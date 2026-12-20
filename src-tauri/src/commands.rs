use crate::discovery::{self, DiscoveryReport};
use crate::models::{
    now_unix, AccountConfig, AccountKind, AppSettings, DashboardState, DockEdge, QuotaStatus,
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
    let now = now_unix();
    let bridge_last_seen = gemini_web_bridge::bridge_alive_last_seen();
    let bridge_connected = gemini_web_bridge::is_bridge_connected(now);
    let active_agy_email = google_agy_cli::discover_agy_display_email();
    DashboardState {
        accounts,
        settings: settings.clone(),
        is_refreshing,
        is_offline,
        last_global_refresh,
        docked_edge: state.dock.docked_edge(),
        bridge_registered: gemini_web_bridge::is_bridge_registered(),
        bridge_connected,
        bridge_last_seen,
        bridge_dir: bridge_dir.to_string_lossy().into_owned(),
        bridge_extension_dir: bridge_extension_dir.to_string_lossy().into_owned(),
        google_oauth_client_configured: google_cloudcode::discover_google_oauth_client().is_some(),
        agy_cli_detected: google_agy_cli::locate_agy_binary(settings.agy_path.as_deref()).is_some(),
        active_agy_email,
    }
}

pub fn emit_dashboard(app: &AppHandle) {
    let snap = build_dashboard_snapshot(app);
    let state = app.state::<AppState>();
    state.dock.sync_pill_size(
        app,
        snap.accounts.len(),
        snap.settings.click_through,
        snap.is_offline,
    );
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
    let all_accounts = state.db.list_accounts().map_err(|e| e.to_string())?;
    let primary_agy_id = poller::find_primary_agy_google_id(&all_accounts);
    let acc = all_accounts
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "找不到该账号".to_string())?;
    let allow_local_agy = primary_agy_id.as_deref() == Some(acc.id.as_str());
    let client = crate::providers::build_http_client();
    let updated =
        poller::fetch_single_account(&client, &state.db, &settings, &acc, allow_local_agy).await;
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
        AccountKind::Google => {
            secrets::delete_google_secret(&account_id).map_err(|e| e.to_string())?;
            secrets::delete_agy_profile_secret(&account_id).map_err(|e| e.to_string())?;
            let state = app.state::<AppState>();
            let _ = state.db.remove_snapshot(&account_id, "antigravity");
        }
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
pub async fn import_muse_local(
    app: AppHandle,
    account_id: String,
    custom_path: Option<String>,
) -> Result<DashboardState, String> {
    let path = match custom_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => secrets::default_muse_auth_path()
            .ok_or_else(|| "未找到本机 ~/.config/muse/auth.json".to_string())?,
    };
    let token = secrets::read_muse_token_from_file(&path).map_err(|e| e.to_string())?;
    secrets::save_api_key_secret("muse", &account_id, &token).map_err(|e| e.to_string())?;
    refresh_account(app, account_id).await
}

#[tauri::command]
pub fn import_google_oauth_client_json(
    app: AppHandle,
    file_path: String,
) -> Result<DashboardState, String> {
    let cfg = secrets::read_google_oauth_client_file(&PathBuf::from(file_path))
        .map_err(|e| e.to_string())?;
    secrets::save_google_oauth_client(&cfg).map_err(|e| e.to_string())?;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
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
    let agy_path = {
        let state = app.state::<AppState>();
        let path = state.settings.lock().unwrap().agy_path.clone();
        path
    };

    let discovered_email = if google_agy_cli::locate_agy_binary(agy_path.as_deref()).is_some() {
        let secret = google_agy_cli::run_isolated_agy_login(agy_path.as_deref(), &account_id)
            .await
            .map_err(|e| e.to_string())?;
        secret.email
    } else if google_cloudcode::discover_google_oauth_client().is_some() {
        let client = crate::providers::build_http_client();
        let secret = google_cloudcode::run_google_oauth_pkce_login(&client, &account_id)
            .await
            .map_err(|e| e.to_string())?;
        secret.email
    } else {
        return Err("未检测到 Antigravity (agy) 且未配置 Google OAuth 客户端 JSON；请安装 Antigravity 或在高级选项中导入 client_secret.json".into());
    };

    {
        let state = app.state::<AppState>();
        let _ = state
            .db
            .update_account_metadata(&account_id, discovered_email.as_deref(), None);
    }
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
    let mut source_candidates = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        source_candidates.push(res_dir.join("browser-bridge"));
    }
    source_candidates.push(exe_dir.join("browser-bridge"));

    for src in source_candidates {
        if src.join("manifest.json").exists() {
            let _ = copy_dir_recursive(&src, &staged_ext);
            break;
        }
    }
    if !staged_ext.join("manifest.json").exists() {
        return Err(format!("扩展文件缺失：未在 {} 找到 manifest.json", staged_ext.display()));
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
    // Test live agy CLI once if present and report matched Google account cleanly.
    if report.agy_cli_found {
        let agy_quota =
            google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await;
        let active_email = google_agy_cli::discover_agy_display_email();
        let all_accounts = state.db.list_accounts().unwrap_or_default();
        let owner_id = poller::resolve_agy_owner_google_id(&all_accounts, active_email.as_deref());
        let owner_label = owner_id
            .as_deref()
            .and_then(|id| all_accounts.iter().find(|a| a.id == id))
            .map(|a| a.label.clone())
            .unwrap_or_else(|| "Gemini".into());
        if agy_quota.status == QuotaStatus::Live {
            report.newly_connected.push(discovery::DiscoveredItem {
                account_id: owner_id.unwrap_or_else(|| "google-1".into()),
                kind: AccountKind::Google,
                label: owner_label,
                source: match active_email {
                    Some(em) => format!("官方 agy CLI（{em}）"),
                    None => "官方 agy CLI（已登录）".into(),
                },
                status: "imported".into(),
            });
        } else if agy_quota.status == QuotaStatus::AuthRequired {
            report.detected_hints.push(discovery::DiscoveredItem {
                account_id: owner_id.unwrap_or_else(|| "google-1".into()),
                kind: AccountKind::Google,
                label: "Antigravity (agy CLI)".into(),
                source: "已检测到 agy.exe，请先在 Antigravity 客户端登录或导入 Google OAuth JSON".into(),
                status: "needs_login".into(),
            });
        }
    }
    trigger_refresh(&app).await;
    Ok(report)
}

#[tauri::command]
pub async fn launch_agy_login(app: AppHandle, account_id: String) -> Result<String, String> {
    // v0.5.0: never spawn a confusing black CLI TUI. Silently refresh the primary account
    // if local agy is already signed in; otherwise instruct the user to use browser OAuth / Web Bridge.
    let state = app.state::<AppState>();
    let all_accounts = state.db.list_accounts().map_err(|e| e.to_string())?;
    let primary_agy_id = poller::find_primary_agy_google_id(&all_accounts);
    if primary_agy_id.as_deref() != Some(account_id.as_str()) {
        return Err("本机 Antigravity CLI 仅绑定一个主账号。请使用下方「Gemini 网页端额度」或配置独立 Google OAuth 客户端。".into());
    }
    let _ = refresh_account(app, account_id).await?;
    Ok("已静默检查并同步本机 Antigravity 登录状态".into())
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
pub fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("内容为空".into());
    }
    #[cfg(windows)]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "clip"])
            .stdin(std::process::Stdio::piped())
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("复制失败: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(trimmed.as_bytes());
        }
        let _ = child.wait();
    }
    Ok(())
}

#[tauri::command]
pub fn open_browser_extensions_page(app: AppHandle) -> Result<String, String> {
    let (_, staged_ext) = stage_and_register_bridge(&app)?;
    let ext_str = staged_ext.to_string_lossy().into_owned();
    let _ = copy_text_to_clipboard(ext_str.clone());

    #[cfg(windows)]
    {
        // Chrome/Edge drop `chrome://extensions` CLI args when already running.
        // Open Windows Explorer directly with the `extension` folder highlighted so the user
        // can drag-and-drop it into chrome://extensions (or paste the auto-copied path).
        let select_arg = format!("/select,{ext_str}");
        let res = std::process::Command::new("explorer.exe")
            .arg(select_arg)
            .spawn();
        if res.is_err() {
            let _ = std::process::Command::new("explorer.exe")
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
