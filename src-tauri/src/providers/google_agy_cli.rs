// MIT-adapted from SeptYagu/codex-usage-overlay (src-tauri/src/antigravity/live.rs)
// and steipete/CodexBar (AntigravityQuotaSummaryParser.swift).

use crate::models::{
    now_unix, ModelQuota, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn locate_agy_binary(configured: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    let mut candidates = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join("agy.exe"));
            candidates.push(dir.join("agy.cmd"));
        }
    }
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("Microsoft/WinGet/Links/agy.exe"));
        candidates.push(local.join("Programs/Antigravity/bin/agy.exe"));
        candidates.push(local.join("Programs/Antigravity/bin/agy.cmd"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local/bin/agy.exe"));
        candidates.push(home.join(".local/bin/agy.cmd"));
    }
    candidates.into_iter().find(|p| p.exists())
}

pub fn discover_agy_display_email() -> Option<String> {
    let app_storage = dirs::config_dir()?
        .join("Antigravity")
        .join("app_storage.json");
    let raw = std::fs::read_to_string(app_storage).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get("agy.onboarding.lastLoginUsername")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())
        .map(ToString::to_string)
}

fn short_group_name(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    if low.contains("claude") || low.contains("gpt") {
        "Claude / GPT".into()
    } else if low.contains("gemini") {
        "Gemini".into()
    } else {
        raw.trim().to_string()
    }
}

fn short_bucket_label(bid: &str, bname: &str, window_hint: Option<&str>) -> String {
    let hint = window_hint.unwrap_or("").to_ascii_lowercase();
    let low_id = bid.to_ascii_lowercase();
    let low_name = bname.to_ascii_lowercase();
    if hint == "weekly" || low_id.contains("week") || low_id.contains("7d") || low_name.contains("week") {
        "周度额度".into()
    } else if hint == "5h" || low_id.contains("5h") || low_name.contains("five hour") || low_name.contains("5-hour") {
        "5小时额度".into()
    } else {
        bname.trim().to_string()
    }
}

pub fn parse_agy_usage_json(raw: &str, now: i64) -> Result<ServiceQuota, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("解析 agy usage JSON 失败: {e}"))?;

    let groups = val
        .get("command")
        .and_then(|c| c.get("data"))
        .and_then(|d| d.get("groups"))
        .or_else(|| val.get("groups"))
        .and_then(|g| g.as_array())
        .ok_or_else(|| "agy usage 输出缺少 groups 字段".to_string())?;

    let mut windows = Vec::new();
    let mut models = Vec::new();

    for group in groups {
        let raw_gname = group
            .get("displayName")
            .or_else(|| group.get("display_name"))
            .or_else(|| group.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Quota");
        let gname = short_group_name(raw_gname);
        let Some(buckets) = group.get("buckets").and_then(|b| b.as_array()) else {
            continue;
        };
        for bucket in buckets {
            let bid = bucket
                .get("id")
                .or_else(|| bucket.get("bucketId"))
                .or_else(|| bucket.get("bucket_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("bucket");
            let raw_bname = bucket
                .get("displayName")
                .or_else(|| bucket.get("display_name"))
                .or_else(|| bucket.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(bid);
            let window_hint = bucket.get("window").and_then(|v| v.as_str());
            let bname = short_bucket_label(bid, raw_bname, window_hint);
            let frac = bucket
                .get("remaining_fraction")
                .or_else(|| bucket.get("remainingFraction"))
                .or_else(|| bucket.get("remaining").and_then(|r| r.get("remaining_fraction")))
                .and_then(|v| v.as_f64());
            let Some(frac) = frac.filter(|f| f.is_finite()) else {
                continue;
            };
            let rem = ((frac.clamp(0.0, 1.0) * 100.0) * 10.0).round() / 10.0;
            let reset = bucket
                .get("reset_time")
                .or_else(|| bucket.get("resetTime"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(parse_rfc3339_to_unix)
                .filter(|ts| *ts > 0);
            let window_secs = if window_hint == Some("5h") || bid.contains("5h") {
                Some(18_000)
            } else if window_hint == Some("weekly") || bid.contains("week") || bid.contains("7d") {
                Some(604_800)
            } else {
                None
            };
            windows.push(QuotaWindow {
                id: format!("agy_{bid}"),
                label: format!("{gname} {bname}"),
                remaining_percent: rem,
                used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
                window_seconds: window_secs,
                resets_at: reset,
                is_shared: false,
            });
            models.push(ModelQuota {
                model_id: bid.to_string(),
                display_name: format!("{gname} {bname}"),
                family: gname.to_ascii_lowercase(),
                remaining_percent: rem,
                resets_at: reset,
            });
        }
    }

    if windows.is_empty() {
        return Err("agy usage 未返回任何已知额度桶".to_string());
    }

    Ok(ServiceQuota {
        service_id: "antigravity".into(),
        display_name: "Antigravity".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::LocalCli,
        status_reason: None,
        windows,
        models,
        credits: None,
        shared_note: None,
        fetched_at: now,
    })
}

pub async fn fetch_via_agy_cli(
    agy_path: Option<&str>,
    profile_dir: Option<&str>,
) -> ServiceQuota {
    let now = now_unix();
    let Some(bin) = locate_agy_binary(agy_path) else {
        return ServiceQuota::unavailable(
            "antigravity",
            "Antigravity",
            "未检测到官方 agy CLI，请在设置中指定 agy.exe 路径或改用 Google OAuth 模式",
            now,
        );
    };

    run_agy_usage(&bin, profile_dir, now).await
}

async fn run_agy_usage(bin: &Path, profile_dir: Option<&str>, now: i64) -> ServiceQuota {
    let mut cmd = Command::new(bin);
    cmd.args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .kill_on_drop(true);

    if let Some(dir) = profile_dir.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.env("USERPROFILE", dir);
        cmd.env("HOME", dir);
    }

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = match tokio::time::timeout(Duration::from_secs(20), cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            return ServiceQuota::error(
                "antigravity",
                "Antigravity",
                format!("启动 agy CLI 失败: {e}"),
                now,
            );
        }
        Err(_) => {
            return ServiceQuota::error(
                "antigravity",
                "Antigravity",
                "agy usage --json 执行超时（20s）",
                now,
            );
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("sign in") || lower.contains("login") || lower.contains("please sign") {
            return ServiceQuota::auth_required(
                "antigravity",
                "Antigravity",
                "agy CLI 尚未登录：请在终端运行一次 agy 完成登录，或改用 Google OAuth 模式",
                now,
            );
        }
        return ServiceQuota::error(
            "antigravity",
            "Antigravity",
            format!(
                "agy usage 失败 (exit {:?}): {}",
                output.status.code(),
                stderr.trim().chars().take(120).collect::<String>()
            ),
            now,
        );
    }

    parse_agy_usage_json(&stdout, now)
        .unwrap_or_else(|e| ServiceQuota::error("antigravity", "Antigravity", e, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agy_cli_usage_report() {
        let raw = r#"{
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [{
                        "name": "Gemini Models",
                        "buckets": [
                            { "id": "gemini-5h", "name": "5-Hour", "remaining_fraction": 0.85, "reset_time": "2026-12-21T03:00:00Z" },
                            { "id": "gemini-weekly", "name": "Weekly", "remaining_fraction": 0.60, "reset_time": "2026-12-27T00:00:00Z" }
                        ]
                    }]
                }
            }
        }"#;
        let sq = parse_agy_usage_json(raw, 1000).unwrap();
        assert_eq!(sq.provenance, QuotaProvenance::LocalCli);
        assert_eq!(sq.windows.len(), 2);
        assert_eq!(sq.windows[0].label, "Gemini 5小时额度");
        assert_eq!(sq.windows[1].label, "Gemini 周度额度");
        assert!((sq.windows[0].remaining_percent - 85.0).abs() < 0.1);
        assert_eq!(sq.windows[0].window_seconds, Some(18_000));
        assert_eq!(sq.windows[1].window_seconds, Some(604_800));
    }
}
