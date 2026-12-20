// Read-only local credential discovery for zero-click onboarding across AI tools.
// Never mutates source files, never logs secret values, and writes credentials strictly
// into Windows Credential Manager.

use crate::models::{AccountConfig, AccountKind, AgyMode};
use crate::providers::{gemini_web_bridge, google_agy_cli, muse};
use crate::secrets;
use crate::storage::db::Database;
use serde::{Deserialize, Serialize};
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
        AccountKind::Google => secrets::has_google_secret(&acc.id),
        AccountKind::Claude => secrets::has_claude_secret(&acc.id),
        other => other
            .api_key_tag()
            .map(|t| secrets::has_api_key_secret(t, &acc.id))
            .unwrap_or(false),
    }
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
) -> Option<AccountConfig> {
    if let Some(existing) = accounts
        .iter()
        .find(|a| a.kind == kind && !has_secret_for_account(a))
        .cloned()
    {
        return Some(existing);
    }
    let next_sort = accounts.iter().map(|a| a.sort_order).max().unwrap_or(-1) + 1;
    let id = if accounts.iter().any(|a| a.id == preferred_id) {
        format!("{}-{}", kind_slug(kind), uuid::Uuid::new_v4().simple())
    } else {
        preferred_id.to_string()
    };
    let label = next_natural_label(kind, accounts);
    let acc = AccountConfig {
        id,
        kind,
        label,
        email: None,
        plan_label: None,
        enabled: true,
        sort_order: next_sort,
        google_browser_slot: if matches!(kind, AccountKind::Google | AccountKind::Grok) {
            Some(
                accounts
                    .iter()
                    .filter(|a| a.kind == kind)
                    .count()
                    .min(9) as u8,
            )
        } else {
            None
        },
        agy_mode: AgyMode::Auto,
        agy_profile_dir: None,
        enable_legacy_gemini_cli: false,
        region: region.map(ToString::to_string),
        custom_endpoint: None,
        custom_json_path: None,
        custom_unit: None,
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

pub fn scan_and_import_local_credentials(db: &Database, agy_path: Option<&str>) -> DiscoveryReport {
    let mut report = DiscoveryReport::default();
    let mut accounts = db.list_accounts().unwrap_or_default();

    // 1. OpenAI Codex (~/.codex/auth.json)
    let openai_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::OpenAi && has_secret_for_account(a));
    if !openai_connected {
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
                    ) {
                        if secrets::save_openai_secret(&acc.id, &secret).is_ok() {
                            let _ = db.update_account_metadata(
                                &acc.id,
                                secret.email.as_deref(),
                                secret.plan_hint.as_deref(),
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
    if !claude_connected {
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
                        ) {
                            if secrets::save_claude_secret(&acc.id, &secret).is_ok() {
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

    // 3. Google OAuth (~/.gemini/oauth_creds.json)
    if let Some(gpath) = default_gemini_oauth_path() {
        if gpath.exists() {
            if let Ok(secret) = secrets::read_google_oauth_file(&gpath) {
                if let Some(target) = accounts
                    .iter()
                    .find(|a| a.kind == AccountKind::Google && !has_secret_for_account(a))
                    .cloned()
                {
                    if secrets::save_google_secret(&target.id, &secret).is_ok() {
                        let _ = db.update_account_metadata(
                            &target.id,
                            secret.email.as_deref(),
                            None,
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

    // 4. Google agy CLI presence (+ auto-create Gemini account on fresh install when signed in)
    report.agy_cli_found = google_agy_cli::locate_agy_binary(agy_path).is_some();
    if report.agy_cli_found && !accounts.iter().any(|a| a.kind == AccountKind::Google) {
        if let Some(agy_email) = google_agy_cli::discover_agy_display_email() {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Google,
                "google-1",
                "Gemini",
                None,
            ) {
                let _ = db.update_account_metadata(&acc.id, Some(&agy_email), None);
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

    // 4b. Auto-discover Gemini Web Bridge slots (/u/0..=/u/9) when cache files exist.
    for slot in 0u8..=9 {
        if gemini_web_bridge::slot_cache_path(slot).exists()
            && !accounts
                .iter()
                .any(|a| a.kind == AccountKind::Google && a.google_browser_slot == Some(slot))
        {
            let next_sort = accounts.iter().map(|a| a.sort_order).max().unwrap_or(-1) + 1;
            let label = next_natural_label(AccountKind::Google, &accounts);
            let id = format!("google-web-{slot}");
            let acc = AccountConfig {
                id: id.clone(),
                kind: AccountKind::Google,
                label: label.clone(),
                email: None,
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
            };
            if db.upsert_account(&acc).is_ok() {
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
    }

    // 4c. Meta Muse Code (~/.config/muse/auth.json or muse CLI)
    let muse_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Muse && has_secret_for_account(a));
    if !muse_connected {
        let mut muse_imported = false;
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
                    ) {
                        if secrets::save_api_key_secret("muse", &acc.id, &tok).is_ok() {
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
        if !muse_imported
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
            ) {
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

    // 5. Grok (~/.grok/auth.json or Bridge cache grok_u0.json)
    let grok_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Grok && has_secret_for_account(a));
    if !grok_connected {
        if let Some(path) = secrets::default_grok_auth_path() {
            if path.exists() {
                if let Ok(tok) = secrets::read_grok_auth_token_from_file(&path) {
                    if let Some(acc) = find_or_create_account(
                        db,
                        &mut accounts,
                        AccountKind::Grok,
                        "grok-auto",
                        "SuperGrok",
                        None,
                    ) {
                        if secrets::save_api_key_secret("grok", &acc.id, &tok).is_ok() {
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
            }
        } else if gemini_web_bridge::bridge_data_dir().join("grok_u0.json").exists()
            && !accounts.iter().any(|a| a.kind == AccountKind::Grok)
        {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Grok,
                "grok-web-0",
                "Grok 网页端",
                None,
            ) {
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

    // 6. GitHub Copilot
    let copilot_connected = accounts
        .iter()
        .any(|a| a.kind == AccountKind::Copilot && has_secret_for_account(a));
    if !copilot_connected {
        if let Some((tok, source)) = discover_copilot_token() {
            if let Some(acc) = find_or_create_account(
                db,
                &mut accounts,
                AccountKind::Copilot,
                "copilot-auto",
                "GitHub Copilot",
                None,
            ) {
                if secrets::save_api_key_secret("copilot", &acc.id, &tok).is_ok() {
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
        if let Some(acc) =
            find_or_create_account(db, &mut accounts, kind, &pref_id, default_label, region)
        {
            if secrets::save_api_key_secret(tag, &acc.id, tok).is_ok() {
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
    if !accounts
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
                ) {
                    if let Ok(team_id) = std::env::var("XAI_TEAM_ID") {
                        let tid = team_id.trim();
                        if !tid.is_empty() {
                            acc.custom_json_path = Some(tid.to_string());
                            let _ = db.upsert_account(&acc);
                        }
                    }
                    if secrets::save_api_key_secret("xai_api", &acc.id, tok).is_ok() {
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
}
