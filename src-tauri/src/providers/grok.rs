// MIT-adapted from JoshuaWang2211/ai-quota-deck (grok.rs & browser-bridge/src/grok.js).

use crate::models::{
    now_unix, AccountConfig, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::gemini_web_bridge::bridge_data_dir;
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const GROK_BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const FRESH_MAX_AGE_SECS: i64 = 5 * 60;
const CACHE_MAX_AGE_SECS: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Deserialize)]
struct BillingResponse {
    #[serde(rename = "creditUsagePercent", default)]
    credit_usage_percent: Option<f64>,
    #[serde(rename = "resetAt", alias = "reset_at", default)]
    reset_at: Option<serde_json::Value>,
    #[serde(rename = "productUsage", default)]
    product_usage: Vec<ProductUsage>,
}

#[derive(Debug, Deserialize)]
struct ProductUsage {
    #[serde(rename = "productName", alias = "product", default)]
    product_name: Option<String>,
    #[serde(rename = "usagePercent", default)]
    usage_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrokBridgeSnapshot {
    pub version: u32,
    pub provider: String,
    pub observed_at: i64,
    pub payload: GrokBridgePayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrokBridgePayload {
    #[serde(default = "default_slot")]
    pub account_id: String,
    #[serde(default)]
    pub used: Option<f64>,
    #[serde(default)]
    pub reset_at: Option<i64>,
    #[serde(default)]
    pub products: Vec<GrokBridgeProduct>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrokBridgeProduct {
    pub name: String,
    pub used: f64,
}

fn default_slot() -> String {
    "0".into()
}

pub fn grok_slot_cache_path(slot: u8) -> PathBuf {
    bridge_data_dir().join(format!("grok_u{slot}.json"))
}

fn parse_reset_value(v: Option<&serde_json::Value>) -> Option<i64> {
    let val = v?;
    match val {
        serde_json::Value::Number(n) => n.as_f64().map(|f| {
            if f > 10_000_000_000.0 {
                (f / 1000.0) as i64
            } else {
                f as i64
            }
        }),
        serde_json::Value::String(s) => parse_rfc3339_to_unix(s),
        _ => None,
    }
}

pub fn parse_grok_billing(raw: &str, now: i64) -> Result<ServiceQuota> {
    let resp: BillingResponse =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Grok billing JSON: {e}"))?;
    let reset = parse_reset_value(resp.reset_at.as_ref());
    let mut windows = Vec::new();
    if let Some(used_raw) = resp.credit_usage_percent.filter(|v| v.is_finite()) {
        let used = used_raw.clamp(0.0, 100.0);
        let rem = ((100.0 - used) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "grok_weekly".into(),
            label: "SuperGrok / Build 额度池".into(),
            remaining_percent: rem,
            used_percent: (used * 10.0).round() / 10.0,
            window_seconds: Some(604_800),
            resets_at: reset,
            is_shared: true,
        });
    }
    for (idx, p) in resp.product_usage.iter().enumerate() {
        if let Some(u) = p.usage_percent.filter(|v| v.is_finite()) {
            let used = u.clamp(0.0, 100.0);
            let rem = ((100.0 - used) * 10.0).round() / 10.0;
            windows.push(QuotaWindow {
                id: format!("grok_prod_{idx}"),
                label: p.product_name.clone().unwrap_or_else(|| format!("产品 #{idx}")),
                remaining_percent: rem,
                used_percent: (used * 10.0).round() / 10.0,
                window_seconds: Some(604_800),
                resets_at: reset,
                is_shared: false,
            });
        }
    }
    if windows.is_empty() {
        return Err(anyhow!("Grok billing 响应未包含额度字段"));
    }
    Ok(ServiceQuota {
        service_id: "grok_quota".into(),
        display_name: "Grok / Grok Build".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: None,
        fetched_at: now,
    })
}

pub fn parse_grok_bridge_cache(raw: &str, expected_slot: u8, now: i64) -> Option<ServiceQuota> {
    let snap: GrokBridgeSnapshot = serde_json::from_str(raw).ok()?;
    if snap.version != 1 || snap.provider != "grok" {
        return None;
    }
    if snap.payload.account_id != expected_slot.to_string() {
        return None;
    }
    let age = now.checked_sub(snap.observed_at)?;
    if !(-60..=CACHE_MAX_AGE_SECS).contains(&age) {
        return None;
    }
    let mut windows = Vec::new();
    let reset = snap.payload.reset_at.map(|r| if r > 10_000_000_000 { r / 1000 } else { r });
    if let Some(u) = snap.payload.used.filter(|v| v.is_finite()) {
        let used = u.clamp(0.0, 100.0);
        let rem = ((100.0 - used) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "grok_web_weekly".into(),
            label: "SuperGrok 周期额度".into(),
            remaining_percent: rem,
            used_percent: (used * 10.0).round() / 10.0,
            window_seconds: Some(604_800),
            resets_at: reset,
            is_shared: true,
        });
    }
    for (idx, p) in snap.payload.products.iter().enumerate() {
        if p.used.is_finite() {
            let used = p.used.clamp(0.0, 100.0);
            let rem = ((100.0 - used) * 10.0).round() / 10.0;
            windows.push(QuotaWindow {
                id: format!("grok_web_prod_{idx}"),
                label: p.name.clone(),
                remaining_percent: rem,
                used_percent: (used * 10.0).round() / 10.0,
                window_seconds: Some(604_800),
                resets_at: reset,
                is_shared: false,
            });
        }
    }
    if windows.is_empty() {
        return None;
    }
    let fresh = age <= FRESH_MAX_AGE_SECS;
    Some(ServiceQuota {
        service_id: "grok_quota".into(),
        display_name: "Grok / Grok Build".into(),
        status: if fresh { QuotaStatus::Live } else { QuotaStatus::Cached },
        provenance: QuotaProvenance::BrowserBridge,
        status_reason: if fresh {
            Some(format!("来自浏览器 grok.com 槽位 #{expected_slot}"))
        } else {
            Some(format!("显示缓存数据（上次更新于 {} 分钟前）", (age / 60).max(1)))
        },
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: None,
        fetched_at: snap.observed_at,
    })
}

pub async fn fetch_grok_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let slot = account.google_browser_slot.unwrap_or(0);

    // 1. Prefer direct Grok Build billing API when token is stored in Windows Credential Manager.
    if let Ok(Some(token)) = secrets::load_api_key_secret("grok", &account.id) {
        match client
            .get(GROK_BILLING_URL)
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(raw) = resp.text().await {
                    if let Ok(sq) = parse_grok_billing(&raw, now) {
                        return (vec![sq], Some("SuperGrok".into()), None, true, None);
                    }
                }
            }
            Ok(resp) if resp.status().as_u16() == 401 => {
                return (
                    vec![ServiceQuota::auth_required(
                        "grok_quota",
                        "Grok / Grok Build",
                        "Grok Token 已失效 (401)，请重新导入或配置",
                        now,
                    )],
                    None,
                    None,
                    true,
                    Some("401 Unauthorized".into()),
                );
            }
            _ => {}
        }
    }

    // 2. Fallback to optional Browser Bridge (`grok_u{slot}.json`).
    let bridge_path = grok_slot_cache_path(slot);
    if bridge_path.exists() {
        if let Ok(raw) = std::fs::read_to_string(&bridge_path) {
            if let Some(sq) = parse_grok_bridge_cache(&raw, slot, now) {
                return (vec![sq], Some("SuperGrok Web".into()), None, true, None);
            }
        }
    }

    (
        vec![ServiceQuota::auth_required(
            "grok_quota",
            "Grok / Grok Build",
            "未连接凭证：请在设置中导入 ~/.grok/auth.json、粘贴 Token 或启用 Browser Bridge 并打开 grok.com",
            now,
        )],
        None,
        None,
        false,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_grok_billing_and_bridge_snapshots() {
        let raw = r#"{
            "creditUsagePercent": 35.0,
            "resetAt": "2026-12-27T00:00:00Z",
            "productUsage": [{ "productName": "Grok Build", "usagePercent": 42.0 }]
        }"#;
        let sq = parse_grok_billing(raw, 1000).unwrap();
        assert_eq!(sq.windows.len(), 2);
        assert!((sq.windows[0].remaining_percent - 65.0).abs() < 0.1);
        assert!((sq.windows[1].remaining_percent - 58.0).abs() < 0.1);

        let b = r#"{"version":1,"provider":"grok","observed_at":1000,"payload":{"account_id":"0","used":25.0,"reset_at":1798000000,"products":[]}}"#;
        let bsq = parse_grok_bridge_cache(b, 0, 1050).unwrap();
        assert_eq!(bsq.status, QuotaStatus::Live);
        assert!((bsq.windows[0].remaining_percent - 75.0).abs() < 0.1);
    }
}
