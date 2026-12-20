pub mod commands;
pub mod models;
pub mod notify;
pub mod poller;
pub mod providers;
pub mod secrets;
pub mod storage;
pub mod tray;
pub mod window;

use crate::models::{AccountState, AppSettings};
use crate::storage::db::Database;
use crate::window::dock::DockManager;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::CheckMenuItem;
use tauri::Manager;

pub struct AppState {
    pub db: Database,
    pub accounts: Arc<Mutex<Vec<AccountState>>>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub is_refreshing: Arc<Mutex<bool>>,
    pub last_global_refresh: Arc<Mutex<Option<i64>>>,
    pub dock: DockManager,
    pub tray_click_through: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub tray_fs_hide: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Database::open_default().expect("failed to initialize SQLite database");

    // Zero-click first-run Codex credential import (read-only from ~/.codex/auth.json
    // into Windows Credential Manager; never modifies the source file).
    if let Ok(accounts) = db.list_accounts() {
        if let Some(openai) = accounts.iter().find(|a| a.id == "openai-1" && a.enabled) {
            if !secrets::has_openai_secret(&openai.id) {
                if let Some(auth_path) = secrets::default_codex_auth_path() {
                    if auth_path.exists() {
                        if let Ok(secret) = secrets::read_codex_auth_file(&auth_path) {
                            if secrets::save_openai_secret(&openai.id, &secret).is_ok() {
                                let _ = db.update_account_metadata(
                                    &openai.id,
                                    secret.email.as_deref(),
                                    secret.plan_hint.as_deref(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    let settings = db.load_settings();
    let initial_accounts = poller::load_cached_account_states(&db);
    let saved_pos = db.load_window_pos();
    let initial_edge = saved_pos.and_then(|p| p.2);

    let app_state = AppState {
        db,
        accounts: Arc::new(Mutex::new(initial_accounts)),
        settings: Arc::new(Mutex::new(settings.clone())),
        is_refreshing: Arc::new(Mutex::new(false)),
        last_global_refresh: Arc::new(Mutex::new(None)),
        dock: DockManager::new(initial_edge),
        tray_click_through: Arc::new(Mutex::new(None)),
        tray_fs_hide: Arc::new(Mutex::new(None)),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("island") {
                let _ = win.show();
                let _ = win.set_always_on_top(true);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_state,
            commands::refresh_now,
            commands::refresh_account,
            commands::save_settings,
            commands::list_accounts,
            commands::upsert_account,
            commands::delete_account,
            commands::remove_account_credentials,
            commands::save_account_api_key,
            commands::import_codex_local,
            commands::import_claude_local,
            commands::import_grok_local,
            commands::import_google_oauth_json,
            commands::save_google_oauth_client_config,
            commands::start_google_oauth_login,
            commands::register_browser_bridge,
            commands::open_bridge_folder,
            commands::set_island_expanded,
            commands::snap_island_to_edge,
            commands::open_settings_window,
            commands::set_click_through,
            commands::hide_island,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = handle.state::<AppState>();

            // Build system tray.
            if let Ok((ct_item, fs_item)) =
                tray::build_tray(&handle, settings.click_through, settings.fullscreen_auto_hide)
            {
                *state.tray_click_through.lock().unwrap() = Some(ct_item);
                *state.tray_fs_hide.lock().unwrap() = Some(fs_item);
            }

            // Place island window cleanly with Win32 tool-window styles & saved coordinates.
            state.dock.apply_initial_placement(&handle, saved_pos);
            if settings.click_through {
                if let Some(win) = handle.get_webview_window("island") {
                    if let Some(hwnd) = DockManager::get_hwnd(&win) {
                        window::win32::set_click_through(hwnd, true);
                    }
                }
            }

            // Settings window is created lazily on demand in `commands::show_settings_window`
            // so idle background mode does not pay for a second hidden WebView2 renderer.

            // Initial non-blocking background refresh & periodic poller.
            let poll_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                commands::trigger_refresh(&poll_handle).await;
                loop {
                    let interval_secs = poll_handle
                        .state::<AppState>()
                        .settings
                        .lock()
                        .unwrap()
                        .refresh_interval_secs
                        .max(60);
                    tokio::time::sleep(Duration::from_secs(interval_secs)).await;
                    commands::trigger_refresh(&poll_handle).await;
                }
            });

            // Lightweight fullscreen auto-hide watcher (1.5s interval).
            let fs_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    let enabled = fs_handle
                        .state::<AppState>()
                        .settings
                        .lock()
                        .unwrap()
                        .fullscreen_auto_hide;
                    let dock = fs_handle.state::<AppState>().dock.clone();
                    dock.update_fullscreen_visibility(&fs_handle, enabled);
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running AI Quota Island");
}
