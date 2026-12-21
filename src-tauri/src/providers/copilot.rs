// MIT-adapted protocol ported from steipete/CodexBar (CopilotUsageFetcher.swift).

use crate::models::{
    now_unix, AccountConfig, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets;
use anyhow::{anyhow, Result};
use serde::Deserialize;

const COPILOT_USER_URL: &str = "https://api.github.com/copilot_internal/user";

#[derive(Debug, Deserialize)]
struct CopilotResponse {
    copilot_plan: Option<String>,
    access_type_sku: Option<String>,
    quota_reset_date: Option<String>,
    quota_snapshots: Option<CopilotSnapshots>,
}

#[derive(Debug, Deserialize)]
struct CopilotSnapshots {
    premium_interactions: Option<CopilotBucket>,
    chat: Option<CopilotBucket>,
    completions: Option<CopilotBucket>,
}

#[derive(Debug, Deserialize)]
struct CopilotBucket {
    percent_remaining: Option<f64>,
    unlimited: Option<bool>,
}

pub fn parse_copilot_usage(raw: &str, now: i64) -> Result<(ServiceQuota, Option<String>)> {
    let resp: CopilotResponse =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Copilot usage JSON: {e}"))?;
    if resp.access_type_sku.as_deref() == Some("subscription_ended") {
        return Ok((
            ServiceQuota::unavailable("copilot", "GitHub Copilot", "订阅已到期", now),
            resp.copilot_plan,
        ));
    }

    let reset = resp
        .quota_reset_date
        .as_deref()
        .and_then(|s| parse_rfc3339_to_unix(s).or_else(|| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|dt| dt.and_utc().timestamp())
        }));

    let mut windows = Vec::new();
    if let Some(snaps) = &resp.quota_snapshots {
        for (id, label, bucket) in [
            ("copilot_premium", "高级请求 (Premium)", &snaps.premium_interactions),
            ("copilot_chat", "Chat 对话", &snaps.chat),
            ("copilot_completions", "代码补全", &snaps.completions),
        ] {
            if let Some(b) = bucket {
                if b.unlimited == Some(true) {
                    continue;
                }
                if let Some(rem_raw) = b.percent_remaining.filter(|v| v.is_finite()) {
                    let rem = (rem_raw.clamp(0.0, 100.0) * 10.0).round() / 10.0;
                    windows.push(QuotaWindow {
                        id: id.into(),
                        label: label.into(),
                        remaining_percent: rem,
                        used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
                        window_seconds: Some(2_592_000),
                        resets_at: reset,
                        is_shared: false,
                    });
                }
            }
        }
    }

    if windows.is_empty() {
        return Ok((
            ServiceQuota {
                service_id: "copilot".into(),
                display_name: "GitHub Copilot".into(),
                status: QuotaStatus::Live,
                provenance: QuotaProvenance::OfficialApi,
                status_reason: Some("无上限套餐或服务端未返回百分比窗口".into()),
                windows,
                models: Vec::new(),
                credits: None,
                shared_note: None,
                fetched_at: now,
                error_kind: None,
                retry_after_secs: None,
            },
            resp.copilot_plan,
        ));
    }

    Ok((
        ServiceQuota {
            service_id: "copilot".into(),
            display_name: "GitHub Copilot".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        resp.copilot_plan,
    ))
}

pub async fn fetch_copilot_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let Some(token) = secrets::load_api_key_secret("copilot", &account.id).ok().flatten() else {
        return (
            vec![ServiceQuota::auth_required(
                "copilot",
                "GitHub Copilot",
                "未连接凭证：请在设置中填入 GitHub OAuth Token（read:user / copilot 权限）",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = match client
        .get(COPILOT_USER_URL)
        .header("Authorization", format!("token {token}"))
        .header("Accept", "application/json")
        .header("Editor-Version", "vscode/1.96.2")
        .header("Editor-Plugin-Version", "copilot-chat/0.26.7")
        .header("User-Agent", "GitHubCopilotChat/0.26.7")
        .header("X-Github-Api-Version", "2025-04-01")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("网络请求失败: {e}");
            return (
                vec![ServiceQuota::error("copilot", "GitHub Copilot", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if !resp.status().is_success() {
        let msg = format!("GitHub Copilot 接口返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error("copilot", "GitHub Copilot", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    match resp.text().await {
        Ok(raw) => match parse_copilot_usage(&raw, now) {
            Ok((sq, plan)) => (vec![sq], plan, None, true, None),
            Err(e) => {
                let msg = e.to_string();
                (
                    vec![ServiceQuota::error("copilot", "GitHub Copilot", msg.clone(), now)],
                    None,
                    None,
                    true,
                    Some(msg),
                )
            }
        },
        Err(e) => (
            vec![ServiceQuota::error("copilot", "GitHub Copilot", e.to_string(), now)],
            None,
            None,
            true,
            Some(e.to_string()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_copilot_quota_snapshots() {
        let raw = r#"{
            "copilot_plan": "individual",
            "quota_reset_date": "2027-01-01",
            "quota_snapshots": {
                "premium_interactions": { "percent_remaining": 64.5, "unlimited": false },
                "chat": { "percent_remaining": 100.0, "unlimited": true }
            }
        }"#;
        let (sq, plan) = parse_copilot_usage(raw, 1000).unwrap();
        assert_eq!(plan.as_deref(), Some("individual"));
        assert_eq!(sq.windows.len(), 1);
        assert!((sq.windows[0].remaining_percent - 64.5).abs() < 0.1);
    }
}
