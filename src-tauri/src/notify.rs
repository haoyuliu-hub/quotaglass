use crate::models::{AccountState, AppSettings, QuotaStatus, ServiceQuota};
use crate::storage::db::Database;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn evaluate_and_notify(
    app: &AppHandle,
    db: &Database,
    settings: &AppSettings,
    previous: &[AccountState],
    current: &[AccountState],
) {
    let now = crate::models::now_unix();
    for cur_acc in current {
        let prev_acc = previous.iter().find(|p| p.config.id == cur_acc.config.id);
        for cur_svc in &cur_acc.services {
            if cur_svc.status != QuotaStatus::Live {
                continue;
            }
            let prev_svc = prev_acc
                .and_then(|p| p.services.iter().find(|s| s.service_id == cur_svc.service_id));

            for cur_win in &cur_svc.windows {
                let reset_key = cur_win.resets_at.unwrap_or(0);
                // 1. Low quota warning & critical notifications (once per reset window).
                if settings.notify_low_quota {
                    let crit = settings.low_quota_critical_pct as f64;
                    let warn = settings.low_quota_warning_pct as f64;
                    if cur_win.remaining_percent <= crit {
                        let key = format!("crit:{}:{}:{}:{reset_key}", cur_acc.config.id, cur_svc.service_id, cur_win.id);
                        if db.try_mark_notification_fired(&key, now) {
                            send_toast(
                                app,
                                "额度即将耗尽",
                                &format!(
                                    "{} · {} ({}) 仅剩 {:.0}%",
                                    cur_acc.config.label, cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                ),
                            );
                        }
                    } else if cur_win.remaining_percent <= warn {
                        let key = format!("warn:{}:{}:{}:{reset_key}", cur_acc.config.id, cur_svc.service_id, cur_win.id);
                        if db.try_mark_notification_fired(&key, now) {
                            send_toast(
                                app,
                                "低额度提醒",
                                &format!(
                                    "{} · {} ({}) 剩余 {:.0}%",
                                    cur_acc.config.label, cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                ),
                            );
                        }
                    }
                }

                // 2. Quota reset detection.
                if settings.notify_reset {
                    if let Some(prev_win) = prev_svc
                        .and_then(|ps: &ServiceQuota| ps.windows.iter().find(|w| w.id == cur_win.id))
                    {
                        let reset_advanced = match (prev_win.resets_at, cur_win.resets_at) {
                            (Some(pr), Some(cr)) => cr > pr + 60,
                            _ => false,
                        };
                        let recovered = prev_win.remaining_percent < 80.0 && cur_win.remaining_percent >= 95.0;
                        if reset_advanced && recovered {
                            let key = format!("reset:{}:{}:{}:{reset_key}", cur_acc.config.id, cur_svc.service_id, cur_win.id);
                            if db.try_mark_notification_fired(&key, now) {
                                send_toast(
                                    app,
                                    "额度已重置",
                                    &format!(
                                        "{} · {} ({}) 已恢复至 {:.0}%",
                                        cur_acc.config.label, cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                    ),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

fn send_toast(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}
