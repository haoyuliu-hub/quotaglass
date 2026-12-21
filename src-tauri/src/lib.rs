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

use crate::models::{AccountState, AppSettings, SlotConflict};
use crate::storage::db::Database;
use crate::window::dock::DockManager;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::CheckMenuItem;
use tauri::{Manager, WindowEvent};

pub struct CachedEnvStatus {
    pub updated_at: Option<Instant>,
    pub bridge_registered: bool,
    pub google_oauth_client_configured: bool,
    pub agy_cli_detected: bool,
    pub active_agy_email: Option<String>,
}

impl Default for CachedEnvStatus {
    fn default() -> Self {
        Self {
            updated_at: None,
            bridge_registered: false,
            google_oauth_client_configured: false,
            agy_cli_detected: false,
            active_agy_email: None,
        }
    }
}

pub struct AppState {
    pub db: Database,
    pub accounts: Arc<Mutex<Vec<AccountState>>>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub is_refreshing: Arc<Mutex<bool>>,
    pub last_global_refresh: Arc<Mutex<Option<i64>>>,
    pub dock: DockManager,
    pub tray_click_through: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub tray_fs_hide: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub tray_pause_polling: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub tray_privacy_mode: Arc<Mutex<Option<CheckMenuItem<tauri::Wry>>>>,
    pub pending_focus_account_id: Arc<Mutex<Option<String>>>,
    pub drag_move_seq: Arc<AtomicU64>,
    pub refresh_coordinator: Arc<poller::RefreshCoordinator>,
    pub poll_reschedule: Arc<tokio::sync::Notify>,
    pub applied_fetch_seq: Arc<Mutex<HashMap<String, u64>>>,
    pub login_ops: Arc<poller::LoginOpCoordinator>,
    pub cached_slot_conflicts: Arc<Mutex<Vec<SlotConflict>>>,
    pub cached_env: Arc<Mutex<CachedEnvStatus>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = providers::google_agy_cli::cleanup_stale_agy_temp_dirs_default();
    let db = Database::open_default().expect("failed to initialize SQLite database");
    let _ = db.prune_legacy_seeded_placeholders(secrets::has_any_account_secret);

    let settings = db.load_settings();
    // Zero-click startup auto-discovery (read-only on local tool configs/env vars;
    // writes strictly into Windows Credential Manager, never modifies source files,
    // and respects user-ignored discovery sources).
    let _ = discovery::scan_and_import_local_credentials_with_options(
        &db,
        settings.agy_path.as_deref(),
        false,
    );

    let initial_accounts = poller::load_cached_account_states(&db);
    let initial_account_count = initial_accounts.len();
    let initial_conflicts = db
        .list_accounts()
        .map(|list| storage::db::detect_slot_conflicts(&list))
        .unwrap_or_default();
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
        tray_pause_polling: Arc::new(Mutex::new(None)),
        tray_privacy_mode: Arc::new(Mutex::new(None)),
        pending_focus_account_id: Arc::new(Mutex::new(None)),
        drag_move_seq: Arc::new(AtomicU64::new(0)),
        refresh_coordinator: Arc::new(poller::RefreshCoordinator::default()),
        poll_reschedule: Arc::new(tokio::sync::Notify::new()),
        applied_fetch_seq: Arc::new(Mutex::new(HashMap::new())),
        login_ops: Arc::new(poller::LoginOpCoordinator::default()),
        cached_slot_conflicts: Arc::new(Mutex::new(initial_conflicts)),
        cached_env: Arc::new(Mutex::new(CachedEnvStatus::default())),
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
            commands::get_account_history,
            commands::clear_quota_history,
            commands::list_ignored_discovery_sources,
            commands::restore_ignored_discovery_source,
            commands::export_safe_preferences,
            commands::rescue_island_window,
            commands::toggle_pin_account,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = handle.state::<AppState>();

            // Build system tray.
            if let Ok(handles) = tray::build_tray(
                &handle,
                settings.click_through,
                settings.fullscreen_auto_hide,
                settings.pause_polling,
                settings.privacy_mode,
            ) {
                *state.tray_click_through.lock().unwrap() = Some(handles.click_through);
                *state.tray_fs_hide.lock().unwrap() = Some(handles.fullscreen_hide);
                *state.tray_pause_polling.lock().unwrap() = Some(handles.pause_polling);
                *state.tray_privacy_mode.lock().unwrap() = Some(handles.privacy_mode);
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

            // Initial non-blocking background refresh & periodic poller (reschedules immediately on interval/pause change).
            let poll_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let paused_initially = poll_handle
                    .state::<AppState>()
                    .settings
                    .lock()
                    .unwrap()
                    .pause_polling;
                if !paused_initially {
                    commands::trigger_refresh(&poll_handle).await;
                }
                loop {
                    let (interval_secs, paused, reschedule) = {
                        let st = poll_handle.state::<AppState>();
                        let s = st.settings.lock().unwrap();
                        (s.refresh_interval_secs.max(60), s.pause_polling, st.poll_reschedule.clone())
                    };
                    if paused {
                        reschedule.notified().await;
                        continue;
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(interval_secs)) => {
                            let still_paused = poll_handle
                                .state::<AppState>()
                                .settings
                                .lock()
                                .unwrap()
                                .pause_polling;
                            if !still_paused {
                                commands::trigger_refresh(&poll_handle).await;
                            }
                        }
                        _ = reschedule.notified() => {
                            continue;
                        }
                    }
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
