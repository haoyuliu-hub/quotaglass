use crate::models::{
    now_unix, AccountConfig, AccountKind, AppSettings, QuotaHistoryPoint, ServiceQuota,
    SlotConflict, MAX_BROWSER_SLOT,
};
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const PRUNE_INTERVAL_SECS: i64 = 86_400;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    last_history_prune_at: Arc<AtomicI64>,
    history_retention_days: Arc<AtomicU32>,
}

/// Allocates the smallest unused browser slot for a provider kind.
/// Google supports `0..=MAX_BROWSER_SLOT`; Grok web bridge supports only single session slot `0`.
pub fn next_free_browser_slot(kind: AccountKind, accounts: &[AccountConfig]) -> Option<u8> {
    match kind {
        AccountKind::Google => {
            let used: BTreeSet<u8> = accounts
                .iter()
                .filter(|a| a.kind == AccountKind::Google)
                .filter_map(|a| a.google_browser_slot)
                .collect();
            (0..=MAX_BROWSER_SLOT).find(|slot| !used.contains(slot))
        }
        AccountKind::Grok => {
            let slot_zero_used = accounts
                .iter()
                .any(|a| a.kind == AccountKind::Grok && a.google_browser_slot == Some(0));
            if slot_zero_used {
                None
            } else {
                Some(0)
            }
        }
        _ => None,
    }
}

/// Detects duplicate browser slot bindings within the same provider kind.
pub fn detect_slot_conflicts(accounts: &[AccountConfig]) -> Vec<SlotConflict> {
    let mut grouped: BTreeMap<(u8, u8), (AccountKind, u8, Vec<&AccountConfig>)> = BTreeMap::new();
    for acc in accounts {
        let kind_key = match acc.kind {
            AccountKind::Google => 0u8,
            AccountKind::Grok => 1u8,
            _ => continue,
        };
        if let Some(slot) = acc.google_browser_slot {
            grouped
                .entry((kind_key, slot))
                .or_insert_with(|| (acc.kind, slot, Vec::new()))
                .2
                .push(acc);
        }
    }
    grouped
        .into_values()
        .filter(|(_, _, list)| list.len() > 1)
        .map(|(kind, slot, mut list)| {
            list.sort_by_key(|a| (a.sort_order, a.id.as_str()));
            SlotConflict {
                kind,
                slot,
                account_ids: list.iter().map(|a| a.id.clone()).collect(),
                account_labels: list.iter().map(|a| a.label.clone()).collect(),
            }
        })
        .collect()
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
                custom_unit TEXT,
                config_version INTEGER NOT NULL DEFAULT 1,
                discovery_source TEXT,
                provider_subject TEXT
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

            CREATE INDEX IF NOT EXISTS idx_history_sampled_at
                ON quota_history(sampled_at);

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notification_state (
                dedup_key TEXT PRIMARY KEY,
                fired_at INTEGER NOT NULL,
                account_id TEXT
            );

            CREATE TABLE IF NOT EXISTS ignored_discovery_sources (
                source_key TEXT PRIMARY KEY,
                ignored_at INTEGER NOT NULL
            );
            ",
        )?;

        Self::migrate_accounts_columns(&conn)?;

        let last_prune: i64 = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'last_history_prune_at'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        let retention_days: u32 = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'main'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
            .map(|s| s.history_retention_days)
            .unwrap_or(30);

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            last_history_prune_at: Arc::new(AtomicI64::new(last_prune)),
            history_retention_days: Arc::new(AtomicU32::new(retention_days)),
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
            (
                "config_version",
                "ALTER TABLE accounts ADD COLUMN config_version INTEGER NOT NULL DEFAULT 1",
            ),
            (
                "discovery_source",
                "ALTER TABLE accounts ADD COLUMN discovery_source TEXT",
            ),
            (
                "provider_subject",
                "ALTER TABLE accounts ADD COLUMN provider_subject TEXT",
            ),
        ];

        for (col, sql) in migrations {
            if !existing.iter().any(|c| c == col) {
                conn.execute(sql, [])?;
            }
        }

        // Safely add `account_id` to pre-existing `notification_state` tables.
        let mut nstmt = conn.prepare("PRAGMA table_info(notification_state)")?;
        let n_existing: Vec<String> = nstmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        drop(nstmt);
        if !n_existing.iter().any(|c| c == "account_id") {
            conn.execute("ALTER TABLE notification_state ADD COLUMN account_id TEXT", [])?;
        }

        // One-time transactional legacy v0.5/v0.6 cleanup.
        // Never deletes valid snapshots by ID (`google-2`/`google-3`).
        let legacy_cleanup_done: bool = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'migrated_legacy_v06_cleanup_v1'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !legacy_cleanup_done {
            let already_v07: bool = conn
                .query_row(
                    "SELECT 1 FROM app_settings WHERE key = 'migrated_click_expand_v1'",
                    [],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            let tx = conn.unchecked_transaction()?;
            if !already_v07 {
                tx.execute_batch(
                    "
                    UPDATE accounts SET label = 'ChatGPT' WHERE id = 'openai-1' AND label IN ('ChatGPT Plus', 'ChatGPT 1');
                    UPDATE accounts SET label = 'Gemini' WHERE id = 'google-1' AND label IN ('Gemini Pro #1', 'Google 主账号', 'Gemini 1');
                    UPDATE accounts SET label = 'Gemini 2' WHERE id = 'google-2' AND label IN ('Gemini Pro #2', 'Google 备用账号');
                    UPDATE accounts SET label = 'Gemini 3' WHERE id = 'google-3' AND label IN ('Gemini Pro #3', 'Google 工作账号');
                    ",
                )?;
            }
            tx.execute_batch(
                "
                DELETE FROM quota_snapshots
                 WHERE service_id = 'antigravity'
                   AND account_id IN (SELECT id FROM accounts WHERE agy_profile_dir LIKE '%agy_profiles%');

                UPDATE accounts
                   SET agy_profile_dir = NULL, agy_mode = 'auto'
                 WHERE agy_profile_dir LIKE '%agy_profiles%';
                ",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO app_settings (key, value_json) VALUES ('migrated_legacy_v06_cleanup_v1', 'true')",
                [],
            )?;
            tx.commit()?;
        }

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

    fn list_accounts_inner(conn: &Connection) -> Result<Vec<AccountConfig>> {
        let mut stmt = conn.prepare(
            "SELECT id, kind, label, email, plan_label, enabled, sort_order,
                    google_browser_slot, agy_mode, agy_profile_dir,
                    enable_legacy_gemini_cli, region, custom_endpoint, custom_json_path, custom_unit,
                    config_version, discovery_source, provider_subject
             FROM accounts ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(1)?;
            let kind = serde_json::from_str(&format!("\"{kind_str}\""))
                .unwrap_or(crate::models::AccountKind::Custom);
            let agy_str: String = row.get(8)?;
            let agy_mode = serde_json::from_str(&format!("\"{agy_str}\"")).unwrap_or_default();
            let slot: Option<i64> = row.get(7)?;
            let version: i64 = row.get::<_, Option<i64>>(15)?.unwrap_or(1).max(1);
            Ok(AccountConfig {
                id: row.get(0)?,
                kind,
                label: row.get(2)?,
                email: row.get(3)?,
                plan_label: row.get(4)?,
                enabled: row.get::<_, i64>(5)? != 0,
                sort_order: row.get(6)?,
                google_browser_slot: slot.map(|s| s.clamp(0, MAX_BROWSER_SLOT as i64) as u8),
                agy_mode,
                agy_profile_dir: row.get(9)?,
                enable_legacy_gemini_cli: row.get::<_, i64>(10)? != 0,
                region: row.get(11)?,
                custom_endpoint: row.get(12)?,
                custom_json_path: row.get(13)?,
                custom_unit: row.get(14)?,
                config_version: version as u64,
                discovery_source: row.get(16)?,
                provider_subject: row.get(17)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountConfig>> {
        let conn = self.conn.lock().unwrap();
        Self::list_accounts_inner(&conn)
    }

    fn upsert_account_inner(conn: &Connection, acc: &AccountConfig) -> Result<()> {
        let kind_str = serde_json::to_string(&acc.kind)?.trim_matches('"').to_string();
        let agy_str = serde_json::to_string(&acc.agy_mode)?
            .trim_matches('"')
            .to_string();
        conn.execute(
            "INSERT INTO accounts (
                id, kind, label, email, plan_label, enabled, sort_order,
                google_browser_slot, agy_mode, agy_profile_dir,
                enable_legacy_gemini_cli, region, custom_endpoint, custom_json_path, custom_unit,
                config_version, discovery_source, provider_subject
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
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
               custom_unit=excluded.custom_unit,
               config_version=accounts.config_version + 1,
               discovery_source=COALESCE(excluded.discovery_source, accounts.discovery_source),
               provider_subject=COALESCE(excluded.provider_subject, accounts.provider_subject)",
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
                acc.config_version.max(1) as i64,
                acc.discovery_source,
                acc.provider_subject,
            ],
        )?;
        Ok(())
    }

    pub fn upsert_account(&self, acc: &AccountConfig) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        Self::upsert_account_inner(&conn, acc)
    }

    /// Inserts or updates an account with backend-enforced slot allocation and conflict policy.
    /// When creating a new Google/Grok account with `google_browser_slot == None`, allocates the
    /// smallest unused slot (or leaves `None` if exhausted / Grok slot 0 is already occupied).
    pub fn upsert_account_with_slot_policy(
        &self,
        acc: &mut AccountConfig,
        force_rebind_slot: bool,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        let all = Self::list_accounts_inner(&tx)?;
        let exists = all.iter().any(|a| a.id == acc.id);

        if !exists && acc.google_browser_slot.is_none() && matches!(acc.kind, AccountKind::Google | AccountKind::Grok) {
            acc.google_browser_slot = next_free_browser_slot(acc.kind, &all);
        }

        if let Some(slot) = acc.google_browser_slot {
            if acc.kind == AccountKind::Google && slot > MAX_BROWSER_SLOT {
                anyhow::bail!("Google 网页槽位超出支持范围（0–{MAX_BROWSER_SLOT}）");
            }
            if acc.kind == AccountKind::Grok && slot > 0 {
                anyhow::bail!("Grok 网页桥接当前仅支持单个浏览器会话（槽位 0）；多账号请配置独立 Token 或 ~/.grok/auth.json");
            }
            if matches!(acc.kind, AccountKind::Google | AccountKind::Grok) {
                let conflicts: Vec<&AccountConfig> = all
                    .iter()
                    .filter(|other| {
                        other.id != acc.id
                            && other.kind == acc.kind
                            && other.google_browser_slot == Some(slot)
                    })
                    .collect();
                if !conflicts.is_empty() {
                    if !force_rebind_slot {
                        let labels = conflicts
                            .iter()
                            .map(|c| c.label.as_str())
                            .collect::<Vec<_>>()
                            .join("、");
                        let slot_name = if acc.kind == AccountKind::Google {
                            format!("/u/{slot}")
                        } else {
                            format!("槽位 {slot}")
                        };
                        anyhow::bail!("SLOT_CONFLICT: 槽位 {slot_name} 已被「{labels}」占用，请确认换绑或选择其他槽位");
                    }
                    let web_service = if acc.kind == AccountKind::Google {
                        "gemini_web"
                    } else {
                        "grok_quota"
                    };
                    for other in conflicts {
                        tx.execute(
                            "UPDATE accounts SET google_browser_slot = NULL, config_version = config_version + 1 WHERE id = ?1",
                            params![other.id],
                        )?;
                        tx.execute(
                            "DELETE FROM quota_snapshots WHERE account_id = ?1 AND service_id = ?2",
                            params![other.id, web_service],
                        )?;
                    }
                }
            }
        }

        Self::upsert_account_inner(&tx, acc)?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_account_version(&self, id: &str) -> Option<u64> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT config_version FROM accounts WHERE id = ?1",
            params![id],
            |row| row.get::<_, i64>(0),
        )
        .ok()
        .map(|v| v.max(1) as u64)
    }

    pub fn bump_account_version(&self, id: &str) -> Result<Option<u64>> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE accounts SET config_version = config_version + 1 WHERE id = ?1",
            params![id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let ver: i64 = conn.query_row(
            "SELECT config_version FROM accounts WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        Ok(Some(ver.max(1) as u64))
    }

    pub fn clear_account_identity_metadata(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE accounts
                SET email = NULL,
                    plan_label = NULL,
                    provider_subject = NULL,
                    config_version = config_version + 1
              WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn update_account_metadata_if_version(
        &self,
        id: &str,
        expected_version: Option<u64>,
        email: Option<&str>,
        plan_label: Option<&str>,
        subject: Option<&str>,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        if let Some(expected) = expected_version {
            let current: Option<i64> = conn
                .query_row(
                    "SELECT config_version FROM accounts WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .ok();
            if current.map(|v| v.max(1) as u64) != Some(expected) {
                return Ok(false);
            }
        }
        if let Some(e) = email {
            conn.execute("UPDATE accounts SET email = ?1 WHERE id = ?2", params![e, id])?;
        }
        if let Some(p) = plan_label {
            conn.execute(
                "UPDATE accounts SET plan_label = ?1 WHERE id = ?2",
                params![p, id],
            )?;
        }
        if let Some(s) = subject {
            conn.execute(
                "UPDATE accounts SET provider_subject = ?1 WHERE id = ?2",
                params![s, id],
            )?;
        }
        Ok(true)
    }

    pub fn update_account_metadata(
        &self,
        id: &str,
        email: Option<&str>,
        plan_label: Option<&str>,
    ) -> Result<()> {
        let _ = self.update_account_metadata_if_version(id, None, email, plan_label, None)?;
        Ok(())
    }

    fn clear_account_notifications_inner(conn: &Connection, id: &str) -> Result<()> {
        let p_crit = format!("crit:{id}:%");
        let p_warn = format!("warn:{id}:%");
        let p_reset = format!("reset:{id}:%");
        let p_ncrit = format!("noreset_crit:{id}:%");
        let p_nwarn = format!("noreset_warn:{id}:%");
        conn.execute(
            "DELETE FROM notification_state
              WHERE account_id = ?1
                 OR dedup_key LIKE ?2
                 OR dedup_key LIKE ?3
                 OR dedup_key LIKE ?4
                 OR dedup_key LIKE ?5
                 OR dedup_key LIKE ?6",
            params![id, p_crit, p_warn, p_reset, p_ncrit, p_nwarn],
        )?;
        Ok(())
    }

    pub fn clear_account_notifications(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        Self::clear_account_notifications_inner(&conn, id)
    }

    pub fn delete_account_with_options(&self, id: &str, clear_history: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM quota_snapshots WHERE account_id = ?1", params![id])?;
        if clear_history {
            tx.execute("DELETE FROM quota_history WHERE account_id = ?1", params![id])?;
        }
        Self::clear_account_notifications_inner(&tx, id)?;
        tx.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_account(&self, id: &str) -> Result<()> {
        self.delete_account_with_options(id, true)
    }

    pub fn ignore_discovery_source(&self, key: &str, now: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO ignored_discovery_sources (source_key, ignored_at) VALUES (?1, ?2)
             ON CONFLICT(source_key) DO UPDATE SET ignored_at = excluded.ignored_at",
            params![key, now],
        )?;
        Ok(())
    }

    pub fn unignore_discovery_source(&self, key: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM ignored_discovery_sources WHERE source_key = ?1",
            params![key],
        )?;
        Ok(())
    }

    pub fn is_discovery_source_ignored(&self, key: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM ignored_discovery_sources WHERE source_key = ?1",
            params![key],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }

    pub fn list_ignored_discovery_sources(&self) -> HashSet<String> {
        let Ok(conn) = self.conn.lock() else {
            return HashSet::new();
        };
        let Ok(mut stmt) = conn.prepare("SELECT source_key FROM ignored_discovery_sources") else {
            return HashSet::new();
        };
        let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(r) => r,
            Err(_) => return HashSet::new(),
        };
        rows.filter_map(Result::ok).collect()
    }

    pub fn list_ignored_discovery_sources_sorted(&self) -> Vec<String> {
        let mut items: Vec<String> = self.list_ignored_discovery_sources().into_iter().collect();
        items.sort();
        items
    }

    pub fn set_history_retention_days(&self, days: u32) {
        self.history_retention_days.store(days, Ordering::Relaxed);
    }

    pub fn query_account_history(
        &self,
        account_id: &str,
        since_unix: i64,
        limit: usize,
    ) -> Result<Vec<QuotaHistoryPoint>> {
        let conn = self.conn.lock().unwrap();
        let cap = limit.clamp(1, 5000) as i64;
        let mut stmt = conn.prepare(
            "SELECT service_id, window_id, remaining_percent, resets_at, sampled_at
               FROM quota_history
              WHERE account_id = ?1 AND sampled_at >= ?2
              ORDER BY sampled_at ASC
              LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![account_id, since_unix, cap], |row| {
            Ok(QuotaHistoryPoint {
                service_id: row.get(0)?,
                window_id: row.get(1)?,
                remaining_percent: row.get(2)?,
                resets_at: row.get(3)?,
                sampled_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn clear_all_history(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let removed = conn.execute("DELETE FROM quota_history", [])?;
        Ok(removed)
    }

    /// Saves a snapshot and appends deduplicated history rows in a single short transaction.
    /// If `expected_version` is supplied and the account was deleted or modified concurrently,
    /// returns `Ok(false)` without writing anything.
    pub fn save_snapshot_if_version(
        &self,
        account_id: &str,
        expected_version: Option<u64>,
        sq: &ServiceQuota,
    ) -> Result<bool> {
        let json = serde_json::to_string(sq)?;
        let saved = {
            let conn = self.conn.lock().unwrap();
            let tx = conn.unchecked_transaction()?;
            if let Some(expected) = expected_version {
                let current: Option<i64> = tx
                    .query_row(
                        "SELECT config_version FROM accounts WHERE id = ?1",
                        params![account_id],
                        |row| row.get(0),
                    )
                    .ok();
                if current.map(|v| v.max(1) as u64) != Some(expected) {
                    return Ok(false);
                }
            }
            tx.execute(
                "INSERT INTO quota_snapshots (account_id, service_id, payload_json, fetched_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(account_id, service_id) DO UPDATE SET
                   payload_json=excluded.payload_json,
                   fetched_at=excluded.fetched_at",
                params![account_id, sq.service_id, json, sq.fetched_at],
            )?;
            if self.history_retention_days.load(Ordering::Relaxed) > 0 {
                let mut hist_stmt = tx.prepare_cached(
                    "INSERT INTO quota_history (account_id, service_id, window_id, remaining_percent, resets_at, sampled_at)
                     SELECT ?1, ?2, ?3, ?4, ?5, ?6
                      WHERE NOT EXISTS (
                        SELECT 1 FROM quota_history
                         WHERE account_id = ?1
                           AND service_id = ?2
                           AND window_id = ?3
                           AND sampled_at = ?6
                      )",
                )?;
                for w in &sq.windows {
                    hist_stmt.execute(params![
                        account_id,
                        sq.service_id,
                        w.id,
                        w.remaining_percent,
                        w.resets_at,
                        sq.fetched_at
                    ])?;
                }
            }
            tx.commit()?;
            true
        };
        if saved {
            self.prune_old_data_if_due(now_unix());
        }
        Ok(saved)
    }

    pub fn save_snapshot(&self, account_id: &str, sq: &ServiceQuota) -> Result<()> {
        let _ = self.save_snapshot_if_version(account_id, None, sq)?;
        Ok(())
    }

    /// Runs retention cleanup at most once per day (`PRUNE_INTERVAL_SECS`) based on current time.
    /// Keeps active `noreset_*` notification latch keys so alerts are not reset prematurely.
    pub fn prune_old_data_if_due(&self, now: i64) -> bool {
        let last = self.last_history_prune_at.load(Ordering::Relaxed);
        if last > 0 && now.saturating_sub(last) < PRUNE_INTERVAL_SECS {
            return false;
        }
        if self
            .last_history_prune_at
            .compare_exchange(last, now, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        let retention_days = self.history_retention_days.load(Ordering::Relaxed);
        let cutoff = if retention_days == 0 {
            now
        } else {
            now.saturating_sub((retention_days as i64) * 86_400)
        };
        let _ = conn.execute(
            "DELETE FROM quota_history WHERE sampled_at < ?1",
            params![cutoff],
        );
        let notif_cutoff = now.saturating_sub(30 * 86_400);
        let _ = conn.execute(
            "DELETE FROM notification_state
              WHERE fired_at < ?1
                AND dedup_key NOT LIKE 'noreset_%'",
            params![notif_cutoff],
        );
        let _ = conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('last_history_prune_at', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![now.to_string()],
        );
        true
    }

    pub fn remove_snapshot(&self, account_id: &str, service_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM quota_snapshots WHERE account_id = ?1 AND service_id = ?2",
            params![account_id, service_id],
        )?;
        Ok(())
    }

    pub fn remove_all_snapshots_for_account(&self, account_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM quota_snapshots WHERE account_id = ?1",
            params![account_id],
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
            Ok(raw) => {
                let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
                settings.sanitize_thresholds();
                settings
            }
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
        self.history_retention_days
            .store(settings.history_retention_days, Ordering::Relaxed);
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

    pub fn try_mark_notification_fired_for_account(
        &self,
        dedup_key: &str,
        account_id: Option<&str>,
        now: i64,
    ) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        let rows = conn.execute(
            "INSERT OR IGNORE INTO notification_state (dedup_key, fired_at, account_id) VALUES (?1, ?2, ?3)",
            params![dedup_key, now, account_id],
        );
        matches!(rows, Ok(1))
    }

    pub fn try_mark_notification_fired(&self, dedup_key: &str, now: i64) -> bool {
        self.try_mark_notification_fired_for_account(dedup_key, None, now)
    }

    pub fn has_notification_key(&self, dedup_key: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM notification_state WHERE dedup_key = ?1",
            params![dedup_key],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }

    pub fn clear_notification_key(&self, dedup_key: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "DELETE FROM notification_state WHERE dedup_key = ?1",
                params![dedup_key],
            );
        }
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
                config_version: 1,
                discovery_source: None,
                provider_subject: None,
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
            error_kind: None,
            retry_after_secs: None,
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
                config_version: 1,
                discovery_source: None,
                provider_subject: None,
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
                error_kind: None,
                retry_after_secs: None,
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

    fn mk_test_account(
        id: &str,
        kind: AccountKind,
        label: &str,
        sort: i32,
        slot: Option<u8>,
    ) -> AccountConfig {
        AccountConfig {
            id: id.into(),
            kind,
            label: label.into(),
            email: Some(format!("{id}@example.com")),
            plan_label: None,
            enabled: true,
            sort_order: sort,
            google_browser_slot: slot,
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
        }
    }

    fn mk_test_sq(service_id: &str, fetched_at: i64, remaining: f64) -> ServiceQuota {
        ServiceQuota {
            service_id: service_id.into(),
            display_name: service_id.into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::LocalCli,
            status_reason: None,
            windows: vec![QuotaWindow {
                id: "w5".into(),
                label: "5h".into(),
                remaining_percent: remaining,
                used_percent: 100.0 - remaining,
                window_seconds: Some(18_000),
                resets_at: Some(fetched_at + 3600),
                is_shared: false,
            }],
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at,
            error_kind: None,
            retry_after_secs: None,
        }
    }

    #[test]
    fn preserves_secondary_google_snapshots_and_migrates_once() {
        let path = std::env::temp_dir().join(format!("qg_mig_once_{}.db", uuid::Uuid::new_v4()));
        {
            let db = Database::open(&path).unwrap();
            for (i, id) in ["google-1", "google-2", "google-3"].into_iter().enumerate() {
                db.upsert_account(&mk_test_account(
                    id,
                    AccountKind::Google,
                    id,
                    i as i32,
                    Some(i as u8),
                ))
                .unwrap();
                db.save_snapshot(id, &mk_test_sq("antigravity", 1000, 75.0))
                    .unwrap();
            }
            // Add a legacy agy_profiles row and clear migration flag to simulate upgrade.
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO accounts (id, kind, label, agy_profile_dir, sort_order) VALUES ('legacy-agy','google','Legacy','C:\\agy_profiles\\x',9)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO quota_snapshots (account_id, service_id, payload_json, fetched_at) VALUES ('legacy-agy','antigravity','{}',1000)",
                [],
            )
            .unwrap();
            conn.execute(
                "DELETE FROM app_settings WHERE key = 'migrated_legacy_v06_cleanup_v1'",
                [],
            )
            .unwrap();
        }

        // Reopen triggers one-time migration: google-1/2/3 keep snapshots; legacy-agy is cleaned.
        let db = Database::open(&path).unwrap();
        for id in ["google-1", "google-2", "google-3"] {
            assert_eq!(db.load_snapshots_for_account(id).unwrap().len(), 1);
        }
        assert_eq!(db.load_snapshots_for_account("legacy-agy").unwrap().len(), 0);

        // Second reopen does NOT drop any newly saved snapshot even if agy_profile_dir was set again.
        db.save_snapshot("legacy-agy", &mk_test_sq("antigravity", 2000, 50.0))
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE accounts SET agy_profile_dir = 'C:\\agy_profiles\\y' WHERE id = 'legacy-agy'",
                [],
            )
            .unwrap();
        }
        drop(db);

        let db2 = Database::open(&path).unwrap();
        assert_eq!(db2.load_snapshots_for_account("legacy-agy").unwrap().len(), 1);
        for id in ["google-1", "google-2", "google-3"] {
            assert_eq!(db2.load_snapshots_for_account(id).unwrap().len(), 1);
        }
        drop(db2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn allocates_smallest_free_slot_detects_conflicts_and_rebinds_safely() {
        let path = std::env::temp_dir().join(format!("qg_slots_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();

        let mut g0 = mk_test_account("g0", AccountKind::Google, "Gemini", 0, None);
        let mut g1 = mk_test_account("g1", AccountKind::Google, "Gemini 2", 1, None);
        let mut g2 = mk_test_account("g2", AccountKind::Google, "Gemini 3", 2, None);
        db.upsert_account_with_slot_policy(&mut g0, false).unwrap();
        db.upsert_account_with_slot_policy(&mut g1, false).unwrap();
        db.upsert_account_with_slot_policy(&mut g2, false).unwrap();
        assert_eq!(
            (g0.google_browser_slot, g1.google_browser_slot, g2.google_browser_slot),
            (Some(0), Some(1), Some(2))
        );

        // Delete middle slot 1 -> next allocation must fill slot 1, NOT duplicate slot 2.
        db.delete_account("g1").unwrap();
        let mut g3 = mk_test_account("g3", AccountKind::Google, "Gemini 4", 3, None);
        db.upsert_account_with_slot_policy(&mut g3, false).unwrap();
        assert_eq!(g3.google_browser_slot, Some(1));

        // Selecting an occupied slot without force fails with SLOT_CONFLICT.
        let mut conflict_edit = g3.clone();
        conflict_edit.google_browser_slot = Some(0);
        let err = db
            .upsert_account_with_slot_policy(&mut conflict_edit, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("SLOT_CONFLICT"));
        assert!(err.contains("Gemini"));

        // Force rebind clears g0's slot and preserves g0's label.
        db.upsert_account_with_slot_policy(&mut conflict_edit, true)
            .unwrap();
        let list = db.list_accounts().unwrap();
        let updated_g0 = list.iter().find(|a| a.id == "g0").unwrap();
        let updated_g3 = list.iter().find(|a| a.id == "g3").unwrap();
        assert_eq!(updated_g0.label, "Gemini");
        assert_eq!(updated_g0.google_browser_slot, None);
        assert_eq!(updated_g3.google_browser_slot, Some(0));

        // Grok allows only slot 0 for web bridge; 2nd Grok account gets None.
        let mut gr1 = mk_test_account("gr1", AccountKind::Grok, "Grok", 4, None);
        let mut gr2 = mk_test_account("gr2", AccountKind::Grok, "Grok 2", 5, None);
        db.upsert_account_with_slot_policy(&mut gr1, false).unwrap();
        db.upsert_account_with_slot_policy(&mut gr2, false).unwrap();
        assert_eq!(gr1.google_browser_slot, Some(0));
        assert_eq!(gr2.google_browser_slot, None);
        let mut bad_grok = gr2.clone();
        bad_grok.google_browser_slot = Some(1);
        assert!(db.upsert_account_with_slot_policy(&mut bad_grok, false).is_err());

        // Raw pre-existing conflict detection keeps labels intact.
        db.upsert_account(&mk_test_account("dup-a", AccountKind::Google, "Label A", 6, Some(7)))
            .unwrap();
        db.upsert_account(&mk_test_account("dup-b", AccountKind::Google, "Label B", 7, Some(7)))
            .unwrap();
        let conflicts = detect_slot_conflicts(&db.list_accounts().unwrap());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].slot, 7);
        assert_eq!(conflicts[0].account_labels, vec!["Label A", "Label B"]);

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn delete_cascades_history_notifications_and_version_guards_block_stale_writes() {
        let path = std::env::temp_dir().join(format!("qg_del_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();

        let acc = mk_test_account("acc-1", AccountKind::Google, "Gemini", 0, Some(0));
        db.upsert_account(&acc).unwrap();
        let v1 = db.get_account_version("acc-1").unwrap();
        assert!(db
            .save_snapshot_if_version("acc-1", Some(v1), &mk_test_sq("antigravity", 1000, 40.0))
            .unwrap());
        // Bumping version rejects stale snapshot and stale metadata writes.
        let v2 = db.bump_account_version("acc-1").unwrap().unwrap();
        assert!(v2 > v1);
        assert!(!db
            .save_snapshot_if_version("acc-1", Some(v1), &mk_test_sq("antigravity", 2000, 10.0))
            .unwrap());
        assert!(!db
            .update_account_metadata_if_version("acc-1", Some(v1), Some("stale@x.com"), None, None)
            .unwrap());

        assert!(db.try_mark_notification_fired_for_account("warn:acc-1:antigravity:w5:999", Some("acc-1"), 1000));
        assert!(db.try_mark_notification_fired("crit:acc-1:antigravity:w5:888", 1000));
        assert!(db.try_mark_notification_fired_for_account("warn:acc-2:antigravity:w5:999", Some("acc-2"), 1000));

        db.delete_account_with_options("acc-1", true).unwrap();
        let conn = db.conn.lock().unwrap();
        let snap_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM quota_snapshots WHERE account_id='acc-1'", [], |r| r.get(0))
            .unwrap();
        let hist_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM quota_history WHERE account_id='acc-1'", [], |r| r.get(0))
            .unwrap();
        let notif_cnt_1: i64 = conn
            .query_row("SELECT COUNT(*) FROM notification_state WHERE dedup_key LIKE '%acc-1%'", [], |r| r.get(0))
            .unwrap();
        let notif_cnt_2: i64 = conn
            .query_row("SELECT COUNT(*) FROM notification_state WHERE dedup_key LIKE '%acc-2%'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(snap_cnt, 0);
        assert_eq!(hist_cnt, 0);
        assert_eq!(notif_cnt_1, 0);
        assert_eq!(notif_cnt_2, 1);

        drop(conn);
        db.ignore_discovery_source("bridge:gemini_u0", 5000).unwrap();
        assert!(db.is_discovery_source_ignored("bridge:gemini_u0"));
        db.unignore_discovery_source("bridge:gemini_u0").unwrap();
        assert!(!db.is_discovery_source_ignored("bridge:gemini_u0"));

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn history_uses_sampled_at_index_dedups_and_prunes_once_per_day() {
        let path = std::env::temp_dir().join(format!("qg_hist_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();
        db.upsert_account(&mk_test_account("h1", AccountKind::OpenAi, "ChatGPT", 0, None))
            .unwrap();

        let sq = mk_test_sq("openai_shared", 5000, 80.0);
        db.save_snapshot("h1", &sq).unwrap();
        db.save_snapshot("h1", &sq).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM quota_history WHERE account_id='h1'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 1);
            let plan: String = conn
                .query_row(
                    "EXPLAIN QUERY PLAN DELETE FROM quota_history WHERE sampled_at < 10",
                    [],
                    |r| r.get(3),
                )
                .unwrap();
            assert!(
                plan.contains("idx_history_sampled_at"),
                "expected idx_history_sampled_at in query plan, got: {plan}"
            );
            // Insert an old row (older than 30d) and verify daily throttle.
            conn.execute(
                "INSERT INTO quota_history (account_id, service_id, window_id, remaining_percent, sampled_at) VALUES ('h1','openai_shared','w5',10.0,100)",
                [],
            )
            .unwrap();
        }
        // Within 1 day of previous prune -> skipped.
        let last = db.last_history_prune_at.load(Ordering::Relaxed);
        assert!(!db.prune_old_data_if_due(last + 60));
        // After 1 day -> executes and removes old row while preserving active noreset_* latch.
        assert!(db.try_mark_notification_fired_for_account("noreset_warn:h1:openai_shared:w5", Some("h1"), 100));
        assert!(db.prune_old_data_if_due(last + PRUNE_INTERVAL_SECS + 10));
        assert!(db.has_notification_key("noreset_warn:h1:openai_shared:w5"));
        let remaining_hist: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM quota_history WHERE sampled_at = 100", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining_hist, 0);

        drop(db);
        let _ = std::fs::remove_file(&path);
    }
}
