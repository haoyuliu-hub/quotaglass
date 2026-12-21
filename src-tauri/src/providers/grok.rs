// MIT-adapted from JoshuaWang2211/ai-quota-deck (grok.rs & browser-bridge/src/grok.js).

use crate::models::{
    now_unix, AccountConfig, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::gemini_web_bridge::bridge_data_dir;
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

pub fn locate_grok_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            #[cfg(windows)]
            {
                candidates.push(dir.join("grok.exe"));
                candidates.push(dir.join("grok.cmd"));
            }
            #[cfg(not(windows))]
            {
                candidates.push(dir.join("grok"));
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/grok.exe"));
            candidates.push(home.join(".local/bin/grok.cmd"));
        }
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("Microsoft/WinGet/Links/grok.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/opt/homebrew/bin/grok"));
        candidates.push(PathBuf::from("/usr/local/bin/grok"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/grok"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Parses `grok usage --json` (Grok Build CLI) when `status == "ok"` and `partialFailure` is null.
pub fn parse_grok_cli_usage_json(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid grok usage JSON: {e}"))?;
    let status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status != "ok" {
        return Err(anyhow!("grok usage 状态非 ok: {status}"));
    }
    if let Some(pf) = val.get("partialFailure") {
        if !pf.is_null() {
            return Err(anyhow!("grok usage 返回 partialFailure"));
        }
    }
    let used_raw = val
        .get("usedPercent")
        .or_else(|| val.get("used_percent"))
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
        .ok_or_else(|| anyhow!("grok usage 缺少有效的 usedPercent"))?;
    let used = used_raw.clamp(0.0, 100.0);
    let rem = ((100.0 - used) * 10.0).round() / 10.0;
    let reset = parse_reset_value(val.get("resetsAt").or_else(|| val.get("resets_at")));
    let period = val
        .get("period")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let window_seconds = if period == "weekly" {
        Some(604_800)
    } else if period == "monthly" {
        Some(30 * 86_400)
    } else {
        None
    };

    Ok(ServiceQuota {
        service_id: "grok_quota".into(),
        display_name: "Grok / Build / Bot".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::LocalCli,
        status_reason: None,
        windows: vec![QuotaWindow {
            id: "grok_cli_usage".into(),
            label: if period == "monthly" {
                "Grok 月度额度池".into()
            } else {
                "Grok Build / Bot 周度池".into()
            },
            remaining_percent: rem,
            used_percent: (used * 10.0).round() / 10.0,
            window_seconds,
            resets_at: reset,
            is_shared: true,
        }],
        models: Vec::new(),
        credits: None,
        shared_note: Some("SuperGrok、Grok Build CLI 与 Grok Bot 共享统一周期额度池。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

async fn fetch_via_grok_cli(bin: &Path, now: i64) -> Option<ServiceQuota> {
    let mut cmd = Command::new(bin);
    cmd.args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = tokio::time::timeout(Duration::from_secs(15), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_grok_cli_usage_json(&stdout, now).ok()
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
        display_name: "Grok / Build / Bot".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: Some("SuperGrok、Grok Build 与 Grok Bot 共享统一周度池；xAI API 账单请在添加账号中选择 xAI API。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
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
        error_kind: None,
        retry_after_secs: None,
    })
}

pub async fn fetch_grok_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    fetch_grok_account_with_options(client, account, true).await
}

pub async fn fetch_grok_account_with_options(
    client: &reqwest::Client,
    account: &AccountConfig,
    allow_local_cli: bool,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();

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

    // 2. Fallback to local Grok Build CLI (`grok usage --json`) only for the designated primary account.
    if allow_local_cli {
        if let Some(bin) = locate_grok_binary() {
            if let Some(sq) = fetch_via_grok_cli(&bin, now).await {
                return (vec![sq], Some("Grok Build CLI".into()), None, true, None);
            }
        }
    }

    // 3. Fallback to Browser Bridge strictly for the single session bound to slot 0.
    if account.google_browser_slot == Some(0) {
        let bridge_path = grok_slot_cache_path(0);
        if bridge_path.exists() {
            if let Ok(raw) = std::fs::read_to_string(&bridge_path) {
                if let Some(sq) = parse_grok_bridge_cache(&raw, 0, now) {
                    return (vec![sq], Some("SuperGrok Web".into()), None, true, None);
                }
            }
        }
    }

    let reason = if account.google_browser_slot == Some(0) {
        "未连接凭证：请在设置中导入 ~/.grok/auth.json、粘贴 Token 或启用 Browser Bridge 并打开 grok.com"
    } else {
        "Grok 网页桥接仅支持单个浏览器会话（槽位 0）；此账号请配置独立 Token 或 ~/.grok/auth.json"
    };

    (
        vec![ServiceQuota::auth_required(
            "grok_quota",
            "Grok / Build / Bot",
            reason,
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

        let cli = r#"{"status":"ok","usedPercent":32.5,"period":"weekly","resetsAt":"2026-12-27T00:00:00Z","partialFailure":null}"#;
        let csq = parse_grok_cli_usage_json(cli, 1000).unwrap();
        assert_eq!(csq.provenance, QuotaProvenance::LocalCli);
        assert!((csq.windows[0].remaining_percent - 67.5).abs() < 0.1);
        assert_eq!(csq.windows[0].window_seconds, Some(604_800));
    }
}
