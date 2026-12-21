// MIT-adapted from JoshuaWang2211/ai-quota-deck (claude.rs) and akiiwa-games/usage-float.

use crate::models::{
    now_unix, AccountConfig, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets::{self, ClaudeOAuthSecret};
use anyhow::{anyhow, Result};
use serde::Deserialize;

const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const CLAUDE_PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";
const CLAUDE_TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
const CLAUDE_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const ANTHROPIC_BETA: &str = "oauth-2025-04-20";

#[derive(Debug, Deserialize)]
struct UsageResponse {
    #[serde(default)]
    limits: Vec<LimitItem>,
    five_hour: Option<FlatWindow>,
    seven_day: Option<FlatWindow>,
    seven_day_opus: Option<FlatWindow>,
    seven_day_sonnet: Option<FlatWindow>,
}

#[derive(Debug, Deserialize)]
struct LimitItem {
    kind: String,
    percent: f64,
    resets_at: Option<String>,
    scope: Option<LimitScope>,
}

#[derive(Debug, Deserialize)]
struct LimitScope {
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FlatWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

pub fn parse_claude_usage(raw: &str, now: i64) -> Result<ServiceQuota> {
    let resp: UsageResponse =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Claude usage JSON: {e}"))?;

    let mut windows = Vec::new();

    if !resp.limits.is_empty() {
        for (idx, item) in resp.limits.iter().enumerate() {
            if !item.percent.is_finite() {
                continue;
            }
            let used = item.percent.clamp(0.0, 100.0);
            let rem = ((100.0 - used) * 10.0).round() / 10.0;
            let reset = item.resets_at.as_deref().and_then(parse_rfc3339_to_unix);
            let scope_model = item
                .scope
                .as_ref()
                .and_then(|s| s.model.as_deref())
                .filter(|m| !m.is_empty());
            let (label, secs) = match (item.kind.as_str(), scope_model) {
                ("five_hour", None) | ("session", None) => ("5小时会话".into(), Some(18_000)),
                ("seven_day", None) | ("weekly", None) => ("7天窗口".into(), Some(604_800)),
                (k, Some(m)) if k.contains("seven_day") || k.contains("weekly") => {
                    (format!("7天 · {m}"), Some(604_800))
                }
                (k, Some(m)) => (format!("{k} · {m}"), None),
                (k, None) => (k.replace('_', " "), None),
            };
            windows.push(QuotaWindow {
                id: format!("claude_{}_{idx}", item.kind),
                label,
                remaining_percent: rem,
                used_percent: (used * 10.0).round() / 10.0,
                window_seconds: secs,
                resets_at: reset,
                is_shared: scope_model.is_none(),
            });
        }
    } else {
        for (id, label, secs, maybe_w) in [
            ("claude_5h", "5小时会话", Some(18_000), &resp.five_hour),
            ("claude_7d", "7天窗口", Some(604_800), &resp.seven_day),
            ("claude_opus_7d", "7天 · Opus", Some(604_800), &resp.seven_day_opus),
            ("claude_sonnet_7d", "7天 · Sonnet", Some(604_800), &resp.seven_day_sonnet),
        ] {
            if let Some(w) = maybe_w {
                if let Some(used_raw) = w.utilization.filter(|v| v.is_finite()) {
                    let used = used_raw.clamp(0.0, 100.0);
                    let rem = ((100.0 - used) * 10.0).round() / 10.0;
                    windows.push(QuotaWindow {
                        id: id.into(),
                        label: label.into(),
                        remaining_percent: rem,
                        used_percent: (used * 10.0).round() / 10.0,
                        window_seconds: secs,
                        resets_at: w.resets_at.as_deref().and_then(parse_rfc3339_to_unix),
                        is_shared: id == "claude_5h" || id == "claude_7d",
                    });
                }
            }
        }
    }

    if windows.is_empty() {
        return Err(anyhow!("Claude 用量响应未包含有效限额窗口"));
    }

    Ok(ServiceQuota {
        service_id: "claude_shared".into(),
        display_name: "Claude & Claude Code（统一额度池）".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: Some("Claude Pro / Max 与 Claude Code CLI 共享 5h / 7d 订阅窗口。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

async fn refresh_claude_token(
    client: &reqwest::Client,
    account_id: &str,
    current: &ClaudeOAuthSecret,
) -> Result<ClaudeOAuthSecret> {
    let rt = current
        .refresh_token
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Claude refreshToken 缺失，请重新导入 ~/.claude/.credentials.json"))?;
    let resp = client
        .post(CLAUDE_TOKEN_URL)
        .json(&serde_json::json!({
            "grant_type": "refresh_token",
            "refresh_token": rt,
            "client_id": CLAUDE_CLIENT_ID
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(anyhow!("Claude Token 刷新失败 (HTTP {})", resp.status().as_u16()));
    }
    let body: serde_json::Value = resp.json().await?;
    let access = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Claude 刷新响应缺少 access_token"))?
        .to_string();
    let refresh = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| current.refresh_token.clone());
    let expires_in = body.get("expires_in").and_then(|v| v.as_i64()).unwrap_or(3600);
    let updated = ClaudeOAuthSecret {
        access_token: access,
        refresh_token: refresh,
        expiry_unix: Some(now_unix() + expires_in),
    };
    let _ = secrets::save_claude_secret(account_id, &updated);
    Ok(updated)
}

async fn fetch_plan_label(client: &reqwest::Client, access_token: &str) -> Option<String> {
    let resp = client
        .get(CLAUDE_PROFILE_URL)
        .bearer_auth(access_token)
        .header("anthropic-beta", ANTHROPIC_BETA)
        .header("User-Agent", "claude-code/2.1.204")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let tier = val
        .get("organization")
        .and_then(|o| o.get("rate_limit_tier"))
        .and_then(|v| v.as_str())?;
    let low = tier.to_ascii_lowercase();
    if low.contains("max_20x") || low.contains("20x") {
        Some("Claude Max 20x".into())
    } else if low.contains("max_5x") || low.contains("5x") {
        Some("Claude Max 5x".into())
    } else if low.contains("max") {
        Some("Claude Max".into())
    } else if low.contains("pro") {
        Some("Claude Pro".into())
    } else {
        Some(tier.to_string())
    }
}

pub async fn fetch_claude_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let mut secret = match secrets::load_claude_secret(&account.id) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return (
                vec![ServiceQuota::auth_required(
                    "claude_shared",
                    "Claude & Claude Code（统一额度池）",
                    "未连接凭证：请在设置中导入 ~/.claude/.credentials.json（需先执行 claude /login）",
                    now,
                )],
                None,
                None,
                false,
                None,
            );
        }
        Err(e) => {
            let msg = format!("读取 Claude 凭据失败: {e}");
            return (
                vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", msg.clone(), now)],
                None,
                None,
                false,
                Some(msg),
            );
        }
    };

    let send_usage = |tok: &str| {
        client
            .get(CLAUDE_USAGE_URL)
            .bearer_auth(tok)
            .header("anthropic-beta", ANTHROPIC_BETA)
            .header("User-Agent", "claude-code/2.1.204")
            .header("Accept", "application/json")
            .send()
    };

    let mut resp = match send_usage(&secret.access_token).await {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("网络请求失败: {e}");
            return (
                vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if resp.status().as_u16() == 401 && secret.refresh_token.is_some() {
        match refresh_claude_token(client, &account.id, &secret).await {
            Ok(updated) => {
                secret = updated;
                if let Ok(retry) = send_usage(&secret.access_token).await {
                    resp = retry;
                }
            }
            Err(e) => {
                let msg = e.to_string();
                return (
                    vec![ServiceQuota::auth_required("claude_shared", "Claude & Claude Code", msg.clone(), now)],
                    None,
                    None,
                    true,
                    Some(msg),
                );
            }
        }
    }

    if resp.status().as_u16() == 429 {
        let msg = "Anthropic 接口触发限流 (HTTP 429)，请稍后再试".to_string();
        return (
            vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    if !resp.status().is_success() {
        let msg = format!("Claude 额度接口返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    let raw = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            return (
                vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", e.to_string(), now)],
                None,
                None,
                true,
                Some(e.to_string()),
            );
        }
    };

    let plan = fetch_plan_label(client, &secret.access_token).await;
    match parse_claude_usage(&raw, now) {
        Ok(sq) => (vec![sq], plan, None, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error("claude_shared", "Claude & Claude Code", msg.clone(), now)],
                plan,
                None,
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
    fn parses_normalized_claude_limits_and_flat_fallback() {
        let raw = r#"{
            "limits": [
                { "kind": "five_hour", "percent": 32.5, "resets_at": "2026-12-21T02:00:00Z" },
                { "kind": "seven_day", "percent": 60.0, "resets_at": "2026-12-26T00:00:00Z" },
                { "kind": "seven_day", "percent": 15.0, "scope": { "model": "Opus" } }
            ]
        }"#;
        let sq = parse_claude_usage(raw, 1000).unwrap();
        assert_eq!(sq.windows.len(), 3);
        assert!((sq.windows[0].remaining_percent - 67.5).abs() < 0.1);
        assert!((sq.windows[1].remaining_percent - 40.0).abs() < 0.1);
        assert_eq!(sq.windows[2].label, "7天 · Opus");

        let flat = r#"{"five_hour":{"utilization":20.0},"seven_day":{"utilization":55.0}}"#;
        let sq2 = parse_claude_usage(flat, 1000).unwrap();
        assert_eq!(sq2.windows.len(), 2);
        assert!((sq2.windows[0].remaining_percent - 80.0).abs() < 0.1);
    }
}
