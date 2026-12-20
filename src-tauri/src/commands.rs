use crate::models::{
    now_unix, AccountConfig, AccountKind, AppSettings, DashboardState, DockEdge, QuotaStatus,
};
use crate::poller;
use crate::providers::gemini_web_bridge;
use crate::providers::google_cloudcode;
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

    DashboardState {
        accounts,
        settings,
        is_refreshing,
        is_offline,
        last_global_refresh,
        docked_edge: state.dock.docked_edge(),
        bridge_registered: gemini_web_bridge::is_bridge_registered(),
        bridge_dir: gemini_web_bridge::bridge_data_dir()
            .to_string_lossy()
            .into_owned(),
        google_oauth_client_configured: google_cloudcode::discover_google_oauth_client().is_some(),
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
        AccountKind::Grok => secrets::delete_api_key_secret("grok", &account_id).map_err(|e| e.to_string())?,
        AccountKind::Copilot => secrets::delete_api_key_secret("copilot", &account_id).map_err(|e| e.to_string())?,
        AccountKind::DeepSeek => secrets::delete_api_key_secret("deep_seek", &account_id).map_err(|e| e.to_string())?,
        AccountKind::OpenRouter => secrets::delete_api_key_secret("open_router", &account_id).map_err(|e| e.to_string())?,
        AccountKind::Moonshot => secrets::delete_api_key_secret("moonshot", &account_id).map_err(|e| e.to_string())?,
        AccountKind::Custom => secrets::delete_api_key_secret("custom", &account_id).map_err(|e| e.to_string())?,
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
    let tag = match kind {
        AccountKind::Grok => "grok",
        AccountKind::Copilot => "copilot",
        AccountKind::DeepSeek => "deep_seek",
        AccountKind::OpenRouter => "open_router",
        AccountKind::Moonshot => "moonshot",
        AccountKind::Custom => "custom",
        _ => return Err("该平台请使用对应的 OAuth / 文件导入方式".into()),
    };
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

#[tauri::command]
pub fn register_browser_bridge(app: AppHandle) -> Result<String, String> {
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
    emit_dashboard(&app);
    Ok(manifest.to_string_lossy().into_owned())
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
pub fn open_settings_window(app: AppHandle) {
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
