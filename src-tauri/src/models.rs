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
            Self::Custom => "自定义 AI",
        }
    }

    /// Clean base name used for uniform Arabic-numeral natural numbering (`ChatGPT 1`, `Gemini 2`, ...).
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
}

impl AccountConfig {
    /// Clean starter configuration (users can run 1, 4, 10, or unlimited accounts across all providers).
    pub fn default_accounts() -> Vec<Self> {
        vec![
            Self {
                id: "openai-1".into(),
                kind: AccountKind::OpenAi,
                label: "ChatGPT 1".into(),
                email: None,
                plan_label: Some("Plus".into()),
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
            },
            Self {
                id: "google-1".into(),
                kind: AccountKind::Google,
                label: "Gemini 1".into(),
                email: None,
                plan_label: Some("Google AI Pro".into()),
                enabled: true,
                sort_order: 1,
                google_browser_slot: Some(0),
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: false,
                region: None,
                custom_endpoint: None,
                custom_json_path: None,
                custom_unit: None,
            },
            Self {
                id: "google-2".into(),
                kind: AccountKind::Google,
                label: "Gemini 2".into(),
                email: None,
                plan_label: Some("Google AI Pro".into()),
                enabled: true,
                sort_order: 2,
                google_browser_slot: Some(1),
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: false,
                region: None,
                custom_endpoint: None,
                custom_json_path: None,
                custom_unit: None,
            },
            Self {
                id: "google-3".into(),
                kind: AccountKind::Google,
                label: "Gemini 3".into(),
                email: None,
                plan_label: Some("Google AI Pro".into()),
                enabled: true,
                sort_order: 3,
                google_browser_slot: Some(2),
                agy_mode: AgyMode::Auto,
                agy_profile_dir: None,
                enable_legacy_gemini_cli: false,
                region: None,
                custom_endpoint: None,
                custom_json_path: None,
                custom_unit: None,
            },
        ]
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
}

impl ServiceQuota {
    pub fn auth_required(
        service_id: &str,
        display_name: &str,
        reason: impl Into<String>,
        now: i64,
    ) -> Self {
        Self {
            service_id: service_id.into(),
            display_name: display_name.into(),
            status: QuotaStatus::AuthRequired,
            provenance: QuotaProvenance::None,
            status_reason: Some(reason.into()),
            windows: Vec::new(),
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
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
    #[default]
    Hover,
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
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            glass_opacity: 0.88,
            enable_refraction: true,
            compact_default: false,
            expand_trigger: ExpandTrigger::Hover,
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
    pub bridge_dir: String,
    #[serde(default)]
    pub bridge_extension_dir: String,
    pub google_oauth_client_configured: bool,
    #[serde(default)]
    pub agy_cli_detected: bool,
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}
