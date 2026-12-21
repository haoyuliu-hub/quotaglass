// Read-only local credential discovery for zero-click onboarding across AI tools.
// Never mutates source files, never logs secret values, and writes credentials strictly
// into Windows Credential Manager.

use crate::models::{now_unix, AccountConfig, AccountKind, AgyMode, MAX_BROWSER_SLOT};
use crate::providers::{gemini_web_bridge, google_agy_cli, grok, muse};
use crate::secrets;
use crate::storage::db::{self, Database};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredItem {
    pub account_id: String,
    pub kind: AccountKind,
    pub label: String,
    pub source: String,
    /// `"imported"` | `"already_connected"` | `"needs_login"`
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscoveryReport {
    pub newly_connected: Vec<DiscoveredItem>,
    pub detected_hints: Vec<DiscoveredItem>,
    pub agy_cli_found: bool,
}

fn kind_slug(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::OpenAi => "open_ai",
        AccountKind::Google => "google",
        AccountKind::Claude => "claude",
        AccountKind::Grok => "grok",
        AccountKind::Copilot => "copilot",
        AccountKind::Cursor => "cursor",
        AccountKind::Zhipu => "zhipu",
        AccountKind::MiniMax => "mini_max",
        AccountKind::DeepSeek => "deep_seek",
        AccountKind::OpenRouter => "open_router",
        AccountKind::Moonshot => "moonshot",
        AccountKind::SiliconFlow => "silicon_flow",
        AccountKind::OneApi => "one_api",
        AccountKind::OpenAiApi => "open_ai_api",
        AccountKind::AnthropicApi => "anthropic_api",
        AccountKind::Mistral => "mistral",
        AccountKind::Perplexity => "perplexity",
        AccountKind::Together => "together",
        AccountKind::Muse => "muse",
        AccountKind::Manus => "manus",
        AccountKind::Poe => "poe",
        AccountKind::XaiApi => "xai_api",
        AccountKind::ElevenLabs => "eleven_labs",
        AccountKind::Custom => "custom",
    }
}

fn has_secret_for_account(acc: &AccountConfig) -> bool {
    match acc.kind {
        AccountKind::OpenAi => secrets::has_openai_secret(&acc.id),
        AccountKind::Google => {
            secrets::has_google_secret(&acc.id) || secrets::has_agy_profile_secret(&acc.id)
        }
        AccountKind::Claude => secrets::has_claude_secret(&acc.id),
        other => other
            .api_key_tag()
            .map(|t| secrets::has_api_key_secret(t, &acc.id))
            .unwrap_or(false),
    }
}

/// Derives all discovery source keys associated with an account so delete/unbind can
/// reliably prevent automatic re-import on subsequent startups until the user explicitly rescans.
pub fn derive_discovery_sources_for_account(acc: &AccountConfig) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(src) = acc.discovery_source.as_deref().filter(|s| !s.trim().is_empty()) {
        keys.push(src.trim().to_string());
    }
    match acc.kind {
        AccountKind::OpenAi if acc.id == "openai-1" => keys.push("local:codex".into()),
        AccountKind::Claude if acc.id == "claude-auto" => keys.push("local:claude".into()),
        AccountKind::Copilot if acc.id == "copilot-auto" => keys.push("local:copilot".into()),
        AccountKind::Muse if matches!(acc.id.as_str(), "muse-auto" | "muse-cli") => {
            keys.push("local:muse".into());
            keys.push("local:muse_cli".into());
        }
        AccountKind::Grok => {
            if acc.id == "grok-auto" {
                keys.push("local:grok".into());
            }
            if acc.google_browser_slot == Some(0) {
                keys.push("bridge:grok_u0".into());
            }
        }
        AccountKind::Google => {
            if let Some(slot) = acc.google_browser_slot {
                keys.push(format!("bridge:gemini_u{slot}"));
            }
            if let Some(em) = acc.email.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                keys.push(format!("local:google_oauth:email:{}", em.to_ascii_lowercase()));
            }
            if let Some(sub) = acc
                .provider_subject
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                keys.push(format!("local:google_oauth:sub:{sub}"));
            }
            if acc.id == "google-1"
                && acc.agy_mode != AgyMode::OAuthCloudCode
                && !secrets::has_agy_profile_secret(&acc.id)
            {
                keys.push("local:agy".into());
            }
        }
        _ => {}
    }
    keys.sort();
    keys.dedup();
    keys
}

/// Checks if a local Google OAuth credential already matches any existing account by subject,
/// email, or identical stored token material, and selects at most one genuinely empty candidate.
pub fn select_google_oauth_import_target<'a>(
    accounts: &'a [AccountConfig],
    incoming_email: Option<&str>,
    incoming_subject: Option<&str>,
    has_oauth: impl Fn(&str) -> bool,
    has_agy_profile: impl Fn(&str) -> bool,
    matches_existing_secret: impl Fn(&str) -> bool,
) -> Option<&'a AccountConfig> {
    let norm_email = incoming_email
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let norm_subject = incoming_subject
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // 1. Deduplicate globally: never import the same local OAuth into a second account.
    let already_imported = accounts.iter().any(|a| {
        if a.kind != AccountKind::Google {
            return false;
        }
        if matches_existing_secret(&a.id) {
            return true;
        }
        if !has_oauth(&a.id) {
            return false;
        }
        if let (Some(sub), Some(asub)) = (norm_subject, a.provider_subject.as_deref()) {
            if sub == asub.trim() {
                return true;
            }
        }
        if let (Some(em), Some(aem)) = (norm_email.as_deref(), a.email.as_deref()) {
            if em.eq_ignore_ascii_case(aem.trim()) {
                return true;
            }
        }
        false
    });
    if already_imported {
        return None;
    }

    // 2. Prefer an existing Google account explicitly matching this subject or email without OAuth.
    if let Some(sub) = norm_subject {
        if let Some(matched) = accounts.iter().find(|a| {
            a.kind == AccountKind::Google
                && !has_oauth(&a.id)
                && a.provider_subject.as_deref().map(str::trim) == Some(sub)
        }) {
            return Some(matched);
        }
    }
    if let Some(em) = norm_email.as_deref() {
        if let Some(matched) = accounts.iter().find(|a| {
            a.kind == AccountKind::Google
                && !has_oauth(&a.id)
                && a.email
                    .as_deref()
                    .map(|e| e.trim().eq_ignore_ascii_case(em))
                    .unwrap_or(false)
        }) {
            return Some(matched);
        }
    }

    // 3. Only fall back to a truly unbound empty Google account (no OAuth, no isolated agy, no email/subject).
    accounts.iter().find(|a| {
        a.kind == AccountKind::Google
            && !has_oauth(&a.id)
            && !has_agy_profile(&a.id)
            && a.email.as_deref().map(str::trim).unwrap_or("").is_empty()
            && a.provider_subject
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
    })
}

/// Pure helper for discovering validated Gemini Web Bridge snapshots without overwriting
/// user-edited labels or reusing predictable `google-web-{slot}` IDs.
pub fn discover_gemini_web_slot_action(
    accounts: &[AccountConfig],
    slot: u8,
    raw: &str,
    now: i64,
) -> Option<(Option<String>, Option<String>)> {
    let (_sq, web_email) = gemini_web_bridge::parse_bridge_cache_with_email(raw, slot, now)?;
    // Already bound to this slot -> no-op.
    if accounts
        .iter()
        .any(|a| a.kind == AccountKind::Google && a.google_browser_slot == Some(slot))
    {
        return None;
    }
    // If email matches an existing Google account, bind only when it currently has no slot.
    if let Some(em) = web_email.as_deref() {
        if let Some(existing) = accounts.iter().find(|a| {
            a.kind == AccountKind::Google
                && a.email
                    .as_deref()
                    .map(|e| e.trim().eq_ignore_ascii_case(em))
                    .unwrap_or(false)
        }) {
            return if existing.google_browser_slot.is_none() {
                Some((Some(existing.id.clone()), web_email))
            } else {
                None
            };
        }
    }
    Some((None, web_email))
}

/// Natural naming across unlimited accounts of every AI provider:
/// 1st account has NO number (`ChatGPT`, `Gemini`, `Claude`, `Muse`),
/// 2nd+ appends Arabic numerals (`Gemini 2`, `Gemini 3`, ...), filling the smallest unused gap.
pub fn next_natural_label(kind: AccountKind, accounts: &[AccountConfig]) -> String {
    let base = kind.natural_base_name();
    let legacy_first = format!("{base} 1");
    let has_base = accounts.iter().any(|a| {
        if a.kind != kind {
            return false;
        }
        let lbl = a.label.trim();
        lbl == base || lbl == legacy_first
    });
    if !has_base {
        return base.to_string();
    }
    let prefix = format!("{base} ");
    let used: std::collections::BTreeSet<usize> = accounts
        .iter()
        .filter(|a| a.kind == kind)
        .filter_map(|a| a.label.strip_prefix(&prefix))
        .filter_map(|rest| rest.trim().parse::<usize>().ok())
        .filter(|n| *n >= 2)
        .collect();
    let mut n = 2usize;
    while used.contains(&n) {
        n += 1;
    }
    format!("{base} {n}")
}

fn find_or_create_account(
    db: &Database,
    accounts: &mut Vec<AccountConfig>,
    kind: AccountKind,
    preferred_id: &str,
    _default_label: &str,
    region: Option<&str>,
    discovery_source: Option<&str>,
) -> Option<AccountConfig> {
    if let Some(existing) = accounts.iter().find(|a| {
        a.kind == kind
            && !has_secret_for_account(a)
            && a.email.as_deref().map(str::trim).unwrap_or("").is_empty()
            && a.provider_subject
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
    }) {
        return Some(existing.clone());
    }
    let next_sort = accounts.iter().map(|a| a.sort_order).max().unwrap_or(-1) + 1;
    let id = if accounts.iter().any(|a| a.id == preferred_id) {
        format!("{}-{}", kind_slug(kind), uuid::Uuid::new_v4().simple())
    } else {
        preferred_id.to_string()
    };
    let label = next_natural_label(kind, accounts);
    let slot = db::next_free_browser_slot(kind, accounts);
    let acc = AccountConfig {
        id,
        kind,
        label,
        email: None,
        plan_label: None,
        enabled: true,
        sort_order: next_sort,
        google_browser_slot: slot,
        agy_mode: AgyMode::Auto,
        agy_profile_dir: None,
        enable_legacy_gemini_cli: false,
        region: region.map(ToString::to_string),
        custom_endpoint: None,
        custom_json_path: None,
        custom_unit: None,
        config_version: 1,
        discovery_source: discovery_source.map(ToString::to_string),
        provider_subject: None,
    };
    if db.upsert_account(&acc).is_ok() {
        accounts.push(acc.clone());
        Some(acc)
    } else {
        None
    }
}

pub fn parse_copilot_hosts_json(raw: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object()?;
    for (host, entry) in obj {
        if host.contains("github.com") {
            if let Some(tok) = entry
                .get("oauth_token")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(tok.to_string());
            }
        }
    }
    obj.values().find_map(|entry| {
        entry
            .get("oauth_token")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    })
}

pub fn parse_gh_hosts_yml(raw: &str) -> Option<String> {
    let mut in_github = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.chars().take_while(|c| c.is_whitespace()).count();
        if indent == 0 {
            in_github = trimmed.starts_with("github.com:");
            continue;
        }
        if in_github {
            if let Some(rest) = trimmed.strip_prefix("oauth_token:") {
                let tok = rest
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim();
                if !tok.is_empty() {
                    return Some(tok.to_string());
                }
            }
        }
    }
    None
}

fn discover_copilot_token() -> Option<(String, String)> {
    if let Some(local) = dirs::data_local_dir() {
        for name in ["hosts.json", "apps.json"] {
            let path = local.join("github-copilot").join(name);
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Some(tok) = parse_copilot_hosts_json(&raw) {
                    return Some((tok, format!("github-copilot/{name}")));
                }
            }
        }
    }
    if let Some(roaming) = dirs::config_dir() {
        let path = roaming.join("GitHub CLI").join("hosts.yml");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Some(tok) = parse_gh_hosts_yml(&raw) {
                return Some((tok, "GitHub CLI/hosts.yml".into()));
            }
        }
    }
    for var in ["COPILOT_TOKEN", "GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), format!("环境变量 {var}")));
            }
        }
    }
    None
}

fn default_gemini_oauth_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini").join("oauth_creds.json"))
}

pub fn scan_and_import_local_credentials_with_options(
    db: &Database,
    agy_path: Option<&str>,
    include_ignored: bool,
) -> DiscoveryReport {
    let mut report = DiscoveryReport::default();
    let mut accounts = db.list_accounts().unwrap_or_default();
    let ignored: HashSet<String> = if include_ignored {
        HashSet::new()
    } else {
        db.list_ignored_discovery_sources()
    };
    let source_allowed = |key: &str| include_ignored || !ignored.contains(key);
    let clear_if_manual = |key: &str| {
        if include_ignored {
            let _ = db.unignore_discovery_source(key);
        }
    };
    let now = now_unix();

    // 1. OpenAI Codex (~/.codex/auth.json)
    let openai_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::OpenAi && has_secret_for_account(a));
    if !openai_connected && source_allowed("local:codex") {
        if let Some(auth_path) = secrets::default_codex_auth_path() {
            if auth_path.exists() {
                if let Ok(secret) = secrets::read_codex_auth_file(&auth_path) {
                    if let Some(acc) = find_or_create_account(
                        db,
                        &mut accounts,
                        AccountKind::OpenAi,
                        "openai-1",
                        "ChatGPT Plus",
                        None,
                        Some("local:codex"),
                    ) {
                        if secrets::save_openai_secret(&acc.id, &secret).is_ok() {
                            clear_if_manual("local:codex");
                            let _ = db.bump_account_version(&acc.id);
                            let _ = db.update_account_metadata_if_version(
                                &acc.id,
                                None,
                                secret.email.as_deref(),
                                secret.plan_hint.as_deref(),
                                secret.account_id.as_deref(),
                            );
                            report.newly_connected.push(DiscoveredItem {
                                account_id: acc.id,
                                kind: AccountKind::OpenAi,
                                label: acc.label,
                                source: "~/.codex/auth.json".into(),
                                status: "imported".into(),
                            });
                        }
                    }
                }
            }
        }
    }

    // 2. Claude Code (~/.claude/.credentials.json)
    let claude_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Claude && has_secret_for_account(a));
    if !claude_connected && source_allowed("local:claude") {
        if let Some(path) = secrets::default_claude_credentials_path() {
            if path.exists() {
                match secrets::read_claude_credentials_file(&path) {
                    Ok(secret) => {
                        if let Some(acc) = find_or_create_account(
                            db,
                            &mut accounts,
                            AccountKind::Claude,
                            "claude-auto",
                            "Claude Pro",
                            None,
                            Some("local:claude"),
                        ) {
                            if secrets::save_claude_secret(&acc.id, &secret).is_ok() {
                                clear_if_manual("local:claude");
                                let _ = db.bump_account_version(&acc.id);
                                report.newly_connected.push(DiscoveredItem {
                                    account_id: acc.id,
                                    kind: AccountKind::Claude,
                                    label: acc.label,
                                    source: "~/.claude/.credentials.json".into(),
                                    status: "imported".into(),
                                });
                            }
                        }
                    }
                    Err(_) => {
                        report.detected_hints.push(DiscoveredItem {
                            account_id: "claude-auto".into(),
                            kind: AccountKind::Claude,
                            label: "Claude Code".into(),
                            source: "检测到 ~/.claude，在终端运行 claude 并 /login 后可自动导入".into(),
                            status: "needs_login".into(),
                        });
                    }
                }
            }
        }
    }

    // 3. Google OAuth (~/.gemini/oauth_creds.json) with identity & token deduplication
    if source_allowed("local:google_oauth") {
        if let Some(gpath) = default_gemini_oauth_path() {
            if gpath.exists() {
                if let Ok(secret) = secrets::read_google_oauth_file(&gpath) {
                    let email_key = secret
                        .email
                        .as_deref()
                        .map(|e| format!("local:google_oauth:email:{}", e.trim().to_ascii_lowercase()));
                    let sub_key = secret
                        .subject
                        .as_deref()
                        .map(|s| format!("local:google_oauth:sub:{}", s.trim()));
                    let allowed_identity = email_key
                        .as_deref()
                        .map(source_allowed)
                        .unwrap_or(true)
                        && sub_key.as_deref().map(source_allowed).unwrap_or(true);
                    if allowed_identity {
                        let target = select_google_oauth_import_target(
                            &accounts,
                            secret.email.as_deref(),
                            secret.subject.as_deref(),
                            secrets::has_google_secret,
                            secrets::has_agy_profile_secret,
                            |id| {
                                let Ok(Some(existing)) = secrets::load_google_secret(id) else {
                                    return false;
                                };
                                match (existing.refresh_token.as_deref(), secret.refresh_token.as_deref()) {
                                    (Some(a), Some(b)) if !a.is_empty() && a == b => return true,
                                    _ => {}
                                }
                                match (existing.access_token.as_deref(), secret.access_token.as_deref()) {
                                    (Some(a), Some(b)) if !a.is_empty() && a == b => true,
                                    _ => false,
                                }
                            },
                        )
                        .cloned();
                        if let Some(target) = target {
                            if secrets::save_google_secret(&target.id, &secret).is_ok() {
                                clear_if_manual("local:google_oauth");
                                if let Some(k) = email_key.as_deref() {
                                    clear_if_manual(k);
                                }
                                if let Some(k) = sub_key.as_deref() {
                                    clear_if_manual(k);
                                }
                                let _ = db.bump_account_version(&target.id);
                                let _ = db.update_account_metadata_if_version(
                                    &target.id,
                                    None,
                                    secret.email.as_deref(),
                                    None,
                                    secret.subject.as_deref(),
                                );
                                report.newly_connected.push(DiscoveredItem {
                                    account_id: target.id,
                                    kind: AccountKind::Google,
                                    label: target.label,
                                    source: "~/.gemini/oauth_creds.json".into(),
                                    status: "imported".into(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. Google agy CLI presence (+ auto-create Gemini account on fresh install when signed in)
    report.agy_cli_found = google_agy_cli::locate_agy_binary(agy_path).is_some();
    if report.agy_cli_found
        && source_allowed("local:agy")
        && !accounts.iter().any(|a| a.kind == AccountKind::Google)
    {
        if let Some(agy_email) = google_agy_cli::discover_agy_display_email() {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Google,
                "google-1",
                "Gemini",
                None,
                Some("local:agy"),
            ) {
                clear_if_manual("local:agy");
                let _ = db.update_account_metadata_if_version(
                    &acc.id,
                    None,
                    Some(&agy_email),
                    None,
                    None,
                );
                report.newly_connected.push(DiscoveredItem {
                    account_id: acc.id,
                    kind: AccountKind::Google,
                    label: acc.label,
                    source: format!("本机 Antigravity ({agy_email})"),
                    status: "imported".into(),
                });
            }
        }
    }

    // 4b. Auto-discover validated Gemini Web Bridge slots (/u/0..=/u/MAX_BROWSER_SLOT).
    // Uses unique UUID IDs so manually edited accounts are never overwritten.
    for slot in 0u8..=MAX_BROWSER_SLOT {
        let source_key = format!("bridge:gemini_u{slot}");
        if !source_allowed(&source_key) {
            continue;
        }
        let path = gemini_web_bridge::slot_cache_path(slot);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some((bind_existing_id, web_email)) =
            discover_gemini_web_slot_action(&accounts, slot, &raw, now)
        else {
            continue;
        };
        if let Some(existing_id) = bind_existing_id {
            if let Some(idx) = accounts.iter().position(|a| a.id == existing_id) {
                let mut updated = accounts[idx].clone();
                updated.google_browser_slot = Some(slot);
                if updated.discovery_source.is_none() {
                    updated.discovery_source = Some(source_key.clone());
                }
                if db.upsert_account_with_slot_policy(&mut updated, false).is_ok() {
                    clear_if_manual(&source_key);
                    accounts[idx] = updated.clone();
                    report.newly_connected.push(DiscoveredItem {
                        account_id: updated.id,
                        kind: AccountKind::Google,
                        label: updated.label,
                        source: format!("Browser Bridge gemini_u{slot}.json"),
                        status: "imported".into(),
                    });
                }
            }
            continue;
        }

        let next_sort = accounts.iter().map(|a| a.sort_order).max().unwrap_or(-1) + 1;
        let label = next_natural_label(AccountKind::Google, &accounts);
        let id = format!("google-web-{}", uuid::Uuid::new_v4().simple());
        let mut acc = AccountConfig {
            id: id.clone(),
            kind: AccountKind::Google,
            label: label.clone(),
            email: web_email,
            plan_label: None,
            enabled: true,
            sort_order: next_sort,
            google_browser_slot: Some(slot),
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
            config_version: 1,
            discovery_source: Some(source_key.clone()),
            provider_subject: None,
        };
        if db.upsert_account_with_slot_policy(&mut acc, false).is_ok() {
            clear_if_manual(&source_key);
            accounts.push(acc);
            report.newly_connected.push(DiscoveredItem {
                account_id: id,
                kind: AccountKind::Google,
                label,
                source: format!("Browser Bridge gemini_u{slot}.json"),
                status: "imported".into(),
            });
        }
    }

    // 4c. Meta Muse Code (~/.config/muse/auth.json or muse CLI)
    let muse_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Muse && has_secret_for_account(a));
    if !muse_connected {
        let mut muse_imported = false;
        if source_allowed("local:muse") {
            if let Some(mpath) = secrets::default_muse_auth_path() {
                if mpath.exists() {
                    if let Ok(tok) = secrets::read_muse_token_from_file(&mpath) {
                        if let Some(acc) = find_or_create_account(
                            db,
                            &mut accounts,
                            AccountKind::Muse,
                            "muse-auto",
                            "Muse",
                            None,
                            Some("local:muse"),
                        ) {
                            if secrets::save_api_key_secret("muse", &acc.id, &tok).is_ok() {
                                clear_if_manual("local:muse");
                                let _ = db.bump_account_version(&acc.id);
                                muse_imported = true;
                                report.newly_connected.push(DiscoveredItem {
                                    account_id: acc.id,
                                    kind: AccountKind::Muse,
                                    label: acc.label,
                                    source: "~/.config/muse/auth.json".into(),
                                    status: "imported".into(),
                                });
                            }
                        }
                    }
                }
            }
        }
        if !muse_imported
            && source_allowed("local:muse_cli")
            && muse::locate_muse_binary().is_some()
            && !accounts.iter().any(|a| a.kind == AccountKind::Muse)
        {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Muse,
                "muse-cli",
                "Muse",
                None,
                Some("local:muse_cli"),
            ) {
                clear_if_manual("local:muse_cli");
                report.newly_connected.push(DiscoveredItem {
                    account_id: acc.id,
                    kind: AccountKind::Muse,
                    label: acc.label,
                    source: "检测到本机 muse CLI".into(),
                    status: "imported".into(),
                });
            }
        }
    }

    // 5. Grok (~/.grok/auth.json or validated Bridge cache grok_u0.json)
    let grok_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Grok && has_secret_for_account(a));
    if !grok_connected {
        let grok_file_exists = secrets::default_grok_auth_path()
            .filter(|p| p.exists())
            .filter(|_| source_allowed("local:grok"));
        if let Some(path) = grok_file_exists {
            if let Ok(tok) = secrets::read_grok_auth_token_from_file(&path) {
                if let Some(acc) = find_or_create_account(
                    db,
                    &mut accounts,
                    AccountKind::Grok,
                    "grok-auto",
                    "SuperGrok",
                    None,
                    Some("local:grok"),
                ) {
                    if secrets::save_api_key_secret("grok", &acc.id, &tok).is_ok() {
                        clear_if_manual("local:grok");
                        let _ = db.bump_account_version(&acc.id);
                        report.newly_connected.push(DiscoveredItem {
                            account_id: acc.id,
                            kind: AccountKind::Grok,
                            label: acc.label,
                            source: "~/.grok/auth.json".into(),
                            status: "imported".into(),
                        });
                    }
                }
            }
        } else if source_allowed("bridge:grok_u0")
            && !accounts.iter().any(|a| a.kind == AccountKind::Grok)
        {
            let grok_bridge_path = gemini_web_bridge::bridge_data_dir().join("grok_u0.json");
            if let Ok(raw) = std::fs::read_to_string(&grok_bridge_path) {
                if grok::parse_grok_bridge_cache(&raw, 0, now).is_some() {
                    let pref = format!("grok-web-{}", uuid::Uuid::new_v4().simple());
                    if let Some(acc) = find_or_create_account(
                        db,
                        &mut accounts,
                        AccountKind::Grok,
                        &pref,
                        "Grok 网页端",
                        None,
                        Some("bridge:grok_u0"),
                    ) {
                        clear_if_manual("bridge:grok_u0");
                        report.newly_connected.push(DiscoveredItem {
                            account_id: acc.id,
                            kind: AccountKind::Grok,
                            label: acc.label,
                            source: "Browser Bridge grok_u0.json".into(),
                            status: "imported".into(),
                        });
                    }
                }
            }
        }
    }

    // 6. GitHub Copilot
    let copilot_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Copilot && has_secret_for_account(a));
    if !copilot_connected && source_allowed("local:copilot") {
        if let Some((tok, source)) = discover_copilot_token() {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Copilot,
                "copilot-auto",
                "GitHub Copilot",
                None,
                Some("local:copilot"),
            ) {
                if secrets::save_api_key_secret("copilot", &acc.id, &tok).is_ok() {
                    clear_if_manual("local:copilot");
                    let _ = db.bump_account_version(&acc.id);
                    report.newly_connected.push(DiscoveredItem {
                        account_id: acc.id,
                        kind: AccountKind::Copilot,
                        label: acc.label,
                        source,
                        status: "imported".into(),
                    });
                }
            }
        }
    }

    // 7. Standard AI API environment variables
    let env_mappings: [(&str, AccountKind, &str, Option<&str>); 19] = [
        ("DEEPSEEK_API_KEY", AccountKind::DeepSeek, "DeepSeek", None),
        ("OPENROUTER_API_KEY", AccountKind::OpenRouter, "OpenRouter", None),
        ("MOONSHOT_API_KEY", AccountKind::Moonshot, "Kimi", Some("cn")),
        ("KIMI_API_KEY", AccountKind::Moonshot, "Kimi", Some("kimi_code")),
        ("SILICONFLOW_API_KEY", AccountKind::SiliconFlow, "硅基流动", Some("cn")),
        ("ZHIPU_API_KEY", AccountKind::Zhipu, "智谱 GLM", Some("cn")),
        ("ZAI_API_KEY", AccountKind::Zhipu, "智谱 GLM", Some("global")),
        ("MINIMAX_API_KEY", AccountKind::MiniMax, "MiniMax", Some("cn")),
        ("OPENAI_ADMIN_KEY", AccountKind::OpenAiApi, "OpenAI API", None),
        ("ANTHROPIC_ADMIN_KEY", AccountKind::AnthropicApi, "Anthropic API", None),
        ("MISTRAL_API_KEY", AccountKind::Mistral, "Mistral", None),
        ("PERPLEXITY_API_KEY", AccountKind::Perplexity, "Perplexity", None),
        ("TOGETHER_API_KEY", AccountKind::Together, "Together", None),
        ("MUSE_TOKEN", AccountKind::Muse, "Muse", None),
        ("META_MUSE_TOKEN", AccountKind::Muse, "Muse", None),
        ("MANUS_SESSION_TOKEN", AccountKind::Manus, "Manus", None),
        ("MANUS_COOKIE", AccountKind::Manus, "Manus", None),
        ("POE_API_KEY", AccountKind::Poe, "Poe", None),
        ("ELEVENLABS_API_KEY", AccountKind::ElevenLabs, "ElevenLabs", None),
    ];

    for (var, kind, default_label, region) in env_mappings {
        let env_source = format!("env:{var}");
        if !source_allowed(&env_source) {
            continue;
        }
        let already = accounts
            .iter()
            .any(|a| a.kind == kind && has_secret_for_account(a));
        if already {
            continue;
        }
        let Ok(val) = std::env::var(var) else {
            continue;
        };
        let tok = val.trim();
        if tok.is_empty() {
            continue;
        }
        let Some(tag) = kind.api_key_tag() else {
            continue;
        };
        let pref_id = format!("{}-env", kind_slug(kind));
        if let Some(acc) = find_or_create_account(
            db,
            &mut accounts,
            kind,
            &pref_id,
            default_label,
            region,
            Some(&env_source),
        ) {
            if secrets::save_api_key_secret(tag, &acc.id, tok).is_ok() {
                clear_if_manual(&env_source);
                let _ = db.bump_account_version(&acc.id);
                report.newly_connected.push(DiscoveredItem {
                    account_id: acc.id,
                    kind,
                    label: acc.label,
                    source: format!("环境变量 {var}"),
                    status: "imported".into(),
                });
            }
        }
    }

    // 7b. xAI API Console (`XAI_MANAGEMENT_API_KEY` + optional `XAI_TEAM_ID`)
    if source_allowed("env:XAI_MANAGEMENT_API_KEY")
        && !accounts
            .iter()
            .any(|a| a.kind == AccountKind::XaiApi && has_secret_for_account(a))
    {
        if let Ok(val) = std::env::var("XAI_MANAGEMENT_API_KEY") {
            let tok = val.trim();
            if !tok.is_empty() {
                if let Some(mut acc) = find_or_create_account(
                    db,
                    &mut accounts,
                    AccountKind::XaiApi,
                    "xai-api-env",
                    "xAI API",
                    None,
                    Some("env:XAI_MANAGEMENT_API_KEY"),
                ) {
                    if let Ok(team_id) = std::env::var("XAI_TEAM_ID") {
                        let tid = team_id.trim();
                        if !tid.is_empty() {
                            acc.custom_json_path = Some(tid.to_string());
                            let _ = db.upsert_account(&acc);
                        }
                    }
                    if secrets::save_api_key_secret("xai_api", &acc.id, tok).is_ok() {
                        clear_if_manual("env:XAI_MANAGEMENT_API_KEY");
                        let _ = db.bump_account_version(&acc.id);
                        report.newly_connected.push(DiscoveredItem {
                            account_id: acc.id,
                            kind: AccountKind::XaiApi,
                            label: acc.label,
                            source: "环境变量 XAI_MANAGEMENT_API_KEY".into(),
                            status: "imported".into(),
                        });
                    }
                }
            }
        }
    }

    report
}

pub fn scan_and_import_local_credentials(db: &Database, agy_path: Option<&str>) -> DiscoveryReport {
    scan_and_import_local_credentials_with_options(db, agy_path, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_copilot_hosts_json_and_gh_hosts_yml() {
        let json = r#"{"github.com:Iv1.abc":{"user":"demo","oauth_token":"ghu_testtoken123"}}"#;
        assert_eq!(
            parse_copilot_hosts_json(json).as_deref(),
            Some("ghu_testtoken123")
        );

        let yml = "github.com:\n    user: demo\n    oauth_token: gho_sampletoken456\n    git_protocol: https\n";
        assert_eq!(
            parse_gh_hosts_yml(yml).as_deref(),
            Some("gho_sampletoken456")
        );
    }

    #[test]
    fn generates_uniform_natural_labels_without_number_on_first_and_fills_gaps() {
        let mk = |id: &str, kind: AccountKind, label: &str| AccountConfig {
            id: id.into(),
            kind,
            label: label.into(),
            email: None,
            plan_label: None,
            enabled: true,
            sort_order: 0,
            google_browser_slot: None,
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
            config_version: 1,
            discovery_source: None,
            provider_subject: None,
        };
        let empty: Vec<AccountConfig> = Vec::new();
        assert_eq!(next_natural_label(AccountKind::OpenAi, &empty), "ChatGPT");
        assert_eq!(next_natural_label(AccountKind::Google, &empty), "Gemini");
        assert_eq!(next_natural_label(AccountKind::Claude, &empty), "Claude");
        assert_eq!(next_natural_label(AccountKind::Muse, &empty), "Muse");

        let mut accounts = vec![
            mk("g1", AccountKind::Google, "Gemini"),
            mk("g2", AccountKind::Google, "Gemini 2"),
            mk("g3", AccountKind::Google, "Gemini 3"),
        ];
        assert_eq!(next_natural_label(AccountKind::Google, &accounts), "Gemini 4");
        accounts.retain(|a| a.label != "Gemini 2");
        assert_eq!(next_natural_label(AccountKind::Google, &accounts), "Gemini 2");
        accounts.retain(|a| a.label != "Gemini");
        assert_eq!(next_natural_label(AccountKind::Google, &accounts), "Gemini");
    }

    #[test]
    fn deduplicates_google_oauth_and_skips_isolated_or_named_accounts() {
        let mk_g = |id: &str, email: Option<&str>, sub: Option<&str>| AccountConfig {
            id: id.into(),
            kind: AccountKind::Google,
            label: id.into(),
            email: email.map(ToString::to_string),
            plan_label: None,
            enabled: true,
            sort_order: 0,
            google_browser_slot: None,
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
            config_version: 1,
            discovery_source: None,
            provider_subject: sub.map(ToString::to_string),
        };

        // Account with isolated agy profile must NOT be selected as empty OAuth slot.
        let accs = vec![mk_g("g-iso", None, None), mk_g("g-other", Some("bob@x.com"), None)];
        let target = select_google_oauth_import_target(
            &accs,
            Some("alice@x.com"),
            Some("sub-alice"),
            |_| false,
            |id| id == "g-iso",
            |_| false,
        );
        assert!(target.is_none());

        // Matching email without OAuth IS selected.
        let accs2 = vec![mk_g("g-alice", Some("alice@x.com"), None)];
        let target2 = select_google_oauth_import_target(
            &accs2,
            Some("ALICE@x.com"),
            Some("sub-alice"),
            |_| false,
            |_| false,
            |_| false,
        );
        assert_eq!(target2.map(|a| a.id.as_str()), Some("g-alice"));

        // Second scan once OAuth exists for alice must NOT import into an empty second account.
        let accs3 = vec![mk_g("g-alice", Some("alice@x.com"), Some("sub-alice")), mk_g("g-empty", None, None)];
        let target3 = select_google_oauth_import_target(
            &accs3,
            Some("alice@x.com"),
            Some("sub-alice"),
            |id| id == "g-alice",
            |_| false,
            |_| false,
        );
        assert!(target3.is_none());
    }

    #[test]
    fn gemini_web_discovery_never_overwrites_moved_slot_or_accepts_expired_files() {
        let valid_u0 = r#"{
            "version": 1,
            "provider": "gemini",
            "observed_at": 1000,
            "payload": {
                "account_id": "0",
                "tier": 2,
                "ratio5h": 0.8,
                "resetTime5h": 5000,
                "ratio7d": 0.7,
                "resetTime7d": 90000,
                "email": "user@example.com"
            }
        }"#;
        let expired_u0 = r#"{
            "version": 1,
            "provider": "gemini",
            "observed_at": 1000,
            "payload": {
                "account_id": "0",
                "tier": 2,
                "ratio5h": 0.8,
                "resetTime5h": 1100,
                "ratio7d": 0.7,
                "resetTime7d": 1100,
                "email": "user@example.com"
            }
        }"#;
        assert!(discover_gemini_web_slot_action(&[], 0, expired_u0, 2000).is_none());

        // User moved `google-web-0` ("My label") to slot 1 -> discovering u0 creates a NEW card,
        // never reuses `google-web-0` and never matches a different email.
        let mut moved = AccountConfig {
            id: "google-web-0".into(),
            kind: AccountKind::Google,
            label: "My label".into(),
            email: Some("other@example.com".into()),
            plan_label: None,
            enabled: true,
            sort_order: 0,
            google_browser_slot: Some(1),
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
            config_version: 2,
            discovery_source: None,
            provider_subject: None,
        };
        let action = discover_gemini_web_slot_action(&[moved.clone()], 0, valid_u0, 1100);
        assert_eq!(action, Some((None, Some("user@example.com".into()))));

        // Same email with no slot binds to existing account instead of duplicating.
        moved.email = Some("user@example.com".into());
        moved.google_browser_slot = None;
        let action_bind = discover_gemini_web_slot_action(&[moved], 0, valid_u0, 1100);
        assert_eq!(
            action_bind,
            Some((Some("google-web-0".into()), Some("user@example.com".into())))
        );
    }

    #[test]
    fn manual_account_deletion_does_not_ignore_platform_wide_local_source() {
        let manual_openai = AccountConfig {
            id: "open_ai-1700000000000".into(),
            kind: AccountKind::OpenAi,
            label: "Manual Work".into(),
            email: None,
            plan_label: None,
            enabled: true,
            sort_order: 0,
            google_browser_slot: None,
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
            config_version: 1,
            discovery_source: None,
            provider_subject: None,
        };
        assert!(!derive_discovery_sources_for_account(&manual_openai).contains(&"local:codex".to_string()));

        let auto_openai = AccountConfig {
            id: "openai-1".into(),
            discovery_source: Some("local:codex".into()),
            ..manual_openai
        };
        assert!(derive_discovery_sources_for_account(&auto_openai).contains(&"local:codex".to_string()));
    }
}
