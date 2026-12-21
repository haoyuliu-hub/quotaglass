use crate::discovery::{self, DiscoveryReport};
use crate::models::{
    now_unix, AccountConfig, AccountKind, AccountState, AppSettings, DashboardState, DockEdge,
    ErrorKind, QuotaHistoryPoint, QuotaStatus,
};
use crate::poller::{self, InFlightOutcome};
use crate::providers::{gemini_web_bridge, google_agy_cli, google_cloudcode};
use crate::secrets::{self, GoogleOAuthClientConfig};
use crate::window::dock::DockManager;
use crate::AppState;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

fn refresh_slot_conflicts_cache(state: &AppState) {
    let conflicts = state
        .db
        .list_accounts()
        .map(|list| crate::storage::db::detect_slot_conflicts(&list))
        .unwrap_or_default();
    *state.cached_slot_conflicts.lock().unwrap() = conflicts;
}

fn invalidate_env_cache(state: &AppState) {
    state.cached_env.lock().unwrap().updated_at = None;
}

fn read_cached_env(state: &AppState, agy_path: Option<&str>) -> (bool, bool, bool, Option<String>) {
    let mut cache = state.cached_env.lock().unwrap();
    let fresh = cache
        .updated_at
        .is_some_and(|t| t.elapsed() < Duration::from_secs(8));
    if !fresh {
        cache.bridge_registered = gemini_web_bridge::is_bridge_registered();
        cache.google_oauth_client_configured =
            google_cloudcode::discover_google_oauth_client().is_some();
        cache.agy_cli_detected = google_agy_cli::locate_agy_binary(agy_path).is_some();
        cache.active_agy_email = google_agy_cli::discover_agy_display_email();
        cache.updated_at = Some(Instant::now());
    }
    (
        cache.bridge_registered,
        cache.google_oauth_client_configured,
        cache.agy_cli_detected,
        cache.active_agy_email.clone(),
    )
}

/// Computes `(is_offline, degraded_count)` without letting a single provider's timeout or
/// auth error mark the entire desktop island offline.
pub fn compute_health_summary(accounts: &[AccountState]) -> (bool, usize) {
    let mut any_live = false;
    let mut any_network_offline = false;
    let mut degraded_count = 0usize;

    for acc in accounts {
        let mut acc_degraded = false;
        for svc in &acc.services {
            if svc.status == QuotaStatus::Live {
                any_live = true;
            }
            if svc.error_kind == Some(ErrorKind::NetworkOffline) {
                any_network_offline = true;
                acc_degraded = true;
            } else if matches!(
                svc.error_kind,
                Some(
                    ErrorKind::AuthExpired
                        | ErrorKind::RateLimited
                        | ErrorKind::IdentityMismatch
                        | ErrorKind::SchemaChanged
                        | ErrorKind::Timeout
                        | ErrorKind::Unknown
                )
            ) {
                acc_degraded = true;
            }
        }
        if acc_degraded {
            degraded_count += 1;
        }
    }

    let is_offline = any_network_offline && !any_live;
    (is_offline, degraded_count)
}

/// Pure merge helper enforcing matching `config_version` and monotonic per-account sequence.
fn merge_account_result_with_seq(
    applied_seq: &mut std::collections::HashMap<String, u64>,
    accounts: &mut [AccountState],
    db_version: Option<u64>,
    item: AccountState,
) -> Option<AccountState> {
    let id = item.config.id.clone();
    let incoming_ver = item.config.config_version;
    let incoming_seq = item.last_applied_seq;
    if db_version != Some(incoming_ver) {
        return None;
    }
    let last_seq = applied_seq.get(&id).copied().unwrap_or(0);
    if incoming_seq > 0 && incoming_seq < last_seq {
        return None;
    }
    if incoming_seq > 0 {
        applied_seq.insert(id.clone(), incoming_seq);
    }

    if let Some(slot) = accounts.iter_mut().find(|a| a.config.id == id) {
        *slot = item.clone();
        return Some(item);
    }
    None
}

/// Applies an account fetch result only if its `config_version` still matches DB AND
/// its monotonic sequence number is strictly newer than (or equal to) the last applied seq.
fn try_merge_account_result(state: &AppState, item: AccountState) -> Option<AccountState> {
    let db_version = state.db.get_account_version(&item.config.id);
    if db_version != Some(item.config.config_version) {
        return None;
    }
    let mut seq_guard = state.applied_fetch_seq.lock().unwrap();
    let mut acc_guard = state.accounts.lock().unwrap();
    merge_account_result_with_seq(&mut seq_guard, &mut acc_guard, db_version, item)
}

pub fn build_dashboard_snapshot(app: &AppHandle) -> DashboardState {
    let state = app.state::<AppState>();
    let accounts = state.accounts.lock().unwrap().clone();
    let settings = state.settings.lock().unwrap().clone();
    let is_refreshing = *state.is_refreshing.lock().unwrap();
    let last_global_refresh = *state.last_global_refresh.lock().unwrap();
    let (is_offline, degraded_count) = compute_health_summary(&accounts);

    let bridge_dir = gemini_web_bridge::bridge_data_dir();
    let bridge_extension_dir = bridge_dir.join("extension");
    let now = now_unix();
    let bridge_last_seen = gemini_web_bridge::bridge_alive_last_seen();
    let bridge_connected = gemini_web_bridge::is_bridge_connected(now);
    let (bridge_registered, google_oauth_client_configured, agy_cli_detected, active_agy_email) =
        read_cached_env(&state, settings.agy_path.as_deref());
    let slot_conflicts = state.cached_slot_conflicts.lock().unwrap().clone();
    let ignored_discovery_sources = state.db.list_ignored_discovery_sources_sorted();
    DashboardState {
        accounts,
        settings,
        is_refreshing,
        is_offline,
        last_global_refresh,
        docked_edge: state.dock.docked_edge(),
        bridge_registered,
        bridge_connected,
        bridge_last_seen,
        bridge_dir: bridge_dir.to_string_lossy().into_owned(),
        bridge_extension_dir: bridge_extension_dir.to_string_lossy().into_owned(),
        google_oauth_client_configured,
        agy_cli_detected,
        active_agy_email,
        slot_conflicts,
        degraded_count,
        ignored_discovery_sources,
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
    crate::tray::update_tray_summary(app, &snap.accounts, &snap.settings);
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
    let coordinator = state.refresh_coordinator.clone();
    let app_for_progress = app.clone();

    let fetched = poller::fetch_all_accounts_streaming(
        &state.db,
        &settings,
        &coordinator,
        &previous,
        move |batch| {
            let st = app_for_progress.state::<AppState>();
            let mut merged_any = false;
            for item in batch {
                if try_merge_account_result(&st, item).is_some() {
                    merged_any = true;
                }
            }
            if merged_any {
                emit_dashboard(&app_for_progress);
            }
        },
    )
    .await;

    if let Ok(fresh_list) = fetched {
        let mut accepted_for_notify = Vec::new();
        for item in fresh_list {
            if let Some(merged) = try_merge_account_result(&state, item) {
                accepted_for_notify.push(merged);
            }
        }
        if !accepted_for_notify.is_empty() {
            crate::notify::evaluate_and_notify(
                app,
                &state.db,
                &settings,
                &previous,
                &accepted_for_notify,
            );
        }
        {
            let mut ts = state.last_global_refresh.lock().unwrap();
            *ts = Some(now_unix());
        }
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
        DockManager::apply_click_through(&win, next);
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

pub fn toggle_pause_polling_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let next = {
        let mut s = state.settings.lock().unwrap();
        s.pause_polling = !s.pause_polling;
        let _ = state.db.save_settings(&s);
        s.pause_polling
    };
    if let Some(item) = state.tray_pause_polling.lock().unwrap().as_ref() {
        let _ = item.set_checked(next);
    }
    state.poll_reschedule.notify_one();
    emit_dashboard(app);
}

pub fn toggle_privacy_mode_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let next = {
        let mut s = state.settings.lock().unwrap();
        s.privacy_mode = !s.privacy_mode;
        let _ = state.db.save_settings(&s);
        s.privacy_mode
    };
    if let Some(item) = state.tray_privacy_mode.lock().unwrap().as_ref() {
        let _ = item.set_checked(next);
    }
    emit_dashboard(app);
}

pub fn rescue_island_window_inner(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let snap = build_dashboard_snapshot(app);
    if let Some((x, y, edge)) = state.dock.rescue_to_primary_monitor(
        app,
        snap.accounts.len(),
        snap.settings.click_through,
        snap.is_offline,
    ) {
        let _ = state.db.save_window_pos(x, y, edge);
    }
    emit_dashboard(app);
    Ok(())
}

#[tauri::command]
pub fn rescue_island_window(app: AppHandle) -> Result<(), String> {
    rescue_island_window_inner(&app)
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
    let primary_grok_cli_id = poller::find_primary_grok_cli_id(&all_accounts);
    let acc = all_accounts
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "找不到该账号".to_string())?;
    if !acc.enabled {
        return Ok(build_dashboard_snapshot(&app));
    }
    let expected_ver = acc.config_version;
    let prev_state = state
        .accounts
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.config.id == account_id)
        .cloned();
    let allow_local_agy = primary_agy_id.as_deref() == Some(acc.id.as_str());
    let allow_local_grok_cli = primary_grok_cli_id.as_deref() == Some(acc.id.as_str());
    let uses_cli = match acc.kind {
        AccountKind::Google => {
            matches!(acc.agy_mode, crate::models::AgyMode::LocalCli | crate::models::AgyMode::Auto)
                && !secrets::has_google_secret(&acc.id)
        }
        AccountKind::Muse => true,
        AccountKind::Grok => !secrets::has_api_key_secret("grok", &acc.id),
        _ => false,
    };

    let coordinator = state.refresh_coordinator.clone();
    let db_c = state.db.clone();
    let settings_c = settings.clone();
    let acc_c = acc.clone();
    let (_seq, outcome, _was_leader) = coordinator
        .execute_shared(&account_id, expected_ver, acc.kind, uses_cli, |seq| async move {
            let client = crate::providers::build_http_client();
            poller::fetch_single_account_checked(
                &client,
                &db_c,
                &settings_c,
                &acc_c,
                allow_local_agy,
                allow_local_grok_cli,
                Some(expected_ver),
                seq,
            )
            .await
        })
        .await;

    let InFlightOutcome::Completed(Some(updated)) = outcome else {
        return Ok(build_dashboard_snapshot(&app));
    };

    if let Some(merged) = try_merge_account_result(&state, updated) {
        let prev_slice: Vec<_> = prev_state.into_iter().collect();
        let cur_slice = vec![merged];
        crate::notify::evaluate_and_notify(&app, &state.db, &settings, &prev_slice, &cur_slice);
        emit_dashboard(&app);
    }
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn save_settings(app: AppHandle, mut settings: AppSettings) -> Result<DashboardState, String> {
    settings.validate_thresholds()?;
    settings.sanitize_appearance();
    let state = app.state::<AppState>();
    let (autostart_changed, poll_changed, agy_path_changed) = {
        let cur = state.settings.lock().unwrap();
        (
            cur.autostart != settings.autostart,
            cur.refresh_interval_secs != settings.refresh_interval_secs
                || cur.pause_polling != settings.pause_polling,
            cur.agy_path != settings.agy_path,
        )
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
        DockManager::apply_click_through(&win, settings.click_through);
    }
    if let Some(item) = state.tray_click_through.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.click_through);
    }
    if let Some(item) = state.tray_fs_hide.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.fullscreen_auto_hide);
    }
    if let Some(item) = state.tray_pause_polling.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.pause_polling);
    }
    if let Some(item) = state.tray_privacy_mode.lock().unwrap().as_ref() {
        let _ = item.set_checked(settings.privacy_mode);
    }

    state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    {
        let mut guard = state.settings.lock().unwrap();
        *guard = settings;
    }
    if agy_path_changed {
        invalidate_env_cache(&state);
    }
    if poll_changed {
        state.poll_reschedule.notify_one();
    }
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn list_accounts(state: State<'_, AppState>) -> Result<Vec<AccountConfig>, String> {
    state.db.list_accounts().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_account(
    app: AppHandle,
    mut account: AccountConfig,
    force_rebind_slot: Option<bool>,
) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    let prev_slot = state
        .db
        .list_accounts()
        .ok()
        .and_then(|list| list.into_iter().find(|a| a.id == account.id))
        .and_then(|a| a.google_browser_slot);
    state
        .db
        .upsert_account_with_slot_policy(&mut account, force_rebind_slot.unwrap_or(false))
        .map_err(|e| e.to_string())?;
    if account.kind == AccountKind::Google && prev_slot != account.google_browser_slot {
        let _ = state.db.remove_snapshot(&account.id, "gemini_web");
    }
    if account.kind == AccountKind::Grok && prev_slot != account.google_browser_slot {
        let _ = state.db.remove_snapshot(&account.id, "grok_quota");
    }
    let cached = poller::load_cached_account_states(&state.db);
    let mut guard = state.accounts.lock().unwrap();
    let existing_map: std::collections::HashMap<String, crate::models::AccountState> = guard
        .drain(..)
        .map(|s| (s.config.id.clone(), s))
        .collect();
    *guard = cached
        .into_iter()
        .map(|mut item| {
            if item.config.id != account.id {
                if let Some(prev) = existing_map.get(&item.config.id) {
                    if prev.config.google_browser_slot == item.config.google_browser_slot {
                        item.services = prev.services.clone();
                        item.connected = prev.connected;
                        item.last_updated = prev.last_updated;
                        item.lowest_remaining = prev.lowest_remaining;
                        item.balance_display = prev.balance_display.clone();
                        item.error_message = prev.error_message.clone();
                    }
                }
            }
            item
        })
        .collect();
    drop(guard);
    refresh_slot_conflicts_cache(&state);
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn delete_account(
    app: AppHandle,
    account_id: String,
    stop_auto_import: Option<bool>,
    clear_history: Option<bool>,
) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    state.login_ops.invalidate(&account_id);
    let target = state
        .db
        .list_accounts()
        .ok()
        .and_then(|list| list.into_iter().find(|a| a.id == account_id));
    if stop_auto_import.unwrap_or(true) {
        if let Some(acc) = target.as_ref() {
            let now = now_unix();
            for key in discovery::derive_discovery_sources_for_account(acc) {
                let _ = state.db.ignore_discovery_source(&key, now);
            }
        }
    }
    secrets::delete_all_secrets_for_account(&account_id);
    state
        .db
        .delete_account_with_options(&account_id, clear_history.unwrap_or(true))
        .map_err(|e| e.to_string())?;
    {
        let mut guard = state.accounts.lock().unwrap();
        guard.retain(|a| a.config.id != account_id);
    }
    state.applied_fetch_seq.lock().unwrap().remove(&account_id);
    refresh_slot_conflicts_cache(&state);
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn remove_account_credentials(
    app: AppHandle,
    account_id: String,
    kind: AccountKind,
    stop_auto_import: Option<bool>,
) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    state.login_ops.invalidate(&account_id);
    let target = state
        .db
        .list_accounts()
        .ok()
        .and_then(|list| list.into_iter().find(|a| a.id == account_id));
    if stop_auto_import.unwrap_or(true) {
        if let Some(acc) = target.as_ref() {
            let now = now_unix();
            for key in discovery::derive_discovery_sources_for_account(acc) {
                let _ = state.db.ignore_discovery_source(&key, now);
            }
        }
    }
    match kind {
        AccountKind::OpenAi => secrets::delete_openai_secret(&account_id).map_err(|e| e.to_string())?,
        AccountKind::Google => {
            secrets::delete_google_secret(&account_id).map_err(|e| e.to_string())?;
            secrets::delete_agy_profile_secret(&account_id).map_err(|e| e.to_string())?;
        }
        AccountKind::Claude => secrets::delete_claude_secret(&account_id).map_err(|e| e.to_string())?,
        other => {
            if let Some(tag) = other.api_key_tag() {
                secrets::delete_api_key_secret(tag, &account_id).map_err(|e| e.to_string())?;
            }
        }
    }
    let _ = state.db.remove_all_snapshots_for_account(&account_id);
    let _ = state.db.clear_account_notifications(&account_id);
    let _ = state.db.clear_account_identity_metadata(&account_id);
    let cached = poller::load_cached_account_states(&state.db);
    *state.accounts.lock().unwrap() = cached;
    refresh_slot_conflicts_cache(&state);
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
    let _ = app.state::<AppState>().db.bump_account_version(&account_id);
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
    let _ = state.db.bump_account_version(&account_id);
    let _ = state.db.update_account_metadata_if_version(
        &account_id,
        None,
        secret.email.as_deref(),
        secret.plan_hint.as_deref(),
        secret.account_id.as_deref(),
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
    let _ = app.state::<AppState>().db.bump_account_version(&account_id);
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
    let _ = app.state::<AppState>().db.bump_account_version(&account_id);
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
    let _ = app.state::<AppState>().db.bump_account_version(&account_id);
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
    let _ = state.db.bump_account_version(&account_id);
    let _ = state.db.update_account_metadata_if_version(
        &account_id,
        None,
        secret.email.as_deref(),
        None,
        secret.subject.as_deref(),
    );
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
    let (agy_path, expected_ver) = {
        let state = app.state::<AppState>();
        let path = state.settings.lock().unwrap().agy_path.clone();
        let ver = state
            .db
            .get_account_version(&account_id)
            .ok_or_else(|| "找不到该账号".to_string())?;
        (path, ver)
    };
    let op_id = app
        .state::<AppState>()
        .login_ops
        .start_op(&account_id, expected_ver);

    let result = if google_agy_cli::locate_agy_binary(agy_path.as_deref()).is_some() {
        let secret = google_agy_cli::run_isolated_agy_login_uncommitted(agy_path.as_deref())
            .await
            .map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        state.login_ops.try_commit(
            &account_id,
            op_id,
            || state.db.get_account_version(&account_id),
            || {
                secrets::save_agy_profile_secret(&account_id, &secret).map_err(|e| e.to_string())?;
                let _ = state.db.bump_account_version(&account_id);
                let _ = state.db.update_account_metadata_if_version(
                    &account_id,
                    None,
                    secret.email.as_deref(),
                    None,
                    secret.subject.as_deref(),
                );
                Ok(())
            },
        )
    } else if google_cloudcode::discover_google_oauth_client().is_some() {
        let client = crate::providers::build_http_client();
        let secret = google_cloudcode::run_google_oauth_pkce_login_uncommitted(&client)
            .await
            .map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        state.login_ops.try_commit(
            &account_id,
            op_id,
            || state.db.get_account_version(&account_id),
            || {
                secrets::save_google_secret(&account_id, &secret).map_err(|e| e.to_string())?;
                let _ = state.db.bump_account_version(&account_id);
                let _ = state.db.update_account_metadata_if_version(
                    &account_id,
                    None,
                    secret.email.as_deref(),
                    None,
                    secret.subject.as_deref(),
                );
                Ok(())
            },
        )
    } else {
        app.state::<AppState>().login_ops.invalidate(&account_id);
        Err("未检测到 Antigravity (agy) 且未配置 Google OAuth 客户端 JSON；请安装 Antigravity 或在高级选项中导入 client_secret.json".into())
    };
    result?;
    refresh_account(app, account_id).await
}

#[tauri::command]
pub fn get_account_history(
    state: State<'_, AppState>,
    account_id: String,
    hours: Option<u32>,
) -> Result<Vec<QuotaHistoryPoint>, String> {
    let span_secs = (hours.unwrap_or(24).clamp(1, 720) as i64) * 3600;
    let since = now_unix().saturating_sub(span_secs);
    state
        .db
        .query_account_history(&account_id, since, 1200)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_quota_history(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.clear_all_history().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_ignored_discovery_sources(state: State<'_, AppState>) -> Vec<String> {
    state.db.list_ignored_discovery_sources_sorted()
}

#[tauri::command]
pub fn restore_ignored_discovery_source(
    app: AppHandle,
    source_key: String,
) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    state
        .db
        .unignore_discovery_source(&source_key)
        .map_err(|e| e.to_string())?;
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

#[tauri::command]
pub fn export_safe_preferences(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let accounts = state.db.list_accounts().map_err(|e| e.to_string())?;
    let anonymized: Vec<serde_json::Value> = accounts
        .into_iter()
        .map(|a| {
            serde_json::json!({
                "kind": a.kind,
                "enabled": a.enabled,
                "sort_order": a.sort_order,
                "google_browser_slot": a.google_browser_slot,
                "agy_mode": a.agy_mode,
                "region": a.region,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": now_unix(),
        "settings": settings,
        "accounts_summary": anonymized,
    }))
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_pin_account(app: AppHandle, account_id: String) -> Result<DashboardState, String> {
    let state = app.state::<AppState>();
    {
        let mut s = state.settings.lock().unwrap();
        if let Some(pos) = s.pinned_account_ids.iter().position(|id| id == &account_id) {
            s.pinned_account_ids.remove(pos);
        } else {
            s.pinned_account_ids.push(account_id);
        }
        state.db.save_settings(&s).map_err(|e| e.to_string())?;
    }
    emit_dashboard(&app);
    Ok(build_dashboard_snapshot(&app))
}

pub fn stage_and_register_bridge(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or_else(|| "无法定位应用目录".to_string())?
        .to_path_buf();
    let host_bin = if cfg!(windows) {
        "ai-quota-island-bridge-host.exe"
    } else {
        "ai-quota-island-bridge-host"
    };
    let host_exe = {
        let beside = exe_dir.join(host_bin);
        if beside.exists() {
            beside
        } else {
            app.path()
                .resource_dir()
                .ok()
                .map(|r| r.join(host_bin))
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
    let mut report = discovery::scan_and_import_local_credentials_with_options(
        &state.db,
        settings.agy_path.as_deref(),
        true,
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
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        let mut child = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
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
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", &ext_str])
            .spawn();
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
                if let Some(slot) = acc.google_browser_slot {
                    let url = format!("https://gemini.google.com/u/{slot}");
                    if webbrowser::open(&url).is_ok() {
                        opened += 1;
                    }
                }
            }
            AccountKind::Grok if !grok_opened && acc.google_browser_slot == Some(0) => {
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
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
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
        DockManager::apply_click_through(&win, enabled);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AccountKind, AgyMode, QuotaProvenance, ServiceQuota};

    fn mk_acc(services: Vec<ServiceQuota>) -> AccountState {
        AccountState {
            config: AccountConfig {
                id: "a".into(),
                kind: AccountKind::OpenAi,
                label: "A".into(),
                email: None,
                plan_label: None,
                enabled: true,
                sort_order: 0,
                google_browser_slot: None,
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: false,
                region: None,
                custom_endpoint: None,
                custom_json_path: None,
                custom_unit: None,
                config_version: 1,
                discovery_source: None,
                provider_subject: None,
            },
            connected: true,
            last_updated: Some(1000),
            lowest_remaining: None,
            active_lowest_remaining: None,
            has_past_reset: false,
            scoped_model_exhausted: false,
            last_applied_seq: 0,
            balance_display: None,
            services,
            error_message: None,
        }
    }

    #[test]
    fn single_service_timeout_does_not_mark_app_offline() {
        let live_svc = ServiceQuota {
            service_id: "s1".into(),
            display_name: "S1".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows: vec![],
            models: vec![],
            credits: None,
            shared_note: None,
            fetched_at: 1000,
            error_kind: None,
            retry_after_secs: None,
        };
        let timeout_svc = ServiceQuota {
            service_id: "s2".into(),
            display_name: "S2".into(),
            status: QuotaStatus::Cached,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: Some("单服务超时，保留上次缓存".into()),
            windows: vec![],
            models: vec![],
            credits: None,
            shared_note: None,
            fetched_at: 900,
            error_kind: Some(ErrorKind::Timeout),
            retry_after_secs: None,
        };
        let offline_svc = ServiceQuota {
            error_kind: Some(ErrorKind::NetworkOffline),
            ..timeout_svc.clone()
        };

        assert_eq!(compute_health_summary(&[mk_acc(vec![live_svc.clone()]), mk_acc(vec![timeout_svc])]), (false, 1));
        assert_eq!(compute_health_summary(&[mk_acc(vec![live_svc]), mk_acc(vec![offline_svc.clone()])]), (false, 1));
        assert_eq!(compute_health_summary(&[mk_acc(vec![offline_svc])]), (true, 1));
    }

    #[test]
    fn monotonic_seq_merge_blocks_stale_global_overwrite_and_version_mismatch() {
        let mk_with_seq = |pct: f64, seq: u64, ver: u64| -> AccountState {
            let mut acc = mk_acc(vec![]);
            acc.active_lowest_remaining = Some(pct);
            acc.last_applied_seq = seq;
            acc.config.config_version = ver;
            acc
        };

        let mut applied_seq = std::collections::HashMap::new();
        let mut accounts = vec![mk_with_seq(80.0, 0, 1)];

        // 1. Manual refresh (seq=2, 30%) lands first, then stale global refresh (seq=1, 80%) is rejected.
        let r_manual = merge_account_result_with_seq(&mut applied_seq, &mut accounts, Some(1), mk_with_seq(30.0, 2, 1));
        assert!(r_manual.is_some());
        assert_eq!(accounts[0].active_lowest_remaining, Some(30.0));
        assert_eq!(accounts[0].last_applied_seq, 2);

        let r_stale = merge_account_result_with_seq(&mut applied_seq, &mut accounts, Some(1), mk_with_seq(80.0, 1, 1));
        assert!(r_stale.is_none());
        assert_eq!(accounts[0].active_lowest_remaining, Some(30.0));
        assert_eq!(accounts[0].last_applied_seq, 2);

        // 2. Strictly newer refresh (seq=3, 20%) is accepted.
        let r_newer = merge_account_result_with_seq(&mut applied_seq, &mut accounts, Some(1), mk_with_seq(20.0, 3, 1));
        assert!(r_newer.is_some());
        assert_eq!(accounts[0].active_lowest_remaining, Some(20.0));
        assert_eq!(accounts[0].last_applied_seq, 3);

        // 3. Config version mismatch or deleted account rejects overwrite even with higher seq.
        assert!(merge_account_result_with_seq(&mut applied_seq, &mut accounts, Some(2), mk_with_seq(90.0, 4, 1)).is_none());
        assert!(merge_account_result_with_seq(&mut applied_seq, &mut accounts, None, mk_with_seq(95.0, 5, 1)).is_none());
        assert_eq!(accounts[0].active_lowest_remaining, Some(20.0));
        assert_eq!(accounts[0].last_applied_seq, 3);
    }

    #[test]
    fn appearance_settings_sanitize_and_backward_compat() {
        // Legacy JSON missing the 3 new appearance fields must deserialize cleanly to defaults.
        let legacy = r#"{
            "theme": "dark",
            "glass_opacity": 0.92,
            "expand_trigger": "click",
            "edge_docking": true,
            "fullscreen_auto_hide": true,
            "click_through": false,
            "always_on_top": true,
            "autostart": false,
            "refresh_interval_secs": 300,
            "notify_low_quota": true,
            "low_quota_warning_pct": 20,
            "low_quota_critical_pct": 5,
            "notify_reset": true,
            "agy_path": null,
            "google_use_sandbox_fallback": false
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy).expect("legacy AppSettings must parse");
        assert_eq!(parsed.accent_preset, "azure");
        assert_eq!(parsed.accent_color, "#0a84ff");
        assert_eq!(parsed.glass_style, "liquid");

        // Invalid values sanitize cleanly; valid custom hex is normalized to lowercase.
        let mut s = AppSettings {
            accent_preset: "neon-invalid".into(),
            accent_color: "not-a-color".into(),
            glass_style: "crystal-invalid".into(),
            glass_opacity: 0.12,
            ..AppSettings::default()
        };
        s.sanitize_appearance();
        assert_eq!(s.accent_preset, "azure");
        assert_eq!(s.accent_color, "#0a84ff");
        assert_eq!(s.glass_style, "liquid");
        assert!((s.glass_opacity - 0.45).abs() < f64::EPSILON);

        let mut custom = AppSettings {
            accent_preset: "CUSTOM".into(),
            accent_color: "  #7C5CFF ".into(),
            glass_style: "Pure".into(),
            glass_opacity: 1.5,
            ..AppSettings::default()
        };
        custom.sanitize_appearance();
        assert_eq!(custom.accent_preset, "custom");
        assert_eq!(custom.accent_color, "#7c5cff");
        assert_eq!(custom.glass_style, "pure");
        assert!((custom.glass_opacity - 0.99).abs() < f64::EPSILON);
    }
}
