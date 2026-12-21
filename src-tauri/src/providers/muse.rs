// Meta Muse Code provider: supports official `muse usage --json` CLI and
// direct `POST https://api.meta.ai/muse-code/key` using device-code (`dca:`) tokens.
// Protocol field references adapted from steipete/CodexBar (MIT, docs/muse.md).

use crate::models::{
    now_unix, AccountConfig, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets;
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const MUSE_MINT_URL: &str = "https://api.meta.ai/muse-code/key";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn locate_muse_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            #[cfg(windows)]
            {
                candidates.push(dir.join("muse.exe"));
                candidates.push(dir.join("muse.cmd"));
            }
            #[cfg(not(windows))]
            {
                candidates.push(dir.join("muse"));
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/muse.exe"));
            candidates.push(home.join(".local/bin/muse.cmd"));
        }
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("Microsoft/WinGet/Links/muse.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/opt/homebrew/bin/muse"));
        candidates.push(PathBuf::from("/usr/local/bin/muse"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/muse"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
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
        serde_json::Value::String(s) => parse_rfc3339_to_unix(s.trim()),
        _ => None,
    }
}

fn window_from_used(
    id: &str,
    label: &str,
    used_raw: f64,
    window_secs: Option<u64>,
    resets_at: Option<i64>,
) -> QuotaWindow {
    let used = used_raw.clamp(0.0, 100.0);
    let rem = ((100.0 - used) * 10.0).round() / 10.0;
    QuotaWindow {
        id: id.into(),
        label: label.into(),
        remaining_percent: rem,
        used_percent: (used * 10.0).round() / 10.0,
        window_seconds: window_secs,
        resets_at,
        is_shared: false,
    }
}

/// Parses `muse usage --json` output into a `ServiceQuota` + optional plan tier.
pub fn parse_muse_usage_json(raw: &str, now: i64) -> Result<(ServiceQuota, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid muse usage JSON: {e}"))?;
    let allowance = val.get("allowance").unwrap_or(&val);
    let tier = allowance
        .get("tier")
        .or_else(|| val.get("tier"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let mut windows = Vec::new();
    if let Some(w5) = allowance.get("window") {
        if let Some(used) = w5
            .get("usedPercent")
            .or_else(|| w5.get("used_percent"))
            .and_then(|v| v.as_f64())
            .filter(|f| f.is_finite())
        {
            let reset = parse_reset_value(w5.get("resetsAtMs").or_else(|| w5.get("resets_at")));
            windows.push(window_from_used(
                "muse_5h",
                "5小时窗口",
                used,
                Some(18_000),
                reset,
            ));
        }
    }
    if let Some(wk) = allowance.get("weekly") {
        if let Some(used) = wk
            .get("usedPercent")
            .or_else(|| wk.get("used_percent"))
            .and_then(|v| v.as_f64())
            .filter(|f| f.is_finite())
        {
            let reset = parse_reset_value(wk.get("resetsAtMs").or_else(|| wk.get("resets_at")));
            windows.push(window_from_used(
                "muse_weekly",
                "周度窗口",
                used,
                Some(604_800),
                reset,
            ));
        }
    }

    if windows.is_empty() {
        return Err(anyhow!("muse usage --json 未包含可用窗口字段"));
    }

    Ok((
        ServiceQuota {
            service_id: "muse_code".into(),
            display_name: "Meta Muse Code".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::LocalCli,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits: None,
            shared_note: Some("来自官方 muse usage --json CLI。".into()),
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        tier,
    ))
}

/// Parses `POST https://api.meta.ai/muse-code/key` response safely (discards inference key & payment card info).
pub fn parse_muse_key_response(
    raw: &str,
    now: i64,
) -> Result<(ServiceQuota, Option<String>, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Meta Muse response JSON: {e}"))?;
    let email = val
        .get("email")
        .or_else(|| val.get("user").and_then(|u| u.get("email")))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())
        .map(ToString::to_string);
    let tier = val
        .get("subs_tier_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let active = val
        .get("is_subs_active")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if !active {
        return Ok((
            ServiceQuota::unavailable(
                "muse_code",
                "Meta Muse Code",
                "当前账号为按量付费 / 未激活 Muse Code 订阅",
                now,
            ),
            tier,
            email,
        ));
    }

    let mut windows = Vec::new();
    if let Some(usage) = val.get("subs_usage").filter(|v| !v.is_null()) {
        for (key, id, label, secs) in [
            ("window", "muse_5h", "5小时窗口", 18_000u64),
            ("five_hour", "muse_5h", "5小时窗口", 18_000u64),
            ("weekly", "muse_weekly", "周度窗口", 604_800u64),
        ] {
            if windows.iter().any(|w: &QuotaWindow| w.id == id) {
                continue;
            }
            if let Some(node) = usage.get(key) {
                let used = node
                    .get("used_percent")
                    .or_else(|| node.get("usedPercent"))
                    .and_then(|v| v.as_f64())
                    .or_else(|| {
                        let u = node.get("used").and_then(|v| v.as_f64())?;
                        let l = node.get("limit").and_then(|v| v.as_f64())?;
                        if l > 0.0 {
                            Some((u / l) * 100.0)
                        } else {
                            None
                        }
                    });
                if let Some(u) = used.filter(|f| f.is_finite()) {
                    let reset = parse_reset_value(
                        node.get("resets_at")
                            .or_else(|| node.get("resetsAtMs"))
                            .or_else(|| node.get("reset_at")),
                    );
                    windows.push(window_from_used(id, label, u, Some(secs), reset));
                }
            }
        }
    }

    if windows.is_empty() {
        return Ok((
            ServiceQuota::unavailable(
                "muse_code",
                "Meta Muse Code",
                "登录响应未包含实时用量窗口（Meta 在 5 小时窗口空闲时可能省略 subs_usage）",
                now,
            ),
            tier,
            email,
        ));
    }

    Ok((
        ServiceQuota {
            service_id: "muse_code".into(),
            display_name: "Meta Muse Code".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits: None,
            shared_note: Some("来自 Meta Muse Code 官方接口（推理密钥与支付信息已在内存中丢弃）。".into()),
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        tier,
        email,
    ))
}

async fn fetch_via_muse_cli(bin: &Path, now: i64) -> Option<(ServiceQuota, Option<String>)> {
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
    parse_muse_usage_json(&stdout, now).ok()
}

pub async fn fetch_muse_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();

    // 1. Prefer stored device-code (`dca:`) token for direct multi-account API reads.
    if let Ok(Some(token)) = secrets::load_api_key_secret("muse", &account.id) {
        let tok = token.trim();
        if !tok.is_empty() {
            match client
                .post(MUSE_MINT_URL)
                .bearer_auth(tok)
                .header("Accept", "application/json")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(raw) = resp.text().await {
                        match parse_muse_key_response(&raw, now) {
                            Ok((sq, tier, email)) => {
                                return (vec![sq], tier, email, true, None);
                            }
                            Err(e) => {
                                let msg = e.to_string();
                                return (
                                    vec![ServiceQuota::error(
                                        "muse_code",
                                        "Meta Muse Code",
                                        msg.clone(),
                                        now,
                                    )],
                                    None,
                                    None,
                                    true,
                                    Some(msg),
                                );
                            }
                        }
                    }
                }
                Ok(resp) if resp.status().as_u16() == 401 => {
                    return (
                        vec![ServiceQuota::auth_required(
                            "muse_code",
                            "Meta Muse Code",
                            "Muse 设备码 Token 无效或已过期 (401)；请使用 dca: Token 或运行 muse login",
                            now,
                        )],
                        None,
                        None,
                        true,
                        Some("401 Unauthorized".into()),
                    );
                }
                Ok(resp) => {
                    let msg = format!("Meta Muse 接口返回 HTTP {}", resp.status().as_u16());
                    return (
                        vec![ServiceQuota::error(
                            "muse_code",
                            "Meta Muse Code",
                            msg.clone(),
                            now,
                        )],
                        None,
                        None,
                        true,
                        Some(msg),
                    );
                }
                Err(e) => {
                    let msg = format!("Meta Muse 网络请求失败: {e}");
                    return (
                        vec![ServiceQuota::error(
                            "muse_code",
                            "Meta Muse Code",
                            msg.clone(),
                            now,
                        )],
                        None,
                        None,
                        true,
                        Some(msg),
                    );
                }
            }
        }
    }

    // 2. Local CLI fallback (`muse usage --json`).
    if let Some(bin) = locate_muse_binary() {
        if let Some((sq, tier)) = fetch_via_muse_cli(&bin, now).await {
            return (vec![sq], tier, None, true, None);
        }
    }

    (
        vec![ServiceQuota::auth_required(
            "muse_code",
            "Meta Muse Code",
            "未连接凭证：请导入 ~/.config/muse/auth.json、粘贴 dca: Token 或在本机安装并登录 Muse CLI",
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
    fn parses_muse_cli_usage_and_key_response() {
        let cli_json = r#"{
            "schemaVersion": 1,
            "allowance": {
                "tier": "Muse Code Power",
                "window": { "usedPercent": 28.5, "resetsAtMs": 1800000000000 },
                "weekly": { "usedPercent": 41.0, "resetsAtMs": 1800500000000 }
            }
        }"#;
        let (sq, tier) = parse_muse_usage_json(cli_json, 1000).unwrap();
        assert_eq!(tier.as_deref(), Some("Muse Code Power"));
        assert_eq!(sq.windows.len(), 2);
        assert!((sq.windows[0].remaining_percent - 71.5).abs() < 0.1);
        assert_eq!(sq.windows[0].resets_at, Some(1800000000));

        let api_json = r#"{
            "email": "dev@example.com",
            "is_subs_active": true,
            "subs_tier_name": "Muse Code Standard",
            "subs_usage": {
                "five_hour": { "used_percent": 20.0, "resets_at": "2026-12-27T00:00:00Z" },
                "weekly": { "used": 30, "limit": 100, "resets_at": "2026-12-30T00:00:00Z" }
            }
        }"#;
        let (sq2, tier2, email2) = parse_muse_key_response(api_json, 1000).unwrap();
        assert_eq!(email2.as_deref(), Some("dev@example.com"));
        assert_eq!(tier2.as_deref(), Some("Muse Code Standard"));
        assert!((sq2.windows[0].remaining_percent - 80.0).abs() < 0.1);
        assert!((sq2.windows[1].remaining_percent - 70.0).abs() < 0.1);
    }
}
