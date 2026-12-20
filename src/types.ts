export type AccountKind =
  | 'open_ai'
  | 'google'
  | 'claude'
  | 'grok'
  | 'copilot'
  | 'deep_seek'
  | 'open_router'
  | 'moonshot'
  | 'custom';

export type AgyMode = 'auto' | 'o_auth_cloud_code' | 'local_cli';
export type QuotaStatus = 'live' | 'cached' | 'auth_required' | 'unavailable' | 'error';
export type QuotaProvenance = 'official_api' | 'browser_bridge' | 'local_cli' | 'none';
export type ThemeMode = 'system' | 'dark' | 'light';
export type ExpandTrigger = 'hover' | 'click';
export type DockEdge = 'left' | 'right' | 'top' | 'bottom';

export interface AccountConfig {
  id: string;
  kind: AccountKind;
  label: string;
  email: string | null;
  plan_label: string | null;
  enabled: boolean;
  sort_order: number;
  google_browser_slot: number | null;
  agy_mode: AgyMode;
  agy_profile_dir: string | null;
  enable_legacy_gemini_cli: boolean;
  region: string | null;
  custom_endpoint: string | null;
  custom_json_path: string | null;
  custom_unit: string | null;
}

export interface QuotaWindow {
  id: string;
  label: string;
  remaining_percent: number;
  used_percent: number;
  window_seconds: number | null;
  resets_at: number | null;
  is_shared: boolean;
}

export interface ModelQuota {
  model_id: string;
  display_name: string;
  family: string;
  remaining_percent: number;
  resets_at: number | null;
}

export interface CreditsInfo {
  has_credits: boolean;
  unlimited: boolean;
  balance: string | null;
  reset_credits_available: number | null;
  balance_display: string | null;
  balance_amount: number | null;
  currency: string | null;
  budget_limit: number | null;
}

export interface ServiceQuota {
  service_id: string;
  display_name: string;
  status: QuotaStatus;
  provenance: QuotaProvenance;
  status_reason: string | null;
  windows: QuotaWindow[];
  models: ModelQuota[];
  credits: CreditsInfo | null;
  shared_note: string | null;
  fetched_at: number;
}

export interface AccountState {
  config: AccountConfig;
  connected: boolean;
  last_updated: number | null;
  lowest_remaining: number | null;
  balance_display: string | null;
  services: ServiceQuota[];
  error_message: string | null;
}

export interface AppSettings {
  theme: ThemeMode;
  glass_opacity: number;
  enable_refraction: boolean;
  compact_default: boolean;
  expand_trigger: ExpandTrigger;
  edge_docking: boolean;
  fullscreen_auto_hide: boolean;
  click_through: boolean;
  always_on_top: boolean;
  autostart: boolean;
  refresh_interval_secs: number;
  notify_low_quota: boolean;
  low_quota_warning_pct: number;
  low_quota_critical_pct: number;
  notify_reset: boolean;
  agy_path: string | null;
  google_use_sandbox_fallback: boolean;
}

export interface DashboardState {
  accounts: AccountState[];
  settings: AppSettings;
  is_refreshing: boolean;
  is_offline: boolean;
  last_global_refresh: number | null;
  docked_edge: DockEdge | null;
  bridge_registered: boolean;
  bridge_dir: string;
  google_oauth_client_configured: boolean;
}

export const PROVIDER_META: Record<
  AccountKind,
  { name: string; short: string; defaultLabel: string; accent: string; desc: string }
> = {
  open_ai: {
    name: 'OpenAI',
    short: 'GPT',
    defaultLabel: 'ChatGPT Plus',
    accent: '#10a37f',
    desc: 'ChatGPT 与 Codex 统一额度池 (wham/usage)',
  },
  google: {
    name: 'Google',
    short: 'Gemini',
    defaultLabel: 'Gemini Pro',
    accent: '#38bdf8',
    desc: 'Antigravity 开发池 + 独立 Gemini App / 网页端',
  },
  claude: {
    name: 'Claude',
    short: 'Claude',
    defaultLabel: 'Claude Pro',
    accent: '#d97757',
    desc: 'Claude Pro / Max & Claude Code (5h / 7d)',
  },
  grok: {
    name: 'Grok',
    short: 'Grok',
    defaultLabel: 'SuperGrok',
    accent: '#a3a3a3',
    desc: 'xAI SuperGrok / Grok Build (Token 或网页桥接)',
  },
  copilot: {
    name: 'Copilot',
    short: 'Copilot',
    defaultLabel: 'GitHub Copilot',
    accent: '#818cf8',
    desc: 'GitHub Copilot 高级请求 / Chat 月度配额',
  },
  deep_seek: {
    name: 'DeepSeek',
    short: 'DS',
    defaultLabel: 'DeepSeek API',
    accent: '#60a5fa',
    desc: '官方 API 账户余额查询 (CNY / USD)',
  },
  open_router: {
    name: 'OpenRouter',
    short: 'OR',
    defaultLabel: 'OpenRouter',
    accent: '#34d399',
    desc: 'OpenRouter Credits 总额与已用额度',
  },
  moonshot: {
    name: 'Moonshot',
    short: 'Kimi',
    defaultLabel: 'Kimi API',
    accent: '#2dd4bf',
    desc: 'Moonshot / Kimi 开放平台可用余额 (.cn / .ai)',
  },
  custom: {
    name: '自定义 AI',
    short: 'AI',
    defaultLabel: '自定义服务',
    accent: '#fbbf24',
    desc: '任意 HTTPS JSON 余额 / 百分比接口',
  },
};
