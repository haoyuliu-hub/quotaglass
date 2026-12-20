use crate::models::{AccountConfig, AppSettings, ServiceQuota};
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

pub fn default_db_path() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("AIQuotaIsland");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("data.db")
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite DB at {}", path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS accounts (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                label TEXT NOT NULL,
                email TEXT,
                plan_label TEXT,
                enabled INTEGER NOT NULL DEFAULT 1,
                sort_order INTEGER NOT NULL DEFAULT 0,
                google_browser_slot INTEGER,
                agy_mode TEXT NOT NULL DEFAULT 'auto',
                agy_profile_dir TEXT,
                enable_legacy_gemini_cli INTEGER NOT NULL DEFAULT 0,
                region TEXT,
                custom_endpoint TEXT,
                custom_json_path TEXT,
                custom_unit TEXT
            );

            CREATE TABLE IF NOT EXISTS quota_snapshots (
                account_id TEXT NOT NULL,
                service_id TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                PRIMARY KEY (account_id, service_id),
                FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS quota_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                account_id TEXT NOT NULL,
                service_id TEXT NOT NULL,
                window_id TEXT NOT NULL,
                remaining_percent REAL NOT NULL,
                resets_at INTEGER,
                sampled_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_history_lookup
                ON quota_history(account_id, service_id, sampled_at DESC);

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notification_state (
                dedup_key TEXT PRIMARY KEY,
                fired_at INTEGER NOT NULL
            );
            ",
        )?;

        Self::migrate_accounts_columns(&conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        Ok(db)
    }

    /// Safely adds v0.2 columns to pre-existing SQLite databases without data loss.
    fn migrate_accounts_columns(conn: &Connection) -> Result<()> {
        let mut stmt = conn.prepare("PRAGMA table_info(accounts)")?;
        let existing: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);

        let migrations = [
            (
                "enable_legacy_gemini_cli",
                "ALTER TABLE accounts ADD COLUMN enable_legacy_gemini_cli INTEGER NOT NULL DEFAULT 0",
            ),
            ("region", "ALTER TABLE accounts ADD COLUMN region TEXT"),
            (
                "custom_endpoint",
                "ALTER TABLE accounts ADD COLUMN custom_endpoint TEXT",
            ),
            (
                "custom_json_path",
                "ALTER TABLE accounts ADD COLUMN custom_json_path TEXT",
            ),
            (
                "custom_unit",
                "ALTER TABLE accounts ADD COLUMN custom_unit TEXT",
            ),
        ];

        for (col, sql) in migrations {
            if !existing.iter().any(|c| c == col) {
                conn.execute(sql, [])?;
            }
        }

        // v0.5/v0.6 cleanup: uniform natural naming (no number on 1st account) + clear non-isolated v0.4 agy_profiles cache.
        conn.execute_batch(
            "
            UPDATE accounts SET label = 'ChatGPT' WHERE id = 'openai-1' AND label IN ('ChatGPT Plus', 'ChatGPT 1');
            UPDATE accounts SET label = 'Gemini' WHERE id = 'google-1' AND label IN ('Gemini Pro #1', 'Google 主账号', 'Gemini 1');
            UPDATE accounts SET label = 'Gemini 2' WHERE id = 'google-2' AND label IN ('Gemini Pro #2', 'Google 备用账号');
            UPDATE accounts SET label = 'Gemini 3' WHERE id = 'google-3' AND label IN ('Gemini Pro #3', 'Google 工作账号');

            DELETE FROM quota_snapshots
             WHERE service_id = 'antigravity'
               AND account_id IN (SELECT id FROM accounts WHERE agy_profile_dir LIKE '%agy_profiles%');

            UPDATE accounts
               SET agy_profile_dir = NULL, agy_mode = 'auto'
             WHERE agy_profile_dir LIKE '%agy_profiles%';

            -- Also clear stale duplicate antigravity snapshots from secondary Google accounts.
            DELETE FROM quota_snapshots
             WHERE service_id = 'antigravity'
               AND account_id IN ('google-2', 'google-3')
               AND account_id NOT IN (
                   SELECT id FROM accounts WHERE kind = 'google' ORDER BY sort_order ASC, id ASC LIMIT 1
               );
            ",
        )?;

        // v0.7 one-time migration: switch legacy default `expand_trigger: "hover"` -> `"click"`.
        let already_migrated: bool = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'migrated_click_expand_v1'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !already_migrated {
            if let Ok(raw) = conn.query_row(
                "SELECT value_json FROM app_settings WHERE key = 'main'",
                [],
                |row| row.get::<_, String>(0),
            ) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        if obj.get("expand_trigger").and_then(|v| v.as_str()) == Some("hover") {
                            obj.insert("expand_trigger".into(), serde_json::Value::String("click".into()));
                            let _ = conn.execute(
                                "UPDATE app_settings SET value_json = ?1 WHERE key = 'main'",
                                params![val.to_string()],
                            );
                        }
                    }
                }
            }
            let _ = conn.execute(
                "INSERT OR IGNORE INTO app_settings (key, value_json) VALUES ('migrated_click_expand_v1', 'true')",
                [],
            );
        }

        // v0.7 one-time migration: raise legacy unused default `glass_opacity: 0.88` -> `0.96`
        // so frosted legibility holds cleanly over text-heavy Windows desktop windows.
        let opacity_migrated: bool = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'migrated_glass_opacity_v1'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !opacity_migrated {
            if let Ok(raw) = conn.query_row(
                "SELECT value_json FROM app_settings WHERE key = 'main'",
                [],
                |row| row.get::<_, String>(0),
            ) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        if let Some(op) = obj.get("glass_opacity").and_then(|v| v.as_f64()) {
                            if (op - 0.88).abs() < 0.005 {
                                obj.insert("glass_opacity".into(), serde_json::json!(0.96));
                                let _ = conn.execute(
                                    "UPDATE app_settings SET value_json = ?1 WHERE key = 'main'",
                                    params![val.to_string()],
                                );
                            }
                        }
                    }
                }
            }
            let _ = conn.execute(
                "INSERT OR IGNORE INTO app_settings (key, value_json) VALUES ('migrated_glass_opacity_v1', 'true')",
                [],
            );
        }

        // v0.7.1 one-time migration: raise legacy frosted opacity defaults (0.88 / 0.96) -> 0.985
        // so sharp OS text behind transparent frameless WebView2 windows cannot bleed through.
        let opacity_v2_migrated: bool = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'migrated_glass_opacity_v2'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !opacity_v2_migrated {
            if let Ok(raw) = conn.query_row(
                "SELECT value_json FROM app_settings WHERE key = 'main'",
                [],
                |row| row.get::<_, String>(0),
            ) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        if let Some(op) = obj.get("glass_opacity").and_then(|v| v.as_f64()) {
                            if op <= 0.965
                                && ((op - 0.88).abs() < 0.005 || (op - 0.96).abs() < 0.005)
                            {
                                obj.insert("glass_opacity".into(), serde_json::json!(0.985));
                                let _ = conn.execute(
                                    "UPDATE app_settings SET value_json = ?1 WHERE key = 'main'",
                                    params![val.to_string()],
                                );
                            }
                        }
                    }
                }
            }
            let _ = conn.execute(
                "INSERT OR IGNORE INTO app_settings (key, value_json) VALUES ('migrated_glass_opacity_v2', 'true')",
                [],
            );
        }
        Ok(())
    }

    /// v0.7.1 one-time upgrade cleanup: remove unconfigured legacy v0.1 seeded placeholders
    /// (`openai-1`, `google-1`, `google-2`, `google-3`) when they have no email, no snapshots,
    /// and no credentials stored in Windows Credential Manager. Never touches user-created IDs.
    pub fn prune_legacy_seeded_placeholders<F>(&self, has_secret: F) -> Result<usize>
    where
        F: Fn(&str) -> bool,
    {
        let conn = self.conn.lock().unwrap();
        let already_done: bool = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'migrated_prune_seeded_placeholders_v1'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if already_done {
            return Ok(0);
        }

        let candidates: Vec<(String, Option<String>)> = {
            let mut stmt = conn.prepare(
                "SELECT id, email FROM accounts WHERE id IN ('openai-1', 'google-1', 'google-2', 'google-3')",
            )?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            out
        };

        let mut removed = 0usize;
        for (id, email) in candidates {
            let has_email = email
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            if has_email {
                continue;
            }
            let snapshot_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM quota_snapshots WHERE account_id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if snapshot_count > 0 {
                continue;
            }
            if has_secret(&id) {
                continue;
            }
            removed += conn.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        }

        conn.execute(
            "INSERT OR IGNORE INTO app_settings (key, value_json) VALUES ('migrated_prune_seeded_placeholders_v1', 'true')",
            [],
        )?;
        Ok(removed)
    }

    pub fn open_default() -> Result<Self> {
        Self::open(&default_db_path())
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountConfig>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, label, email, plan_label, enabled, sort_order,
                    google_browser_slot, agy_mode, agy_profile_dir,
                    enable_legacy_gemini_cli, region, custom_endpoint, custom_json_path, custom_unit
             FROM accounts ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(1)?;
            let kind = serde_json::from_str(&format!("\"{kind_str}\""))
                .unwrap_or(crate::models::AccountKind::Custom);
            let agy_str: String = row.get(8)?;
            let agy_mode = serde_json::from_str(&format!("\"{agy_str}\"")).unwrap_or_default();
            let slot: Option<i64> = row.get(7)?;
            Ok(AccountConfig {
                id: row.get(0)?,
                kind,
                label: row.get(2)?,
                email: row.get(3)?,
                plan_label: row.get(4)?,
                enabled: row.get::<_, i64>(5)? != 0,
                sort_order: row.get(6)?,
                google_browser_slot: slot.map(|s| s.clamp(0, 63) as u8),
                agy_mode,
                agy_profile_dir: row.get(9)?,
                enable_legacy_gemini_cli: row.get::<_, i64>(10)? != 0,
                region: row.get(11)?,
                custom_endpoint: row.get(12)?,
                custom_json_path: row.get(13)?,
                custom_unit: row.get(14)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_account(&self, acc: &AccountConfig) -> Result<()> {
        let kind_str = serde_json::to_string(&acc.kind)?.trim_matches('"').to_string();
        let agy_str = serde_json::to_string(&acc.agy_mode)?
            .trim_matches('"')
            .to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO accounts (
                id, kind, label, email, plan_label, enabled, sort_order,
                google_browser_slot, agy_mode, agy_profile_dir,
                enable_legacy_gemini_cli, region, custom_endpoint, custom_json_path, custom_unit
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
               kind=excluded.kind,
               label=excluded.label,
               email=COALESCE(excluded.email, accounts.email),
               plan_label=COALESCE(excluded.plan_label, accounts.plan_label),
               enabled=excluded.enabled,
               sort_order=excluded.sort_order,
               google_browser_slot=excluded.google_browser_slot,
               agy_mode=excluded.agy_mode,
               agy_profile_dir=excluded.agy_profile_dir,
               enable_legacy_gemini_cli=excluded.enable_legacy_gemini_cli,
               region=excluded.region,
               custom_endpoint=excluded.custom_endpoint,
               custom_json_path=excluded.custom_json_path,
               custom_unit=excluded.custom_unit",
            params![
                acc.id,
                kind_str,
                acc.label,
                acc.email,
                acc.plan_label,
                if acc.enabled { 1 } else { 0 },
                acc.sort_order,
                acc.google_browser_slot.map(|v| v as i64),
                agy_str,
                acc.agy_profile_dir,
                if acc.enable_legacy_gemini_cli { 1 } else { 0 },
                acc.region,
                acc.custom_endpoint,
                acc.custom_json_path,
                acc.custom_unit,
            ],
        )?;
        Ok(())
    }

    pub fn update_account_metadata(
        &self,
        id: &str,
        email: Option<&str>,
        plan_label: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(e) = email {
            conn.execute("UPDATE accounts SET email = ?1 WHERE id = ?2", params![e, id])?;
        }
        if let Some(p) = plan_label {
            conn.execute(
                "UPDATE accounts SET plan_label = ?1 WHERE id = ?2",
                params![p, id],
            )?;
        }
        Ok(())
    }

    pub fn delete_account(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn save_snapshot(&self, account_id: &str, sq: &ServiceQuota) -> Result<()> {
        let json = serde_json::to_string(sq)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO quota_snapshots (account_id, service_id, payload_json, fetched_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account_id, service_id) DO UPDATE SET
               payload_json=excluded.payload_json,
               fetched_at=excluded.fetched_at",
            params![account_id, sq.service_id, json, sq.fetched_at],
        )?;
        for w in &sq.windows {
            conn.execute(
                "INSERT INTO quota_history (account_id, service_id, window_id, remaining_percent, resets_at, sampled_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    account_id,
                    sq.service_id,
                    w.id,
                    w.remaining_percent,
                    w.resets_at,
                    sq.fetched_at
                ],
            )?;
        }
        let cutoff = sq.fetched_at - 30 * 86_400;
        let _ = conn.execute("DELETE FROM quota_history WHERE sampled_at < ?1", params![cutoff]);
        Ok(())
    }

    pub fn remove_snapshot(&self, account_id: &str, service_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM quota_snapshots WHERE account_id = ?1 AND service_id = ?2",
            params![account_id, service_id],
        )?;
        Ok(())
    }

    pub fn load_snapshots_for_account(&self, account_id: &str) -> Result<Vec<ServiceQuota>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM quota_snapshots WHERE account_id = ?1 ORDER BY service_id ASC",
        )?;
        let rows = stmt.query_map(params![account_id], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            if let Ok(sq) = serde_json::from_str::<ServiceQuota>(&r?) {
                out.push(sq);
            }
        }
        Ok(out)
    }

    pub fn load_settings(&self) -> AppSettings {
        let Ok(conn) = self.conn.lock() else {
            return AppSettings::default();
        };
        let res: rusqlite::Result<String> = conn.query_row(
            "SELECT value_json FROM app_settings WHERE key = 'main'",
            [],
            |row| row.get(0),
        );
        match res {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => AppSettings::default(),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(settings)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('main', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
            params![json],
        )?;
        Ok(())
    }

    pub fn save_window_pos(
        &self,
        x: i32,
        y: i32,
        docked: Option<crate::models::DockEdge>,
    ) -> Result<()> {
        let val = serde_json::json!({ "x": x, "y": y, "docked": docked });
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('window_pos', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
            params![val.to_string()],
        )?;
        Ok(())
    }

    pub fn load_window_pos(&self) -> Option<(i32, i32, Option<crate::models::DockEdge>)> {
        let conn = self.conn.lock().ok()?;
        let raw: String = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'window_pos'",
                [],
                |row| row.get(0),
            )
            .ok()?;
        let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let x = val.get("x")?.as_i64()? as i32;
        let y = val.get("y")?.as_i64()? as i32;
        let docked = val
            .get("docked")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        Some((x, y, docked))
    }

    pub fn try_mark_notification_fired(&self, dedup_key: &str, now: i64) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        let rows = conn.execute(
            "INSERT OR IGNORE INTO notification_state (dedup_key, fired_at) VALUES (?1, ?2)",
            params![dedup_key, now],
        );
        matches!(rows, Ok(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AccountKind, AgyMode, QuotaProvenance, QuotaStatus, QuotaWindow};

    #[test]
    fn migrates_legacy_schema_and_supports_unlimited_accounts() {
        let path = std::env::temp_dir().join(format!("qg_mig_{}.db", uuid::Uuid::new_v4()));
        // Simulate v0.1 table without new columns.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE accounts (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    label TEXT NOT NULL,
                    email TEXT,
                    plan_label TEXT,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    google_browser_slot INTEGER,
                    agy_mode TEXT NOT NULL DEFAULT 'auto',
                    agy_profile_dir TEXT
                );
                INSERT INTO accounts VALUES ('openai-1','open_ai','ChatGPT Plus',NULL,'Plus',1,0,NULL,'auto',NULL);",
            )
            .unwrap();
        }

        let db = Database::open(&path).unwrap();
        let kinds = [
            AccountKind::Google,
            AccountKind::Claude,
            AccountKind::Grok,
            AccountKind::Copilot,
            AccountKind::DeepSeek,
            AccountKind::OpenRouter,
            AccountKind::Moonshot,
            AccountKind::Custom,
            AccountKind::OpenAi,
        ];
        for (idx, kind) in kinds.into_iter().enumerate() {
            db.upsert_account(&AccountConfig {
                id: format!("acct-{idx}"),
                kind,
                label: format!("Test #{idx}"),
                email: None,
                plan_label: None,
                enabled: true,
                sort_order: (idx + 1) as i32,
                google_browser_slot: Some(idx as u8),
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: idx == 0,
                region: Some("cn".into()),
                custom_endpoint: Some("https://example.com/quota".into()),
                custom_json_path: Some("data.balance".into()),
                custom_unit: Some("USD".into()),
            })
            .unwrap();
        }

        let accounts = db.list_accounts().unwrap();
        assert_eq!(accounts.len(), 10);
        assert_eq!(accounts[0].label, "ChatGPT");
        assert!(accounts[1].enable_legacy_gemini_cli);
        assert_eq!(accounts[8].custom_unit.as_deref(), Some("USD"));

        let fresh_path = std::env::temp_dir().join(format!("qg_fresh_{}.db", uuid::Uuid::new_v4()));
        let fresh_db = Database::open(&fresh_path).unwrap();
        assert!(fresh_db.list_accounts().unwrap().is_empty());
        drop(fresh_db);
        let _ = std::fs::remove_file(&fresh_path);

        let sq = ServiceQuota {
            service_id: "openai_shared".into(),
            display_name: "ChatGPT & Codex".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows: vec![QuotaWindow {
                id: "shared_5h".into(),
                label: "5小时窗口".into(),
                remaining_percent: 82.0,
                used_percent: 18.0,
                window_seconds: Some(18_000),
                resets_at: Some(2000),
                is_shared: true,
            }],
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: 1000,
        };
        db.save_snapshot("openai-1", &sq).unwrap();
        assert_eq!(db.load_snapshots_for_account("openai-1").unwrap().len(), 1);
        assert!(db.try_mark_notification_fired("k1", 1000));
        assert!(!db.try_mark_notification_fired("k1", 1001));

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn prunes_only_unconfigured_legacy_seeded_placeholders() {
        let path = std::env::temp_dir().join(format!("qg_prune_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();

        let mk = |id: &str, kind: AccountKind, label: &str, email: Option<&str>, sort: i32| {
            AccountConfig {
                id: id.into(),
                kind,
                label: label.into(),
                email: email.map(ToString::to_string),
                plan_label: None,
                enabled: true,
                sort_order: sort,
                google_browser_slot: None,
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: false,
                region: None,
                custom_endpoint: None,
                custom_json_path: None,
                custom_unit: None,
            }
        };

        // Connected legacy row (has email)
        db.upsert_account(&mk("openai-1", AccountKind::OpenAi, "ChatGPT", Some("a@example.com"), 0)).unwrap();
        // Legacy row kept because caller reports a stored secret
        db.upsert_account(&mk("google-1", AccountKind::Google, "Gemini", None, 1)).unwrap();
        // Unconfigured legacy placeholders -> should be pruned
        db.upsert_account(&mk("google-2", AccountKind::Google, "Gemini 2", None, 2)).unwrap();
        db.upsert_account(&mk("google-3", AccountKind::Google, "Gemini 3", None, 3)).unwrap();
        // Custom user-created unconfigured account -> must NEVER be pruned
        db.upsert_account(&mk("google-custom-123", AccountKind::Google, "Gemini 4", None, 4)).unwrap();

        let removed = db
            .prune_legacy_seeded_placeholders(|id| id == "google-1")
            .unwrap();
        assert_eq!(removed, 2);

        let remaining: Vec<String> = db
            .list_accounts()
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(
            remaining,
            vec!["openai-1", "google-1", "google-custom-123"]
        );

        // Second run is a no-op even if secret check now returns false.
        let removed_again = db.prune_legacy_seeded_placeholders(|_| false).unwrap();
        assert_eq!(removed_again, 0);
        assert_eq!(db.list_accounts().unwrap().len(), 3);

        // Legacy row with snapshot (no email, no secret) is also preserved on a fresh DB.
        let path2 = std::env::temp_dir().join(format!("qg_prune_snap_{}.db", uuid::Uuid::new_v4()));
        let db2 = Database::open(&path2).unwrap();
        db2.upsert_account(&mk("google-2", AccountKind::Google, "Gemini 2", None, 0)).unwrap();
        db2.save_snapshot(
            "google-2",
            &ServiceQuota {
                service_id: "antigravity".into(),
                display_name: "Antigravity".into(),
                status: QuotaStatus::Cached,
                provenance: QuotaProvenance::LocalCli,
                status_reason: None,
                windows: Vec::new(),
                models: Vec::new(),
                credits: None,
                shared_note: None,
                fetched_at: 1000,
            },
        )
        .unwrap();
        assert_eq!(db2.prune_legacy_seeded_placeholders(|_| false).unwrap(), 0);
        assert_eq!(db2.list_accounts().unwrap().len(), 1);

        drop(db);
        drop(db2);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&path2);
    }
}
