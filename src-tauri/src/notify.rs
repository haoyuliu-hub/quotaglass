use crate::models::{AccountState, AppSettings, QuotaStatus, ServiceQuota};
use crate::storage::db::Database;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEvent {
    pub title: String,
    pub body: String,
}

/// Evaluates low-quota and reset notifications purely against SQLite deduplication state.
/// For windows without `resets_at`, uses persistent latch keys (`noreset_*`) that clear once
/// quota recovers above the warning threshold so subsequent drops alert cleanly.
pub fn evaluate_notifications(
    db: &Database,
    settings: &AppSettings,
    previous: &[AccountState],
    current: &[AccountState],
    now: i64,
) -> Vec<NotificationEvent> {
    let mut events = Vec::new();
    let crit = settings.low_quota_critical_pct.min(100) as f64;
    let warn = settings
        .low_quota_warning_pct
        .min(100)
        .max(settings.low_quota_critical_pct.min(100)) as f64;

    for (idx, cur_acc) in current.iter().enumerate() {
        let prev_acc = previous.iter().find(|p| p.config.id == cur_acc.config.id);
        let acc_id = cur_acc.config.id.as_str();
        let display_label = if settings.privacy_mode {
            let letter = (b'A' + (idx % 26) as u8) as char;
            format!("账号 {letter}")
        } else {
            cur_acc.config.label.clone()
        };
        for cur_svc in &cur_acc.services {
            if cur_svc.status != QuotaStatus::Live {
                continue;
            }
            let prev_svc = prev_acc
                .and_then(|p| p.services.iter().find(|s| s.service_id == cur_svc.service_id));

            for cur_win in &cur_svc.windows {
                // Skip past-reset windows: stale readings at or after resets_at must not trigger false alerts.
                if cur_win.resets_at.is_some_and(|r| r > 0 && r <= now) {
                    continue;
                }
                let has_reset = cur_win.resets_at.is_some_and(|r| r > 0);
                let reset_key = cur_win.resets_at.filter(|r| *r > 0).unwrap_or(0);
                let noreset_crit_key = format!("noreset_crit:{acc_id}:{}:{}", cur_svc.service_id, cur_win.id);
                let noreset_warn_key = format!("noreset_warn:{acc_id}:{}:{}", cur_svc.service_id, cur_win.id);
                let had_noreset_low = !has_reset
                    && (db.has_notification_key(&noreset_crit_key)
                        || db.has_notification_key(&noreset_warn_key));

                // 1. Low quota warning & critical notifications.
                if settings.notify_low_quota {
                    if has_reset {
                        if cur_win.remaining_percent <= crit {
                            let key = format!("crit:{acc_id}:{}:{}:{reset_key}", cur_svc.service_id, cur_win.id);
                            if db.try_mark_notification_fired_for_account(&key, Some(acc_id), now) {
                                events.push(NotificationEvent {
                                    title: "额度即将耗尽".into(),
                                    body: format!(
                                        "{display_label} · {} ({}) 仅剩 {:.0}%",
                                        cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                    ),
                                });
                            }
                        } else if cur_win.remaining_percent <= warn {
                            let key = format!("warn:{acc_id}:{}:{}:{reset_key}", cur_svc.service_id, cur_win.id);
                            if db.try_mark_notification_fired_for_account(&key, Some(acc_id), now) {
                                events.push(NotificationEvent {
                                    title: "低额度提醒".into(),
                                    body: format!(
                                        "{display_label} · {} ({}) 剩余 {:.0}%",
                                        cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                    ),
                                });
                            }
                        }
                    } else if cur_win.remaining_percent <= crit {
                        let _ = db.try_mark_notification_fired_for_account(&noreset_warn_key, Some(acc_id), now);
                        if db.try_mark_notification_fired_for_account(&noreset_crit_key, Some(acc_id), now) {
                            events.push(NotificationEvent {
                                title: "额度即将耗尽".into(),
                                body: format!(
                                    "{} · {} ({}) 仅剩 {:.0}%",
                                    cur_acc.config.label, cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                ),
                            });
                        }
                    } else if cur_win.remaining_percent <= warn {
                        db.clear_notification_key(&noreset_crit_key);
                        if db.try_mark_notification_fired_for_account(&noreset_warn_key, Some(acc_id), now) {
                            events.push(NotificationEvent {
                                title: "低额度提醒".into(),
                                body: format!(
                                    "{} · {} ({}) 剩余 {:.0}%",
                                    cur_acc.config.label, cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                ),
                            });
                        }
                    } else {
                        // Recovered above warning threshold: clear latches so a future drop notifies again.
                        db.clear_notification_key(&noreset_crit_key);
                        db.clear_notification_key(&noreset_warn_key);
                    }
                } else if !has_reset && cur_win.remaining_percent > warn {
                    db.clear_notification_key(&noreset_crit_key);
                    db.clear_notification_key(&noreset_warn_key);
                }

                // 2. Quota reset detection.
                if settings.notify_reset {
                    if let Some(prev_win) = prev_svc
                        .and_then(|ps: &ServiceQuota| ps.windows.iter().find(|w| w.id == cur_win.id))
                    {
                        if has_reset {
                            let reset_advanced = match (prev_win.resets_at, cur_win.resets_at) {
                                (Some(pr), Some(cr)) => cr > pr + 60,
                                _ => false,
                            };
                            let recovered = prev_win.remaining_percent < 80.0 && cur_win.remaining_percent >= 95.0;
                            if reset_advanced && recovered {
                                let key = format!("reset:{acc_id}:{}:{}:{reset_key}", cur_svc.service_id, cur_win.id);
                                if db.try_mark_notification_fired_for_account(&key, Some(acc_id), now) {
                                    events.push(NotificationEvent {
                                        title: "额度已重置".into(),
                                        body: format!(
                                            "{display_label} · {} ({}) 已恢复至 {:.0}%",
                                            cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                        ),
                                    });
                                }
                            }
                        } else if had_noreset_low && prev_win.remaining_percent <= warn && cur_win.remaining_percent >= 95.0 {
                            events.push(NotificationEvent {
                                title: "额度已恢复".into(),
                                body: format!(
                                    "{display_label} · {} ({}) 已恢复至 {:.0}%",
                                    cur_svc.display_name, cur_win.label, cur_win.remaining_percent
                                ),
                            });
                        }
                    }
                }
            }
        }
    }
    events
}

pub fn evaluate_and_notify(
    app: &AppHandle,
    db: &Database,
    settings: &AppSettings,
    previous: &[AccountState],
    current: &[AccountState],
) {
    let now = crate::models::now_unix();
    for event in evaluate_notifications(db, settings, previous, current, now) {
        send_toast(app, &event.title, &event.body);
    }
}

fn send_toast(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AccountConfig, AccountKind, AgyMode, QuotaProvenance, QuotaWindow};

    fn mk_state(id: &str, pct: f64, resets_at: Option<i64>) -> AccountState {
        AccountState {
            config: AccountConfig {
                id: id.into(),
                kind: AccountKind::OpenAi,
                label: "Test".into(),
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
            lowest_remaining: Some(pct),
            active_lowest_remaining: Some(pct),
            has_past_reset: false,
            scoped_model_exhausted: false,
            last_applied_seq: 0,
            balance_display: None,
            services: vec![ServiceQuota {
                service_id: "svc".into(),
                display_name: "Svc".into(),
                status: QuotaStatus::Live,
                provenance: QuotaProvenance::OfficialApi,
                status_reason: None,
                windows: vec![QuotaWindow {
                    id: "w".into(),
                    label: "额度".into(),
                    remaining_percent: pct,
                    used_percent: 100.0 - pct,
                    window_seconds: None,
                    resets_at,
                    is_shared: false,
                }],
                models: Vec::new(),
                credits: None,
                shared_note: None,
                fetched_at: 1000,
                error_kind: None,
                retry_after_secs: None,
            }],
            error_message: None,
        }
    }

    #[test]
    fn handles_no_reset_low_recover_low_and_dedups_manual_plus_auto() {
        let path = std::env::temp_dir().join(format!("qg_notif_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();
        let settings = AppSettings::default(); // warn=20, crit=5

        // First drop without resets_at alerts once.
        let s_low1 = vec![mk_state("a1", 15.0, None)];
        let e1 = evaluate_notifications(&db, &settings, &[], &s_low1, 100);
        assert_eq!(e1.len(), 1);
        assert_eq!(e1[0].title, "低额度提醒");

        // Immediate repeat (simulating manual refresh followed by auto refresh) is deduped.
        let e2 = evaluate_notifications(&db, &settings, &s_low1, &s_low1, 105);
        assert!(e2.is_empty());

        // Recovery clears latch and emits recovery notice.
        let s_rec = vec![mk_state("a1", 100.0, None)];
        let e3 = evaluate_notifications(&db, &settings, &s_low1, &s_rec, 200);
        assert_eq!(e3.len(), 1);
        assert_eq!(e3[0].title, "额度已恢复");

        // Second drop without resets_at alerts again!
        let e4 = evaluate_notifications(&db, &settings, &s_rec, &s_low1, 300);
        assert_eq!(e4.len(), 1);
        assert_eq!(e4[0].title, "低额度提醒");

        // With resets_at: reset advance + recovery fires reset toast once.
        let s_r_low = vec![mk_state("a2", 4.0, Some(2000))];
        let s_r_hi = vec![mk_state("a2", 100.0, Some(5000))];
        assert_eq!(evaluate_notifications(&db, &settings, &[], &s_r_low, 1000).len(), 1);
        assert_eq!(evaluate_notifications(&db, &settings, &s_r_low, &s_r_low, 1001).len(), 0);
        let e_reset = evaluate_notifications(&db, &settings, &s_r_low, &s_r_hi, 2100);
        assert_eq!(e_reset.len(), 1);
        assert_eq!(e_reset[0].title, "额度已重置");

        // Past-reset live window must NOT trigger a false low-quota alert.
        let s_past = vec![mk_state("a3", 1.0, Some(999))];
        assert!(evaluate_notifications(&db, &settings, &[], &s_past, 1000).is_empty());

        // Privacy mode masks custom account label in notification body.
        let mut priv_settings = settings.clone();
        priv_settings.privacy_mode = true;
        let s_priv = vec![mk_state("a4", 2.0, Some(5000))];
        let e_priv = evaluate_notifications(&db, &priv_settings, &[], &s_priv, 1000);
        assert_eq!(e_priv.len(), 1);
        assert!(!e_priv[0].body.contains("Test"));
        assert!(e_priv[0].body.contains("账号 A"));

        drop(db);
        let _ = std::fs::remove_file(&path);
    }
}
