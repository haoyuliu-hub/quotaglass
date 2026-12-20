pub mod commands;
pub mod discovery;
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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::CheckMenuItem;
use tauri::{Manager, WindowEvent};

pub struct AppState {
    pub db: Database,
    pub accounts: Arc<Mutex<Vec<AccountState>>>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub is_refreshing: Arc<Mutex<bool>>,
    pub last_global_refresh: Arc<Mutex<Option<i64>>>,
    pub dock: DockManager,
    pub tray_click_through: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub tray_fs_hide: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub pending_focus_account_id: Arc<Mutex<Option<String>>>,
    pub drag_move_seq: Arc<AtomicU64>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Database::open_default().expect("failed to initialize SQLite database");
    let _ = db.prune_legacy_seeded_placeholders(secrets::has_any_account_secret);

    let settings = db.load_settings();
    // Zero-click startup auto-discovery (read-only on local tool configs/env vars;
    // writes strictly into Windows Credential Manager, never modifies source files).
    let _ = discovery::scan_and_import_local_credentials(&db, settings.agy_path.as_deref());

    let initial_accounts = poller::load_cached_account_states(&db);
    let initial_account_count = initial_accounts.len();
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
        pending_focus_account_id: Arc::new(Mutex::new(None)),
        drag_move_seq: Arc::new(AtomicU64::new(0)),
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
        .on_window_event(|window, event| {
            if window.label() != "island" {
                return;
            }
            if let WindowEvent::Moved(_) = event {
                let app = window.app_handle().clone();
                let state = app.state::<AppState>();
                if state.dock.is_programmatic_move_recent() {
                    return;
                }
                let seq = state.drag_move_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let seq_arc = state.drag_move_seq.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(180)).await;
                    while crate::window::win32::is_left_mouse_button_down() {
                        if seq_arc.load(Ordering::SeqCst) != seq {
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(75)).await;
                    }
                    if seq_arc.load(Ordering::SeqCst) != seq {
                        return;
                    }
                    let st = app.state::<AppState>();
                    let edge_docking = st.settings.lock().unwrap().edge_docking;
                    if let Some((x, y, edge)) = st.dock.snap_current_position(&app, edge_docking) {
                        let _ = st.db.save_window_pos(x, y, edge);
                    }
                });
            }
        })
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
            commands::import_muse_local,
            commands::import_google_oauth_json,
            commands::import_google_oauth_client_json,
            commands::save_google_oauth_client_config,
            commands::start_google_oauth_login,
            commands::register_browser_bridge,
            commands::open_bridge_folder,
            commands::copy_text_to_clipboard,
            commands::scan_local_accounts,
            commands::launch_agy_login,
            commands::open_external_url,
            commands::open_browser_extensions_page,
            commands::open_all_web_quota_pages,
            commands::take_focus_account_id,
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

            // Place island window cleanly with Win32 tool-window styles, dynamic pill sizing & saved coordinates.
            state.dock.apply_initial_placement(
                &handle,
                saved_pos,
                initial_account_count,
                settings.click_through,
                false,
            );
            if settings.click_through {
                if let Some(win) = handle.get_webview_window("island") {
                    if let Some(hwnd) = DockManager::get_hwnd(&win) {
                        window::win32::set_click_through(hwnd, true);
                    }
                }
            }

            // Settings window is created lazily on demand in `commands::show_settings_window`
            // so idle background mode does not pay for a second hidden WebView2 renderer.

            // Always re-stage extension files & ensure Native Messaging Host is registered (HKCU, no admin).
            let _ = commands::stage_and_register_bridge(&handle);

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
