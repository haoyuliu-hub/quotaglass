// MIT-adapted from SeptYagu/codex-usage-overlay (src-tauri/src/antigravity/live.rs)
// and steipete/CodexBar (AntigravityQuotaSummaryParser.swift).

use crate::models::{
    now_unix, ModelQuota, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets::{self, AgyProfileSecret};
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Semaphore;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_TOKEN_FILENAME: &str = "antigravity-oauth-token";
static AGY_CLI_SEMAPHORE: Semaphore = Semaphore::const_new(2);

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn create(prefix: &str) -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Removes orphaned `qg-agy-login-*` and `qg-agy-poll-*` temp directories left behind after crashes.
pub fn cleanup_stale_agy_temp_dirs(base_dir: &Path, max_age: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(base_dir) else {
        return 0;
    };
    let now = std::time::SystemTime::now();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with("qg-agy-login-") && !name_str.starts_with("qg-agy-poll-") {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or_default();
        if age >= max_age && std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub fn cleanup_stale_agy_temp_dirs_default() -> usize {
    cleanup_stale_agy_temp_dirs(&std::env::temp_dir(), Duration::from_secs(600))
}

fn prepare_isolated_dirs(home: &Path) -> std::io::Result<PathBuf> {
    let cli_dir = home.join(".gemini").join("antigravity-cli");
    std::fs::create_dir_all(&cli_dir)?;
    std::fs::create_dir_all(home.join("AppData").join("Roaming"))?;
    std::fs::create_dir_all(home.join("AppData").join("Local"))?;
    std::fs::create_dir_all(home.join(".config"))?;
    Ok(cli_dir)
}

fn stage_isolated_token_files(cli_dir: &Path, secret: &AgyProfileSecret) -> std::io::Result<()> {
    std::fs::write(cli_dir.join("installation_id"), &secret.installation_id)?;
    std::fs::write(cli_dir.join(DEFAULT_TOKEN_FILENAME), &secret.token_json)?;
    if secret.token_filename != DEFAULT_TOKEN_FILENAME && !secret.token_filename.is_empty() {
        std::fs::write(cli_dir.join(&secret.token_filename), &secret.token_json)?;
    }
    Ok(())
}

fn apply_isolated_agy_env(cmd: &mut Command, home: &Path, headless: bool) {
    cmd.current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GEMINI_HOME", home.join(".gemini"))
        .env("ANTIGRAVITY_GEMINI_DIR", home.join(".gemini"))
        .env("TMP", home)
        .env("TEMP", home)
        .env("TMPDIR", home)
        .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("GOOGLE_APPLICATION_CREDENTIALS")
        .env_remove("AGY_ADC_AUTH")
        .env_remove("GOOGLE_GEMINI_BASE_URL")
        .env_remove("CLOUD_CODE_URL");

    // Only isolate APPDATA / LOCALAPPDATA / XDG_CONFIG_HOME during headless polling so
    // interactive `agy login` launches Chrome/Edge in the user's real signed-in browser profile.
    if headless {
        cmd.env("APPDATA", home.join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", home.join("AppData").join("Local"))
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("AGY_CLI_NONINTERACTIVE_HEADLESS", "1");
    }

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn redact_diagnostic(raw: &str) -> String {
    let mut out = Vec::new();
    for tok in raw.split_whitespace() {
        if tok.starts_with("ya29.")
            || tok.starts_with("1//")
            || tok.starts_with("eyJ")
            || tok.len() > 80
        {
            out.push("[REDACTED]");
        } else {
            out.push(tok);
        }
    }
    out.join(" ").chars().take(180).collect()
}

pub fn parse_agy_login_status_email(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        let rest = trimmed
            .strip_prefix("Signed in as ")
            .or_else(|| trimmed.strip_prefix("signed in as "))?;
        let candidate = rest
            .split_whitespace()
            .next()?
            .trim_matches(|c: char| matches!(c, '(' | ')' | '"' | '\'' | ',' | ';' | '.'));
        if candidate.contains('@') && candidate.len() >= 5 {
            return Some(candidate.to_string());
        }
    }
    None
}

pub fn extract_email_from_agy_token_json(raw: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    for key in ["id_token_email", "email"] {
        if let Some(em) = val
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.contains('@') && !s.is_empty())
        {
            return Some(em.to_string());
        }
    }
    let id_token = val
        .get("id_token")
        .or_else(|| val.get("token").and_then(|t| t.get("id_token")))
        .and_then(|v| v.as_str())?;
    secrets::decode_jwt_claims(id_token)
        .email
        .filter(|s| s.contains('@') && !s.is_empty())
}

pub fn extract_subject_from_agy_token_json(raw: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let id_token = val
        .get("id_token")
        .or_else(|| val.get("token").and_then(|t| t.get("id_token")))
        .and_then(|v| v.as_str())?;
    secrets::decode_jwt_claims(id_token)
        .subject
        .filter(|s| !s.trim().is_empty())
}

fn looks_like_token_json(raw: &str) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let has_keys = |obj: &serde_json::Value| {
        obj.get("access_token").and_then(|v| v.as_str()).is_some()
            || obj.get("refresh_token").and_then(|v| v.as_str()).is_some()
    };
    has_keys(&val) || val.get("token").map(has_keys).unwrap_or(false)
}

fn find_agy_token_file(profile_dir: &Path) -> Option<(String, String)> {
    let primary = profile_dir.join(DEFAULT_TOKEN_FILENAME);
    if primary.is_file() {
        if let Ok(content) = std::fs::read_to_string(&primary) {
            if looks_like_token_json(&content) {
                return Some((DEFAULT_TOKEN_FILENAME.to_string(), content));
            }
        }
    }
    let entries = std::fs::read_dir(profile_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".log")
            || name == "installation_id"
            || name.contains(".db")
            || name.ends_with(".pb")
            || name.ends_with(".pbtxt")
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() == 0 || meta.len() > 256 * 1024 {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path) {
            if looks_like_token_json(&content) {
                return Some((name, content));
            }
        }
    }
    None
}

/// Opens the official browser sign-in flow using an isolated temporary profile home and
/// `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, never touching the user's global Antigravity session.
/// Returns the secret without saving so callers can atomically guard persistence against
/// concurrent deletes, unbinds, or newer login operations.
pub async fn run_isolated_agy_login_uncommitted(
    agy_path: Option<&str>,
) -> Result<AgyProfileSecret> {
    let bin = locate_agy_binary(agy_path)
        .ok_or_else(|| anyhow!("未检测到官方 agy.exe，请先安装 Antigravity 或在设置中指定路径"))?;
    let guard = TempDirGuard::create("qg-agy-login")
        .map_err(|e| anyhow!("创建临时隔离目录失败: {e}"))?;
    let cli_dir = prepare_isolated_dirs(guard.path())
        .map_err(|e| anyhow!("初始化临时隔离目录失败: {e}"))?;
    let installation_id = uuid::Uuid::new_v4().to_string();
    std::fs::write(cli_dir.join("installation_id"), &installation_id)
        .map_err(|e| anyhow!("写入临时 installation_id 失败: {e}"))?;

    let mut login_cmd = Command::new(&bin);
    login_cmd
        .arg("login")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    apply_isolated_agy_env(&mut login_cmd, guard.path(), false);

    let output = tokio::time::timeout(Duration::from_secs(180), login_cmd.output())
        .await
        .map_err(|_| anyhow!("Google 浏览器登录超时（180 秒），请重试"))?
        .map_err(|e| anyhow!("启动 agy login 失败: {e}"))?;

    if !output.status.success() {
        let stderr = redact_diagnostic(&String::from_utf8_lossy(&output.stderr));
        let stdout = redact_diagnostic(&String::from_utf8_lossy(&output.stdout));
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(anyhow!(
            "Google 登录未完成 (exit {:?}){}",
            output.status.code(),
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            }
        ));
    }

    let (raw_filename, token_json) = find_agy_token_file(&cli_dir)
        .ok_or_else(|| anyhow!("浏览器授权已返回，但隔离目录中未找到 agy 登录凭据文件"))?;

    // Mirror unified token filenames to `antigravity-oauth-token` so isolated `agy usage --json`
    // always authenticates cleanly without inheriting the host's `antigravity-unified-session`.
    if raw_filename != DEFAULT_TOKEN_FILENAME {
        let _ = std::fs::write(cli_dir.join(DEFAULT_TOKEN_FILENAME), &token_json);
    }

    let mut status_cmd = Command::new(&bin);
    status_cmd
        .args(["login", "--status"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    apply_isolated_agy_env(&mut status_cmd, guard.path(), true);

    let email = tokio::time::timeout(Duration::from_secs(10), status_cmd.output())
        .await
        .ok()
        .and_then(|r| r.ok())
        .and_then(|o| {
            let stdout = String::from_utf8_lossy(&o.stdout);
            parse_agy_login_status_email(&stdout)
        })
        .or_else(|| extract_email_from_agy_token_json(&token_json));

    let subject = extract_subject_from_agy_token_json(&token_json);
    let secret = AgyProfileSecret {
        token_filename: DEFAULT_TOKEN_FILENAME.to_string(),
        token_json,
        installation_id,
        email,
        subject,
    };
    Ok(secret)
}

pub async fn run_isolated_agy_login(
    agy_path: Option<&str>,
    account_id: &str,
) -> Result<AgyProfileSecret> {
    let secret = run_isolated_agy_login_uncommitted(agy_path).await?;
    secrets::save_agy_profile_secret(account_id, &secret)?;
    Ok(secret)
}

/// Polls an isolated per-account `agy` profile completely headlessly using an ephemeral temp dir
/// that is deleted immediately on drop, persisting any refreshed token back to Windows Credential Manager
/// only if `can_persist_secret()` still holds (preventing deleted/unbound accounts from being resurrected).
pub async fn fetch_via_isolated_agy_profile_guarded<F>(
    agy_path: Option<&str>,
    account_id: &str,
    can_persist_secret: F,
) -> (ServiceQuota, Option<String>, Option<String>)
where
    F: Fn() -> bool,
{
    let now = now_unix();
    let secret = match secrets::load_agy_profile_secret(account_id) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return (
                ServiceQuota::auth_required(
                    "antigravity",
                    "Antigravity",
                    "独立账号：点击「浏览器登录 Google 账号」即可并发实时监控",
                    now,
                ),
                None,
                None,
            );
        }
        Err(e) => {
            return (
                ServiceQuota::error(
                    "antigravity",
                    "Antigravity",
                    format!("读取独立 Antigravity 凭据失败: {e}"),
                    now,
                ),
                None,
                None,
            );
        }
    };

    let Some(bin) = locate_agy_binary(agy_path) else {
        return (
            ServiceQuota::unavailable(
                "antigravity",
                "Antigravity",
                "未检测到官方 agy CLI，请在设置中指定 agy.exe 路径",
                now,
            ),
            secret.email,
            secret.subject,
        );
    };

    let Ok(_permit) = AGY_CLI_SEMAPHORE.acquire().await else {
        return (
            ServiceQuota::error("antigravity", "Antigravity", "并发限流器异常", now),
            secret.email,
            secret.subject,
        );
    };

    let guard = match TempDirGuard::create("qg-agy-poll") {
        Ok(g) => g,
        Err(e) => {
            return (
                ServiceQuota::error(
                    "antigravity",
                    "Antigravity",
                    format!("创建临时运行目录失败: {e}"),
                    now,
                ),
                secret.email,
                secret.subject,
            );
        }
    };
    let cli_dir = match prepare_isolated_dirs(guard.path()) {
        Ok(d) => d,
        Err(e) => {
            return (
                ServiceQuota::error(
                    "antigravity",
                    "Antigravity",
                    format!("初始化临时运行目录失败: {e}"),
                    now,
                ),
                secret.email,
                secret.subject,
            );
        }
    };
    if let Err(e) = stage_isolated_token_files(&cli_dir, &secret) {
        return (
            ServiceQuota::error(
                "antigravity",
                "Antigravity",
                format!("写入临时会话失败: {e}"),
                now,
            ),
            secret.email,
            secret.subject,
        );
    }

    let mut cmd = Command::new(&bin);
    cmd.args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    apply_isolated_agy_env(&mut cmd, guard.path(), true);

    let output = match tokio::time::timeout(Duration::from_secs(25), cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            return (
                ServiceQuota::error(
                    "antigravity",
                    "Antigravity",
                    format!("启动独立 agy CLI 失败: {e}"),
                    now,
                ),
                secret.email,
                secret.subject,
            );
        }
        Err(_) => {
            return (
                ServiceQuota::error(
                    "antigravity",
                    "Antigravity",
                    "独立 agy usage --json 执行超时（25s）",
                    now,
                ),
                secret.email,
                secret.subject,
            );
        }
    };

    // Persist rotated/refreshed token back into Windows Credential Manager before TempDirGuard drops,
    // strictly guarded by `can_persist_secret()` so deleted/unbound accounts cannot be resurrected.
    let mut active_email = secret.email.clone();
    let mut active_subject = secret.subject.clone();
    let check_paths = [
        cli_dir.join(DEFAULT_TOKEN_FILENAME),
        cli_dir.join(&secret.token_filename),
    ];
    for p in check_paths {
        if let Ok(updated_raw) = std::fs::read_to_string(&p) {
            if updated_raw != secret.token_json && looks_like_token_json(&updated_raw) {
                let refreshed_email = extract_email_from_agy_token_json(&updated_raw)
                    .or_else(|| active_email.clone());
                let refreshed_subject = extract_subject_from_agy_token_json(&updated_raw)
                    .or_else(|| active_subject.clone());
                if can_persist_secret() {
                    let updated_secret = AgyProfileSecret {
                        token_filename: DEFAULT_TOKEN_FILENAME.to_string(),
                        token_json: updated_raw,
                        installation_id: secret.installation_id.clone(),
                        email: refreshed_email.clone(),
                        subject: refreshed_subject.clone(),
                    };
                    if secrets::save_agy_profile_secret(account_id, &updated_secret).is_ok() {
                        active_email = refreshed_email;
                        active_subject = refreshed_subject;
                    }
                }
                break;
            }
        }
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let lower = format!("{stdout}\n{stderr}").to_ascii_lowercase();
        if lower.contains("not signed in")
            || lower.contains("sign in")
            || lower.contains("invalid_grant")
            || lower.contains("login")
        {
            return (
                ServiceQuota::auth_required(
                    "antigravity",
                    "Antigravity",
                    "独立 Google 登录已过期，请重新点击「浏览器登录」",
                    now,
                ),
                active_email,
                active_subject,
            );
        }
        return (
            ServiceQuota::error(
                "antigravity",
                "Antigravity",
                format!(
                    "独立 agy usage 失败 (exit {:?}): {}",
                    output.status.code(),
                    redact_diagnostic(&stderr)
                ),
                now,
            ),
            active_email,
            active_subject,
        );
    }

    let sq = parse_agy_usage_json(&stdout, now)
        .unwrap_or_else(|e| ServiceQuota::error("antigravity", "Antigravity", e, now));
    (sq, active_email, active_subject)
}

pub async fn fetch_via_isolated_agy_profile(
    agy_path: Option<&str>,
    account_id: &str,
) -> (ServiceQuota, Option<String>) {
    let (sq, email, _) = fetch_via_isolated_agy_profile_guarded(agy_path, account_id, || true).await;
    (sq, email)
}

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
            #[cfg(windows)]
            {
                candidates.push(dir.join("agy.exe"));
                candidates.push(dir.join("agy.cmd"));
            }
            #[cfg(not(windows))]
            {
                candidates.push(dir.join("agy"));
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("Microsoft/WinGet/Links/agy.exe"));
            candidates.push(local.join("Programs/Antigravity/bin/agy.exe"));
            candidates.push(local.join("Programs/Antigravity/bin/agy.cmd"));
        }
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/agy.exe"));
            candidates.push(home.join(".local/bin/agy.cmd"));
        }
    }
    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/opt/homebrew/bin/agy"));
        candidates.push(PathBuf::from("/usr/local/bin/agy"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/agy"));
        }
        candidates.push(PathBuf::from(
            "/Applications/Antigravity.app/Contents/Resources/app/bin/agy",
        ));
    }
    candidates.into_iter().find(|p| p.exists())
}

pub fn discover_agy_display_email() -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        candidates.push(cfg.join("Antigravity").join("app_storage.json"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".config").join("Antigravity").join("app_storage.json"));
    }
    for app_storage in candidates {
        let Ok(raw) = std::fs::read_to_string(app_storage) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if let Some(email) = val
            .get("agy.onboarding.lastLoginUsername")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.contains('@') && !s.is_empty())
            .map(ToString::to_string)
        {
            return Some(email);
        }
    }
    None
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
        error_kind: None,
        retry_after_secs: None,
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

    #[test]
    fn parses_agy_login_status_email() {
        assert_eq!(
            parse_agy_login_status_email("Signed in as alice@gmail.com (Google OAuth).\n").as_deref(),
            Some("alice@gmail.com")
        );
        assert_eq!(parse_agy_login_status_email("Error: not signed in"), None);
    }

    #[test]
    fn extracts_email_from_agy_token_json() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;

        let direct = r#"{"id_token_email":"second@example.com","token":{"access_token":"a","refresh_token":"r"}}"#;
        assert_eq!(
            extract_email_from_agy_token_json(direct).as_deref(),
            Some("second@example.com")
        );

        let payload = URL_SAFE_NO_PAD.encode(r#"{"email":"jwt@example.com","sub":"google-sub-42"}"#);
        let jwt = format!("hdr.{payload}.sig");
        let nested = serde_json::json!({
            "token": { "access_token": "a", "id_token": jwt }
        })
        .to_string();
        assert_eq!(
            extract_email_from_agy_token_json(&nested).as_deref(),
            Some("jwt@example.com")
        );
        assert_eq!(
            extract_subject_from_agy_token_json(&nested).as_deref(),
            Some("google-sub-42")
        );
    }

    #[test]
    fn cleans_up_only_stale_agy_temp_dirs() {
        let root = TempDirGuard::create("qg-cleanup-root").unwrap();
        let stale_poll = root.path().join("qg-agy-poll-old");
        let fresh_login = root.path().join("qg-agy-login-fresh");
        let unrelated = root.path().join("other-dir");
        std::fs::create_dir_all(&stale_poll).unwrap();
        std::fs::create_dir_all(&fresh_login).unwrap();
        std::fs::create_dir_all(&unrelated).unwrap();

        std::thread::sleep(Duration::from_millis(80));
        // Recreate fresh_login so its mtime is newer than max_age.
        std::fs::remove_dir_all(&fresh_login).unwrap();
        std::fs::create_dir_all(&fresh_login).unwrap();

        let removed = cleanup_stale_agy_temp_dirs(root.path(), Duration::from_millis(50));
        assert_eq!(removed, 1);
        assert!(!stale_poll.exists());
        assert!(fresh_login.exists());
        assert!(unrelated.exists());
    }

    #[test]
    fn finds_token_file_by_default_name_and_json_fallback() {
        let dir = TempDirGuard::create("qg-tok-test").unwrap();
        std::fs::write(dir.path().join("installation_id"), "uuid-1").unwrap();
        std::fs::write(dir.path().join("cli.log"), "access_token log noise").unwrap();
        std::fs::write(
            dir.path().join("custom-session.json"),
            r#"{"token":{"access_token":"abc","refresh_token":"def"}}"#,
        )
        .unwrap();
        let (name, raw) = find_agy_token_file(dir.path()).unwrap();
        assert_eq!(name, "custom-session.json");
        assert!(looks_like_token_json(&raw));

        std::fs::write(
            dir.path().join(DEFAULT_TOKEN_FILENAME),
            r#"{"access_token":"primary","refresh_token":"r"}"#,
        )
        .unwrap();
        let (name2, _) = find_agy_token_file(dir.path()).unwrap();
        assert_eq!(name2, DEFAULT_TOKEN_FILENAME);
    }

    #[test]
    fn stages_both_default_and_unified_token_filenames() {
        let dir = TempDirGuard::create("qg-stage-test").unwrap();
        let secret = AgyProfileSecret {
            token_filename: "antigravity-oauth-token-unified".into(),
            token_json: r#"{"access_token":"tok","refresh_token":"ref"}"#.into(),
            installation_id: "inst-123".into(),
            email: Some("second@example.com".into()),
            subject: None,
        };
        stage_isolated_token_files(dir.path(), &secret).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("installation_id")).unwrap(),
            "inst-123"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join(DEFAULT_TOKEN_FILENAME)).unwrap(),
            secret.token_json
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("antigravity-oauth-token-unified")).unwrap(),
            secret.token_json
        );
    }
}
