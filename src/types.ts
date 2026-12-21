export type AccountKind =
  | 'open_ai'
  | 'google'
  | 'claude'
  | 'grok'
  | 'copilot'
  | 'cursor'
  | 'zhipu'
  | 'mini_max'
  | 'deep_seek'
  | 'open_router'
  | 'moonshot'
  | 'silicon_flow'
  | 'one_api'
  | 'open_ai_api'
  | 'anthropic_api'
  | 'mistral'
  | 'perplexity'
  | 'together'
  | 'muse'
  | 'manus'
  | 'poe'
  | 'xai_api'
  | 'eleven_labs'
  | 'custom';

export type ProviderCategory = 'subscription' | 'cn_api' | 'global_api' | 'gateway';

export const PROVIDER_CATEGORIES: { id: ProviderCategory; label: string }[] = [
  { id: 'subscription', label: '订阅与编码' },
  { id: 'cn_api', label: '国产平台' },
  { id: 'global_api', label: '海外账单' },
  { id: 'gateway', label: '聚合与通用' },
];

export type AgyMode = 'auto' | 'o_auth_cloud_code' | 'local_cli';
export type QuotaStatus = 'live' | 'cached' | 'auth_required' | 'unavailable' | 'error';
export type QuotaProvenance = 'official_api' | 'browser_bridge' | 'local_cli' | 'none';
export type ErrorKind =
  | 'auth_expired'
  | 'rate_limited'
  | 'bridge_disconnected'
  | 'identity_mismatch'
  | 'schema_changed'
  | 'timeout'
  | 'network_offline'
  | 'config_required'
  | 'unknown';
export type ThemeMode = 'system' | 'dark' | 'light';
export type AccentPreset =
  | 'azure'
  | 'iris'
  | 'mint'
  | 'sakura'
  | 'amber'
  | 'emerald'
  | 'coral'
  | 'graphite'
  | 'custom';
export type GlassStyle = 'liquid' | 'frosted' | 'pure';

export interface QuotaHistoryPoint {
  service_id: string;
  window_id: string;
  remaining_percent: number;
  resets_at: number | null;
  sampled_at: number;
}
export type ExpandTrigger = 'hover' | 'click';
export type DockEdge = 'left' | 'right' | 'top' | 'bottom';

export const MAX_BROWSER_SLOT = 15;

export interface SlotConflict {
  kind: AccountKind;
  slot: number;
  account_ids: string[];
  account_labels: string[];
}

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
  config_version?: number;
  discovery_source?: string | null;
  provider_subject?: string | null;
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
  error_kind?: ErrorKind | null;
  retry_after_secs?: number | null;
}

export interface AccountState {
  config: AccountConfig;
  connected: boolean;
  last_updated: number | null;
  lowest_remaining: number | null;
  active_lowest_remaining?: number | null;
  has_past_reset?: boolean;
  scoped_model_exhausted?: boolean;
  last_applied_seq?: number;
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
  privacy_mode?: boolean;
  pause_polling?: boolean;
  tray_only_mode?: boolean;
  history_retention_days?: number;
  pinned_account_ids?: string[];
  accent_preset?: AccentPreset;
  accent_color?: string;
  glass_style?: GlassStyle;
}

export interface DiscoveredItem {
  account_id: string;
  kind: AccountKind;
  label: string;
  source: string;
  status: string;
}

export interface DiscoveryReport {
  newly_connected: DiscoveredItem[];
  detected_hints: DiscoveredItem[];
  agy_cli_found: boolean;
}

export interface DashboardState {
  accounts: AccountState[];
  settings: AppSettings;
  is_refreshing: boolean;
  is_offline: boolean;
  last_global_refresh: number | null;
  docked_edge: DockEdge | null;
  bridge_registered: boolean;
  bridge_connected: boolean;
  bridge_last_seen: number | null;
  bridge_dir: string;
  bridge_extension_dir: string;
  google_oauth_client_configured: boolean;
  agy_cli_detected: boolean;
  active_agy_email: string | null;
  slot_conflicts?: SlotConflict[];
  degraded_count?: number;
  ignored_discovery_sources?: string[];
}

export const PROVIDER_META: Record<
  AccountKind,
  {
    name: string;
    short: string;
    defaultLabel: string;
    accent: string;
    desc: string;
    category: ProviderCategory;
    hint: string;
    keyUrl?: string;
  }
> = {
  open_ai: {
    name: 'OpenAI',
    short: 'GPT',
    defaultLabel: 'ChatGPT',
    accent: '#10a37f',
    desc: 'ChatGPT 与 Codex 统一额度池 (wham/usage)',
    category: 'subscription',
    hint: '自动识别 ~/.codex/auth.json',
    keyUrl: 'https://chatgpt.com',
  },
  google: {
    name: 'Google',
    short: 'Gemini',
    defaultLabel: 'Gemini',
    accent: '#38bdf8',
    desc: 'Antigravity 开发池 + 独立 Gemini App / 网页端',
    category: 'subscription',
    hint: '主号自动读取 / 网页桥接',
    keyUrl: 'https://gemini.google.com',
  },
  claude: {
    name: 'Claude',
    short: 'Claude',
    defaultLabel: 'Claude',
    accent: '#d97757',
    desc: 'Claude Pro / Max & Claude Code (5h / 7d)',
    category: 'subscription',
    hint: '自动识别 ~/.claude',
    keyUrl: 'https://claude.ai/settings/usage',
  },
  grok: {
    name: 'Grok',
    short: 'Grok',
    defaultLabel: 'Grok',
    accent: '#a3a3a3',
    desc: 'SuperGrok / Grok Build / Grok Bot 统一周度池（CLI、Token 或网页桥接）',
    category: 'subscription',
    hint: 'CLI / Token / 网页桥接',
    keyUrl: 'https://grok.com',
  },
  muse: {
    name: 'Meta Muse',
    short: 'Muse',
    defaultLabel: 'Muse',
    accent: '#0ea5e9',
    desc: 'Meta Muse Code 订阅（muse usage --json 或 dca: 设备码 Token）',
    category: 'subscription',
    hint: 'CLI 或 dca: Token',
    keyUrl: 'https://dev.meta.ai',
  },
  manus: {
    name: 'Cue / Manus',
    short: 'Manus',
    defaultLabel: 'Manus',
    accent: '#10b981',
    desc: 'Cue / Manus 总积分、月度/周期积分与每日刷新进度',
    category: 'subscription',
    hint: 'session_id Cookie',
    keyUrl: 'https://manus.im/app',
  },
  copilot: {
    name: 'Copilot',
    short: 'Copilot',
    defaultLabel: 'Copilot',
    accent: '#818cf8',
    desc: 'GitHub Copilot 高级请求 / Chat 月度配额',
    category: 'subscription',
    hint: '自动识别 gh / Copilot',
    keyUrl: 'https://github.com/settings/tokens',
  },
  cursor: {
    name: 'Cursor',
    short: 'Cursor',
    defaultLabel: 'Cursor',
    accent: '#94a3b8',
    desc: '个人套餐用量 (Session Cookie) 或团队账单 Admin API',
    category: 'subscription',
    hint: 'Cookie / Admin Key',
    keyUrl: 'https://cursor.com/dashboard?tab=usage',
  },
  zhipu: {
    name: '智谱 GLM',
    short: 'GLM',
    defaultLabel: '智谱 GLM',
    accent: '#3b82f6',
    desc: '智谱 BigModel / Z.ai GLM Coding Plan (5h / 周 / MCP)',
    category: 'cn_api',
    hint: 'API Key (.cn / z.ai)',
    keyUrl: 'https://open.bigmodel.cn/usercenter/apikeys',
  },
  mini_max: {
    name: 'MiniMax',
    short: 'MiniMax',
    defaultLabel: 'MiniMax',
    accent: '#f43f5e',
    desc: 'MiniMax / 海螺 Coding Plan (5h / 周度窗口)',
    category: 'cn_api',
    hint: 'Coding Plan API Key',
    keyUrl: 'https://platform.minimaxi.com/user-center/basic-information/interface-key',
  },
  deep_seek: {
    name: 'DeepSeek',
    short: 'DS',
    defaultLabel: 'DeepSeek',
    accent: '#60a5fa',
    desc: '官方 API 账户余额查询 (CNY / USD)',
    category: 'cn_api',
    hint: 'API Key',
    keyUrl: 'https://platform.deepseek.com/api_keys',
  },
  moonshot: {
    name: 'Moonshot',
    short: 'Kimi',
    defaultLabel: 'Kimi',
    accent: '#2dd4bf',
    desc: 'Kimi 开放平台余额 (.cn / .ai) 及 Kimi Code 订阅窗口',
    category: 'cn_api',
    hint: 'API Key / Kimi Code Key',
    keyUrl: 'https://platform.moonshot.cn/console/api-keys',
  },
  silicon_flow: {
    name: '硅基流动',
    short: 'SF',
    defaultLabel: '硅基流动',
    accent: '#7c3aed',
    desc: '硅基流动 .cn / .com 官方账户余额（含充值与赠金）',
    category: 'cn_api',
    hint: 'API Key',
    keyUrl: 'https://cloud.siliconflow.cn/account/ak',
  },
  open_ai_api: {
    name: 'OpenAI API',
    short: 'OAI API',
    defaultLabel: 'OpenAI API',
    accent: '#14b8a6',
    desc: 'Organization Costs API 本月消费（需 sk-admin Key）',
    category: 'global_api',
    hint: 'Admin Key (sk-admin-...)',
    keyUrl: 'https://platform.openai.com/settings/organization/admin-keys',
  },
  anthropic_api: {
    name: 'Anthropic API',
    short: 'Ant API',
    defaultLabel: 'Anthropic API',
    accent: '#e07a5f',
    desc: 'Admin Cost Report 本月消费（需 sk-ant-admin Key）',
    category: 'global_api',
    hint: 'Admin Key (sk-ant-admin-...)',
    keyUrl: 'https://console.anthropic.com/settings/admin-keys',
  },
  mistral: {
    name: 'Mistral AI',
    short: 'Mistral',
    defaultLabel: 'Mistral',
    accent: '#f97316',
    desc: 'Mistral Admin Usage 本月消费（Enterprise Key）',
    category: 'global_api',
    hint: 'Admin API Key',
    keyUrl: 'https://console.mistral.ai/api-keys',
  },
  perplexity: {
    name: 'Perplexity',
    short: 'PPLX',
    defaultLabel: 'Perplexity',
    accent: '#06b6d4',
    desc: 'Analytics Credit Usage 本月消费（Org Key）',
    category: 'global_api',
    hint: 'Org Analytics Key',
    keyUrl: 'https://www.perplexity.ai/settings/api',
  },
  together: {
    name: 'Together AI',
    short: 'Together',
    defaultLabel: 'Together',
    accent: '#6366f1',
    desc: 'Billing Usage API 本月消费（Org Key）',
    category: 'global_api',
    hint: 'API Key',
    keyUrl: 'https://api.together.xyz/settings/api-keys',
  },
  xai_api: {
    name: 'xAI API',
    short: 'xAI API',
    defaultLabel: 'xAI API',
    accent: '#71717a',
    desc: 'xAI API Console 预付余额（独立于 SuperGrok / Grok Build）',
    category: 'global_api',
    hint: 'Team ID + Mgmt Key',
    keyUrl: 'https://console.x.ai',
  },
  eleven_labs: {
    name: 'ElevenLabs',
    short: '11Labs',
    defaultLabel: 'ElevenLabs',
    accent: '#f59e0b',
    desc: '官方语音合成本月字符配额剩余百分比与重置时间',
    category: 'global_api',
    hint: 'xi-api-key',
    keyUrl: 'https://elevenlabs.io/app/settings/api-keys',
  },
  poe: {
    name: 'Poe',
    short: 'Poe',
    defaultLabel: 'Poe',
    accent: '#a855f7',
    desc: 'Poe 官方 API 当前计算点数余额 (current_point_balance)',
    category: 'gateway',
    hint: 'POE API Key',
    keyUrl: 'https://poe.com/api_key',
  },
  open_router: {
    name: 'OpenRouter',
    short: 'OR',
    defaultLabel: 'OpenRouter',
    accent: '#34d399',
    desc: 'OpenRouter Credits 总额与已用额度',
    category: 'gateway',
    hint: 'API Key',
    keyUrl: 'https://openrouter.ai/settings/keys',
  },
  one_api: {
    name: 'One-API 网关',
    short: 'Relay',
    defaultLabel: '中转网关',
    accent: '#8b5cf6',
    desc: '兼容 New-API / One-API / AIHubMix / LiteLLM 账单与余量',
    category: 'gateway',
    hint: 'Base URL + Token',
  },
  custom: {
    name: '自定义 AI',
    short: 'AI',
    defaultLabel: '自定义 AI',
    accent: '#f59e0b',
    desc: '任意 HTTPS JSON 余额 / 百分比接口',
    category: 'gateway',
    hint: 'URL + JSON 路径',
  },
};

/**
 * Natural naming across unlimited accounts of every AI provider:
 * 1st account has NO number (`ChatGPT`, `Gemini`, `Claude`, `Muse`),
 * 2nd+ appends Arabic numerals (`Gemini 2`, `Gemini 3`, ...), filling the smallest unused gap.
 */
export function nextNaturalAccountLabel(
  kind: AccountKind,
  accounts: { config: { kind: AccountKind; label: string } }[],
): string {
  const base = PROVIDER_META[kind].defaultLabel;
  const legacyFirst = `${base} 1`;
  const hasBase = accounts.some((acc) => {
    if (acc.config.kind !== kind) return false;
    const lbl = acc.config.label.trim();
    return lbl === base || lbl === legacyFirst;
  });
  if (!hasBase) return base;
  const prefix = `${base} `;
  const used = new Set<number>();
  for (const acc of accounts) {
    if (acc.config.kind !== kind) continue;
    if (acc.config.label.startsWith(prefix)) {
      const n = Number(acc.config.label.slice(prefix.length).trim());
      if (Number.isInteger(n) && n >= 2) used.add(n);
    }
  }
  let n = 2;
  while (used.has(n)) n += 1;
  return `${base} ${n}`;
}
