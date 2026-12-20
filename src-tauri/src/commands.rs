use crate::discovery::{self, DiscoveryReport};
use crate::models::{
    now_unix, AccountConfig, AccountKind, AgyMode, AppSettings, DashboardState, DockEdge,
    QuotaStatus,
};
use crate::poller;
use crate::providers::{gemini_web_bridge, google_agy_cli, google_cloudcode};
use crate::secrets::{self, GoogleOAuthClientConfig};
use crate::window::dock::DockManager;
use crate::window::win32;
use crate::AppState;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

pub fn build_dashboard_snapshot(app: &AppHandle) -> DashboardState {
    let state = app.state::<AppState>();
    let accounts = state.accounts.lock().unwrap().clone();
    let settings = state.settings.lock().unwrap().clone();
    let is_refreshing = *state.is_refreshing.lock().unwrap();
    let last_global_refresh = *state.last_global_refresh.lock().unwrap();
    let is_offline = accounts.iter().any(|a| {
        a.services.iter().any(|s| {
            s.status == QuotaStatus::Cached
                && s.status_reason.as_deref().unwrap_or("").contains("离线")
        })
    });

    let bridge_dir = gemini_web_bridge::bridge_data_dir();
    let bridge_extension_dir = bridge_dir.join("extension");
    DashboardState {
        accounts,
        settings: settings.clone(),
        is_refreshing,
        is_offline,
        last_global_refresh,
        docked_edge: state.dock.docked_edge(),
        bridge_registered: gemini_web_bridge::is_bridge_registered(),
        bridge_dir: bridge_dir.to_string_lossy().into_owned(),
        bridge_extension_dir: bridge_extension_dir.to_string_lossy().into_owned(),
        google_oauth_client_configured: google_cloudcode::discover_google_oauth_client().is_some(),
        agy_cli_detected: google_agy_cli::locate_agy_binary(settings.agy_path.as_deref()).is_some(),
    }
}

pub fn emit_dashboard(app: &AppHandle) {
    let snap = build_dashboard_snapshot(app);
    crate::tray::update_tray_summary(app, &snap.accounts);
    let _ = app.emit("dashboard-updated", &snap);
}

pub async fn trigger_refresh(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut busy = state.is_refreshing.lock().unwrap();
        if *busy {
            return;
        }
        *busy = true;
    }
    emit_dashboard(app);

    let settings = state.settings.lock().unwrap().clone();
    let previous = state.accounts.lock().unwrap().clone();
    let next = poller::fetch_all_accounts(&state.db, &settings).await;

    crate::notify::evaluate_and_notify(app, &state.db, &settings, &previous, &next);

    {
        let mut acc_guard = state.accounts.lock().unwrap();
        *acc_guard = next;
    }
    {
        let mut ts = state.last_global_refresh.lock().unwrap();
        *ts = Some(now_unix());
    }
    {
        let mut busy = state.is_refreshing.lock().unwrap();
        *busy = false;
    }
    emit_dashboard(app);
}

pub fn show_settings_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }
    let handle = app.clone();
    // Spawn off the main GUI thread to avoid Windows WebView2 COM creation deadlock.
    tauri::async_runtime::spawn(async move {
        if handle.get_webview_window("settings").is_some() {
            return;
        }
        let _ = tauri::WebviewWindowBuilder::new(
            &handle,
            "settings",
            tauri::WebviewUrl::App("index.html".into()),
        )
        .title("QuotaGlass — 账号与设置")
        .inner_size(980.0, 720.0)
        .min_inner_size(780.0, 560.0)
        .resizable(true)
        .maximizable(false)
        .center()
        .build();
    });
}

pub fn toggle_click_through_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let next = {
        let mut s = state.settings.lock().unwrap();
        s.click_through = !s.click_through;
        let _ = state.db.save_settings(&s);
        s.click_through
    };
    if let Some(win) = app.get_webview_window("island") {
        if let Some(hwnd) = DockManager::get_hwnd(&win) {
            win32::set_click_through(hwnd, next);
        }
    }
    if let Some(item) = state.tray_click_through.lock().unwrap().as_ref() {
        let _ = item.set_checked(next);
    }
    emit_dashboard(app);
}

pub fn toggle_fullscreen_hide_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let next = {
        let mut s = state.settings.lock().unwrap();
        s.fullscreen_auto_hide = !s.fullscreen_auto_hide;
        let _ = state.db.save_settings(&s);
        s.fullscreen_auto_hide
    };
    if let Some(item) = state.tray_fs_hide.lock().unwrap().as_ref() {
        let _ = item.set_checked(next);
    }
    emit_dashboard(app);
}

#[tauri::command]
pub fn get_dashboard_state(app: AppHandle) -> DashboardState {
    build_dashboard_snapshot(&app)
}

#[tauri::command]
pub async fn refresh_now(app: AppHandle) -> DashboardState {
    trigger_refresh(&app).await;
    build_dashboard_snapshot(&app)
}

#[tauri::command]
pub async fn refresh_account(app: AppHandle, account_id: String) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    let acc = state
        .db
        .list_accounts()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "找不到该账号".to_string())?;
    let client = crate::providers::build_http_client();
    let updated = poller::fetch_single_account(&client, &state.db, &settings, &acc).await;
    {
        let mut guard = state.accounts.lock().unwrap();
        if let Some(slot) = guard.iter_mut().find(|a| a.config.id == account_id) {
            *slot = updated;
        } else {
            guard.push(updated);
            guard.sort_by_key(|a| a.config.sort_order);
        }
    }
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: AppSettings) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    let autostart_changed = {
        let cur = state.settings.lock().unwrap();
        cur.autostart != settings.autostart
    };

    if autostart_changed {
        let mgr = app.autolaunch();
        let res = if settings.autostart {
            mgr.enable()
        } else {
            mgr.disable()
        };
        if let Err(e) = res {
            return Err(format!("更新开机自启失败: {e}"));
        }
    }

    if let Some(win) = app.get_webview_window("island") {
        let _ = win.set_always_on_top(settings.always_on_top);
        if let Some(hwnd) = DockManager::get_hwnd(&win) {
            win32::set_click_through(hwnd, settings.click_through);
        }
    }
    if let Some(item) = state.tray_click_through.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.click_through);
    }
    if let Some(item) = state.tray_fs_hide.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.fullscreen_auto_hide);
    }

    state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    {
        let mut guard = state.settings.lock().unwrap();
        *guard = settings;
    }
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn list_accounts(state: State<'_, AppState>) -> Result<Vec<AccountConfig>, String> {
    state.db.list_accounts().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_account(app: AppHandle, account: AccountConfig) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    state.db.upsert_account(&account).map_err(|e| e.to_string())?;
    let cached = poller::load_cached_account_states(&state.db);
    *state.accounts.lock().unwrap() = cached;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn delete_account(app: AppHandle, account_id: String) -> Result<DashboardState, String> {
    secrets::delete_all_secrets_for_account(&account_id);
    let state = app.state::<AppState>();
    state.db.delete_account(&account_id).map_err(|e| e.to_string())?;
    let cached = poller::load_cached_account_states(&state.db);
    *state.accounts.lock().unwrap() = cached;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn remove_account_credentials(
    app: AppHandle,
    account_id: String,
    kind: AccountKind,
) -> Result<DashboardState, String> {
    match kind {
        AccountKind::OpenAi => secrets::delete_openai_secret(&account_id).map_err(|e| e.to_string())?,
        AccountKind::Google => secrets::delete_google_secret(&account_id).map_err(|e| e.to_string())?,
        AccountKind::Claude => secrets::delete_claude_secret(&account_id).map_err(|e| e.to_string())?,
        other => {
            if let Some(tag) = other.api_key_tag() {
                secrets::delete_api_key_secret(tag, &account_id).map_err(|e| e.to_string())?;
            }
        }
    }
    let state = app.state::<AppState>();
    let cached = poller::load_cached_account_states(&state.db);
    *state.accounts.lock().unwrap() = cached;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub async fn save_account_api_key(
    app: AppHandle,
    account_id: String,
    kind: AccountKind,
    token: String,
) -> Result<DashboardState, String> {
    let tag = kind
        .api_key_tag()
        .ok_or_else(|| "该平台请使用对应的 OAuth / 文件导入方式".to_string())?;
    secrets::save_api_key_secret(tag, &account_id, &token).map_err(|e| e.to_string())?;
    refresh_account(app, account_id).await
}

#[tauri::command]
pub async fn import_codex_local(
    app: AppHandle,
    account_id: String,
    custom_path: Option<String>,
) -> Result<DashboardState, String> {
    let path = match custom_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => secrets::default_codex_auth_path()
            .ok_or_else(|| "未找到本机 ~/.codex/auth.json".to_string())?,
    };
    let secret = secrets::read_codex_auth_file(&path).map_err(|e| e.to_string())?;
    secrets::save_openai_secret(&account_id, &secret).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let _ = state.db.update_account_metadata(
        &account_id,
        secret.email.as_deref(),
        secret.plan_hint.as_deref(),
    );
    refresh_account(app, account_id).await
}

#[tauri::command]
pub async fn import_claude_local(
    app: AppHandle,
    account_id: String,
    custom_path: Option<String>,
) -> Result<DashboardState, String> {
    let path = match custom_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => secrets::default_claude_credentials_path()
            .ok_or_else(|| "未找到本机 ~/.claude/.credentials.json".to_string())?,
    };
    let secret = secrets::read_claude_credentials_file(&path).map_err(|e| e.to_string())?;
    secrets::save_claude_secret(&account_id, &secret).map_err(|e| e.to_string())?;
    refresh_account(app, account_id).await
}

#[tauri::command]
pub async fn import_grok_local(
    app: AppHandle,
    account_id: String,
    custom_path: Option<String>,
) -> Result<DashboardState, String> {
    let path = match custom_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => secrets::default_grok_auth_path()
            .ok_or_else(|| "未找到本机 ~/.grok/auth.json".to_string())?,
    };
    let token = secrets::read_grok_auth_token_from_file(&path).map_err(|e| e.to_string())?;
    secrets::save_api_key_secret("grok", &account_id, &token).map_err(|e| e.to_string())?;
    refresh_account(app, account_id).await
}

#[tauri::command]
pub async fn import_google_oauth_json(
    app: AppHandle,
    account_id: String,
    file_path: String,
) -> Result<DashboardState, String> {
    let secret =
        secrets::read_google_oauth_file(&PathBuf::from(file_path)).map_err(|e| e.to_string())?;
    secrets::save_google_secret(&account_id, &secret).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let _ = state
        .db
        .update_account_metadata(&account_id, secret.email.as_deref(), None);
    refresh_account(app, account_id).await
}

#[tauri::command]
pub fn save_google_oauth_client_config(
    app: AppHandle,
    client_id: String,
    client_secret: String,
) -> Result<DashboardState, String> {
    let cid = client_id.trim();
    let csec = client_secret.trim();
    if cid.is_empty() || csec.is_empty() {
        return Err("Client ID 和 Client Secret 均不能为空".into());
    }
    secrets::save_google_oauth_client(&GoogleOAuthClientConfig {
        client_id: cid.to_string(),
        client_secret: csec.to_string(),
    })
    .map_err(|e| e.to_string())?;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub async fn start_google_oauth_login(
    app: AppHandle,
    account_id: String,
) -> Result<DashboardState, String> {
    let client = crate::providers::build_http_client();
    let secret = google_cloudcode::run_google_oauth_pkce_login(&client, &account_id)
        .await
        .map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let _ = state
        .db
        .update_account_metadata(&account_id, secret.email.as_deref(), None);
    refresh_account(app, account_id).await
}

pub fn stage_and_register_bridge(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or_else(|| "无法定位应用目录".to_string())?
        .to_path_buf();
    let host_exe = {
        let beside = exe_dir.join("ai-quota-island-bridge-host.exe");
        if beside.exists() {
            beside
        } else {
            app.path()
                .resource_dir()
                .ok()
                .map(|r| r.join("ai-quota-island-bridge-host.exe"))
                .filter(|p| p.exists())
                .ok_or_else(|| format!("未找到 Native Messaging 主机程序: {}", beside.display()))?
        }
    };

    let staged_ext = gemini_web_bridge::bridge_data_dir().join("extension");
    if let Ok(res_dir) = app.path().resource_dir() {
        let src = res_dir.join("browser-bridge");
        if src.exists() {
            let _ = copy_dir_recursive(&src, &staged_ext);
        }
    }

    let manifest =
        gemini_web_bridge::register_native_messaging_host(&host_exe).map_err(|e| e.to_string())?;
    Ok((manifest, staged_ext))
}

#[tauri::command]
pub fn register_browser_bridge(app: AppHandle) -> Result<String, String> {
    let (manifest, _) = stage_and_register_bridge(&app)?;
    emit_dashboard(&app);
    Ok(manifest.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn scan_local_accounts(app: AppHandle) -> Result<DiscoveryReport, String> {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    let mut report = discovery::scan_and_import_local_credentials(
        &state.db,
        settings.agy_path.as_deref(),
    );
    // Test live agy CLI once if present and google-1 has no OAuth credential yet.
    if report.agy_cli_found {
        let agy_quota =
            google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await;
        if agy_quota.status == QuotaStatus::Live {
            report.newly_connected.push(discovery::DiscoveredItem {
                account_id: "google-1".into(),
                kind: AccountKind::Google,
                label: "Gemini Pro #1".into(),
                source: "官方 agy CLI（已登录）".into(),
                status: "imported".into(),
            });
        } else if agy_quota.status == QuotaStatus::AuthRequired {
            report.detected_hints.push(discovery::DiscoveredItem {
                account_id: "google-1".into(),
                kind: AccountKind::Google,
                label: "Antigravity (agy CLI)".into(),
                source: "已检测到 agy.exe，点击「一键浏览器登录 Antigravity」即可启用".into(),
                status: "needs_login".into(),
            });
        }
    }
    trigger_refresh(&app).await;
    Ok(report)
}

#[tauri::command]
pub async fn launch_agy_login(app: AppHandle, account_id: String) -> Result<String, String> {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    let Some(bin) = google_agy_cli::locate_agy_binary(settings.agy_path.as_deref()) else {
        return Err("未检测到本机 agy.exe，请在「外观 → 本地工具」指定路径或改用 Google OAuth JSON 导入".into());
    };

    let mut acc = state
        .db
        .list_accounts()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "找不到该账号".to_string())?;

    acc.agy_mode = AgyMode::LocalCli;
    if acc.sort_order > 1 && acc.agy_profile_dir.as_deref().unwrap_or("").trim().is_empty() {
        let dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("AIQuotaIsland")
            .join("agy_profiles")
            .join(&acc.id);
        let _ = std::fs::create_dir_all(&dir);
        acc.agy_profile_dir = Some(dir.to_string_lossy().into_owned());
    }
    state.db.upsert_account(&acc).map_err(|e| e.to_string())?;
    let profile_dir = acc.agy_profile_dir.clone();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Launch interactive `agy` in a visible console window so the user completes official Google OAuth in their browser.
        let mut cmd = std::process::Command::new("cmd");
        if let Some(dir) = profile_dir.as_deref().filter(|s| !s.trim().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
            cmd.env("USERPROFILE", dir).env("HOME", dir);
        }
        let bin_str = bin.to_string_lossy().into_owned();
        cmd.args(["/C", "start", "QuotaGlass — Google Antigravity 登录", &bin_str]);
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW for wrapper cmd; `start` spawns visible console
        cmd.spawn().map_err(|e| format!("无法启动 agy 登录窗口: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        return Err("一键 agy 窗口登录目前仅支持 Windows".into());
    }

    // Background watcher polls every 5s up to 180s and auto-refreshes once sign-in finishes.
    let app_c = app.clone();
    let acc_id_c = account_id.clone();
    let agy_path_c = settings.agy_path.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..36 {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let sq = google_agy_cli::fetch_via_agy_cli(
                agy_path_c.as_deref(),
                profile_dir.as_deref(),
            )
            .await;
            if sq.status == QuotaStatus::Live {
                let _ = refresh_account(app_c.clone(), acc_id_c.clone()).await;
                break;
            }
        }
    });

    emit_dashboard(&app);
    Ok("已启动官方 agy 登录窗口，请在弹出的终端/浏览器中完成 Google 登录，成功后将自动同步额度".into())
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let allowed = trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1")
        || trimmed.starts_with("http://localhost");
    if !allowed {
        return Err("仅允许打开 HTTPS 或本地回环地址".into());
    }
    webbrowser::open(trimmed).map_err(|e| format!("无法打开浏览器: {e}"))
}

#[tauri::command]
pub fn open_browser_extensions_page(app: AppHandle) -> Result<String, String> {
    let (_, staged_ext) = stage_and_register_bridge(&app)?;
    let ext_str = staged_ext.to_string_lossy().into_owned();
    let _ = std::fs::create_dir_all(&staged_ext);

    #[cfg(windows)]
    {
        // Best-effort clipboard copy via Win32 clip.exe so users can Ctrl+V instantly.
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        if let Ok(mut child) = std::process::Command::new("cmd")
            .args(["/C", "clip"])
            .stdin(std::process::Stdio::piped())
            .creation_flags(0x0800_0000)
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(ext_str.as_bytes());
            }
            let _ = child.wait();
        }

        let chrome_paths = [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        let edge_paths = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ];
        let mut launched = false;
        for p in chrome_paths {
            if std::path::Path::new(p).exists() {
                let _ = std::process::Command::new(p)
                    .arg("chrome://extensions")
                    .spawn();
                launched = true;
                break;
            }
        }
        if !launched {
            for p in edge_paths {
                if std::path::Path::new(p).exists() {
                    let _ = std::process::Command::new(p)
                        .arg("edge://extensions")
                        .spawn();
                    launched = true;
                    break;
                }
            }
        }
        if !launched {
            let _ = std::process::Command::new("explorer")
                .arg(&staged_ext)
                .spawn();
        }
    }

    emit_dashboard(&app);
    Ok(ext_str)
}

#[tauri::command]
pub fn open_all_web_quota_pages(app: AppHandle) -> Result<u32, String> {
    let state = app.state::<AppState>();
    let accounts = state.db.list_accounts().map_err(|e| e.to_string())?;
    let mut opened = 0u32;
    let mut grok_opened = false;
    for acc in accounts.into_iter().filter(|a| a.enabled) {
        match acc.kind {
            AccountKind::Google => {
                let slot = acc.google_browser_slot.unwrap_or(0);
                let url = format!("https://gemini.google.com/u/{slot}");
                if webbrowser::open(&url).is_ok() {
                    opened += 1;
                }
            }
            AccountKind::Grok if !grok_opened => {
                if webbrowser::open("https://grok.com").is_ok() {
                    grok_opened = true;
                    opened += 1;
                }
            }
            _ => {}
        }
    }
    Ok(opened)
}

#[tauri::command]
pub fn take_focus_account_id(app: AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    let mut guard = state.pending_focus_account_id.lock().unwrap();
    guard.take()
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn open_bridge_folder() -> Result<(), String> {
    let dir = gemini_web_bridge::bridge_data_dir();
    let ext = dir.join("extension");
    let target = if ext.exists() { ext } else { dir };
    let _ = std::fs::create_dir_all(&target);
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_island_expanded(app: AppHandle, expanded: bool) {
    let state = app.state::<AppState>();
    state.dock.set_expanded(&app, expanded);
}

#[tauri::command]
pub fn snap_island_to_edge(app: AppHandle) -> Option<DockEdge> {
    let state = app.state::<AppState>();
    let edge_docking = state.settings.lock().unwrap().edge_docking;
    let res = state.dock.snap_current_position(&app, edge_docking);
    if let Some((x, y, edge)) = res {
        let _ = state.db.save_window_pos(x, y, edge);
        return edge;
    }
    None
}

#[tauri::command]
pub fn open_settings_window(app: AppHandle, focus_account_id: Option<String>) {
    if let Some(id) = focus_account_id.filter(|s| !s.trim().is_empty()) {
        let state = app.state::<AppState>();
        *state.pending_focus_account_id.lock().unwrap() = Some(id.clone());
        if app.get_webview_window("settings").is_some() {
            let _ = app.emit("focus-account", id);
        }
    }
    show_settings_window(&app);
}

#[tauri::command]
pub fn set_click_through(app: AppHandle, enabled: bool) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    let _ = {
        let mut s = state.settings.lock().unwrap();
        s.click_through = enabled;
        state.db.save_settings(&s).map_err(|e| e.to_string())?;
        s.clone()
    };
    if let Some(win) = app.get_webview_window("island") {
        if let Some(hwnd) = DockManager::get_hwnd(&win) {
            win32::set_click_through(hwnd, enabled);
        }
    }
    if let Some(item) = state.tray_click_through.lock().unwrap().as_ref() {
        let _ = item.set_checked(enabled);
    }
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn hide_island(app: AppHandle) {
    if let Some(win) = app.get_webview_window("island") {
        app.state::<AppState>().dock.set_manually_hidden(true);
        let _ = win.hide();
    }
}
