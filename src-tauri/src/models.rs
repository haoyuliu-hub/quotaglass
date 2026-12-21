use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    OpenAi,
    Google,
    Claude,
    Grok,
    Copilot,
    Cursor,
    Zhipu,
    MiniMax,
    DeepSeek,
    OpenRouter,
    Moonshot,
    SiliconFlow,
    OneApi,
    OpenAiApi,
    AnthropicApi,
    Mistral,
    Perplexity,
    Together,
    Muse,
    Manus,
    Poe,
    XaiApi,
    ElevenLabs,
    Custom,
}

impl AccountKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Google => "Google Gemini",
            Self::Claude => "Claude",
            Self::Grok => "Grok",
            Self::Copilot => "GitHub Copilot",
            Self::Cursor => "Cursor",
            Self::Zhipu => "智谱 GLM / Z.ai",
            Self::MiniMax => "MiniMax",
            Self::DeepSeek => "DeepSeek",
            Self::OpenRouter => "OpenRouter",
            Self::Moonshot => "Moonshot / Kimi",
            Self::SiliconFlow => "硅基流动 SiliconFlow",
            Self::OneApi => "One-API / New-API 网关",
            Self::OpenAiApi => "OpenAI API (Org)",
            Self::AnthropicApi => "Anthropic API (Admin)",
            Self::Mistral => "Mistral AI (Admin)",
            Self::Perplexity => "Perplexity API",
            Self::Together => "Together AI",
            Self::Muse => "Meta Muse Code",
            Self::Manus => "Cue / Manus",
            Self::Poe => "Poe",
            Self::XaiApi => "xAI API Console",
            Self::ElevenLabs => "ElevenLabs",
            Self::Custom => "自定义 AI",
        }
    }

    /// Clean base name used for uniform natural numbering (`ChatGPT`, `Gemini`, `Gemini 2`, ...).
    pub fn natural_base_name(&self) -> &'static str {
        match self {
            Self::OpenAi => "ChatGPT",
            Self::Google => "Gemini",
            Self::Claude => "Claude",
            Self::Grok => "Grok",
            Self::Copilot => "Copilot",
            Self::Cursor => "Cursor",
            Self::Zhipu => "智谱 GLM",
            Self::MiniMax => "MiniMax",
            Self::DeepSeek => "DeepSeek",
            Self::OpenRouter => "OpenRouter",
            Self::Moonshot => "Kimi",
            Self::SiliconFlow => "硅基流动",
            Self::OneApi => "中转网关",
            Self::OpenAiApi => "OpenAI API",
            Self::AnthropicApi => "Anthropic API",
            Self::Mistral => "Mistral",
            Self::Perplexity => "Perplexity",
            Self::Together => "Together",
            Self::Muse => "Muse",
            Self::Manus => "Manus",
            Self::Poe => "Poe",
            Self::XaiApi => "xAI API",
            Self::ElevenLabs => "ElevenLabs",
            Self::Custom => "自定义 AI",
        }
    }

    /// Credential tag used in Windows Credential Manager for token/API-key based providers.
    pub fn api_key_tag(&self) -> Option<&'static str> {
        match self {
            Self::OpenAi | Self::Google | Self::Claude => None,
            Self::Grok => Some("grok"),
            Self::Copilot => Some("copilot"),
            Self::Cursor => Some("cursor"),
            Self::Zhipu => Some("zhipu"),
            Self::MiniMax => Some("mini_max"),
            Self::DeepSeek => Some("deep_seek"),
            Self::OpenRouter => Some("open_router"),
            Self::Moonshot => Some("moonshot"),
            Self::SiliconFlow => Some("silicon_flow"),
            Self::OneApi => Some("one_api"),
            Self::OpenAiApi => Some("open_ai_api"),
            Self::AnthropicApi => Some("anthropic_api"),
            Self::Mistral => Some("mistral"),
            Self::Perplexity => Some("perplexity"),
            Self::Together => Some("together"),
            Self::Muse => Some("muse"),
            Self::Manus => Some("manus"),
            Self::Poe => Some("poe"),
            Self::XaiApi => Some("xai_api"),
            Self::ElevenLabs => Some("eleven_labs"),
            Self::Custom => Some("custom"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgyMode {
    #[default]
    Auto,
    OAuthCloudCode,
    LocalCli,
}

pub const MAX_BROWSER_SLOT: u8 = 15;

fn default_config_version() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlotConflict {
    pub kind: AccountKind,
    pub slot: u8,
    pub account_ids: Vec<String>,
    pub account_labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountConfig {
    pub id: String,
    pub kind: AccountKind,
    pub label: String,
    pub email: Option<String>,
    pub plan_label: Option<String>,
    pub enabled: bool,
    pub sort_order: i32,
    /// Multi-account browser slot (`/u/0`, `/u/1`, ...) for Gemini Web or Grok Web bridge.
    pub google_browser_slot: Option<u8>,
    #[serde(default)]
    pub agy_mode: AgyMode,
    pub agy_profile_dir: Option<String>,
    /// Legacy Gemini CLI was retired for consumer accounts in mid-2026 (succeeded by Antigravity).
    /// Enable only for Google Workspace / Cloud Code Enterprise accounts that still expose it.
    #[serde(default)]
    pub enable_legacy_gemini_cli: bool,
    /// Optional region hint (e.g. `"cn"` or `"ai"` for Moonshot/Kimi).
    #[serde(default)]
    pub region: Option<String>,
    /// Optional custom HTTPS endpoint for `AccountKind::Custom`.
    #[serde(default)]
    pub custom_endpoint: Option<String>,
    /// Optional dot-separated JSON path for `AccountKind::Custom` (e.g. `"data.balance"`).
    #[serde(default)]
    pub custom_json_path: Option<String>,
    /// Optional unit/currency suffix for `AccountKind::Custom` (e.g. `"USD"`, `"CNY"`, `"%"`).
    #[serde(default)]
    pub custom_unit: Option<String>,
    /// Monotonically incremented on configuration/credential changes to discard stale in-flight polls.
    #[serde(default = "default_config_version")]
    pub config_version: u64,
    /// Discovery source key (e.g. `"local:codex"`, `"bridge:gemini_u0"`) when auto-imported.
    #[serde(default)]
    pub discovery_source: Option<String>,
    /// Stable provider account subject (e.g. JWT `sub`) when available.
    #[serde(default)]
    pub provider_subject: Option<String>,
}

impl AccountConfig {
    /// Clean fresh-install state: zero hardcoded default accounts.
    /// Startup auto-discovery adds only providers actually detected on this machine.
    pub fn default_accounts() -> Vec<Self> {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaStatus {
    Live,
    Cached,
    AuthRequired,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaProvenance {
    OfficialApi,
    BrowserBridge,
    LocalCli,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub id: String,
    pub label: String,
    pub remaining_percent: f64,
    pub used_percent: f64,
    pub window_seconds: Option<u64>,
    pub resets_at: Option<i64>,
    pub is_shared: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelQuota {
    pub model_id: String,
    pub display_name: String,
    pub family: String,
    pub remaining_percent: f64,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreditsInfo {
    pub has_credits: bool,
    pub unlimited: bool,
    pub balance: Option<String>,
    pub reset_credits_available: Option<u32>,
    #[serde(default)]
    pub balance_display: Option<String>,
    #[serde(default)]
    pub balance_amount: Option<f64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub budget_limit: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    AuthExpired,
    RateLimited,
    BridgeDisconnected,
    IdentityMismatch,
    SchemaChanged,
    Timeout,
    NetworkOffline,
    ConfigRequired,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaHistoryPoint {
    pub service_id: String,
    pub window_id: String,
    pub remaining_percent: f64,
    pub resets_at: Option<i64>,
    pub sampled_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountRiskSummary {
    pub active_lowest_percent: Option<f64>,
    pub reference_lowest_percent: Option<f64>,
    pub has_past_reset_window: bool,
    pub scoped_model_exhausted: bool,
    pub bottleneck_service_id: Option<String>,
    pub bottleneck_window_id: Option<String>,
    pub bottleneck_label: Option<String>,
}

/// Unified risk assessment shared by poller, tray, notifications, and UI.
/// - Excludes past-reset windows (live or cached) from active/reference lows.
/// - Keeps scoped model exhaustion separate from general pool availability when windows exist.
pub fn assess_account_risk(services: &[ServiceQuota], now: i64) -> AccountRiskSummary {
    let mut active_lowest: Option<f64> = None;
    let mut reference_lowest: Option<f64> = None;
    let mut has_past_reset_window = false;
    let mut scoped_model_exhausted = false;
    let mut bottleneck_service_id: Option<String> = None;
    let mut bottleneck_window_id: Option<String> = None;
    let mut bottleneck_label: Option<String> = None;

    for svc in services {
        if !matches!(svc.status, QuotaStatus::Live | QuotaStatus::Cached) {
            continue;
        }
        let is_live = svc.status == QuotaStatus::Live;
        if !svc.windows.is_empty() {
            let mut has_usable_window = false;
            for w in &svc.windows {
                if !w.remaining_percent.is_finite() {
                    continue;
                }
                let past_reset = w.resets_at.is_some_and(|r| r > 0 && r <= now);
                if past_reset {
                    has_past_reset_window = true;
                    continue;
                }
                if w.remaining_percent > 0.5 {
                    has_usable_window = true;
                }
                if is_live {
                    if active_lowest.is_none_or(|cur| w.remaining_percent < cur) {
                        active_lowest = Some(w.remaining_percent);
                        bottleneck_service_id = Some(svc.service_id.clone());
                        bottleneck_window_id = Some(w.id.clone());
                        bottleneck_label = Some(w.label.clone());
                    }
                } else if reference_lowest.is_none_or(|cur| w.remaining_percent < cur) {
                    reference_lowest = Some(w.remaining_percent);
                }
            }
            if has_usable_window
                && svc
                    .models
                    .iter()
                    .any(|m| m.remaining_percent.is_finite() && m.remaining_percent <= 0.5)
            {
                scoped_model_exhausted = true;
            }
        } else {
            for m in &svc.models {
                if !m.remaining_percent.is_finite() {
                    continue;
                }
                let past_reset = m.resets_at.is_some_and(|r| r > 0 && r <= now);
                if past_reset {
                    has_past_reset_window = true;
                    continue;
                }
                if is_live {
                    if active_lowest.is_none_or(|cur| m.remaining_percent < cur) {
                        active_lowest = Some(m.remaining_percent);
                        bottleneck_service_id = Some(svc.service_id.clone());
                        bottleneck_window_id = Some(m.model_id.clone());
                        bottleneck_label = Some(m.display_name.clone());
                    }
                } else if reference_lowest.is_none_or(|cur| m.remaining_percent < cur) {
                    reference_lowest = Some(m.remaining_percent);
                }
            }
        }
    }

    AccountRiskSummary {
        active_lowest_percent: active_lowest,
        reference_lowest_percent: reference_lowest,
        has_past_reset_window,
        scoped_model_exhausted,
        bottleneck_service_id,
        bottleneck_window_id,
        bottleneck_label,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceQuota {
    pub service_id: String,
    pub display_name: String,
    pub status: QuotaStatus,
    pub provenance: QuotaProvenance,
    pub status_reason: Option<String>,
    pub windows: Vec<QuotaWindow>,
    pub models: Vec<ModelQuota>,
    pub credits: Option<CreditsInfo>,
    pub shared_note: Option<String>,
    pub fetched_at: i64,
    #[serde(default)]
    pub error_kind: Option<ErrorKind>,
    #[serde(default)]
    pub retry_after_secs: Option<u64>,
}

impl ServiceQuota {
    pub fn auth_required(
        service_id: &str,
        display_name: &str,
        reason: impl Into<String>,
        now: i64,
    ) -> Self {
        let reason_str = reason.into();
        let low = reason_str.to_ascii_lowercase();
        let kind = if low.contains("401")
            || low.contains("403")
            || low.contains("失效")
            || low.contains("过期")
            || low.contains("invalid_grant")
        {
            ErrorKind::AuthExpired
        } else {
            ErrorKind::ConfigRequired
        };
        Self {
            service_id: service_id.into(),
            display_name: display_name.into(),
            status: QuotaStatus::AuthRequired,
            provenance: QuotaProvenance::None,
            status_reason: Some(reason_str),
            windows: Vec::new(),
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
            error_kind: Some(kind),
            retry_after_secs: None,
        }
    }

    pub fn unavailable(
        service_id: &str,
        display_name: &str,
        reason: impl Into<String>,
        now: i64,
    ) -> Self {
        Self {
            service_id: service_id.into(),
            display_name: display_name.into(),
            status: QuotaStatus::Unavailable,
            provenance: QuotaProvenance::None,
            status_reason: Some(reason.into()),
            windows: Vec::new(),
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        }
    }

    pub fn error(
        service_id: &str,
        display_name: &str,
        reason: impl Into<String>,
        now: i64,
    ) -> Self {
        Self {
            service_id: service_id.into(),
            display_name: display_name.into(),
            status: QuotaStatus::Error,
            provenance: QuotaProvenance::None,
            status_reason: Some(reason.into()),
            windows: Vec::new(),
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
            error_kind: Some(ErrorKind::Unknown),
            retry_after_secs: None,
        }
    }

    pub fn lowest_remaining(&self) -> Option<f64> {
        let win_min = self
            .windows
            .iter()
            .map(|w| w.remaining_percent)
            .reduce(f64::min);
        let mod_min = self
            .models
            .iter()
            .map(|m| m.remaining_percent)
            .reduce(f64::min);
        match (win_min, mod_min) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountState {
    pub config: AccountConfig,
    pub connected: bool,
    pub last_updated: Option<i64>,
    pub lowest_remaining: Option<f64>,
    #[serde(default)]
    pub active_lowest_remaining: Option<f64>,
    #[serde(default)]
    pub has_past_reset: bool,
    #[serde(default)]
    pub scoped_model_exhausted: bool,
    #[serde(default)]
    pub last_applied_seq: u64,
    #[serde(default)]
    pub balance_display: Option<String>,
    pub services: Vec<ServiceQuota>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExpandTrigger {
    Hover,
    #[default]
    Click,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub glass_opacity: f64,
    #[serde(default = "default_true")]
    pub enable_refraction: bool,
    #[serde(default)]
    pub compact_default: bool,
    pub expand_trigger: ExpandTrigger,
    pub edge_docking: bool,
    pub fullscreen_auto_hide: bool,
    pub click_through: bool,
    pub always_on_top: bool,
    pub autostart: bool,
    pub refresh_interval_secs: u64,
    pub notify_low_quota: bool,
    pub low_quota_warning_pct: u32,
    pub low_quota_critical_pct: u32,
    pub notify_reset: bool,
    pub agy_path: Option<String>,
    pub google_use_sandbox_fallback: bool,
    #[serde(default)]
    pub privacy_mode: bool,
    #[serde(default)]
    pub pause_polling: bool,
    #[serde(default)]
    pub tray_only_mode: bool,
    #[serde(default = "default_history_retention_days")]
    pub history_retention_days: u32,
    #[serde(default)]
    pub pinned_account_ids: Vec<String>,
    #[serde(default = "default_accent_preset")]
    pub accent_preset: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_glass_style")]
    pub glass_style: String,
}

fn default_true() -> bool {
    true
}

fn default_history_retention_days() -> u32 {
    30
}

fn default_accent_preset() -> String {
    "azure".into()
}

fn default_accent_color() -> String {
    "#0a84ff".into()
}

fn default_glass_style() -> String {
    "liquid".into()
}

impl AppSettings {
    pub fn sanitize_appearance(&mut self) {
        let preset = self.accent_preset.trim().to_lowercase();
        self.accent_preset = match preset.as_str() {
            "azure" | "iris" | "mint" | "sakura" | "amber" | "emerald" | "coral" | "graphite"
            | "custom" => preset,
            _ => default_accent_preset(),
        };

        let color = self.accent_color.trim().to_lowercase();
        let valid_hex = color.len() == 7
            && color.starts_with('#')
            && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit());
        self.accent_color = if valid_hex {
            color
        } else {
            default_accent_color()
        };

        let style = self.glass_style.trim().to_lowercase();
        self.glass_style = match style.as_str() {
            "liquid" | "frosted" | "pure" => style,
            _ => default_glass_style(),
        };

        if !self.glass_opacity.is_finite() {
            self.glass_opacity = 0.985;
        } else {
            self.glass_opacity = self.glass_opacity.clamp(0.45, 0.99);
        }
    }

    pub fn sanitize_thresholds(&mut self) {
        self.low_quota_critical_pct = self.low_quota_critical_pct.min(100);
        self.low_quota_warning_pct = self.low_quota_warning_pct.min(100);
        if self.low_quota_critical_pct > self.low_quota_warning_pct {
            self.low_quota_warning_pct = self.low_quota_critical_pct;
        }
    }

    pub fn validate_thresholds(&self) -> Result<(), String> {
        if self.low_quota_warning_pct > 100 || self.low_quota_critical_pct > 100 {
            return Err("提醒阈值必须在 0% 至 100% 之间".into());
        }
        if self.low_quota_critical_pct > self.low_quota_warning_pct {
            return Err("危急阈值不能高于预警阈值（需满足 0 ≤ 危急 ≤ 预警 ≤ 100）".into());
        }
        Ok(())
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            glass_opacity: 0.985,
            enable_refraction: true,
            compact_default: false,
            expand_trigger: ExpandTrigger::Click,
            edge_docking: true,
            fullscreen_auto_hide: true,
            click_through: false,
            always_on_top: true,
            autostart: false,
            refresh_interval_secs: 300,
            notify_low_quota: true,
            low_quota_warning_pct: 20,
            low_quota_critical_pct: 5,
            notify_reset: true,
            agy_path: None,
            google_use_sandbox_fallback: false,
            privacy_mode: false,
            pause_polling: false,
            tray_only_mode: false,
            history_retention_days: 30,
            pinned_account_ids: Vec::new(),
            accent_preset: default_accent_preset(),
            accent_color: default_accent_color(),
            glass_style: default_glass_style(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardState {
    pub accounts: Vec<AccountState>,
    pub settings: AppSettings,
    pub is_refreshing: bool,
    pub is_offline: bool,
    pub last_global_refresh: Option<i64>,
    pub docked_edge: Option<DockEdge>,
    pub bridge_registered: bool,
    #[serde(default)]
    pub bridge_connected: bool,
    #[serde(default)]
    pub bridge_last_seen: Option<i64>,
    pub bridge_dir: String,
    #[serde(default)]
    pub bridge_extension_dir: String,
    pub google_oauth_client_configured: bool,
    #[serde(default)]
    pub agy_cli_detected: bool,
    #[serde(default)]
    pub active_agy_email: Option<String>,
    #[serde(default)]
    pub slot_conflicts: Vec<SlotConflict>,
    #[serde(default)]
    pub degraded_count: usize,
    #[serde(default)]
    pub ignored_discovery_sources: Vec<String>,
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}
