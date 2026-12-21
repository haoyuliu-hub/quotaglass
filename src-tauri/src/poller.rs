use crate::models::{
    assess_account_risk, now_unix, AccountConfig, AccountKind, AccountState, AgyMode, AppSettings,
    ErrorKind, QuotaStatus, ServiceQuota,
};
use crate::providers::{
    api_balance, build_http_client, claude, coding_plans, copilot, gemini_web_bridge,
    google_agy_cli, google_cloudcode, grok, muse, openai_codex,
};
use crate::secrets;
use crate::storage::db::Database;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{watch, Mutex as AsyncMutex, Semaphore};
use tokio::task::JoinSet;

/// Outcome published via `tokio::sync::watch` so waiting callers never miss completion notifications.
#[derive(Clone)]
pub enum InFlightOutcome {
    Completed(Option<AccountState>),
    Aborted,
}

struct InFlightEntry {
    config_version: u64,
    seq: u64,
    tx: watch::Sender<Option<InFlightOutcome>>,
}

pub enum FlightTicket {
    Leader(LeaderGuard, u64),
    Follower(watch::Receiver<Option<InFlightOutcome>>, u64),
}

pub struct LeaderGuard {
    coordinator: Arc<RefreshCoordinator>,
    account_id: String,
    seq: u64,
    tx: watch::Sender<Option<InFlightOutcome>>,
    finished: bool,
}

impl LeaderGuard {
    pub fn finish(mut self, outcome: InFlightOutcome) {
        self.finished = true;
        // Remove from map BEFORE publishing result so immediate retries start a clean flight.
        if let Ok(mut map) = self.coordinator.in_flight.lock() {
            if map.get(&self.account_id).is_some_and(|e| e.seq == self.seq) {
                map.remove(&self.account_id);
            }
        }
        let _ = self.tx.send(Some(outcome));
    }
}

impl Drop for LeaderGuard {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        if let Ok(mut map) = self.coordinator.in_flight.lock() {
            if map.get(&self.account_id).is_some_and(|e| e.seq == self.seq) {
                map.remove(&self.account_id);
            }
        }
        if self.tx.borrow().is_none() {
            let _ = self.tx.send(Some(InFlightOutcome::Aborted));
        }
    }
}

/// Coordinates concurrent refresh runs across global and single-account triggers:
/// - Shares in-flight work per `(account_id, config_version)` via `watch` (zero lost wakeups).
/// - Assigns monotonic sequence numbers so stale results never overwrite newer readings.
/// - Acquires per-kind semaphore BEFORE pool semaphore (CLI max 2, net max 4) to prevent starvation.
pub struct RefreshCoordinator {
    cli_sem: Arc<Semaphore>,
    net_sem: Arc<Semaphore>,
    per_kind_limit: usize,
    kind_sems: AsyncMutex<HashMap<String, Arc<Semaphore>>>,
    in_flight: StdMutex<HashMap<String, Arc<InFlightEntry>>>,
    next_seq: AtomicU64,
}

impl Default for RefreshCoordinator {
    fn default() -> Self {
        Self::new(2, 4, 2)
    }
}

impl RefreshCoordinator {
    pub fn new(cli_limit: usize, net_limit: usize, per_kind_limit: usize) -> Self {
        Self {
            cli_sem: Arc::new(Semaphore::new(cli_limit.max(1))),
            net_sem: Arc::new(Semaphore::new(net_limit.max(1))),
            per_kind_limit: per_kind_limit.max(1),
            kind_sems: AsyncMutex::new(HashMap::new()),
            in_flight: StdMutex::new(HashMap::new()),
            next_seq: AtomicU64::new(1),
        }
    }

    pub fn begin_or_subscribe(
        self: &Arc<Self>,
        account_id: &str,
        config_version: u64,
    ) -> FlightTicket {
        let mut map = self.in_flight.lock().unwrap();
        if let Some(existing) = map.get(account_id) {
            if existing.config_version == config_version {
                return FlightTicket::Follower(existing.tx.subscribe(), existing.seq);
            }
        }
        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let (tx, _rx) = watch::channel(None);
        let entry = Arc::new(InFlightEntry {
            config_version,
            seq,
            tx: tx.clone(),
        });
        map.insert(account_id.to_string(), entry);
        FlightTicket::Leader(
            LeaderGuard {
                coordinator: self.clone(),
                account_id: account_id.to_string(),
                seq,
                tx,
                finished: false,
            },
            seq,
        )
    }

    pub async fn execute_shared<F, Fut>(
        self: &Arc<Self>,
        account_id: &str,
        config_version: u64,
        kind: AccountKind,
        uses_cli: bool,
        work: F,
    ) -> (u64, InFlightOutcome, bool)
    where
        F: FnOnce(u64) -> Fut,
        Fut: std::future::Future<Output = Option<AccountState>>,
    {
        match self.begin_or_subscribe(account_id, config_version) {
            FlightTicket::Follower(mut rx, seq) => {
                let res = rx.wait_for(|v| v.is_some()).await;
                let outcome = res
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or(InFlightOutcome::Aborted);
                (seq, outcome, false)
            }
            FlightTicket::Leader(guard, seq) => {
                // Acquire per-kind semaphore FIRST so slow accounts of one provider cannot starve others.
                let kind_sem = self.kind_semaphore(kind).await;
                let Ok(_kind_permit) = kind_sem.acquire_owned().await else {
                    guard.finish(InFlightOutcome::Aborted);
                    return (seq, InFlightOutcome::Aborted, true);
                };
                let pool_sem = if uses_cli {
                    self.cli_sem.clone()
                } else {
                    self.net_sem.clone()
                };
                let Ok(_pool_permit) = pool_sem.acquire_owned().await else {
                    guard.finish(InFlightOutcome::Aborted);
                    return (seq, InFlightOutcome::Aborted, true);
                };
                let state = work(seq).await;
                let outcome = InFlightOutcome::Completed(state);
                guard.finish(outcome.clone());
                (seq, outcome, true)
            }
        }
    }

    pub async fn kind_semaphore(&self, kind: AccountKind) -> Arc<Semaphore> {
        let key = format!("{kind:?}");
        let limit = self.per_kind_limit;
        let mut map = self.kind_sems.lock().await;
        map.entry(key)
            .or_insert_with(|| Arc::new(Semaphore::new(limit)))
            .clone()
    }
}

/// Guards interactive login flows so late-finishing or cancelled logins can never overwrite
/// newer logins or resurrect deleted/unbound accounts.
#[derive(Default)]
pub struct LoginOpCoordinator {
    next_op_id: AtomicU64,
    active: StdMutex<HashMap<String, (u64, u64)>>,
}

impl LoginOpCoordinator {
    pub fn start_op(&self, account_id: &str, expected_version: u64) -> u64 {
        let op_id = self.next_op_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.active
            .lock()
            .unwrap()
            .insert(account_id.to_string(), (op_id, expected_version));
        op_id
    }

    pub fn invalidate(&self, account_id: &str) {
        self.active.lock().unwrap().remove(account_id);
    }

    pub fn try_commit<F, R>(
        &self,
        account_id: &str,
        op_id: u64,
        current_version: impl FnOnce() -> Option<u64>,
        commit_fn: F,
    ) -> Result<R, String>
    where
        F: FnOnce() -> Result<R, String>,
    {
        let mut map = self.active.lock().unwrap();
        let Some(&(active_op, expected_ver)) = map.get(account_id) else {
            return Err("登录操作已取消或账号已变更，已丢弃过期授权结果".into());
        };
        if active_op != op_id {
            return Err("已有更新的登录操作正在进行或完成，已丢弃过期授权结果".into());
        }
        if current_version() != Some(expected_ver) {
            map.remove(account_id);
            return Err("账号在登录期间已被删除或修改，已丢弃过期授权结果".into());
        }
        let res = commit_fn();
        map.remove(account_id);
        res
    }
}

/// Classifies non-live service states into structured `ErrorKind` values for truthful diagnostics.
pub fn classify_service_error(status: QuotaStatus, reason: Option<&str>) -> Option<ErrorKind> {
    if matches!(status, QuotaStatus::Live | QuotaStatus::Cached) {
        return None;
    }
    let raw = reason.unwrap_or("").trim();
    let low = raw.to_ascii_lowercase();
    if low.contains("不一致") || low.contains("mismatch") {
        return Some(ErrorKind::IdentityMismatch);
    }
    if low.contains("401")
        || low.contains("403")
        || low.contains("unauthorized")
        || low.contains("invalid_grant")
        || low.contains("已失效")
        || low.contains("已过期")
        || low.contains("not signed in")
        || low.contains("未登录")
    {
        return Some(ErrorKind::AuthExpired);
    }
    if low.contains("429") || low.contains("rate limit") || low.contains("too many requests") || low.contains("限流") {
        return Some(ErrorKind::RateLimited);
    }
    if low.contains("timeout") || low.contains("timed out") || low.contains("超时") {
        return Some(ErrorKind::Timeout);
    }
    if low.contains("browser bridge")
        || low.contains("槽位")
        || low.contains("扩展")
        || low.contains("gemini.google.com")
        || low.contains("grok.com")
    {
        return Some(ErrorKind::BridgeDisconnected);
    }
    if low.contains("parse")
        || low.contains("json")
        || low.contains("缺少")
        || low.contains("invalid")
        || low.contains("解析")
        || low.contains("格式")
    {
        return Some(ErrorKind::SchemaChanged);
    }
    if low.contains("dns")
        || low.contains("connect")
        || low.contains("connection")
        || low.contains("network")
        || low.contains("error sending request")
        || low.contains("离线")
        || low.contains("网络")
    {
        return Some(ErrorKind::NetworkOffline);
    }
    match status {
        QuotaStatus::AuthRequired => Some(ErrorKind::ConfigRequired),
        QuotaStatus::Error => Some(ErrorKind::Unknown),
        _ => None,
    }
}

fn cached_fallback_reason(err_kind: Option<ErrorKind>, detail: Option<&str>) -> String {
    let inner = detail.unwrap_or("暂无法连接");
    match err_kind {
        Some(ErrorKind::NetworkOffline) => format!("网络不可用，显示缓存（{inner}）"),
        Some(ErrorKind::Timeout) => format!("单服务超时，保留上次缓存（{inner}）"),
        Some(ErrorKind::RateLimited) => format!("服务限流，保留上次缓存（{inner}）"),
        Some(ErrorKind::AuthExpired) => format!("登录失效，保留上次缓存（{inner}）"),
        Some(ErrorKind::SchemaChanged) => format!("暂时无法识别读数，保留上次记录（{inner}）"),
        _ => format!("暂未更新，保留上次缓存（{inner}）"),
    }
}

pub enum StreamingOutcome {
    Fresh(AccountState),
    SkippedOrStale,
    Panicked,
}

fn uses_cli_pool(account: &AccountConfig) -> bool {
    match account.kind {
        AccountKind::Google => {
            matches!(account.agy_mode, AgyMode::LocalCli | AgyMode::Auto)
                && !secrets::has_google_secret(&account.id)
        }
        AccountKind::Muse => true,
        AccountKind::Grok => !secrets::has_api_key_secret("grok", &account.id),
        _ => false,
    }
}

fn extract_balance_display(services: &[ServiceQuota]) -> Option<String> {
    services.iter().find_map(|s| {
        if !matches!(s.status, QuotaStatus::Live | QuotaStatus::Cached) {
            return None;
        }
        s.credits
            .as_ref()
            .and_then(|c| c.balance_display.clone())
    })
}

/// Resolves the single Google account that owns the currently active global `agy.exe` session.
/// Uses email matching first so switching accounts inside Antigravity never overwrites the wrong account.
pub fn resolve_agy_owner_google_id(
    accounts: &[AccountConfig],
    active_agy_email: Option<&str>,
) -> Option<String> {
    let mut googles: Vec<&AccountConfig> = accounts
        .iter()
        .filter(|a| a.enabled && a.kind == AccountKind::Google)
        .collect();
    googles.sort_by_key(|a| (a.sort_order, a.id.as_str()));

    if let Some(active_em) = active_agy_email
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())
    {
        if let Some(matched) = googles.iter().find(|a| {
            a.email
                .as_deref()
                .map(|e| e.trim().eq_ignore_ascii_case(active_em))
                .unwrap_or(false)
        }) {
            return Some(matched.id.clone());
        }
        // No account carries this email yet: attribute to the first unattributed non-OAuth-only account.
        return googles
            .iter()
            .find(|a| a.email.is_none() && a.agy_mode != AgyMode::OAuthCloudCode)
            .map(|a| a.id.clone());
    }

    googles
        .iter()
        .find(|a| a.agy_mode == AgyMode::LocalCli)
        .or_else(|| googles.iter().find(|a| a.agy_mode == AgyMode::Auto))
        .map(|a| a.id.clone())
}

pub fn find_primary_agy_google_id(accounts: &[AccountConfig]) -> Option<String> {
    let active_email = google_agy_cli::discover_agy_display_email();
    let eligible: Vec<AccountConfig> = accounts
        .iter()
        .filter(|a| a.kind != AccountKind::Google || !secrets::has_agy_profile_secret(&a.id))
        .cloned()
        .collect();
    resolve_agy_owner_google_id(&eligible, active_email.as_deref())
}

pub fn find_primary_grok_cli_id(accounts: &[AccountConfig]) -> Option<String> {
    let mut groks: Vec<&AccountConfig> = accounts
        .iter()
        .filter(|a| a.enabled && a.kind == AccountKind::Grok && !secrets::has_api_key_secret("grok", &a.id))
        .collect();
    groks.sort_by_key(|a| (a.sort_order, a.id.as_str()));
    groks
        .iter()
        .find(|a| a.google_browser_slot == Some(0))
        .or_else(|| groks.first())
        .map(|a| a.id.clone())
}

/// Checks identity agreement between the developer pool email (OAuth / agy / saved config)
/// and a Browser Bridge slot email, returning `Some(reason)` when they conflict.
pub fn resolve_gemini_web_identity_conflict(
    established_email: Option<&str>,
    web_email: Option<&str>,
    slot: u8,
) -> Option<String> {
    let est = established_email
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())?;
    let web = web_email
        .map(str::trim)
        .filter(|s| s.contains('@') && !s.is_empty())?;
    if est.eq_ignore_ascii_case(web) {
        None
    } else {
        Some(format!(
            "网页槽位 /u/{slot} 当前登录账号（{web}）与当前账号（{est}）不一致，已隔离网页额度；请在设置中核对槽位"
        ))
    }
}

pub async fn fetch_single_account(
    client: &reqwest::Client,
    db: &Database,
    settings: &AppSettings,
    account: &AccountConfig,
    allow_local_agy: bool,
) -> AccountState {
    fetch_single_account_checked(client, db, settings, account, allow_local_agy, true, None, 0)
        .await
        .unwrap_or_else(|| AccountState {
            config: account.clone(),
            connected: false,
            last_updated: None,
            lowest_remaining: None,
            active_lowest_remaining: None,
            has_past_reset: false,
            scoped_model_exhausted: false,
            last_applied_seq: 0,
            balance_display: None,
            services: Vec::new(),
            error_message: None,
        })
}

/// Fetches a single account and persists metadata/snapshots strictly guarded by `expected_version`.
/// Returns `None` if the account was deleted or modified while the request was in flight.
pub async fn fetch_single_account_checked(
    client: &reqwest::Client,
    db: &Database,
    settings: &AppSettings,
    account: &AccountConfig,
    allow_local_agy: bool,
    allow_local_grok_cli: bool,
    expected_version: Option<u64>,
    fetch_seq: u64,
) -> Option<AccountState> {
    let ver = expected_version.unwrap_or(account.config_version);
    let cached_services = db.load_snapshots_for_account(&account.id).unwrap_or_default();

    let (mut services, discovered_plan, discovered_email, discovered_subject, connected, err_msg) =
        match account.kind {
            AccountKind::OpenAi => {
                let (s, p, e, c, er) = openai_codex::fetch_openai_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Google => {
                fetch_google_account(
                    client,
                    db,
                    settings,
                    account,
                    allow_local_agy,
                    ver,
                    &cached_services,
                )
                .await
            }
            AccountKind::Claude => {
                let (s, p, e, c, er) = claude::fetch_claude_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Grok => {
                let (s, p, e, c, er) =
                    grok::fetch_grok_account_with_options(client, account, allow_local_grok_cli)
                        .await;
                (s, p, e, None, c, er)
            }
            AccountKind::Muse => {
                let (s, p, e, c, er) = muse::fetch_muse_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Manus => {
                let (s, p, e, c, er) = api_balance::fetch_manus_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Copilot => {
                let (s, p, e, c, er) = copilot::fetch_copilot_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Cursor | AccountKind::Zhipu | AccountKind::MiniMax => {
                let (s, p, e, c, er) = coding_plans::fetch_coding_plan_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::Moonshot if account.region.as_deref() == Some("kimi_code") => {
                let (s, p, e, c, er) = coding_plans::fetch_kimi_code_account(client, account).await;
                (s, p, e, None, c, er)
            }
            AccountKind::DeepSeek
            | AccountKind::OpenRouter
            | AccountKind::Moonshot
            | AccountKind::SiliconFlow
            | AccountKind::OneApi
            | AccountKind::OpenAiApi
            | AccountKind::AnthropicApi
            | AccountKind::Mistral
            | AccountKind::Perplexity
            | AccountKind::Together
            | AccountKind::Poe
            | AccountKind::XaiApi
            | AccountKind::ElevenLabs
            | AccountKind::Custom => {
                let (s, p, e, c, er) = api_balance::fetch_balance_account(client, account).await;
                (s, p, e, None, c, er)
            }
        };

    // Abort all write-backs if the account was deleted or modified while fetching.
    if db.get_account_version(&account.id) != Some(ver) {
        return None;
    }

    // Drop legacy obsolete service caches if present from v0.1.
    let _ = db.remove_snapshot(&account.id, "chatgpt_web_chat");
    if account.kind == AccountKind::Google && !account.enable_legacy_gemini_cli {
        let _ = db.remove_snapshot(&account.id, "gemini_cli");
    }

    if discovered_email.is_some() || discovered_plan.is_some() || discovered_subject.is_some() {
        let ok = db
            .update_account_metadata_if_version(
                &account.id,
                Some(ver),
                discovered_email.as_deref(),
                discovered_plan.as_deref(),
                discovered_subject.as_deref(),
            )
            .unwrap_or(false);
        if !ok {
            return None;
        }
    }

    for svc in &mut services {
        if svc.status == QuotaStatus::Live {
            svc.error_kind = None;
            if matches!(db.save_snapshot_if_version(&account.id, Some(ver), svc), Ok(false)) {
                return None;
            }
        } else if svc.status == QuotaStatus::Error {
            let err_kind = classify_service_error(svc.status, svc.status_reason.as_deref());
            svc.error_kind = err_kind;
            if let Some(prev) = cached_services
                .iter()
                .find(|c| c.service_id == svc.service_id && (!c.windows.is_empty() || c.credits.is_some()))
            {
                let mut cached = prev.clone();
                cached.status = QuotaStatus::Cached;
                cached.error_kind = err_kind;
                cached.status_reason = Some(cached_fallback_reason(err_kind, svc.status_reason.as_deref()));
                *svc = cached;
            }
        } else if svc.status != QuotaStatus::Cached {
            svc.error_kind = classify_service_error(svc.status, svc.status_reason.as_deref());
        }
    }

    let mut config = account.clone();
    if let Some(e) = discovered_email {
        config.email = Some(e);
    }
    if let Some(p) = discovered_plan {
        config.plan_label = Some(p);
    }
    if let Some(s) = discovered_subject {
        config.provider_subject = Some(s);
    }

    let risk = assess_account_risk(&services, now_unix());
    let lowest_remaining = risk.active_lowest_percent.or(risk.reference_lowest_percent);
    let balance_display = extract_balance_display(&services);

    let last_updated = services
        .iter()
        .filter(|s| matches!(s.status, QuotaStatus::Live | QuotaStatus::Cached))
        .map(|s| s.fetched_at)
        .max()
        .or_else(|| cached_services.iter().map(|s| s.fetched_at).max());

    Some(AccountState {
        config,
        connected,
        last_updated,
        lowest_remaining,
        active_lowest_remaining: risk.active_lowest_percent,
        has_past_reset: risk.has_past_reset_window,
        scoped_model_exhausted: risk.scoped_model_exhausted,
        last_applied_seq: fetch_seq,
        balance_display,
        services,
        error_message: err_msg,
    })
}

async fn fetch_google_account(
    client: &reqwest::Client,
    db: &Database,
    settings: &AppSettings,
    account: &AccountConfig,
    allow_local_agy: bool,
    expected_version: u64,
    cached_services: &[ServiceQuota],
) -> (
    Vec<ServiceQuota>,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
) {
    let now = now_unix();
    let has_oauth = secrets::has_google_secret(&account.id);
    let has_agy_profile = secrets::has_agy_profile_secret(&account.id);
    let db_guard = db.clone();
    let acc_id_guard = account.id.clone();
    let can_persist = move || db_guard.get_account_version(&acc_id_guard) == Some(expected_version);

    let cached_agy_fallback = |now_ts: i64| -> ServiceQuota {
        if let Some(prev) = cached_services
            .iter()
            .find(|c| c.service_id == "antigravity" && !c.windows.is_empty())
        {
            let mut cached = prev.clone();
            cached.status = QuotaStatus::Cached;
            cached.status_reason = Some(
                "本机 agy 当前已切换至其他账号（保留此账号上次同步缓存；点击「浏览器登录 Google 账号」可独立实时刷新）".into(),
            );
            cached
        } else {
            ServiceQuota::auth_required(
                "antigravity",
                "Antigravity",
                "独立账号：点击「浏览器登录 Google 账号」即可独立并发监控，互不影响主账号",
                now_ts,
            )
        }
    };

    let (mut antigravity, gemini_cli, mut dev_email, dev_subject, tier_label) =
        match account.agy_mode {
            AgyMode::LocalCli => {
                let (agy, iso_email, iso_sub) = if has_agy_profile {
                    google_agy_cli::fetch_via_isolated_agy_profile_guarded(
                        settings.agy_path.as_deref(),
                        &account.id,
                        can_persist,
                    )
                    .await
                } else if allow_local_agy {
                    (
                        google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await,
                        None,
                        None,
                    )
                } else {
                    (cached_agy_fallback(now), None, None)
                };
                let cli = if account.enable_legacy_gemini_cli && has_oauth {
                    let (_, c, _, _) = google_cloudcode::fetch_google_cloudcode_services(
                        client,
                        &account.id,
                        settings.google_use_sandbox_fallback,
                    )
                    .await;
                    c
                } else {
                    ServiceQuota::auth_required(
                        "gemini_cli",
                        "Legacy Gemini CLI（Workspace / 企业版）",
                        "未授权：请导入企业版 oauth_creds.json",
                        now,
                    )
                };
                let agy_email = if has_agy_profile {
                    iso_email
                } else if allow_local_agy && agy.status == QuotaStatus::Live {
                    google_agy_cli::discover_agy_display_email()
                } else {
                    None
                };
                (
                    agy,
                    cli,
                    agy_email.or_else(|| account.email.clone()),
                    iso_sub,
                    None,
                )
            }
            AgyMode::OAuthCloudCode => {
                let (agy, cli, em, tier) = google_cloudcode::fetch_google_cloudcode_services(
                    client,
                    &account.id,
                    settings.google_use_sandbox_fallback,
                )
                .await;
                let sub = secrets::load_google_secret(&account.id)
                    .ok()
                    .flatten()
                    .and_then(|s| s.subject);
                (agy, cli, em, sub, tier)
            }
            AgyMode::Auto => {
                let (mut agy, cli, mut email, mut sub, tier) = if has_agy_profile {
                    let (iso_agy, iso_email, iso_sub) =
                        google_agy_cli::fetch_via_isolated_agy_profile_guarded(
                            settings.agy_path.as_deref(),
                            &account.id,
                            can_persist,
                        )
                        .await;
                    let cli_res = if account.enable_legacy_gemini_cli && has_oauth {
                        let (_, c, _, _) = google_cloudcode::fetch_google_cloudcode_services(
                            client,
                            &account.id,
                            settings.google_use_sandbox_fallback,
                        )
                        .await;
                        c
                    } else {
                        ServiceQuota::auth_required(
                            "gemini_cli",
                            "Legacy Gemini CLI（Workspace / 企业版）",
                            "未授权：仅企业版 / Workspace 账号按需启用",
                            now,
                        )
                    };
                    (
                        iso_agy,
                        cli_res,
                        iso_email.or_else(|| account.email.clone()),
                        iso_sub,
                        None,
                    )
                } else if has_oauth {
                    let (a, c, em, t) = google_cloudcode::fetch_google_cloudcode_services(
                        client,
                        &account.id,
                        settings.google_use_sandbox_fallback,
                    )
                    .await;
                    let s = secrets::load_google_secret(&account.id)
                        .ok()
                        .flatten()
                        .and_then(|g| g.subject);
                    (a, c, em, s, t)
                } else {
                    (
                        if allow_local_agy {
                            ServiceQuota::auth_required(
                                "antigravity",
                                "Antigravity",
                                "未授权：点击「浏览器登录 Google 账号」即可连接",
                                now,
                            )
                        } else {
                            cached_agy_fallback(now)
                        },
                        ServiceQuota::auth_required(
                            "gemini_cli",
                            "Legacy Gemini CLI（Workspace / 企业版）",
                            "未授权：仅企业版 / Workspace 账号按需启用",
                            now,
                        ),
                        account.email.clone(),
                        None,
                        None,
                    )
                };
                if !has_agy_profile && agy.status != QuotaStatus::Live && allow_local_agy {
                    let cli_agy =
                        google_agy_cli::fetch_via_agy_cli(settings.agy_path.as_deref(), None).await;
                    if cli_agy.status == QuotaStatus::Live {
                        agy = cli_agy;
                        if email.is_none() {
                            email = google_agy_cli::discover_agy_display_email();
                        }
                        if sub.is_none() {
                            sub = None;
                        }
                    }
                }
                (agy, cli, email, sub, tier)
            }
        };

    antigravity.service_id = "antigravity".into();
    antigravity.display_name = "Antigravity".into();
    if antigravity.shared_note.is_none() {
        antigravity.shared_note = Some(
            "Antigravity IDE 与 agy CLI 共享同一开发池（独立于 Gemini App 网页/移动端）。".into(),
        );
    }

    // Independent consumer Gemini App / Web pool via explicitly bound per-slot Browser Bridge.
    // Unbound accounts (`None`) never silently fall back to slot `/u/0`.
    let mut gemini_web = match account.google_browser_slot {
        Some(slot) => {
            let (mut web_sq, web_email) = gemini_web_bridge::read_gemini_web_slot_with_email(slot);
            web_sq.display_name = "Gemini App / 网页端".into();
            let web_valid = matches!(web_sq.status, QuotaStatus::Live | QuotaStatus::Cached);
            if web_valid {
                if let Some(conflict_reason) = resolve_gemini_web_identity_conflict(
                    dev_email.as_deref().or(account.email.as_deref()),
                    web_email.as_deref(),
                    slot,
                ) {
                    ServiceQuota::unavailable(
                        "gemini_web",
                        "Gemini App / 网页端",
                        conflict_reason,
                        now,
                    )
                } else {
                    if dev_email.is_none() {
                        dev_email = web_email;
                    }
                    web_sq
                }
            } else {
                web_sq
            }
        }
        None => ServiceQuota::unavailable(
            "gemini_web",
            "Gemini App / 网页端",
            "未绑定浏览器槽位：请在设置中为该账号选择 /u/N 槽位",
            now,
        ),
    };
    gemini_web.display_name = "Gemini App / 网页端".into();

    let mut services = vec![antigravity, gemini_web];
    if account.enable_legacy_gemini_cli {
        services.push(gemini_cli);
    }

    let connected = has_oauth
        || has_agy_profile
        || matches!(services[0].status, QuotaStatus::Live | QuotaStatus::Cached)
        || matches!(services[1].status, QuotaStatus::Live | QuotaStatus::Cached);

    let err_msg = if (has_oauth || has_agy_profile) && services[0].status == QuotaStatus::Error {
        services[0].status_reason.clone()
    } else {
        None
    };

    (services, tier_label, dev_email, dev_subject, connected, err_msg)
}

async fn drain_streaming_join_set<T, F>(
    mut join_set: JoinSet<Option<T>>,
    flush_interval: Duration,
    mut on_progress: F,
) -> Vec<T>
where
    T: Clone + Send + 'static,
    F: FnMut(Vec<T>) + Send,
{
    let mut fresh_results: Vec<T> = Vec::new();
    let mut batch: Vec<T> = Vec::new();
    let mut first_emitted = false;
    let mut flush_deadline: Option<tokio::time::Instant> = None;

    loop {
        if join_set.is_empty() {
            break;
        }
        if let Some(deadline) = flush_deadline {
            tokio::select! {
                joined = join_set.join_next() => {
                    match joined {
                        Some(Ok(Some(item))) => {
                            fresh_results.push(item.clone());
                            batch.push(item);
                            if !first_emitted || batch.len() >= 3 {
                                first_emitted = true;
                                flush_deadline = None;
                                on_progress(std::mem::take(&mut batch));
                            }
                        }
                        Some(Ok(None)) | Some(Err(_)) => {}
                        None => break,
                    }
                }
                _ = tokio::time::sleep_until(deadline) => {
                    flush_deadline = None;
                    if !batch.is_empty() {
                        first_emitted = true;
                        on_progress(std::mem::take(&mut batch));
                    }
                }
            }
        } else if let Some(joined) = join_set.join_next().await {
            if let Ok(Some(item)) = joined {
                fresh_results.push(item.clone());
                batch.push(item);
                if !first_emitted || batch.len() >= 3 {
                    first_emitted = true;
                    flush_deadline = None;
                    on_progress(std::mem::take(&mut batch));
                } else {
                    flush_deadline = Some(tokio::time::Instant::now() + flush_interval);
                }
            }
        } else {
            break;
        }
    }

    if !batch.is_empty() {
        on_progress(batch);
    }

    fresh_results
}

/// Streams account updates progressively as tasks finish with an independent 120ms flush timer.
/// Uses shared `watch`-based flights and never injects stale cached states as fresh results.
pub async fn fetch_all_accounts_streaming<F>(
    db: &Database,
    settings: &AppSettings,
    coordinator: &Arc<RefreshCoordinator>,
    previous: &[AccountState],
    on_progress: F,
) -> anyhow::Result<Vec<AccountState>>
where
    F: FnMut(Vec<AccountState>) + Send,
{
    let client = build_http_client();
    let accounts = db.list_accounts()?;
    let primary_agy_id = find_primary_agy_google_id(&accounts);
    let primary_grok_cli_id = find_primary_grok_cli_id(&accounts);
    let _ = previous;

    let enabled_accounts: Vec<AccountConfig> = accounts.into_iter().filter(|a| a.enabled).collect();
    if enabled_accounts.is_empty() {
        return Ok(Vec::new());
    }

    let mut join_set: JoinSet<Option<AccountState>> = JoinSet::new();
    for acc in enabled_accounts {
        let client_c = client.clone();
        let db_c = db.clone();
        let settings_c = settings.clone();
        let coord_c = coordinator.clone();
        let allow_local_agy = primary_agy_id.as_deref() == Some(acc.id.as_str());
        let allow_local_grok_cli = primary_grok_cli_id.as_deref() == Some(acc.id.as_str());
        let expected_ver = acc.config_version;
        let uses_cli = uses_cli_pool(&acc);
        let acc_id = acc.id.clone();

        join_set.spawn(async move {
            let (_seq, outcome, was_leader) = coord_c
                .execute_shared(&acc_id, expected_ver, acc.kind, uses_cli, |seq| async move {
                    fetch_single_account_checked(
                        &client_c,
                        &db_c,
                        &settings_c,
                        &acc,
                        allow_local_agy,
                        allow_local_grok_cli,
                        Some(expected_ver),
                        seq,
                    )
                    .await
                })
                .await;
            let mapped = match outcome {
                InFlightOutcome::Completed(Some(state)) if was_leader => StreamingOutcome::Fresh(state),
                InFlightOutcome::Completed(Some(state)) => StreamingOutcome::Fresh(state),
                _ => StreamingOutcome::SkippedOrStale,
            };
            match mapped {
                StreamingOutcome::Fresh(state) => Some(state),
                StreamingOutcome::SkippedOrStale | StreamingOutcome::Panicked => None,
            }
        });
    }

    let mut fresh_results =
        drain_streaming_join_set(join_set, Duration::from_millis(120), on_progress).await;

    let mut seen: HashSet<String> = HashSet::new();
    fresh_results.retain(|s| seen.insert(s.config.id.clone()));
    fresh_results.sort_by_key(|a| (a.config.sort_order, a.config.id.clone()));
    Ok(fresh_results)
}

pub async fn fetch_all_accounts(db: &Database, settings: &AppSettings) -> Vec<AccountState> {
    let coordinator = Arc::new(RefreshCoordinator::default());
    fetch_all_accounts_streaming(db, settings, &coordinator, &[], |_| {})
        .await
        .unwrap_or_default()
}

pub fn load_cached_account_states(db: &Database) -> Vec<AccountState> {
    let accounts = db.list_accounts().unwrap_or_default();
    accounts
        .into_iter()
        .filter(|a| a.enabled)
        .map(|acc| {
            let mut cached = db.load_snapshots_for_account(&acc.id).unwrap_or_default();
            cached.retain(|s| {
                s.service_id != "chatgpt_web_chat"
                    && (acc.kind != AccountKind::Google || acc.enable_legacy_gemini_cli || s.service_id != "gemini_cli")
            });
            for s in &mut cached {
                if s.status == QuotaStatus::Live {
                    s.status = QuotaStatus::Cached;
                }
            }
            let connected = match acc.kind {
                AccountKind::OpenAi => secrets::has_openai_secret(&acc.id),
                AccountKind::Google => {
                    secrets::has_google_secret(&acc.id)
                        || secrets::has_agy_profile_secret(&acc.id)
                        || !cached.is_empty()
                }
                AccountKind::Claude => secrets::has_claude_secret(&acc.id),
                AccountKind::Grok => secrets::has_api_key_secret("grok", &acc.id) || !cached.is_empty(),
                other => other
                    .api_key_tag()
                    .map(|tag| secrets::has_api_key_secret(tag, &acc.id))
                    .unwrap_or(false),
            };
            let risk = assess_account_risk(&cached, now_unix());
            let lowest_remaining = risk.active_lowest_percent.or(risk.reference_lowest_percent);
            let balance_display = extract_balance_display(&cached);
            let last_updated = cached.iter().map(|s| s.fetched_at).max();
            AccountState {
                config: acc,
                connected,
                last_updated,
                lowest_remaining,
                active_lowest_remaining: risk.active_lowest_percent,
                has_past_reset: risk.has_past_reset_window,
                scoped_model_exhausted: risk.scoped_model_exhausted,
                last_applied_seq: 0,
                balance_display,
                services: cached,
                error_message: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_google(id: &str, sort: i32, email: Option<&str>) -> AccountConfig {
        AccountConfig {
            id: id.into(),
            kind: AccountKind::Google,
            label: id.into(),
            email: email.map(ToString::to_string),
            plan_label: None,
            enabled: true,
            sort_order: sort,
            google_browser_slot: Some(sort as u8),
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

    #[test]
    fn resolves_agy_owner_by_active_email_without_cross_account_pollution() {
        let accounts = vec![
            mk_google("google-1", 0, Some("first@example.com")),
            mk_google("google-2", 1, Some("second@example.com")),
            mk_google("google-3", 2, None),
        ];
        assert_eq!(
            resolve_agy_owner_google_id(&accounts, Some("second@example.com")).as_deref(),
            Some("google-2")
        );
        assert_eq!(
            resolve_agy_owner_google_id(&accounts, Some("third@example.com")).as_deref(),
            Some("google-3")
        );
        let all_named = vec![
            mk_google("google-1", 0, Some("first@example.com")),
            mk_google("google-2", 1, Some("second@example.com")),
        ];
        assert_eq!(
            resolve_agy_owner_google_id(&all_named, Some("other@example.com")),
            None
        );
    }

    #[test]
    fn isolates_gemini_web_when_email_conflicts() {
        assert!(resolve_gemini_web_identity_conflict(
            Some("alice@example.com"),
            Some("ALICE@example.com"),
            0
        )
        .is_none());
        let reason = resolve_gemini_web_identity_conflict(
            Some("alice@example.com"),
            Some("bob@example.com"),
            1,
        )
        .unwrap();
        assert!(reason.contains("bob@example.com"));
        assert!(reason.contains("alice@example.com"));
        assert!(reason.contains("/u/1"));
    }

    #[tokio::test]
    async fn watch_coordinator_prevents_lost_wakeups_and_shares_single_flight() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let coord = Arc::new(RefreshCoordinator::new(2, 4, 2));

        // 1. Exact replay of wait-example.rs: leader releases BEFORE follower awaits.
        let FlightTicket::Leader(leader, _) = coord.begin_or_subscribe("a", 1) else {
            panic!("expected leader");
        };
        let FlightTicket::Follower(mut rx, _) = coord.begin_or_subscribe("a", 1) else {
            panic!("expected follower");
        };
        leader.finish(InFlightOutcome::Completed(None));
        let res = tokio::time::timeout(Duration::from_millis(100), rx.wait_for(|v| v.is_some()))
            .await
            .expect("follower must never time out on lost notification");
        assert!(res.is_ok());

        // 2. 20 concurrent callers on same (account, version) run work EXACTLY once.
        let runs = Arc::new(AtomicUsize::new(0));
        let (gate_tx, gate_rx) = watch::channel(false);
        let mut set = JoinSet::new();
        for _ in 0..20usize {
            let c = coord.clone();
            let r = runs.clone();
            let mut rx = gate_rx.clone();
            set.spawn(async move {
                c.execute_shared("shared-acc", 1, AccountKind::OpenAi, false, |_seq| async move {
                    r.fetch_add(1, Ordering::SeqCst);
                    let _ = rx.wait_for(|v| *v).await;
                    None
                })
                .await
            });
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        let _ = gate_tx.send(true);
        let mut count = 0usize;
        while set.join_next().await.is_some() {
            count += 1;
        }
        assert_eq!(count, 20);
        assert_eq!(runs.load(Ordering::SeqCst), 1);

        // 3. Dropped leader wakes follower with Aborted; next request acquires cleanly.
        let FlightTicket::Leader(drop_leader, _) = coord.begin_or_subscribe("b", 1) else {
            panic!("expected leader");
        };
        let FlightTicket::Follower(mut rx_b, _) = coord.begin_or_subscribe("b", 1) else {
            panic!("expected follower");
        };
        drop(drop_leader);
        let aborted = tokio::time::timeout(Duration::from_millis(100), rx_b.wait_for(|v| v.is_some()))
            .await
            .expect("follower must wake on abort")
            .unwrap()
            .clone();
        assert!(matches!(aborted, Some(InFlightOutcome::Aborted)));
        assert!(matches!(coord.begin_or_subscribe("b", 1), FlightTicket::Leader(_, _)));
    }

    #[tokio::test]
    async fn kind_semaphore_prevents_slow_provider_from_starving_other_provider() {
        let coord = Arc::new(RefreshCoordinator::new(2, 4, 2));
        let (release_tx, release_rx) = watch::channel(false);
        let mut set = JoinSet::new();
        for i in 0..6usize {
            let c = coord.clone();
            let mut rx = release_rx.clone();
            set.spawn(async move {
                c.execute_shared(&format!("slow-{i}"), 1, AccountKind::OpenAi, false, |_| async move {
                    let _ = rx.wait_for(|v| *v).await;
                    None
                })
                .await;
                "slow"
            });
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
        let fast_start = std::time::Instant::now();
        let _ = coord
            .execute_shared("fast-claude", 1, AccountKind::Claude, false, |_| async move { None })
            .await;
        assert!(fast_start.elapsed() < Duration::from_millis(150));
        let _ = release_tx.send(true);
        while set.join_next().await.is_some() {}
    }

    #[test]
    fn login_op_coordinator_rejects_stale_overlapping_and_deleted_logins() {
        let ops = LoginOpCoordinator::default();
        let stored = StdMutex::new(Option::<String>::None);

        let op1 = ops.start_op("g1", 1);
        let op2 = ops.start_op("g1", 1);

        // Older op1 finishing after op2 started must NOT write.
        let r1 = ops.try_commit("g1", op1, || Some(1), || {
            *stored.lock().unwrap() = Some("token-1".into());
            Ok(())
        });
        assert!(r1.is_err());
        assert_eq!(*stored.lock().unwrap(), None);

        // Newer op2 commits cleanly.
        let r2 = ops.try_commit("g1", op2, || Some(1), || {
            *stored.lock().unwrap() = Some("token-2".into());
            Ok(())
        });
        assert!(r2.is_ok());
        assert_eq!(stored.lock().unwrap().as_deref(), Some("token-2"));

        // Account deleted/version bumped mid-login must reject commit.
        let op3 = ops.start_op("g1", 1);
        let r3 = ops.try_commit("g1", op3, || Some(2), || {
            *stored.lock().unwrap() = Some("token-3".into());
            Ok(())
        });
        assert!(r3.is_err());
        assert_eq!(stored.lock().unwrap().as_deref(), Some("token-2"));

        // Explicit invalidate (unbind/delete) rejects commit.
        let op4 = ops.start_op("g2", 1);
        ops.invalidate("g2");
        assert!(ops.try_commit("g2", op4, || Some(1), || Ok(())).is_err());
    }

    #[test]
    fn unified_risk_assessment_and_error_classification_match_rules() {
        use crate::models::{ModelQuota, QuotaProvenance, QuotaWindow};
        let win = |id: &str, pct: f64, reset: Option<i64>| QuotaWindow {
            id: id.into(),
            label: id.into(),
            remaining_percent: pct,
            used_percent: 100.0 - pct,
            window_seconds: None,
            resets_at: reset,
            is_shared: false,
        };
        let svc = |status: QuotaStatus, windows: Vec<QuotaWindow>, models: Vec<ModelQuota>| ServiceQuota {
            service_id: "s".into(),
            display_name: "S".into(),
            status,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models,
            credits: None,
            shared_note: None,
            fetched_at: 1000,
            error_kind: None,
            retry_after_secs: None,
        };

        // 5h 80% + 7d 70% + 24h 1% => active lowest MUST be 1%.
        let r3 = assess_account_risk(
            &[
                svc(QuotaStatus::Live, vec![win("5h", 80.0, Some(2000))], vec![]),
                svc(QuotaStatus::Live, vec![win("7d", 70.0, Some(2000))], vec![]),
                svc(QuotaStatus::Live, vec![win("24h", 1.0, Some(2000))], vec![]),
            ],
            1000,
        );
        assert_eq!(r3.active_lowest_percent, Some(1.0));

        // 5h 80% live + 7d 1% cached past reset => excluded from risk & reference.
        let r4 = assess_account_risk(
            &[
                svc(QuotaStatus::Live, vec![win("5h", 80.0, Some(2000))], vec![]),
                svc(QuotaStatus::Cached, vec![win("7d", 1.0, Some(999))], vec![]),
            ],
            1000,
        );
        assert_eq!(r4.active_lowest_percent, Some(80.0));
        assert_eq!(r4.reference_lowest_percent, None);
        assert!(r4.has_past_reset_window);

        // Live 5h 1% past reset => excluded and flagged has_past_reset_window.
        let r5 = assess_account_risk(
            &[svc(QuotaStatus::Live, vec![win("5h", 1.0, Some(999))], vec![])],
            1000,
        );
        assert_eq!(r5.active_lowest_percent, None);
        assert!(r5.has_past_reset_window);

        // Model 0% while general window pool is 80% => active lowest remains 80% + scoped flag.
        let r6 = assess_account_risk(
            &[svc(
                QuotaStatus::Live,
                vec![win("5h", 80.0, Some(2000))],
                vec![ModelQuota {
                    model_id: "m1".into(),
                    display_name: "M1".into(),
                    family: "f".into(),
                    remaining_percent: 0.0,
                    resets_at: Some(2000),
                }],
            )],
            1000,
        );
        assert_eq!(r6.active_lowest_percent, Some(80.0));
        assert!(r6.scoped_model_exhausted);

        assert_eq!(classify_service_error(QuotaStatus::Error, Some("429 rate limit")), Some(ErrorKind::RateLimited));
        assert_eq!(classify_service_error(QuotaStatus::Error, Some("请求超时 25s")), Some(ErrorKind::Timeout));
        assert_eq!(classify_service_error(QuotaStatus::Error, Some("401 Unauthorized")), Some(ErrorKind::AuthExpired));
        assert_eq!(classify_service_error(QuotaStatus::Error, Some("解析 JSON 失败")), Some(ErrorKind::SchemaChanged));
        assert_eq!(classify_service_error(QuotaStatus::Error, Some("dns error connecting")), Some(ErrorKind::NetworkOffline));
        assert_eq!(classify_service_error(QuotaStatus::Unavailable, Some("当前登录账号不一致")), Some(ErrorKind::IdentityMismatch));
        assert_eq!(classify_service_error(QuotaStatus::Live, Some("offline")), None);
    }

    #[tokio::test]
    async fn streaming_flush_timer_emits_pending_batch_without_waiting_for_slow_task() {
        let mut join_set: JoinSet<Option<&'static str>> = JoinSet::new();
        join_set.spawn(async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            Some("fast-1")
        });
        join_set.spawn(async {
            tokio::time::sleep(Duration::from_millis(25)).await;
            Some("fast-2")
        });
        join_set.spawn(async {
            tokio::time::sleep(Duration::from_millis(450)).await;
            Some("slow-3")
        });

        let start = std::time::Instant::now();
        let mut events: Vec<(Duration, Vec<&'static str>)> = Vec::new();
        let collected = drain_streaming_join_set(join_set, Duration::from_millis(120), |batch| {
            events.push((start.elapsed(), batch));
        })
        .await;

        assert_eq!(collected.len(), 3);
        assert!(events.len() >= 3, "expected at least 3 flushes, got {:?}", events);
        let second_flush = events
            .iter()
            .find(|(_, batch)| batch.contains(&"fast-2"))
            .expect("fast-2 must be emitted");
        assert!(
            second_flush.0 < Duration::from_millis(320),
            "fast-2 waited too long for slow task: {:?}",
            second_flush
        );
    }
}
