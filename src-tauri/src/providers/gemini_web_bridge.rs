// MIT-adapted from JoshuaWang2211/ai-quota-deck (src-tauri/src/gemini.rs),
// extended to isolate multi-account Google Web slots (/u/0, /u/1, /u/2, ...).

pub use crate::models::MAX_BROWSER_SLOT;
use crate::models::{now_unix, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const BRIDGE_HOST_NAME: &str = "com.aiquotaisland.bridge";
/// Fixed extension ID matching the public key embedded in `browser-bridge/manifest.json`.
pub const BRIDGE_EXTENSION_ID: &str = "bedomcgdflemoikefopdhhggdkjcebbj";

const FRESH_MAX_AGE_SECS: i64 = 5 * 60;
const CACHE_MAX_AGE_SECS: i64 = 7 * 24 * 60 * 60;
const CLOCK_SKEW_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeSnapshotFile {
    pub version: u32,
    pub provider: String,
    pub observed_at: i64,
    pub payload: BridgeGeminiPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeGeminiPayload {
    #[serde(rename = "account_id")]
    pub account_id: String,
    #[serde(default)]
    pub tier: Option<i64>,
    pub ratio5h: f64,
    #[serde(default)]
    pub reset_time5h: Option<i64>,
    pub ratio7d: f64,
    #[serde(default)]
    pub reset_time7d: Option<i64>,
    #[serde(default)]
    pub email: Option<String>,
}

pub fn bridge_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("AIQuotaIsland")
        .join("bridge")
}

pub fn slot_cache_path(slot: u8) -> PathBuf {
    bridge_data_dir().join(format!("gemini_u{slot}.json"))
}

pub fn bridge_alive_last_seen() -> Option<i64> {
    let dir = bridge_data_dir();
    let mut latest: Option<i64> = None;
    if let Ok(raw) = std::fs::read_to_string(dir.join("bridge_alive.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(ts) = val.get("last_seen").and_then(|v| v.as_i64()) {
                latest = Some(latest.map_or(ts, |cur| cur.max(ts)));
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if (name.starts_with("gemini_u") || name.starts_with("grok_u")) && name.ends_with(".json")
            {
                if let Ok(raw) = std::fs::read_to_string(entry.path()) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if let Some(ts) = val.get("observed_at").and_then(|v| v.as_i64()) {
                            latest = Some(latest.map_or(ts, |cur| cur.max(ts)));
                        }
                    }
                }
            }
        }
    }
    latest
}

pub fn is_bridge_connected(now: i64) -> bool {
    bridge_alive_last_seen()
        .map(|ts| now.saturating_sub(ts) <= 24 * 60 * 60 && ts <= now + CLOCK_SKEW_SECS)
        .unwrap_or(false)
}

pub fn read_gemini_web_slot_with_email(slot: u8) -> (ServiceQuota, Option<String>) {
    let now = now_unix();
    let path = slot_cache_path(slot);
    if !path.exists() {
        return (
            ServiceQuota::unavailable(
                "gemini_web",
                "Gemini 网页端",
                format!(
                    "暂不可获取：Google 未公开网页端额度接口；请在设置中启用 Browser Bridge 并打开 gemini.google.com/u/{slot}"
                ),
                now,
            ),
            None,
        );
    }

    let raw = match std::fs::read_to_string(&path) {
        Ok(r) => r,
        Err(e) => {
            return (
                ServiceQuota::error(
                    "gemini_web",
                    "Gemini 网页端",
                    format!("读取 Browser Bridge 缓存失败: {e}"),
                    now,
                ),
                None,
            );
        }
    };

    match parse_bridge_cache_with_email(&raw, slot, now) {
        Some((sq, email)) => (sq, email),
        None => (
            ServiceQuota::unavailable(
                "gemini_web",
                "Gemini 网页端",
                format!("暂不可获取：/u/{slot} 的 Browser Bridge 缓存已过期或格式无效"),
                now,
            ),
            None,
        ),
    }
}

pub fn read_gemini_web_slot(slot: u8) -> ServiceQuota {
    read_gemini_web_slot_with_email(slot).0
}

pub fn parse_bridge_cache_with_email(
    raw: &str,
    expected_slot: u8,
    now: i64,
) -> Option<(ServiceQuota, Option<String>)> {
    if expected_slot > MAX_BROWSER_SLOT {
        return None;
    }
    let snap: BridgeSnapshotFile = serde_json::from_str(raw).ok()?;
    if snap.version != 1 || snap.provider != "gemini" {
        return None;
    }
    if snap.payload.account_id != expected_slot.to_string() {
        return None;
    }
    let age = now.checked_sub(snap.observed_at)?;
    if !(-CLOCK_SKEW_SECS..=CACHE_MAX_AGE_SECS).contains(&age) {
        return None;
    }
    if !snap.payload.ratio5h.is_finite() || !snap.payload.ratio7d.is_finite() {
        return None;
    }

    let to_window = |id: &str, label: &str, ratio: f64, reset: Option<i64>, secs: u64| {
        let clamped = ratio.clamp(0.0, 1.0);
        let rem = ((clamped * 100.0) * 10.0).round() / 10.0;
        QuotaWindow {
            id: id.into(),
            label: label.into(),
            remaining_percent: rem,
            used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
            window_seconds: Some(secs),
            resets_at: reset,
            is_shared: false,
        }
    };

    let mut windows = Vec::new();
    if snap.payload.reset_time5h.is_none_or(|r| r > now) {
        windows.push(to_window(
            "gemini_web_5h",
            "5小时窗口",
            snap.payload.ratio5h,
            snap.payload.reset_time5h,
            18_000,
        ));
    }
    if snap.payload.reset_time7d.is_none_or(|r| r > now) {
        windows.push(to_window(
            "gemini_web_7d",
            "7天窗口",
            snap.payload.ratio7d,
            snap.payload.reset_time7d,
            604_800,
        ));
    }

    if windows.is_empty() {
        return None;
    }

    // Only extract email AFTER all structural, slot, freshness, and window checks pass.
    let email = snap
        .payload
        .email
        .map(|s| s.trim().to_string())
        .filter(|s| s.contains('@') && !s.is_empty());

    let is_fresh = age <= FRESH_MAX_AGE_SECS;
    let tier_note = match snap.payload.tier {
        Some(1) => "Free",
        Some(2) => "AI Pro",
        Some(3) => "AI Ultra",
        _ => "网页端",
    };

    let sq = ServiceQuota {
        service_id: "gemini_web".into(),
        display_name: "Gemini 网页端".into(),
        status: if is_fresh {
            QuotaStatus::Live
        } else {
            QuotaStatus::Cached
        },
        provenance: QuotaProvenance::BrowserBridge,
        status_reason: if is_fresh {
            Some(format!("来自浏览器 /u/{expected_slot}（{tier_note}）"))
        } else {
            Some(format!(
                "显示缓存数据（上次更新于 {} 分钟前）",
                (age / 60).max(1)
            ))
        },
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: None,
        fetched_at: snap.observed_at,
        error_kind: None,
        retry_after_secs: None,
    };
    Some((sq, email))
}

pub fn parse_bridge_cache(raw: &str, expected_slot: u8, now: i64) -> Option<ServiceQuota> {
    parse_bridge_cache_with_email(raw, expected_slot, now).map(|(sq, _)| sq)
}

#[cfg(windows)]
pub fn is_bridge_registered() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
    let mut hkey = HKEY::default();
    let ok = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Google\\Chrome\\NativeMessagingHosts\\com.aiquotaisland.bridge"),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if ok.is_ok() {
        unsafe { let _ = RegCloseKey(hkey); }
        true
    } else {
        false
    }
}

#[cfg(target_os = "macos")]
fn macos_native_messaging_dirs() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let app_support = home.join("Library").join("Application Support");
    vec![
        app_support.join("Google/Chrome/NativeMessagingHosts"),
        app_support.join("Microsoft Edge/NativeMessagingHosts"),
        app_support.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
        app_support.join("Arc/User Data/NativeMessagingHosts"),
    ]
}

#[cfg(target_os = "macos")]
pub fn is_bridge_registered() -> bool {
    let filename = format!("{BRIDGE_HOST_NAME}.json");
    macos_native_messaging_dirs()
        .into_iter()
        .any(|dir| dir.join(&filename).exists())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn is_bridge_registered() -> bool {
    false
}

/// Writes the Chrome & Edge Native Messaging host manifest and registers it under HKCU (no admin required).
pub fn register_native_messaging_host(host_exe_path: &std::path::Path) -> anyhow::Result<PathBuf> {
    let dir = bridge_data_dir();
    std::fs::create_dir_all(&dir)?;
    let manifest_path = dir.join("native_host_manifest.json");
    let manifest = serde_json::json!({
        "name": BRIDGE_HOST_NAME,
        "description": "AI Quota Island Gemini Web Bridge Native Messaging Host",
        "path": host_exe_path.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [
            format!("chrome-extension://{BRIDGE_EXTENSION_ID}/")
        ]
    });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;

    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
            REG_OPTION_NON_VOLATILE, REG_SZ,
        };
        let manifest_wide: Vec<u16> = OsStr::new(&manifest_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(manifest_wide.as_ptr() as *const u8, manifest_wide.len() * 2)
        };
        for subkey in [
            format!("Software\\Google\\Chrome\\NativeMessagingHosts\\{BRIDGE_HOST_NAME}"),
            format!("Software\\Microsoft\\Edge\\NativeMessagingHosts\\{BRIDGE_HOST_NAME}"),
            format!("Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts\\{BRIDGE_HOST_NAME}"),
        ] {
            let subkey_w: Vec<u16> = OsStr::new(&subkey)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let mut hkey = HKEY::default();
            let status = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    windows::core::PCWSTR(subkey_w.as_ptr()),
                    0,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    None,
                    &mut hkey,
                    None,
                )
            };
            if status.is_ok() {
                unsafe {
                    let _ = RegSetValueExW(hkey, None, 0, REG_SZ, Some(bytes));
                    let _ = RegCloseKey(hkey);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let filename = format!("{BRIDGE_HOST_NAME}.json");
        let manifest_json = serde_json::to_string_pretty(&manifest)?;
        for (idx, host_dir) in macos_native_messaging_dirs().into_iter().enumerate() {
            let parent_exists = host_dir.parent().is_some_and(|p| p.exists());
            if idx == 0 || parent_exists {
                let _ = std::fs::create_dir_all(&host_dir);
                let _ = std::fs::write(host_dir.join(&filename), &manifest_json);
            }
        }
    }

    Ok(manifest_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fresh_and_cached_gemini_web_snapshots() {
        let raw = r#"{
            "version": 1,
            "provider": "gemini",
            "observed_at": 1000,
            "payload": {
                "account_id": "1",
                "tier": 2,
                "ratio5h": 0.75,
                "resetTime5h": 5000,
                "ratio7d": 0.40,
                "resetTime7d": 90000
            }
        }"#;
        let fresh = parse_bridge_cache(raw, 1, 1100).unwrap();
        assert_eq!(fresh.status, QuotaStatus::Live);
        assert_eq!(fresh.provenance, QuotaProvenance::BrowserBridge);
        assert!((fresh.windows[0].remaining_percent - 75.0).abs() < 0.1);
        assert!((fresh.windows[1].remaining_percent - 40.0).abs() < 0.1);

        // Wrong slot must never leak across accounts!
        assert!(parse_bridge_cache(raw, 0, 1100).is_none());

        // Older than 5m is marked Cached, not Live.
        let stale = parse_bridge_cache(raw, 1, 1600).unwrap();
        assert_eq!(stale.status, QuotaStatus::Cached);
    }

    #[test]
    fn never_returns_email_from_invalid_wrong_slot_or_expired_snapshot() {
        let with_email = r#"{
            "version": 1,
            "provider": "gemini",
            "observed_at": 1000,
            "payload": {
                "account_id": "2",
                "tier": 2,
                "ratio5h": 0.5,
                "resetTime5h": 5000,
                "ratio7d": 0.6,
                "resetTime7d": 90000,
                "email": "alice@example.com"
            }
        }"#;
        let (sq, email) = parse_bridge_cache_with_email(with_email, 2, 1100).unwrap();
        assert_eq!(sq.status, QuotaStatus::Live);
        assert_eq!(email.as_deref(), Some("alice@example.com"));

        // Wrong slot must return None (no email leak)
        assert!(parse_bridge_cache_with_email(with_email, 0, 1100).is_none());
        // Slot out of unified MAX_BROWSER_SLOT range must return None
        assert!(parse_bridge_cache_with_email(with_email, MAX_BROWSER_SLOT + 1, 1100).is_none());
        // Expired (> 7 days) must return None (no email leak)
        assert!(parse_bridge_cache_with_email(with_email, 2, 1000 + CACHE_MAX_AGE_SECS + 1).is_none());
        // All windows past reset must return None
        assert!(parse_bridge_cache_with_email(with_email, 2, 100_000).is_none());
        // Wrong provider must return None
        let wrong_provider = with_email.replace("\"gemini\"", "\"grok\"");
        assert!(parse_bridge_cache_with_email(&wrong_provider, 2, 1100).is_none());
        // Wrong version must return None
        let wrong_ver = with_email.replace("\"version\": 1", "\"version\": 9");
        assert!(parse_bridge_cache_with_email(&wrong_ver, 2, 1100).is_none());
    }
}
