use crate::models::{AccountState, AppSettings};
use crate::window::dock::DockManager;
use std::sync::{Mutex, OnceLock};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
struct TrayRenderCache {
    last_icon_key: Option<(Option<i32>, u32, u32)>,
    last_tooltip: String,
}

fn tray_cache() -> &'static Mutex<TrayRenderCache> {
    static CACHE: OnceLock<Mutex<TrayRenderCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(TrayRenderCache::default()))
}

pub fn render_tray_icon_rgba(lowest_pct: Option<f64>, warn_pct: u32, crit_pct: u32) -> Vec<u8> {
    let size = 32usize;
    let mut buf = vec![0u8; size * size * 4];
    let crit = crit_pct.min(100) as f64;
    let warn = warn_pct.min(100).max(crit_pct.min(100)) as f64;
    let (cr, cg, cb) = match lowest_pct {
        Some(p) if p <= crit => (248u8, 113u8, 113u8), // coral red
        Some(p) if p <= warn => (251u8, 191u8, 36u8),  // amber
        Some(_) => (52u8, 211u8, 153u8),               // emerald
        None => (148u8, 163u8, 184u8),                 // muted slate
    };
    let frac = lowest_pct.map(|p| (p / 100.0).clamp(0.0, 1.0)).unwrap_or(0.0);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f64 + 0.5 - 16.0;
            let dy = y as f64 + 0.5 - 16.0;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;
            if dist <= 13.5 {
                // Dark obsidian disc background
                buf[idx] = 17;
                buf[idx + 1] = 19;
                buf[idx + 2] = 24;
                buf[idx + 3] = 245;
            }
            if (dist - 9.5).abs() <= 2.1 {
                // Track ring
                buf[idx] = 75;
                buf[idx + 1] = 85;
                buf[idx + 2] = 99;
                buf[idx + 3] = 255;
                let mut angle = dy.atan2(dx) + std::f64::consts::FRAC_PI_2;
                if angle < 0.0 {
                    angle += std::f64::consts::TAU;
                }
                if frac > 0.0 && angle <= frac * std::f64::consts::TAU {
                    buf[idx] = cr;
                    buf[idx + 1] = cg;
                    buf[idx + 2] = cb;
                    buf[idx + 3] = 255;
                }
            }
        }
    }
    buf
}

pub struct TrayMenuHandles {
    pub click_through: CheckMenuItem<tauri::Wry>,
    pub fullscreen_hide: CheckMenuItem<tauri::Wry>,
    pub pause_polling: CheckMenuItem<tauri::Wry>,
    pub privacy_mode: CheckMenuItem<tauri::Wry>,
}

pub fn build_tray(
    app: &AppHandle,
    click_through: bool,
    auto_hide_fs: bool,
    pause_polling: bool,
    privacy_mode: bool,
) -> tauri::Result<TrayMenuHandles> {
    let toggle_show = MenuItem::with_id(app, "toggle_show", "显示 / 隐藏悬浮岛", true, None::<&str>)?;
    let rescue_window = MenuItem::with_id(app, "rescue_window", "找回悬浮窗（重置到主屏）", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "立即刷新全部额度", true, None::<&str>)?;
    let pause_item = CheckMenuItem::with_id(app, "pause_polling", "暂停自动采集", true, pause_polling, None::<&str>)?;
    let privacy_item = CheckMenuItem::with_id(app, "privacy_mode", "隐私演示模式", true, privacy_mode, None::<&str>)?;
    let ct_item = CheckMenuItem::with_id(app, "click_through", "鼠标穿透模式", true, click_through, None::<&str>)?;
    let fs_item = CheckMenuItem::with_id(app, "fullscreen_hide", "全屏应用自动隐藏", true, auto_hide_fs, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "账号与设置...", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 QuotaGlass", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_show,
            &rescue_window,
            &refresh,
            &pause_item,
            &sep1,
            &privacy_item,
            &ct_item,
            &fs_item,
            &settings,
            &sep2,
            &quit,
        ],
    )?;

    let defaults = AppSettings::default();
    let icon = Image::new_owned(
        render_tray_icon_rgba(
            None,
            defaults.low_quota_warning_pct,
            defaults.low_quota_critical_pct,
        ),
        32,
        32,
    );

    let _tray = TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("QuotaGlass — 正在初始化")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            match event.id().as_ref() {
                "toggle_show" => toggle_island_visibility(app),
                "rescue_window" => {
                    let _ = crate::commands::rescue_island_window_inner(app);
                }
                "refresh" => {
                    let app_c = app.clone();
                    tauri::async_runtime::spawn(async move {
                        crate::commands::trigger_refresh(&app_c).await;
                    });
                }
                "pause_polling" => {
                    crate::commands::toggle_pause_polling_from_tray(app);
                }
                "privacy_mode" => {
                    crate::commands::toggle_privacy_mode_from_tray(app);
                }
                "click_through" => {
                    crate::commands::toggle_click_through_from_tray(app);
                }
                "fullscreen_hide" => {
                    crate::commands::toggle_fullscreen_hide_from_tray(app);
                }
                "settings" => {
                    crate::commands::show_settings_window(app);
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_island_visibility(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(TrayMenuHandles {
        click_through: ct_item,
        fullscreen_hide: fs_item,
        pause_polling: pause_item,
        privacy_mode: privacy_item,
    })
}

pub fn toggle_island_visibility(app: &AppHandle) {
    let Some(win) = app.get_webview_window("island") else {
        return;
    };
    let dock = app.state::<crate::AppState>().dock.clone();
    let visible = win.is_visible().unwrap_or(false);
    if visible {
        dock.set_manually_hidden(true);
        let _ = win.hide();
    } else {
        dock.set_manually_hidden(false);
        let _ = win.show();
        let _ = win.set_always_on_top(true);
        let _ = app.emit("island-shown", true);
    }
}

pub fn update_tray_summary(app: &AppHandle, accounts: &[AccountState], settings: &AppSettings) {
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    let lowest = accounts
        .iter()
        .filter_map(|a| a.active_lowest_remaining)
        .reduce(f64::min);
    let icon_key = (
        lowest.map(|v| v.round() as i32),
        settings.low_quota_warning_pct,
        settings.low_quota_critical_pct,
    );

    let mut lines = vec![if settings.pause_polling {
        "QuotaGlass（已暂停采集）".to_string()
    } else if settings.privacy_mode {
        "QuotaGlass（演示模式）".to_string()
    } else {
        "QuotaGlass".to_string()
    }];
    for (idx, acc) in accounts.iter().take(12).enumerate() {
        let name = if settings.privacy_mode {
            let letter = (b'A' + (idx % 26) as u8) as char;
            format!("账号 {letter}")
        } else {
            acc.config.label.clone()
        };
        let reading = if let Some(p) = acc.active_lowest_remaining {
            format!("{p:.0}%")
        } else if acc.has_past_reset {
            "到点待刷新".into()
        } else if let Some(p) = acc.lowest_remaining {
            format!("{p:.0}% (缓存)")
        } else if let Some(bal) = &acc.balance_display {
            if settings.privacy_mode {
                "余额已隐藏".into()
            } else {
                bal.clone()
            }
        } else if acc.connected {
            "暂无读数".into()
        } else {
            "未连接".into()
        };
        lines.push(format!("{name}: {reading}"));
    }
    let tooltip = lines.join("\n");

    let (update_icon, update_tooltip) = {
        let mut cache = tray_cache().lock().unwrap();
        let need_icon = cache.last_icon_key != Some(icon_key);
        let need_tip = cache.last_tooltip != tooltip;
        if need_icon {
            cache.last_icon_key = Some(icon_key);
        }
        if need_tip {
            cache.last_tooltip = tooltip.clone();
        }
        (need_icon, need_tip)
    };

    if update_icon {
        let icon = Image::new_owned(
            render_tray_icon_rgba(
                lowest,
                settings.low_quota_warning_pct,
                settings.low_quota_critical_pct,
            ),
            32,
            32,
        );
        let _ = tray.set_icon(Some(icon));
    }
    if update_tooltip {
        let _ = tray.set_tooltip(Some(tooltip));
    }
    let _ = DockManager::get_hwnd;
}
