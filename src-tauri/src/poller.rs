use crate::models::{
    now_unix, AccountConfig, AccountKind, AccountState, AgyMode, AppSettings, QuotaStatus,
    ServiceQuota,
};
use crate::providers::{
    api_balance, build_http_client, claude, coding_plans, copilot, gemini_web_bridge,
    google_agy_cli, google_cloudcode, grok, muse, openai_codex,
};
use crate::secrets;
use crate::storage::db::Database;
use std::time::Duration;

fn extract_balance_display(services: &[ServiceQuota]) -> Option<String> {
    services.iter().find_map(|s| {
        if !matches!(s.status, QuotaStatus::Live | QuotaStatus::Cached) {
            return None;
        }
        s.credits
            .as_ref()
            .and_then(|c| c.balance_display.clone())
    })
}

/// Resolves the single Google account that owns the currently active global `agy.exe` session.
/// Uses email matching first so switching accounts inside Antigravity never overwrites the wrong account.
pub fn resolve_agy_owner_google_id(
    accounts: &[AccountConfig],
    active_agy_email: Option<&str>,
) -> Option<String> {
    let mut googles: Vec<&AccountConfig> = accounts
        .iter()
        .filter(|a| a.enabled && a.kind == AccountKind::Google)
        .collect();
    googles.sort_by_key(|a| (a.sort_order, a.id.as_str()));

    if let Some(active_em) = active_agy_email
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())
    {
        if let Some(matched) = googles.iter().find(|a| {
            a.email
                .as_deref()
                .map(|e| e.trim().eq_ignore_ascii_case(active_em))
                .unwrap_or(false)
        }) {
            return Some(matched.id.clone());
        }
        // No account carries this email yet: attribute to the first unattributed non-OAuth-only account.
        return googles
            .iter()
            .find(|a| a.email.is_none() && a.agy_mode != AgyMode::OAuthCloudCode)
            .map(|a| a.id.clone());
    }

    googles
        .iter()
        .find(|a| a.agy_mode == AgyMode::LocalCli)
        .or_else(|| googles.iter().find(|a| a.agy_mode == AgyMode::Auto))
        .map(|a| a.id.clone())
}

pub fn find_primary_agy_google_id(accounts: &[AccountConfig]) -> Option<String> {
    let active_email = google_agy_cli::discover_agy_display_email();
    let eligible: Vec<AccountConfig> = accounts
        .iter()
        .filter(|a| a.kind != AccountKind::Google || !secrets::has_agy_profile_secret(&a.id))
        .cloned()
        .collect();
    resolve_agy_owner_google_id(&eligible, active_email.as_deref())
}

pub async fn fetch_single_account(
    client: &reqwest::Client,
    db: &Database,
    settings: &AppSettings,
    account: &AccountConfig,
    allow_local_agy: bool,
) -> AccountState {
    let cached_services = db.load_snapshots_for_account(&account.id).unwrap_or_default();

    let (mut services, discovered_plan, discovered_email, connected, err_msg) = match account.kind {
        AccountKind::OpenAi => openai_codex::fetch_openai_account(client, account).await,
        AccountKind::Google => {
            fetch_google_account(client, settings, account, allow_local_agy, &cached_services).await
        }
        AccountKind::Claude => claude::fetch_claude_account(client, account).await,
        AccountKind::Grok => grok::fetch_grok_account(client, account).await,
        AccountKind::Muse => muse::fetch_muse_account(client, account).await,
        AccountKind::Manus => api_balance::fetch_manus_account(client, account).await,
        AccountKind::Copilot => copilot::fetch_copilot_account(client, account).await,
        AccountKind::Cursor | AccountKind::Zhipu | AccountKind::MiniMax => {
            coding_plans::fetch_coding_plan_account(client, account).await
        }
        AccountKind::Moonshot if account.region.as_deref() == Some("kimi_code") => {
            coding_plans::fetch_kimi_code_account(client, account).await
        }
        AccountKind::DeepSeek
        | AccountKind::OpenRouter
        | AccountKind::Moonshot
        | AccountKind::SiliconFlow
        | AccountKind::OneApi
        | AccountKind::OpenAiApi
        | AccountKind::AnthropicApi
        | AccountKind::Mistral
        | AccountKind::Perplexity
        | AccountKind::Together
        | AccountKind::Poe
        | AccountKind::XaiApi
        | AccountKind::ElevenLabs
        | AccountKind::Custom => api_balance::fetch_balance_account(client, account).await,
    };

    // Drop legacy obsolete service caches if present from v0.1.
    let _ = db.remove_snapshot(&account.id, "chatgpt_web_chat");
    if account.kind == AccountKind::Google && !account.enable_legacy_gemini_cli {
        let _ = db.remove_snapshot(&account.id, "gemini_cli");
    }

    if discovered_email.is_some() || discovered_plan.is_some() {
        let _ = db.update_account_metadata(
            &account.id,
            discovered_email.as_deref(),
            discovered_plan.as_deref(),
        );
    }

    for svc in &mut services {
        if svc.status == QuotaStatus::Live {
            let _ = db.save_snapshot(&account.id, svc);
        } else if svc.status == QuotaStatus::Error {
            if let Some(prev) = cached_services
                .iter()
                .find(|c| c.service_id == svc.service_id && (!c.windows.is_empty() || c.credits.is_some()))
            {
                let mut cached = prev.clone();
                cached.status = QuotaStatus::Cached;
                cached.status_reason = Some(format!(
                    "离线/异常回退缓存（{}）",
                    svc.status_reason.as_deref().unwrap_or("网络异常")
                ));
                *svc = cached;
            }
        }
    }

    let mut config = account.clone();
    if let Some(e) = discovered_email {
        config.email = Some(e);
    }
    if let Some(p) = discovered_plan {
        config.plan_label = Some(p);
    }

    let lowest_remaining = services
        .iter()
        .filter(|s| matches!(s.status, QuotaStatus::Live | QuotaStatus::Cached))
        .filter_map(ServiceQuota::lowest_remaining)
        .reduce(f64::min);

    let balance_display = extract_balance_display(&services);

    let last_updated = services
        .iter()
        .filter(|s| matches!(s.status, QuotaStatus::Live | QuotaStatus::Cached))
        .map(|s| s.fetched_at)
        .max()
        .or_else(|| cached_services.iter().map(|s| s.fetched_at).max());

    AccountState {
        config,
        connected,
        last_updated,
        lowest_remaining,
        balance_display,
        services,
        error_message: err_msg,
    }
}

async fn fetch_google_account(
    client: &reqwest::Client,
    settings: &AppSettings,
    account: &AccountConfig,
    allow_local_agy: bool,
    cached_services: &[ServiceQuota],
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let has_oauth = secrets::has_google_secret(&account.id);
    let has_agy_profile = secrets::has_agy_profile_secret(&account.id);

    let cached_agy_fallback = |now_ts: i64| -> ServiceQuota {
        if let Some(prev) = cached_services
            .iter()
            .find(|c| c.service_id == "antigravity" && !c.windows.is_empty())
        {
            let mut cached = prev.clone();
            cached.status = QuotaStatus::Cached;
            cached.status_reason = Some(
                "本机 agy 当前已切换至其他账号（保留此账号上次同步缓存；点击「浏览器登录 Google 账号」可独立实时刷新）".into(),
            );
            cached
        } else {
            ServiceQuota::auth_required(
                "antigravity",
                "Antigravity",
                "独立账号：点击「浏览器登录 Google 账号」即可独立并发监控，互不影响主账号",
                now_ts,
            )
        }
    };

    let (mut antigravity, gemini_cli, mut email, tier_label) = match account.agy_mode {
        AgyMode::LocalCli => {
            let (agy, iso_email) = if has_agy_profile {
                google_agy_cli::fetch_via_isolated_agy_profile(settings.agy_path.as_deref(), &account.id).await
            } else if allow_local_agy {
                (
                    google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await,
                    None,
                )
            } else {
                (cached_agy_fallback(now), None)
            };
            let cli = if account.enable_legacy_gemini_cli && has_oauth {
                let (_, c, _, _) = google_cloudcode::fetch_google_cloudcode_services(
                    client,
                    &account.id,
                    settings.google_use_sandbox_fallback,
                )
                .await;
                c
            } else {
                ServiceQuota::auth_required(
                    "gemini_cli",
                    "Legacy Gemini CLI（Workspace / 企业版）",
                    "未授权：请导入企业版 oauth_creds.json",
                    now,
                )
            };
            let agy_email = if has_agy_profile {
                iso_email
            } else if allow_local_agy && agy.status == QuotaStatus::Live {
                google_agy_cli::discover_agy_display_email()
            } else {
                None
            };
            (agy, cli, agy_email.or_else(|| account.email.clone()), None)
        }
        AgyMode::OAuthCloudCode => {
            google_cloudcode::fetch_google_cloudcode_services(
                client,
                &account.id,
                settings.google_use_sandbox_fallback,
            )
            .await
        }
        AgyMode::Auto => {
            let (mut agy, cli, mut email, tier) = if has_agy_profile {
                let (iso_agy, iso_email) = google_agy_cli::fetch_via_isolated_agy_profile(
                    settings.agy_path.as_deref(),
                    &account.id,
                )
                .await;
                let cli_res = if account.enable_legacy_gemini_cli && has_oauth {
                    let (_, c, _, _) = google_cloudcode::fetch_google_cloudcode_services(
                        client,
                        &account.id,
                        settings.google_use_sandbox_fallback,
                    )
                    .await;
                    c
                } else {
                    ServiceQuota::auth_required(
                        "gemini_cli",
                        "Legacy Gemini CLI（Workspace / 企业版）",
                        "未授权：仅企业版 / Workspace 账号按需启用",
                        now,
                    )
                };
                (iso_agy, cli_res, iso_email.or_else(|| account.email.clone()), None)
            } else if has_oauth {
                google_cloudcode::fetch_google_cloudcode_services(
                    client,
                    &account.id,
                    settings.google_use_sandbox_fallback,
                )
                .await
            } else {
                (
                    if allow_local_agy {
                        ServiceQuota::auth_required(
                            "antigravity",
                            "Antigravity",
                            "未授权：点击「浏览器登录 Google 账号」即可连接",
                            now,
                        )
                    } else {
                        cached_agy_fallback(now)
                    },
                    ServiceQuota::auth_required(
                        "gemini_cli",
                        "Legacy Gemini CLI（Workspace / 企业版）",
                        "未授权：仅企业版 / Workspace 账号按需启用",
                        now,
                    ),
                    account.email.clone(),
                    None,
                )
            };
            if !has_agy_profile && agy.status != QuotaStatus::Live && allow_local_agy {
                let cli_agy =
                    google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await;
                if cli_agy.status == QuotaStatus::Live {
                    agy = cli_agy;
                    if email.is_none() {
                        email = google_agy_cli::discover_agy_display_email();
                    }
                }
            }
            (agy, cli, email, tier)
        }
    };

    antigravity.service_id = "antigravity".into();
    antigravity.display_name = "Antigravity".into();
    if antigravity.shared_note.is_none() {
        antigravity.shared_note = Some(
            "Antigravity IDE 与 agy CLI 共享同一开发池（独立于 Gemini App 网页/移动端）。".into(),
        );
    }

    // Independent consumer Gemini App / Web pool via per-slot Browser Bridge (/u/0, /u/1, /u/2, ...).
    let slot = account.google_browser_slot.unwrap_or(0);
    let (mut gemini_web, web_email) = gemini_web_bridge::read_gemini_web_slot_with_email(slot);
    gemini_web.display_name = "Gemini App / 网页端".into();
    if email.is_none() {
        email = web_email;
    }

    let mut services = vec![antigravity, gemini_web];
    if account.enable_legacy_gemini_cli {
        services.push(gemini_cli);
    }

    let connected = has_oauth
        || has_agy_profile
        || matches!(services[0].status, QuotaStatus::Live | QuotaStatus::Cached)
        || matches!(services[1].status, QuotaStatus::Live | QuotaStatus::Cached);

    let err_msg = if (has_oauth || has_agy_profile) && services[0].status == QuotaStatus::Error {
        services[0].status_reason.clone()
    } else {
        None
    };

    (services, tier_label, email, connected, err_msg)
}

pub async fn fetch_all_accounts(db: &Database, settings: &AppSettings) -> Vec<AccountState> {
    let client = build_http_client();
    let accounts = db.list_accounts().unwrap_or_default();
    let primary_agy_id = find_primary_agy_google_id(&accounts);
    let mut handles = Vec::new();
    for (idx, acc) in accounts.into_iter().filter(|a| a.enabled).enumerate() {
        let client_c = client.clone();
        let db_c = db.clone();
        let settings_c = settings.clone();
        let allow_local_agy = primary_agy_id.as_deref() == Some(acc.id.as_str());
        handles.push(tokio::spawn(async move {
            // Mild staggered jitter capped at 2.4s so even 20+ accounts stay polite without lagging.
            let jitter_ms = ((idx as u64) * 140).min(2400);
            if jitter_ms > 0 {
                tokio::time::sleep(Duration::from_millis(jitter_ms)).await;
            }
            fetch_single_account(&client_c, &db_c, &settings_c, &acc, allow_local_agy).await
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        if let Ok(state) = h.await {
            results.push(state);
        }
    }
    results.sort_by_key(|a| a.config.sort_order);
    results
}

pub fn load_cached_account_states(db: &Database) -> Vec<AccountState> {
    let accounts = db.list_accounts().unwrap_or_default();
    accounts
        .into_iter()
        .filter(|a| a.enabled)
        .map(|acc| {
            let mut cached = db.load_snapshots_for_account(&acc.id).unwrap_or_default();
            cached.retain(|s| {
                s.service_id != "chatgpt_web_chat"
                    && (acc.kind != AccountKind::Google || acc.enable_legacy_gemini_cli || s.service_id != "gemini_cli")
            });
            for s in &mut cached {
                if s.status == QuotaStatus::Live {
                    s.status = QuotaStatus::Cached;
                }
            }
            let connected = match acc.kind {
                AccountKind::OpenAi => secrets::has_openai_secret(&acc.id),
                AccountKind::Google => {
                    secrets::has_google_secret(&acc.id)
                        || secrets::has_agy_profile_secret(&acc.id)
                        || !cached.is_empty()
                }
                AccountKind::Claude => secrets::has_claude_secret(&acc.id),
                AccountKind::Grok => secrets::has_api_key_secret("grok", &acc.id) || !cached.is_empty(),
                other => other
                    .api_key_tag()
                    .map(|tag| secrets::has_api_key_secret(tag, &acc.id))
                    .unwrap_or(false),
            };
            let lowest_remaining = cached
                .iter()
                .filter_map(ServiceQuota::lowest_remaining)
                .reduce(f64::min);
            let balance_display = extract_balance_display(&cached);
            let last_updated = cached.iter().map(|s| s.fetched_at).max();
            AccountState {
                config: acc,
                connected,
                last_updated,
                lowest_remaining,
                balance_display,
                services: cached,
                error_message: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_google(id: &str, sort: i32, email: Option<&str>) -> AccountConfig {
        AccountConfig {
            id: id.into(),
            kind: AccountKind::Google,
            label: id.into(),
            email: email.map(ToString::to_string),
            plan_label: None,
            enabled: true,
            sort_order: sort,
            google_browser_slot: Some(sort as u8),
            agy_mode: AgyMode::Auto,
            agy_profile_dir: None,
            enable_legacy_gemini_cli: false,
            region: None,
            custom_endpoint: None,
            custom_json_path: None,
            custom_unit: None,
        }
    }

    #[test]
    fn resolves_agy_owner_by_active_email_without_cross_account_pollution() {
        let accounts = vec![
            mk_google("google-1", 0, Some("first@example.com")),
            mk_google("google-2", 1, Some("second@example.com")),
            mk_google("google-3", 2, None),
        ];
        assert_eq!(
            resolve_agy_owner_google_id(&accounts, Some("second@example.com")).as_deref(),
            Some("google-2")
        );
        assert_eq!(
            resolve_agy_owner_google_id(&accounts, Some("third@example.com")).as_deref(),
            Some("google-3")
        );
        let all_named = vec![
            mk_google("google-1", 0, Some("first@example.com")),
            mk_google("google-2", 1, Some("second@example.com")),
        ];
        assert_eq!(
            resolve_agy_owner_google_id(&all_named, Some("other@example.com")),
            None
        );
    }
}
