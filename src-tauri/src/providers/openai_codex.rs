// MIT-adapted from JoshuaWang2211/ai-quota-deck (codex.rs), SeptYagu/codex-usage-overlay
// (codex/client.rs), and akiiwa-games/usage-float (CODEX_CLIENT_ID / token refresh).

use crate::models::{
    now_unix, AccountConfig, CreditsInfo, ModelQuota, QuotaProvenance, QuotaStatus, QuotaWindow,
    ServiceQuota,
};
use crate::secrets::{self, OpenAiOAuthSecret};
use anyhow::{anyhow, Result};
use serde::Deserialize;

pub const CODEX_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
pub const CODEX_TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
pub const DEFAULT_CODEX_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";

#[derive(Debug, Deserialize)]
struct UsageResponse {
    plan_type: Option<String>,
    rate_limit: Option<RateLimitBlock>,
    code_review_rate_limit: Option<RateLimitBlock>,
    additional_rate_limits: Option<Vec<AdditionalRateLimit>>,
    model_usage: Option<std::collections::BTreeMap<String, ModelAvailability>>,
    credits: Option<CreditsBlock>,
    rate_limit_reset_credits: Option<ResetCreditsBlock>,
}

#[derive(Debug, Deserialize)]
struct RateLimitBlock {
    #[allow(dead_code)]
    allowed: Option<bool>,
    #[allow(dead_code)]
    limit_reached: Option<bool>,
    primary_window: Option<WindowBlock>,
    secondary_window: Option<WindowBlock>,
}

#[derive(Debug, Deserialize)]
struct AdditionalRateLimit {
    limit_name: Option<String>,
    #[allow(dead_code)]
    metered_feature: Option<String>,
    rate_limit: Option<RateLimitBlock>,
}

#[derive(Debug, Deserialize)]
struct WindowBlock {
    used_percent: Option<f64>,
    limit_window_seconds: Option<u64>,
    reset_after_seconds: Option<u64>,
    reset_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ModelAvailability {
    available: Option<bool>,
    available_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct CreditsBlock {
    has_credits: Option<bool>,
    unlimited: Option<bool>,
    balance: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct ResetCreditsBlock {
    available_count: Option<u32>,
}

pub fn format_plan_label(plan_type: &str) -> String {
    match plan_type.trim().to_ascii_lowercase().as_str() {
        "plus" => "ChatGPT Plus".into(),
        "pro" => "ChatGPT Pro".into(),
        "free" => "ChatGPT Free".into(),
        "team" => "ChatGPT Team".into(),
        "business" => "ChatGPT Business".into(),
        "enterprise" => "ChatGPT Enterprise".into(),
        "go" => "ChatGPT Go".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("ChatGPT {}{}", first.to_uppercase(), chars.as_str()),
                None => "ChatGPT".into(),
            }
        }
    }
}

fn label_for_window_seconds(secs: u64) -> String {
    match secs {
        18_000 => "5小时窗口".into(),
        86_400 => "24小时窗口".into(),
        604_800 => "7天窗口".into(),
        2_592_000 => "30天窗口".into(),
        s if s >= 86_400 && s % 86_400 == 0 => format!("{}天窗口", s / 86_400),
        s if s >= 3_600 && s % 3_600 == 0 => format!("{}小时窗口", s / 3_600),
        s if s >= 60 => format!("{}分钟窗口", s / 60),
        s => format!("{s}秒窗口"),
    }
}

fn window_id_for_seconds(prefix: &str, secs: Option<u64>, fallback: &str) -> String {
    match secs {
        Some(18_000) => format!("{prefix}_5h"),
        Some(86_400) => format!("{prefix}_24h"),
        Some(604_800) => format!("{prefix}_7d"),
        Some(2_592_000) => format!("{prefix}_30d"),
        Some(s) => format!("{prefix}_{s}s"),
        None => format!("{prefix}_{fallback}"),
    }
}

fn convert_window(
    prefix: &str,
    fallback_key: &str,
    block: &WindowBlock,
    now: i64,
    is_shared: bool,
) -> Option<QuotaWindow> {
    let used = block.used_percent?;
    if !used.is_finite() {
        return None;
    }
    let used_clamped = used.clamp(0.0, 100.0);
    let remaining = (100.0 - used_clamped).clamp(0.0, 100.0);
    let resets_at = block
        .reset_at
        .or_else(|| block.reset_after_seconds.map(|after| now + after as i64));
    let label = match block.limit_window_seconds {
        Some(secs) => label_for_window_seconds(secs),
        None if fallback_key == "primary" => "短周期窗口".into(),
        None => "长周期窗口".into(),
    };
    Some(QuotaWindow {
        id: window_id_for_seconds(prefix, block.limit_window_seconds, fallback_key),
        label,
        remaining_percent: (remaining * 10.0).round() / 10.0,
        used_percent: (used_clamped * 10.0).round() / 10.0,
        window_seconds: block.limit_window_seconds,
        resets_at,
        is_shared,
    })
}

/// Parses raw JSON from `GET https://chatgpt.com/backend-api/wham/usage` into the single
/// unified 2026-12 ChatGPT & Codex subscription pool.
pub fn parse_wham_usage(raw: &str, now: i64) -> Result<(ServiceQuota, Option<String>)> {
    let resp: UsageResponse =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid OpenAI usage payload: {e}"))?;

    let mut windows = Vec::new();
    if let Some(rl) = &resp.rate_limit {
        if let Some(w) = &rl.primary_window {
            if let Some(parsed) = convert_window("shared", "primary", w, now, true) {
                windows.push(parsed);
            }
        }
        if let Some(w) = &rl.secondary_window {
            if let Some(parsed) = convert_window("shared", "secondary", w, now, true) {
                if !windows.iter().any(|existing| existing.id == parsed.id) {
                    windows.push(parsed);
                }
            }
        }
    }
    windows.sort_by_key(|w| w.window_seconds.unwrap_or(u64::MAX));

    if let Some(cr) = &resp.code_review_rate_limit {
        for (key, maybe_w) in [("primary", &cr.primary_window), ("secondary", &cr.secondary_window)] {
            if let Some(w) = maybe_w {
                if let Some(mut parsed) = convert_window("code_review", key, w, now, false) {
                    parsed.label = format!("代码审查 · {}", parsed.label);
                    windows.push(parsed);
                }
            }
        }
    }

    if let Some(extras) = &resp.additional_rate_limits {
        for (idx, extra) in extras.iter().enumerate() {
            let name = extra.limit_name.as_deref().unwrap_or("额外额度");
            let prefix = format!("extra_{idx}");
            if let Some(rl) = &extra.rate_limit {
                for (key, maybe_w) in [("primary", &rl.primary_window), ("secondary", &rl.secondary_window)] {
                    if let Some(w) = maybe_w {
                        if let Some(mut parsed) = convert_window(&prefix, key, w, now, false) {
                            parsed.label = format!("{name} · {}", parsed.label);
                            windows.push(parsed);
                        }
                    }
                }
            }
        }
    }

    let mut models = Vec::new();
    if let Some(model_map) = &resp.model_usage {
        for (model_id, avail) in model_map {
            let is_avail = avail.available.unwrap_or(true);
            if !is_avail {
                models.push(ModelQuota {
                    model_id: model_id.clone(),
                    display_name: model_id.clone(),
                    family: "openai".into(),
                    remaining_percent: 0.0,
                    resets_at: avail.available_at,
                });
            }
        }
    }

    let credits = resp.credits.as_ref().map(|c| {
        let balance = c.balance.as_ref().and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        });
        CreditsInfo {
            has_credits: c.has_credits.unwrap_or(false),
            unlimited: c.unlimited.unwrap_or(false),
            balance: balance.clone(),
            reset_credits_available: resp
                .rate_limit_reset_credits
                .as_ref()
                .and_then(|r| r.available_count),
            balance_display: balance.filter(|b| b != "0").map(|b| format!("${b}")),
            balance_amount: None,
            currency: None,
            budget_limit: None,
        }
    });

    let plan_label = resp.plan_type.as_deref().map(format_plan_label);

    let shared_service = ServiceQuota {
        service_id: "openai_shared".into(),
        display_name: "ChatGPT & Codex（统一额度池）".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models,
        credits,
        shared_note: Some(
            "2026-12 起 ChatGPT 高级推理 / Work 与 Codex 已合并为单一共享额度池（基础 Instant 对话不计入）。".into(),
        ),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    };

    Ok((shared_service, plan_label))
}

async fn refresh_openai_token(
    client: &reqwest::Client,
    account_id: &str,
    current: &OpenAiOAuthSecret,
) -> Result<OpenAiOAuthSecret> {
    let refresh_token = current
        .refresh_token
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("无可用的 refresh_token，请在设置中重新导入 Codex 登录凭证"))?;
    let client_id = current
        .client_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CODEX_CLIENT_ID);

    let resp = client
        .post(CODEX_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "OpenAI Token 刷新失败 (HTTP {})，请重新登录 Codex 后再次导入",
            resp.status().as_u16()
        ));
    }

    let body: serde_json::Value = resp.json().await?;
    let new_access = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("OpenAI 刷新响应缺少 access_token"))?
        .to_string();
    let new_refresh = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| current.refresh_token.clone());
    let new_id = body
        .get("id_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| current.id_token.clone());

    let claims = new_id
        .as_deref()
        .map(secrets::decode_jwt_claims)
        .unwrap_or_else(|| secrets::decode_jwt_claims(&new_access));

    let updated = OpenAiOAuthSecret {
        access_token: new_access,
        refresh_token: new_refresh,
        id_token: new_id,
        account_id: current.account_id.clone().or(claims.account_id),
        email: claims.email.or_else(|| current.email.clone()),
        plan_hint: claims.plan_hint.or_else(|| current.plan_hint.clone()),
        client_id: Some(client_id.to_string()),
        last_refresh: Some(now_unix()),
    };

    let _ = secrets::save_openai_secret(account_id, &updated);
    Ok(updated)
}

pub async fn fetch_openai_with_secret(
    client: &reqwest::Client,
    secret: &OpenAiOAuthSecret,
    persist_account_id: Option<&str>,
) -> Result<(Vec<ServiceQuota>, Option<String>, Option<String>)> {
    let now = now_unix();
    let send_usage = |tok: &str, acct: Option<&str>| {
        let mut req = client
            .get(CODEX_USAGE_URL)
            .bearer_auth(tok)
            .header("Accept", "application/json");
        if let Some(id) = acct.filter(|s| !s.is_empty()) {
            req = req.header("ChatGPT-Account-Id", id);
        }
        req.send()
    };

    let mut active_secret = secret.clone();
    let mut resp = send_usage(&active_secret.access_token, active_secret.account_id.as_deref()).await?;

    if resp.status().as_u16() == 401 {
        if let Some(id) = persist_account_id {
            active_secret = refresh_openai_token(client, id, &active_secret).await?;
            resp = send_usage(&active_secret.access_token, active_secret.account_id.as_deref()).await?;
        }
    }

    let status = resp.status();
    if status.as_u16() == 429 {
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("稍后");
        return Err(anyhow!("OpenAI 接口触发限流 (HTTP 429)，建议 {retry_after} 秒后重试"));
    }
    if !status.is_success() {
        return Err(anyhow!("OpenAI 额度接口返回 HTTP {}", status.as_u16()));
    }

    let raw = resp.text().await?;
    let (shared, plan_label) = parse_wham_usage(&raw, now)?;
    Ok((vec![shared], plan_label, active_secret.email))
}

pub async fn fetch_openai_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let secret = match secrets::load_openai_secret(&account.id) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return (
                vec![ServiceQuota::auth_required(
                    "openai_shared",
                    "ChatGPT & Codex（统一额度池）",
                    "未连接凭证：请在设置中导入 Codex auth.json",
                    now,
                )],
                None,
                None,
                false,
                None,
            );
        }
        Err(e) => {
            let msg = format!("读取凭据库失败: {e}");
            return (
                vec![ServiceQuota::error(
                    "openai_shared",
                    "ChatGPT & Codex（统一额度池）",
                    msg.clone(),
                    now,
                )],
                None,
                None,
                false,
                Some(msg),
            );
        }
    };

    match fetch_openai_with_secret(client, &secret, Some(&account.id)).await {
        Ok((services, plan, email)) => (services, plan, email, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error(
                    "openai_shared",
                    "ChatGPT & Codex（统一额度池）",
                    msg.clone(),
                    now,
                )],
                None,
                secret.email,
                true,
                Some(msg),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unified_wham_usage_schema_and_sorts_windows() {
        let raw = r#"{
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true,
                "limit_reached": false,
                "primary_window": { "used_percent": 14, "limit_window_seconds": 604800, "reset_at": 1798339919 },
                "secondary_window": { "used_percent": 25.5, "limit_window_seconds": 18000, "reset_at": 1797773954 }
            },
            "credits": { "has_credits": false, "unlimited": false, "balance": "0" },
            "rate_limit_reset_credits": { "available_count": 2 }
        }"#;
        let (sq, plan) = parse_wham_usage(raw, 1797756204).unwrap();
        assert_eq!(plan.as_deref(), Some("ChatGPT Plus"));
        assert_eq!(sq.windows[0].id, "shared_5h");
        assert!((sq.windows[0].remaining_percent - 74.5).abs() < 0.01);
        assert_eq!(sq.windows[1].id, "shared_7d");
        assert!((sq.windows[1].remaining_percent - 86.0).abs() < 0.01);
        assert_eq!(sq.credits.unwrap().reset_credits_available, Some(2));
    }

    #[test]
    fn deduplicates_identical_window_durations_and_ignores_bool_models() {
        let raw = r#"{
            "plan_type": "plus",
            "rate_limit": {
                "primary_window": { "used_percent": 10, "limit_window_seconds": 18000 },
                "secondary_window": { "used_percent": 10, "limit_window_seconds": 18000 }
            },
            "model_usage": { "gpt-6-astra": { "available": true } }
        }"#;
        let (sq, _) = parse_wham_usage(raw, 1000).unwrap();
        assert_eq!(sq.windows.len(), 1);
        assert!(sq.models.is_empty());
    }
}
