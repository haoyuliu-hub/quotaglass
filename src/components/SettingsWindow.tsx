import { useEffect, useMemo, useRef, useState } from 'react';
import { Button, Glass, SegmentedControl, Slider, Switch } from 'glisse';
import { AnimatePresence, LayoutGroup, motion, useReducedMotion } from 'motion/react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Bell,
  BookOpen,
  Check,
  ClipboardPaste,
  ExternalLink,
  FolderOpen,
  Globe,
  KeyRound,
  Plus,
  RefreshCw,
  RotateCcw,
  ScanSearch,
  Search,
  ShieldCheck,
  Sliders,
  Trash2,
  Users,
} from 'lucide-react';
import {
  type AccentPreset,
  type AccountConfig,
  type AccountKind,
  type AppSettings,
  type DashboardState,
  type DiscoveryReport,
  type GlassStyle,
  MAX_BROWSER_SLOT,
  PROVIDER_CATEGORIES,
  PROVIDER_META,
  type ProviderCategory,
  type ThemeMode,
  nextNaturalAccountLabel,
} from '../types';
import {
  type QuotaThresholds,
  accountMetricLabel,
  applyThemeWithSuppression,
  quotaTone,
} from '../utils/format';
import {
  COLOR_PRESETS,
  DEFAULT_ACCENT_COLOR,
  DEFAULT_ACCENT_PRESET,
  DEFAULT_GLASS_STYLE,
  GLASS_STYLES,
  normalizeHexColor,
  resolveAccentHex,
} from '../utils/theme';
import { detectProviderFromToken } from '../utils/keyDetect';
import { ProviderGlyph } from './BrandIcons';
import {
  LIQUID_EASE,
  LIQUID_SPRING,
  LiquidChevron,
  LiquidDisclosure,
} from './LiquidMotion';

type SectionId = 'accounts' | 'appearance' | 'notifications' | 'bridge' | 'guide' | 'about';
type GuideFilter = 'all' | 'island' | 'settings' | 'shortcuts' | 'tech';

const ALL_KINDS: AccountKind[] = [
  'open_ai',
  'google',
  'claude',
  'cursor',
  'grok',
  'muse',
  'manus',
  'copilot',
  'zhipu',
  'mini_max',
  'deep_seek',
  'moonshot',
  'silicon_flow',
  'open_ai_api',
  'anthropic_api',
  'mistral',
  'perplexity',
  'together',
  'xai_api',
  'eleven_labs',
  'open_router',
  'poe',
  'one_api',
  'custom',
];

const ORG_SPEND_KINDS = new Set<AccountKind>([
  'open_ai_api',
  'anthropic_api',
  'mistral',
  'perplexity',
  'together',
]);

const RELAY_PRESETS = [
  { label: 'New-API / One-API', url: 'https://api.example.com', name: 'New-API 网关' },
  { label: 'AIHubMix', url: 'https://aihubmix.com', name: 'AIHubMix' },
  { label: 'LiteLLM 本地', url: 'http://127.0.0.1:4000', name: 'LiteLLM 本地网关' },
];

function sanitizeTokenInput(raw: string): string {
  let value = raw.trim();
  if (
    value.length >= 2 &&
    ((value.startsWith('"') && value.endsWith('"')) ||
      (value.startsWith("'") && value.endsWith("'")))
  ) {
    value = value.slice(1, -1).trim();
  }
  if (/^bearer\s+/i.test(value)) {
    value = value.replace(/^bearer\s+/i, '').trim();
  }
  return value;
}

export function SettingsWindow() {
  const [dashboard, setDashboard] = useState<DashboardState | null>(null);
  const [tab, setTab] = useState<SectionId>('accounts');
  const [guideFilter, setGuideFilter] = useState<GuideFilter>('all');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [showOAuthClient, setShowOAuthClient] = useState(false);
  const [showBridgeGuide, setShowBridgeGuide] = useState(false);

  const [newCategory, setNewCategory] = useState<ProviderCategory>('subscription');
  const [pickerQuery, setPickerQuery] = useState('');
  const [newKind, setNewKind] = useState<AccountKind>('cursor');
  const [newLabel, setNewLabel] = useState('');
  const [smartPasteDraft, setSmartPasteDraft] = useState('');
  const [isScanning, setIsScanning] = useState(false);
  const [showAddForm, setShowAddForm] = useState(false);
  const reduceMotion = useReducedMotion();
  const pollTimerRef = useRef<number | null>(null);

  const [tokenDrafts, setTokenDrafts] = useState<Record<string, string>>({});
  const [labelDrafts, setLabelDrafts] = useState<Record<string, string>>({});
  const [confirmAction, setConfirmAction] = useState<{
    id: string;
    type: 'delete' | 'unbind';
  } | null>(null);
  const [pendingSlotRebind, setPendingSlotRebind] = useState<{
    account: AccountConfig;
    slot: number;
    ownerLabel: string;
  } | null>(null);
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');
  const [hexDraft, setHexDraft] = useState(DEFAULT_ACCENT_COLOR);
  const colorCommitTimerRef = useRef<number | null>(null);

  const thresholds = useMemo<QuotaThresholds>(
    () => ({
      warnPct: dashboard?.settings.low_quota_warning_pct ?? 20,
      critPct: dashboard?.settings.low_quota_critical_pct ?? 5,
    }),
    [dashboard?.settings.low_quota_warning_pct, dashboard?.settings.low_quota_critical_pct],
  );

  const primaryGoogleId = useMemo(() => {
    if (!dashboard) return null;
    const googles = [...dashboard.accounts]
      .filter((a) => a.config.kind === 'google')
      .sort((a, b) => a.config.sort_order - b.config.sort_order || a.config.id.localeCompare(b.config.id));
    if (dashboard.active_agy_email) {
      const em = dashboard.active_agy_email.trim().toLowerCase();
      const matched = googles.find((a) => a.config.email?.trim().toLowerCase() === em);
      if (matched) return matched.config.id;
      const unnamed = googles.find((a) => !a.config.email && a.config.agy_mode !== 'o_auth_cloud_code');
      return unnamed?.config.id ?? null;
    }
    return googles[0]?.config.id ?? null;
  }, [dashboard]);

  const detectedFromPaste = useMemo(
    () => detectProviderFromToken(smartPasteDraft),
    [smartPasteDraft],
  );

  const pickerKinds = useMemo(() => {
    const q = pickerQuery.trim().toLowerCase();
    if (q) {
      return ALL_KINDS.filter((k) => {
        const meta = PROVIDER_META[k];
        return (
          meta.name.toLowerCase().includes(q) ||
          meta.short.toLowerCase().includes(q) ||
          meta.desc.toLowerCase().includes(q) ||
          k.includes(q)
        );
      });
    }
    return ALL_KINDS.filter((k) => PROVIDER_META[k].category === newCategory);
  }, [newCategory, pickerQuery]);

  useEffect(() => {
    document.body.classList.add('settings-mode');
    void invoke<DashboardState>('get_dashboard_state').then((snap) => {
      setDashboard(snap);
      setHexDraft(resolveAccentHex(snap.settings.accent_preset, snap.settings.accent_color));
      applyThemeWithSuppression(
        snap.settings.theme,
        snap.settings.glass_opacity,
        snap.settings.enable_refraction,
        {
          accentPreset: snap.settings.accent_preset,
          accentColor: snap.settings.accent_color,
          glassStyle: snap.settings.glass_style,
        },
      );
    });
    void invoke<string | null>('take_focus_account_id').then((focusId) => {
      if (focusId) {
        setTab('accounts');
        setExpandedIds((prev) => ({ ...prev, [focusId]: true }));
      }
    });
    const unlisten = listen<DashboardState>('dashboard-updated', (e) => {
      setDashboard(e.payload);
      setHexDraft(resolveAccentHex(e.payload.settings.accent_preset, e.payload.settings.accent_color));
      applyThemeWithSuppression(
        e.payload.settings.theme,
        e.payload.settings.glass_opacity,
        e.payload.settings.enable_refraction,
        {
          accentPreset: e.payload.settings.accent_preset,
          accentColor: e.payload.settings.accent_color,
          glassStyle: e.payload.settings.glass_style,
        },
      );
    });
    const unlistenFocus = listen<string>('focus-account', (e) => {
      if (e.payload) {
        setTab('accounts');
        setExpandedIds((prev) => ({ ...prev, [e.payload]: true }));
      }
    });
    return () => {
      document.body.classList.remove('settings-mode');
      if (pollTimerRef.current != null) window.clearInterval(pollTimerRef.current);
      if (colorCommitTimerRef.current != null) window.clearTimeout(colorCommitTimerRef.current);
      void unlisten.then((fn) => fn());
      void unlistenFocus.then((fn) => fn());
    };
  }, []);

  // Poll bridge heartbeat every 2.5s while the 3-step guide or Bridge tab is open and waiting.
  useEffect(() => {
    if (!dashboard || dashboard.bridge_connected) return;
    if (!showBridgeGuide && tab !== 'bridge') return;
    const id = window.setInterval(() => {
      void invoke<DashboardState>('get_dashboard_state').then(setDashboard);
    }, 2500);
    return () => window.clearInterval(id);
  }, [dashboard?.bridge_connected, showBridgeGuide, tab]);

  const startShortAutoPoll = () => {
    if (pollTimerRef.current != null) window.clearInterval(pollTimerRef.current);
    let ticks = 0;
    pollTimerRef.current = window.setInterval(() => {
      ticks += 1;
      void invoke<DashboardState>('refresh_now').then(setDashboard);
      if (ticks >= 12 && pollTimerRef.current != null) {
        window.clearInterval(pollTimerRef.current);
        pollTimerRef.current = null;
      }
    }, 5000);
  };

  const handleScanLocal = async () => {
    setIsScanning(true);
    try {
      const report = await invoke<DiscoveryReport>('scan_local_accounts');
      if (report.newly_connected.length > 0) {
        const names = report.newly_connected.map((i) => i.label).join('、');
        flash('ok', `已自动连接：${names}`);
      } else if (report.detected_hints.length > 0) {
        flash('ok', report.detected_hints[0].source);
      } else {
        flash('ok', '扫描完成，未发现新的本地凭证');
      }
    } catch (e) {
      flash('err', String(e));
    } finally {
      setIsScanning(false);
    }
  };

  const handleQuickAddFromPaste = async () => {
    if (!dashboard || !detectedFromPaste) return;
    const raw = sanitizeTokenInput(smartPasteDraft);
    const kind = detectedFromPaste.kind;
    const label = newLabel.trim() || nextNaturalAccountLabel(kind, dashboard.accounts);
    const id = `${kind}-${Date.now()}`;
    const cfg: AccountConfig = {
      id,
      kind,
      label,
      email: null,
      plan_label: null,
      enabled: true,
      sort_order: dashboard.accounts.length,
      google_browser_slot: null, // Backend allocates smallest unused slot cleanly.
      agy_mode: 'auto',
      agy_profile_dir: null,
      enable_legacy_gemini_cli: false,
      region: detectedFromPaste.region ?? null,
      custom_endpoint: null,
      custom_json_path: null,
      custom_unit: null,
    };
    setBusyId(id);
    try {
      await invoke<DashboardState>('upsert_account', { account: cfg });
      if (kind !== 'open_ai' && kind !== 'google' && kind !== 'claude') {
        const updated = await invoke<DashboardState>('save_account_api_key', {
          accountId: id,
          kind,
          token: raw,
        });
        setDashboard(updated);
      }
      setSmartPasteDraft('');
      setNewLabel('');
      setShowAddForm(false);
      setExpandedIds((prev) => ({ ...prev, [id]: true }));
      flash('ok', `已自动识别并添加 ${label}`);
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handlePasteAndConnect = async (accountId: string, kind: AccountKind) => {
    try {
      const clip = await navigator.clipboard.readText();
      const token = sanitizeTokenInput(clip);
      if (!token) {
        flash('err', '剪贴板为空，请先复制 Key / Token');
        return;
      }
      setBusyId(accountId);
      const updated = await invoke<DashboardState>('save_account_api_key', {
        accountId,
        kind,
        token,
      });
      setDashboard(updated);
      setTokenDrafts((prev) => ({ ...prev, [accountId]: '' }));
      flash('ok', '已从剪贴板粘贴并完成校验');
    } catch (e) {
      flash('err', `无法读取剪贴板或校验失败：${String(e)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleLaunchAgyLogin = async (accountId: string) => {
    setBusyId(accountId);
    try {
      const msg = await invoke<string>('launch_agy_login', { accountId });
      flash('ok', msg);
      startShortAutoPoll();
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleOpenExternal = async (url: string, autoPoll = false) => {
    try {
      await invoke('open_external_url', { url });
      if (autoPoll) startShortAutoPoll();
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleCopyText = async (text: string, okMsg: string) => {
    try {
      await invoke('copy_text_to_clipboard', { text });
      flash('ok', okMsg);
    } catch {
      try {
        await navigator.clipboard.writeText(text);
        flash('ok', okMsg);
      } catch (e) {
        flash('err', `复制失败：${String(e)}`);
      }
    }
  };

  const handleOpenExtensionsPage = async () => {
    try {
      await invoke<string>('open_browser_extensions_page');
      setShowBridgeGuide(true);
      flash('ok', '已打开 extension 文件夹并复制路径，按下方 3 步拖入 Chrome / Edge 即可');
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleImportGoogleClientJson = async () => {
    const selected = await open({
      title: '选择 Google Cloud 下载的 Desktop OAuth JSON (client_secret_*.json)',
      filters: [{ name: 'JSON', extensions: ['json'] }],
    });
    if (!selected || typeof selected !== 'string') return;
    try {
      const updated = await invoke<DashboardState>('import_google_oauth_client_json', {
        filePath: selected,
      });
      setDashboard(updated);
      flash('ok', '已导入 Google OAuth 客户端！现在可为任意多个 Google 账号并发独立登录');
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleOpenAllWebPages = async () => {
    try {
      const count = await invoke<number>('open_all_web_quota_pages');
      flash('ok', `已打开 ${count} 个网页额度标签页，同步中...`);
      startShortAutoPoll();
    } catch (e) {
      flash('err', String(e));
    }
  };

  const flash = (kind: 'ok' | 'err', text: string) => {
    setNotice({ kind, text });
    window.setTimeout(() => setNotice(null), 4000);
  };

  const toggleExpanded = (id: string) => {
    setExpandedIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const updateSettings = async (patch: Partial<AppSettings>) => {
    if (!dashboard) return;
    const next = { ...dashboard.settings, ...patch };
    try {
      const updated = await invoke<DashboardState>('save_settings', { settings: next });
      setDashboard(updated);
      setHexDraft(resolveAccentHex(updated.settings.accent_preset, updated.settings.accent_color));
      applyThemeWithSuppression(
        updated.settings.theme,
        updated.settings.glass_opacity,
        updated.settings.enable_refraction,
        {
          accentPreset: updated.settings.accent_preset,
          accentColor: updated.settings.accent_color,
          glassStyle: updated.settings.glass_style,
        },
      );
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleRefreshAccount = async (accountId: string) => {
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('refresh_account', { accountId });
      setDashboard(updated);
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleCreateAccount = async () => {
    if (!dashboard) return;
    const label = newLabel.trim() || nextNaturalAccountLabel(newKind, dashboard.accounts);
    const id = `${newKind}-${Date.now()}`;
    const cfg: AccountConfig = {
      id,
      kind: newKind,
      label,
      email: null,
      plan_label: null,
      enabled: true,
      sort_order: dashboard.accounts.length,
      google_browser_slot: null, // Backend allocates smallest unused slot cleanly.
      agy_mode: 'auto',
      agy_profile_dir: null,
      enable_legacy_gemini_cli: false,
      region:
        newKind === 'moonshot' || newKind === 'zhipu' || newKind === 'mini_max' || newKind === 'silicon_flow'
          ? 'cn'
          : newKind === 'cursor'
            ? 'personal'
            : null,
      custom_endpoint: newKind === 'custom' || newKind === 'one_api' ? '' : null,
      custom_json_path: newKind === 'custom' ? 'data.balance' : newKind === 'one_api' ? '' : null,
      custom_unit: newKind === 'custom' ? 'USD' : null,
    };
    try {
      const updated = await invoke<DashboardState>('upsert_account', { account: cfg });
      setDashboard(updated);
      setNewLabel('');
      setShowAddForm(false);
      setExpandedIds((prev) => ({ ...prev, [id]: true }));
      flash('ok', `已添加 ${label}`);
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleUpsertAccount = async (cfg: AccountConfig, forceRebindSlot = false) => {
    try {
      const updated = await invoke<DashboardState>('upsert_account', {
        account: cfg,
        forceRebindSlot,
      });
      setDashboard(updated);
      setPendingSlotRebind(null);
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleConfirmUnbind = async (accountId: string, kind: AccountKind) => {
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('remove_account_credentials', {
        accountId,
        kind,
        stopAutoImport: true,
      });
      setDashboard(updated);
      setConfirmAction(null);
      flash('ok', '已解除绑定并暂停该来源的自动重新导入');
    } catch (e) {
      flash('err', `解除绑定失败：${String(e)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleConfirmDelete = async (accountId: string, label: string) => {
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('delete_account', {
        accountId,
        stopAutoImport: true,
        clearHistory: true,
      });
      setDashboard(updated);
      setConfirmAction(null);
      flash('ok', `已删除「${label}」及其本地快照与历史记录`);
    } catch (e) {
      flash('err', `删除失败：${String(e)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveToken = async (accountId: string, kind: AccountKind) => {
    const token = sanitizeTokenInput(tokenDrafts[accountId] ?? '');
    if (!token) {
      flash('err', '请输入有效的 API Key 或 Token');
      return;
    }
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('save_account_api_key', {
        accountId,
        kind,
        token,
      });
      setDashboard(updated);
      setTokenDrafts((prev) => ({ ...prev, [accountId]: '' }));
      flash('ok', '已保存并完成校验');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleImportFile = async (
    accountId: string,
    command:
      | 'import_codex_local'
      | 'import_claude_local'
      | 'import_grok_local'
      | 'import_muse_local'
      | 'import_google_oauth_json',
    pickFile: boolean,
  ) => {
    let selectedPath: string | null = null;
    if (pickFile) {
      const selected = await open({
        title: '选择本地凭证 JSON 文件',
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (!selected || typeof selected !== 'string') return;
      selectedPath = selected;
    }
    setBusyId(accountId);
    try {
      const payload =
        command === 'import_google_oauth_json'
          ? { accountId, filePath: selectedPath }
          : { accountId, customPath: selectedPath };
      const updated = await invoke<DashboardState>(command, payload);
      setDashboard(updated);
      flash('ok', '凭证已安全导入');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleGoogleLogin = async (accountId: string) => {
    setBusyId(accountId);
    flash('ok', '已打开浏览器，请在页面中选择要绑定的 Google 账号并确认授权...');
    try {
      const updated = await invoke<DashboardState>('start_google_oauth_login', { accountId });
      setDashboard(updated);
      flash('ok', 'Google 账号登录成功，已启用独立后台实时监控');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveOAuthClient = async () => {
    const id = clientId.trim();
    const secret = clientSecret.trim();
    if (!id || !secret) {
      flash('err', '请填写 Client ID 与 Client Secret');
      return;
    }
    try {
      const updated = await invoke<DashboardState>('save_google_oauth_client_config', {
        clientId: id,
        clientSecret: secret,
      });
      setDashboard(updated);
      setClientId('');
      setClientSecret('');
      setShowOAuthClient(false);
      flash('ok', '已保存 OAuth 客户端配置');
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleRegisterBridge = async () => {
    try {
      await invoke<string>('register_browser_bridge');
      flash('ok', '已注册浏览器桥接主机');
    } catch (e) {
      flash('err', String(e));
    }
  };

  if (!dashboard) {
    return (
      <div style={{ padding: 36, color: 'var(--text-secondary)', fontSize: 13 }}>
        正在加载设置...
      </div>
    );
  }

  const navItems: { id: SectionId; label: string; icon: React.ReactNode }[] = [
    { id: 'accounts', label: '账号', icon: <Users size={15} /> },
    { id: 'appearance', label: '外观', icon: <Sliders size={15} /> },
    { id: 'notifications', label: '通知', icon: <Bell size={15} /> },
    { id: 'bridge', label: '网页桥接', icon: <Globe size={15} /> },
    { id: 'guide', label: '使用说明', icon: <BookOpen size={15} /> },
    { id: 'about', label: '关于', icon: <ShieldCheck size={15} /> },
  ];

  const bridgeSteps = [
    {
      title: '复制并打开 chrome://extensions',
      detail: 'Chrome 会忽略外部命令行传来的 chrome:// 参数。点上方「复制 chrome://extensions」，粘贴到 Chrome / Edge 地址栏并回车，打开右上角「开发者模式」。',
    },
    {
      title: '把自动弹出的 extension 文件夹拖进浏览器',
      detail: '点「打开扩展文件夹」后会在资源管理器高亮选中 extension 文件夹（路径也已自动复制）；直接拖拽到扩展管理页，或点「加载已解压的扩展程序」后 Ctrl+V。',
    },
    {
      title: '打开 Gemini / Grok 网页自动连通',
      detail: '扩展加载后会在几秒内自动握手，上方状态变为绿色「扩展已连通 ✓」。再点「打开全部网页槽位」即可同时采集 /u/0、/u/1、/u/2、… 无限账号邮箱与 5h / 7d 额度。',
    },
  ];

  return (
    <div style={{ position: 'relative', height: '100vh', overflow: 'hidden' }}>
      <div className="settings-backdrop" data-glisse-backdrop="" />

      <div
        style={{
          position: 'relative',
          zIndex: 1,
          display: 'grid',
          gridTemplateColumns: '200px minmax(0, 1fr)',
          height: '100vh',
        }}
      >
        {/* Floating glass sidebar (glass reserved for chrome & controls) */}
        <aside style={{ padding: '16px 12px', display: 'flex', flexDirection: 'column' }}>
          <Glass
            variant="regular"
            style={{
              height: '100%',
              borderRadius: 18,
              padding: '16px 10px',
              display: 'flex',
              flexDirection: 'column',
              gap: 3,
              backgroundColor: 'var(--sidebar-glass-bg)',
              border: '1px solid var(--inset-group-border)',
            }}
          >
            <div style={{ padding: '2px 11px 16px' }}>
              <div style={{ fontSize: 15.5, fontWeight: 700, letterSpacing: '-0.025em' }}>
                QuotaGlass
              </div>
              <div className="tabular-nums" style={{ fontSize: 11.5, color: 'var(--text-tertiary)', marginTop: 2 }}>
                {dashboard.accounts.length} 个账号
              </div>
            </div>

            <LayoutGroup id="settings-nav">
              {navItems.map((item) => {
                const active = tab === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className="qg-nav-item"
                    data-active={active}
                    onClick={() => setTab(item.id)}
                  >
                    {active && (
                      <motion.span
                        layoutId="qg-nav-lens"
                        className="qg-nav-lens"
                        transition={reduceMotion ? { duration: 0.01 } : LIQUID_SPRING}
                      />
                    )}
                    <span className="qg-nav-inner">
                      <span className="qg-nav-icon" style={{ display: 'flex', flexShrink: 0 }}>
                        {item.icon}
                      </span>
                      <span>{item.label}</span>
                    </span>
                  </button>
                );
              })}
            </LayoutGroup>
          </Glass>
        </aside>

        {/* Plain Inset Grouped workspace */}
        <main className="island-scroll island-scroll-fade" style={{ padding: '22px 28px 36px 16px' }}>
          <div style={{ maxWidth: 660, width: '100%', display: 'flex', flexDirection: 'column' }}>
            <AnimatePresence>
              {notice && (
                <motion.div
                  key="qg-notice"
                  initial={reduceMotion ? { opacity: 1 } : { opacity: 0, y: -6, scale: 0.98 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: -4, scale: 0.99 }}
                  transition={{ duration: reduceMotion ? 0.01 : 0.18, ease: LIQUID_EASE }}
                  className={notice.kind === 'ok' ? 'badge-ok' : 'badge-crit'}
                  style={{ padding: '8px 13px', borderRadius: 12, fontSize: 12.5, fontWeight: 520, marginBottom: 14 }}
                >
                  {notice.text}
                </motion.div>
              )}
            </AnimatePresence>

            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={tab}
                initial={reduceMotion ? { opacity: 1 } : { opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: -4 }}
                transition={{ duration: reduceMotion ? 0.01 : 0.18, ease: LIQUID_EASE }}
                style={{ display: 'flex', flexDirection: 'column' }}
              >

            {tab === 'accounts' && (
              <>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: 16 }}>
                  <h1 style={{ fontSize: 22, fontWeight: 700, margin: 0, letterSpacing: '-0.025em' }}>
                    账号
                  </h1>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <Button
                      size="sm"
                      icon={<ScanSearch size={13.5} className={isScanning ? 'spin-slow' : ''} />}
                      disabled={isScanning}
                      style={{ whiteSpace: 'nowrap', flexShrink: 0 }}
                      onClick={() => void handleScanLocal()}
                    >
                      {isScanning ? '扫描中' : '扫描本机'}
                    </Button>
                    <Button
                      variant="filled"
                      size="sm"
                      className="qg-primary-btn"
                      icon={<Plus size={14} />}
                      style={{ whiteSpace: 'nowrap', flexShrink: 0 }}
                      onClick={() => setShowAddForm((v) => !v)}
                    >
                      添加账号
                    </Button>
                  </div>
                </div>

                <LiquidDisclosure open={showAddForm}>
                  <div
                    className="qg-inset-group"
                    style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 12, marginBottom: 18 }}
                  >
                    {/* Smart quick-paste auto-detector */}
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 7,
                        padding: '7px 10px',
                        borderRadius: 10,
                        background: 'var(--glass-surface)',
                        border: detectedFromPaste ? '1px solid var(--accent-focus)' : '1px solid var(--glass-border-subtle)',
                      }}
                    >
                      <ClipboardPaste size={13.5} style={{ color: 'var(--accent-focus)', flexShrink: 0 }} />
                      <input
                        style={{
                          flex: 1,
                          border: 'none',
                          background: 'transparent',
                          color: 'var(--text-primary)',
                          fontSize: 12,
                          outline: 'none',
                          minWidth: 0,
                        }}
                        placeholder="智能粘贴：粘贴任意 Key / Cursor Cookie 自动识别平台..."
                        value={smartPasteDraft}
                        onChange={(e) => {
                          const val = e.target.value;
                          setSmartPasteDraft(val);
                          const hit = detectProviderFromToken(val);
                          if (hit) {
                            setNewKind(hit.kind);
                            setNewCategory(PROVIDER_META[hit.kind].category);
                          }
                        }}
                      />
                      {detectedFromPaste && (
                        <Button
                          variant="filled"
                          size="sm"
                          className="qg-primary-btn"
                          style={{ whiteSpace: 'nowrap', flexShrink: 0 }}
                          onClick={() => void handleQuickAddFromPaste()}
                        >
                          一键连接 {PROVIDER_META[detectedFromPaste.kind].short}
                        </Button>
                      )}
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
                      <SegmentedControl
                        aria-label="协议分类"
                        items={PROVIDER_CATEGORIES.map((c) => ({ value: c.id, label: c.label }))}
                        value={newCategory}
                        onValueChange={(v) => {
                          const cat = v as ProviderCategory;
                          setNewCategory(cat);
                          setPickerQuery('');
                          const first = ALL_KINDS.find((k) => PROVIDER_META[k].category === cat);
                          if (first) setNewKind(first);
                        }}
                      />
                      <div style={{ position: 'relative', flex: '1 1 160px', minWidth: 150 }}>
                        <Search
                          size={12}
                          style={{
                            position: 'absolute',
                            left: 9,
                            top: '50%',
                            transform: 'translateY(-50%)',
                            color: 'var(--text-tertiary)',
                            pointerEvents: 'none',
                          }}
                        />
                        <input
                          className="qg-input"
                          style={{ width: '100%', paddingLeft: 27, paddingTop: 5, paddingBottom: 5, fontSize: 11.5 }}
                          placeholder="搜索 24 类协议..."
                          value={pickerQuery}
                          onChange={(e) => setPickerQuery(e.target.value)}
                        />
                      </div>
                    </div>

                    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 7 }}>
                      {pickerKinds.map((k) => {
                        const meta = PROVIDER_META[k];
                        const active = newKind === k;
                        return (
                          <button
                            key={k}
                            type="button"
                            className="qg-provider-tile"
                            data-active={active}
                            onClick={() => setNewKind(k)}
                          >
                            <span style={{ color: meta.accent, display: 'flex', flexShrink: 0 }}>
                              <ProviderGlyph kind={k} size={14} />
                            </span>
                            <div style={{ minWidth: 0 }}>
                              <div style={{ fontSize: 12, fontWeight: active ? 620 : 520, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                {meta.name}
                              </div>
                              <div style={{ fontSize: 10, color: 'var(--text-tertiary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                {meta.hint}
                              </div>
                            </div>
                          </button>
                        );
                      })}
                    </div>

                    <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)', lineHeight: 1.45 }}>
                      {PROVIDER_META[newKind].desc}
                    </div>

                    <div style={{ display: 'flex', gap: 8 }}>
                      <input
                        className="qg-input"
                        style={{ flex: 1 }}
                        placeholder={`名称（默认：${nextNaturalAccountLabel(newKind, dashboard.accounts)}）`}
                        value={newLabel}
                        onChange={(e) => setNewLabel(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') void handleCreateAccount();
                        }}
                      />
                      <Button variant="filled" size="sm" className="qg-primary-btn" onClick={() => void handleCreateAccount()}>
                        添加
                      </Button>
                      <Button size="sm" onClick={() => setShowAddForm(false)}>
                        取消
                      </Button>
                    </div>
                  </div>
                </LiquidDisclosure>

                {/* Unified Inset Grouped accounts list */}
                {dashboard.accounts.length === 0 ? (
                  <div
                    className="qg-inset-group"
                    style={{
                      padding: '32px 20px',
                      textAlign: 'center',
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      gap: 10,
                    }}
                  >
                    <div style={{ fontSize: 14, fontWeight: 620 }}>还没有配置任何账号</div>
                    <div style={{ fontSize: 12.5, color: 'var(--text-tertiary)', maxWidth: 380, lineHeight: 1.55 }}>
                      QuotaGlass 不再内置任何默认演示账号。点击「扫描本机」自动导入已登录的 AI 工具，或点「添加账号」从 24 类协议中自由添加。
                    </div>
                    <div style={{ display: 'flex', gap: 8, marginTop: 4 }}>
                      <Button
                        variant="filled"
                        size="sm"
                        className="qg-primary-btn"
                        icon={<ScanSearch size={13.5} />}
                        onClick={() => void handleScanLocal()}
                      >
                        扫描本机
                      </Button>
                      <Button size="sm" icon={<Plus size={13.5} />} onClick={() => setShowAddForm(true)}>
                        手动添加账号
                      </Button>
                    </div>
                  </div>
                ) : (
                <div className="qg-inset-group">
                  {dashboard.accounts.map((acc, idx) => {
                    const kind = acc.config.kind;
                    const meta = PROVIDER_META[kind];
                    const isBusy = busyId === acc.config.id;
                    const isOpen = Boolean(expandedIds[acc.config.id]);
                    const metric = accountMetricLabel(acc);
                    const hasReading = acc.connected && metric !== '—';
                    const isTokenProvider =
                      kind !== 'open_ai' && kind !== 'google' && kind !== 'claude';
                    const isOrgSpendProvider = ORG_SPEND_KINDS.has(kind);

                    return (
                      <div key={acc.config.id}>
                        {idx > 0 && <div className="qg-inset-divider" />}

                        <div style={{ display: 'flex', alignItems: 'center', paddingRight: 10 }}>
                          <button
                            type="button"
                            className="qg-disclosure-row"
                            onClick={() => toggleExpanded(acc.config.id)}
                            aria-expanded={isOpen}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 11, minWidth: 0 }}>
                              <span
                                style={{
                                  width: 30,
                                  height: 30,
                                  borderRadius: 8,
                                  background: 'var(--glass-surface)',
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'center',
                                  color: meta.accent,
                                  flexShrink: 0,
                                }}
                              >
                                <ProviderGlyph kind={kind} size={15} />
                              </span>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ fontSize: 13.5, fontWeight: 580, letterSpacing: '-0.01em' }}>
                                  {acc.config.label}
                                </div>
                                <div
                                  style={{
                                    fontSize: 11.5,
                                    color: 'var(--text-tertiary)',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                  }}
                                >
                                  {acc.config.email ?? (acc.connected ? meta.name : '未连接')}
                                </div>
                              </div>
                            </div>

                            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexShrink: 0 }}>
                              {hasReading ? (
                                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                                  <span
                                    style={{
                                      width: 6,
                                      height: 6,
                                      borderRadius: 999,
                                      background: `var(--quota-${quotaTone(
                                        acc.lowest_remaining,
                                        acc.lowest_remaining != null || acc.balance_display
                                          ? 'live'
                                          : 'auth_required',
                                        thresholds,
                                      )})`,
                                    }}
                                  />
                                  <span className="tabular-nums" style={{ fontSize: 13, fontWeight: 640, color: 'var(--text-primary)' }}>
                                    {metric}
                                  </span>
                                </span>
                              ) : (
                                <span style={{ fontSize: 12, fontWeight: 520, color: 'var(--accent-focus)' }}>
                                  连接
                                </span>
                              )}
                              <span style={{ color: 'var(--text-tertiary)', display: 'flex' }}>
                                <LiquidChevron open={isOpen} size={15} />
                              </span>
                            </div>
                          </button>

                          <button
                            type="button"
                            className="glass-icon-btn"
                            onClick={() => void handleRefreshAccount(acc.config.id)}
                            disabled={isBusy}
                            title="刷新"
                            aria-label={`刷新 ${acc.config.label}`}
                            style={{ flexShrink: 0 }}
                          >
                            <RefreshCw size={13} className={isBusy ? 'spin-slow' : ''} />
                          </button>
                        </div>

                        <LiquidDisclosure open={isOpen}>
                          <div
                            style={{
                              borderTop: '0.5px solid var(--glass-border-subtle)',
                              padding: '13px 16px 12px 56px',
                              display: 'flex',
                              flexDirection: 'column',
                              gap: 12,
                              background: 'var(--glass-surface)',
                            }}
                          >
                            {/* Clean inline nickname editor (no robotic #1/#2 labels) */}
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                              <span style={{ fontSize: 11.5, color: 'var(--text-tertiary)', whiteSpace: 'nowrap' }}>
                                备注名称
                              </span>
                              <input
                                className="qg-input"
                                style={{ flex: 1, padding: '4px 9px', fontSize: 12 }}
                                value={labelDrafts[acc.config.id] ?? acc.config.label}
                                onChange={(e) =>
                                  setLabelDrafts((prev) => ({ ...prev, [acc.config.id]: e.target.value }))
                                }
                                onBlur={() => {
                                  const next = (labelDrafts[acc.config.id] ?? acc.config.label).trim();
                                  if (next && next !== acc.config.label) {
                                    void handleUpsertAccount({ ...acc.config, label: next });
                                  }
                                }}
                                onKeyDown={(e) => {
                                  if (e.key === 'Enter') {
                                    (e.target as HTMLInputElement).blur();
                                  }
                                }}
                              />
                            </div>
                            {kind === 'open_ai' && (
                              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                                <Button
                                  size="sm"
                                  icon={<KeyRound size={13} />}
                                  onClick={() => void handleImportFile(acc.config.id, 'import_codex_local', false)}
                                >
                                  导入本机 Codex 凭证
                                </Button>
                                <Button
                                  size="sm"
                                  onClick={() => void handleImportFile(acc.config.id, 'import_codex_local', true)}
                                >
                                  选择 auth.json
                                </Button>
                              </div>
                            )}

                            {kind === 'claude' && (
                              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                                <Button
                                  size="sm"
                                  icon={<KeyRound size={13} />}
                                  onClick={() => void handleImportFile(acc.config.id, 'import_claude_local', false)}
                                >
                                  导入本机 Claude 凭证
                                </Button>
                                <Button
                                  size="sm"
                                  onClick={() => void handleImportFile(acc.config.id, 'import_claude_local', true)}
                                >
                                  选择凭证 JSON
                                </Button>
                              </div>
                            )}

                            {kind === 'google' && (() => {
                              const isPrimaryGoogle = acc.config.id === primaryGoogleId;
                              const agySvc = acc.services.find((s) => s.service_id === 'antigravity');
                              const agyLive = agySvc?.status === 'live';
                              const agyCached = agySvc?.status === 'cached';
                              const isLoggingIn = busyId === acc.config.id;
                              const canDirectBrowserLogin =
                                dashboard.agy_cli_detected || dashboard.google_oauth_client_configured;
                              return (
                                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                                  {/* Card 1: Antigravity (isolated per-account browser sign-in — zero client_secret.json!) */}
                                  <div
                                    style={{
                                      padding: '11px 13px',
                                      borderRadius: 10,
                                      border: '0.5px solid var(--glass-border-subtle)',
                                      background: 'var(--inset-group-bg)',
                                      display: 'flex',
                                      flexDirection: 'column',
                                      gap: 8,
                                    }}
                                  >
                                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                                      <span style={{ fontSize: 12.5, fontWeight: 620 }}>① Antigravity 开发池</span>
                                      <span
                                        style={{
                                          fontSize: 11,
                                          color: agyLive
                                            ? 'var(--quota-ok)'
                                            : agyCached
                                              ? 'var(--quota-warn)'
                                              : 'var(--text-tertiary)',
                                        }}
                                      >
                                        {agyLive && isPrimaryGoogle
                                          ? '已自动读取本机登录'
                                          : agyLive
                                            ? '独立登录已连接'
                                            : agyCached
                                              ? '缓存中 · 可重新登录'
                                              : '支持无限多账号并发'}
                                      </span>
                                    </div>

                                    {agyLive ? (
                                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                                        <div style={{ fontSize: 11.5, color: 'var(--text-secondary)', lineHeight: 1.5 }}>
                                          {acc.config.email
                                            ? `当前绑定邮箱：${acc.config.email}。静默后台实时监控，独立凭据存放在 Windows 凭据管理器，不干扰其他账号。`
                                            : '已静默连接并实时监控，独立凭据存放在 Windows 凭据管理器，不干扰其他账号。'}
                                        </div>
                                        {canDirectBrowserLogin && (
                                          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                                            <Button
                                              size="sm"
                                              disabled={isLoggingIn}
                                              icon={<RefreshCw size={12.5} className={isLoggingIn ? 'spin-slow' : undefined} />}
                                              onClick={() => void handleGoogleLogin(acc.config.id)}
                                            >
                                              {isLoggingIn ? '等待浏览器授权中...' : '切换 / 重新登录'}
                                            </Button>
                                          </div>
                                        )}
                                      </div>
                                    ) : (
                                      <>
                                        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, alignItems: 'center' }}>
                                          {canDirectBrowserLogin ? (
                                            <>
                                              <Button
                                                variant="filled"
                                                size="sm"
                                                className="qg-primary-btn"
                                                disabled={isLoggingIn}
                                                icon={
                                                  isLoggingIn ? (
                                                    <RefreshCw size={12.5} className="spin-slow" />
                                                  ) : (
                                                    <KeyRound size={13} />
                                                  )
                                                }
                                                onClick={() => void handleGoogleLogin(acc.config.id)}
                                              >
                                                {isLoggingIn ? '等待浏览器授权中...' : '浏览器登录 Google 账号'}
                                              </Button>
                                              {isPrimaryGoogle && dashboard.agy_cli_detected && (
                                                <Button
                                                  size="sm"
                                                  icon={<RefreshCw size={12.5} />}
                                                  onClick={() => void handleLaunchAgyLogin(acc.config.id)}
                                                >
                                                  同步当前主账号
                                                </Button>
                                              )}
                                            </>
                                          ) : (
                                            <>
                                              <Button
                                                variant="filled"
                                                size="sm"
                                                className="qg-primary-btn"
                                                icon={<KeyRound size={13} />}
                                                onClick={() => void handleImportGoogleClientJson()}
                                              >
                                                导入 Google client_secret.json
                                              </Button>
                                              <Button
                                                size="sm"
                                                icon={<ExternalLink size={12} />}
                                                onClick={() =>
                                                  void handleOpenExternal(
                                                    'https://console.cloud.google.com/apis/credentials',
                                                    false,
                                                  )
                                                }
                                              >
                                                获取 OAuth JSON
                                              </Button>
                                              <Button
                                                size="sm"
                                                onClick={() => void handleImportFile(acc.config.id, 'import_google_oauth_json', true)}
                                              >
                                                导入 oauth_creds.json
                                              </Button>
                                            </>
                                          )}
                                        </div>
                                        <div style={{ fontSize: 11, color: 'var(--text-tertiary)', lineHeight: 1.5 }}>
                                          {canDirectBrowserLogin
                                            ? '支持同时添加任意多个 Google 账号（2 个、3 个或 10 个），互不顶号、不退出当前 Antigravity。点击后在浏览器选择该账号即可自动显示邮箱与 5h / 周度额度。'
                                            : '未检测到本机 Antigravity (agy.exe)。安装 Antigravity 后可一键浏览器登录任意多个 Google 账号；也可手动导入 Google Cloud client_secret.json。'}
                                        </div>
                                        {canDirectBrowserLogin && (
                                          <details style={{ fontSize: 11, color: 'var(--text-tertiary)' }}>
                                            <summary style={{ cursor: 'pointer', userSelect: 'none' }}>
                                              高级：导入 OAuth JSON / 企业版凭据
                                            </summary>
                                            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginTop: 8 }}>
                                              <Button
                                                size="sm"
                                                icon={<KeyRound size={12} />}
                                                onClick={() => void handleImportGoogleClientJson()}
                                              >
                                                导入 client_secret.json
                                              </Button>
                                              <Button
                                                size="sm"
                                                icon={<ExternalLink size={12} />}
                                                onClick={() =>
                                                  void handleOpenExternal(
                                                    'https://console.cloud.google.com/apis/credentials',
                                                    false,
                                                  )
                                                }
                                              >
                                                获取 OAuth JSON
                                              </Button>
                                              <Button
                                                size="sm"
                                                onClick={() => void handleImportFile(acc.config.id, 'import_google_oauth_json', true)}
                                              >
                                                导入 oauth_creds.json
                                              </Button>
                                            </div>
                                          </details>
                                        )}
                                      </>
                                    )}
                                  </div>

                                {/* Card 2: Independent Gemini Web (/u/slot) */}
                                <div
                                  style={{
                                    padding: '11px 13px',
                                    borderRadius: 10,
                                    border: '0.5px solid var(--glass-border-subtle)',
                                    background: 'var(--inset-group-bg)',
                                    display: 'flex',
                                    flexDirection: 'column',
                                    gap: 8,
                                  }}
                                >
                                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                                      <span style={{ fontSize: 12.5, fontWeight: 620 }}>② Gemini 网页端额度</span>
                                      <span
                                        style={{
                                          fontSize: 10.5,
                                          fontWeight: 560,
                                          color: dashboard.bridge_connected ? 'var(--quota-ok)' : 'var(--text-tertiary)',
                                        }}
                                      >
                                        {dashboard.bridge_connected ? '· 扩展已连通 ✓' : '· 待加载扩展'}
                                      </span>
                                    </div>
                                    <select
                                      className="qg-select"
                                      style={{ padding: '2px 7px', fontSize: 11.5 }}
                                      value={acc.config.google_browser_slot ?? ''}
                                      onChange={(e) => {
                                        const rawVal = e.target.value;
                                        if (rawVal === '') {
                                          setPendingSlotRebind(null);
                                          void handleUpsertAccount({
                                            ...acc.config,
                                            google_browser_slot: null,
                                          });
                                          return;
                                        }
                                        const chosen = Number(rawVal);
                                        const occupant = dashboard.accounts.find(
                                          (other) =>
                                            other.config.id !== acc.config.id &&
                                            other.config.kind === 'google' &&
                                            other.config.google_browser_slot === chosen,
                                        );
                                        if (occupant) {
                                          setPendingSlotRebind({
                                            account: acc.config,
                                            slot: chosen,
                                            ownerLabel: occupant.config.label,
                                          });
                                        } else {
                                          setPendingSlotRebind(null);
                                          void handleUpsertAccount({
                                            ...acc.config,
                                            google_browser_slot: chosen,
                                          });
                                        }
                                      }}
                                    >
                                      <option value="">未绑定网页槽位</option>
                                      {Array.from({ length: MAX_BROWSER_SLOT + 1 }, (_, n) => {
                                        const occupant = dashboard.accounts.find(
                                          (other) =>
                                            other.config.id !== acc.config.id &&
                                            other.config.kind === 'google' &&
                                            other.config.google_browser_slot === n,
                                        );
                                        return (
                                          <option key={n} value={n}>
                                            槽位 /u/{n}
                                            {occupant ? `（由 ${occupant.config.label} 占用）` : ''}
                                          </option>
                                        );
                                      })}
                                    </select>
                                  </div>
                                  {dashboard.slot_conflicts?.some((c) =>
                                    c.account_ids.includes(acc.config.id),
                                  ) && (
                                    <div
                                      style={{
                                        padding: '7px 10px',
                                        borderRadius: 7,
                                        background: 'rgba(248, 113, 113, 0.12)',
                                        border: '0.5px solid var(--quota-crit)',
                                        fontSize: 11,
                                        color: 'var(--quota-crit)',
                                        lineHeight: 1.5,
                                      }}
                                    >
                                      检测到网页槽位冲突：请为冲突账号选择不同的 /u/N 槽位或解绑其中一个（不会自动覆盖您的名称）。
                                    </div>
                                  )}
                                  {pendingSlotRebind?.account.id === acc.config.id && (
                                    <div
                                      style={{
                                        padding: '8px 10px',
                                        borderRadius: 7,
                                        background: 'var(--glass-surface)',
                                        border: '0.5px solid var(--quota-warn)',
                                        fontSize: 11.5,
                                        display: 'flex',
                                        alignItems: 'center',
                                        justifyContent: 'space-between',
                                        gap: 8,
                                        flexWrap: 'wrap',
                                      }}
                                    >
                                      <span>
                                        槽位 /u/{pendingSlotRebind.slot} 正被「{pendingSlotRebind.ownerLabel}」占用，确认换绑到当前账号？
                                      </span>
                                      <div style={{ display: 'flex', gap: 6 }}>
                                        <Button
                                          size="sm"
                                          variant="filled"
                                          className="qg-primary-btn"
                                          onClick={() =>
                                            void handleUpsertAccount(
                                              {
                                                ...pendingSlotRebind.account,
                                                google_browser_slot: pendingSlotRebind.slot,
                                              },
                                              true,
                                            )
                                          }
                                        >
                                          确认换绑
                                        </Button>
                                        <Button size="sm" onClick={() => setPendingSlotRebind(null)}>
                                          取消
                                        </Button>
                                      </div>
                                    </div>
                                  )}
                                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                                    <Button
                                      size="sm"
                                      disabled={acc.config.google_browser_slot == null}
                                      icon={<ExternalLink size={12.5} />}
                                      onClick={() => {
                                        if (acc.config.google_browser_slot == null) return;
                                        void handleOpenExternal(
                                          `https://gemini.google.com/u/${acc.config.google_browser_slot}`,
                                          true,
                                        );
                                      }}
                                    >
                                      {acc.config.google_browser_slot != null
                                        ? `打开 /u/${acc.config.google_browser_slot} 自动拉取`
                                        : '请先绑定槽位'}
                                    </Button>
                                    <Button
                                      size="sm"
                                      icon={<Globe size={12.5} />}
                                      onClick={() => void handleOpenExtensionsPage()}
                                    >
                                      {dashboard.bridge_connected ? '打开扩展文件夹' : '安装网页桥接扩展'}
                                    </Button>
                                    <Button
                                      size="sm"
                                      onClick={() =>
                                        void handleCopyText(
                                          'chrome://extensions',
                                          '已复制 chrome://extensions，请粘贴到 Chrome 地址栏并开启开发者模式',
                                        )
                                      }
                                    >
                                      复制 chrome://extensions
                                    </Button>
                                  </div>
                                  {(!dashboard.bridge_connected || showBridgeGuide) && (
                                    <div
                                      style={{
                                        padding: '9px 11px',
                                        borderRadius: 8,
                                        background: 'var(--glass-surface)',
                                        border: '0.5px solid var(--glass-border-subtle)',
                                        fontSize: 11,
                                        color: 'var(--text-secondary)',
                                        lineHeight: 1.55,
                                      }}
                                    >
                                      <div>1. 点「复制 chrome://extensions」，粘贴到浏览器地址栏并开启右上角<strong>开发者模式</strong>。</div>
                                      <div>2. 点「安装网页桥接扩展」会弹出 <code>extension</code> 文件夹，直接拖进该浏览器页即可。</div>
                                      <div>3. 再点「打开 /u/{acc.config.google_browser_slot ?? 0} 自动拉取」，几秒内自动握手并显示邮箱与 5h / 7d 额度。</div>
                                    </div>
                                  )}
                                </div>

                                  <SettingToggle
                                    label="启用旧版 Gemini CLI（仅企业 / Workspace）"
                                    checked={acc.config.enable_legacy_gemini_cli}
                                    onChange={(checked) =>
                                      void handleUpsertAccount({
                                        ...acc.config,
                                        enable_legacy_gemini_cli: checked,
                                      })
                                    }
                                  />
                                </div>
                              );
                            })()}

                            {isTokenProvider && (
                              <div style={{ display: 'flex', flexDirection: 'column', gap: 9 }}>
                                {kind === 'moonshot' && (
                                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12, gap: 8, flexWrap: 'wrap' }}>
                                    <span style={{ color: 'var(--text-secondary)' }}>模式 / 区域</span>
                                    <SegmentedControl
                                      aria-label="Moonshot 模式"
                                      items={[
                                        { value: 'cn', label: '国内 (.cn)' },
                                        { value: 'ai', label: '国际 (.ai)' },
                                        { value: 'kimi_code', label: 'Kimi Code' },
                                      ]}
                                      value={acc.config.region ?? 'cn'}
                                      onValueChange={(region) =>
                                        void handleUpsertAccount({ ...acc.config, region })
                                      }
                                    />
                                  </div>
                                )}

                                {(kind === 'zhipu' || kind === 'mini_max' || kind === 'silicon_flow') && (
                                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12 }}>
                                    <span style={{ color: 'var(--text-secondary)' }}>节点</span>
                                    <SegmentedControl
                                      aria-label={`${meta.name} 节点`}
                                      items={[
                                        { value: 'cn', label: '国内 (.cn)' },
                                        { value: 'global', label: '国际 (Global)' },
                                      ]}
                                      value={acc.config.region ?? 'cn'}
                                      onValueChange={(region) =>
                                        void handleUpsertAccount({ ...acc.config, region })
                                      }
                                    />
                                  </div>
                                )}

                                {kind === 'cursor' && (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12 }}>
                                      <span style={{ color: 'var(--text-secondary)' }}>模式</span>
                                      <SegmentedControl
                                        aria-label="Cursor 模式"
                                        items={[
                                          { value: 'personal', label: '个人订阅' },
                                          { value: 'team', label: 'Team Admin' },
                                        ]}
                                        value={acc.config.region ?? 'personal'}
                                        onValueChange={(region) =>
                                          void handleUpsertAccount({ ...acc.config, region })
                                        }
                                      />
                                    </div>
                                    {acc.config.region === 'team' && (
                                      <input
                                        className="qg-input"
                                        placeholder="月预算上限 USD（选填，填后显示百分比）"
                                        value={acc.config.custom_unit ?? ''}
                                        onChange={(e) =>
                                          void handleUpsertAccount({
                                            ...acc.config,
                                            custom_unit: e.target.value.trim() || null,
                                          })
                                        }
                                      />
                                    )}
                                  </div>
                                )}

                                {kind === 'one_api' && (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
                                    <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                                      {RELAY_PRESETS.map((preset) => (
                                        <button
                                          key={preset.label}
                                          type="button"
                                          className="qg-link-btn"
                                          style={{
                                            padding: '2px 7px',
                                            background: 'var(--glass-surface-hover)',
                                            border: '0.5px solid var(--glass-border-subtle)',
                                          }}
                                          onClick={() =>
                                            void handleUpsertAccount({
                                              ...acc.config,
                                              custom_endpoint: preset.url,
                                            })
                                          }
                                        >
                                          {preset.label}
                                        </button>
                                      ))}
                                    </div>
                                    <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr', gap: 7 }}>
                                      <input
                                        className="qg-input"
                                        placeholder="https://api.example.com"
                                        value={acc.config.custom_endpoint ?? ''}
                                        onChange={(e) =>
                                          void handleUpsertAccount({
                                            ...acc.config,
                                            custom_endpoint: e.target.value.trim(),
                                          })
                                        }
                                      />
                                      <input
                                        className="qg-input"
                                        placeholder="New-Api-User ID (选填)"
                                        value={acc.config.custom_json_path ?? ''}
                                        onChange={(e) =>
                                          void handleUpsertAccount({
                                            ...acc.config,
                                            custom_json_path: e.target.value.trim() || null,
                                          })
                                        }
                                      />
                                    </div>
                                  </div>
                                )}

                                {isOrgSpendProvider && (
                                  <input
                                    className="qg-input"
                                    placeholder="月预算上限 USD（选填，例如 100；填后显示百分比）"
                                    value={acc.config.custom_unit ?? ''}
                                    onChange={(e) =>
                                      void handleUpsertAccount({
                                        ...acc.config,
                                        custom_unit: e.target.value.trim() || null,
                                      })
                                    }
                                  />
                                )}

                                {kind === 'custom' && (
                                  <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr 0.7fr', gap: 7 }}>
                                    <input
                                      className="qg-input"
                                      placeholder="https://api.example.com/v1/balance"
                                      value={acc.config.custom_endpoint ?? ''}
                                      onChange={(e) =>
                                        void handleUpsertAccount({
                                          ...acc.config,
                                          custom_endpoint: e.target.value.trim(),
                                        })
                                      }
                                    />
                                    <input
                                      className="qg-input"
                                      placeholder="data.balance"
                                      value={acc.config.custom_json_path ?? ''}
                                      onChange={(e) =>
                                        void handleUpsertAccount({
                                          ...acc.config,
                                          custom_json_path: e.target.value.trim(),
                                        })
                                      }
                                    />
                                    <input
                                      className="qg-input"
                                      placeholder="USD / %"
                                      value={acc.config.custom_unit ?? ''}
                                      onChange={(e) =>
                                        void handleUpsertAccount({
                                          ...acc.config,
                                          custom_unit: e.target.value.trim(),
                                        })
                                      }
                                    />
                                  </div>
                                )}

                                {kind === 'xai_api' && (
                                  <input
                                    className="qg-input"
                                    placeholder="xAI Team ID（必填，在 console.x.ai 账单页查看）"
                                    value={acc.config.custom_json_path ?? ''}
                                    onChange={(e) =>
                                      void handleUpsertAccount({
                                        ...acc.config,
                                        custom_json_path: e.target.value.trim() || null,
                                      })
                                    }
                                  />
                                )}

                                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                                  <input
                                    type="password"
                                    className="qg-input"
                                    style={{ flex: 1, minWidth: 180 }}
                                    placeholder={
                                      kind === 'cursor' && acc.config.region !== 'team'
                                        ? '粘贴 WorkosCursorSessionToken Cookie 值'
                                        : kind === 'manus'
                                          ? '粘贴 Manus session_id 或完整 Cookie'
                                          : kind === 'muse'
                                            ? '粘贴 Meta Muse dca: 设备码 Token'
                                            : kind === 'xai_api'
                                              ? '粘贴 xAI Management API Key'
                                              : `粘贴 ${meta.name} API Key 或 Token`
                                    }
                                    value={tokenDrafts[acc.config.id] ?? ''}
                                    onChange={(e) =>
                                      setTokenDrafts((prev) => ({
                                        ...prev,
                                        [acc.config.id]: e.target.value,
                                      }))
                                    }
                                    onKeyDown={(e) => {
                                      if (e.key === 'Enter') void handleSaveToken(acc.config.id, kind);
                                    }}
                                  />
                                  <Button
                                    variant="filled"
                                    size="sm"
                                    className="qg-primary-btn"
                                    icon={<ClipboardPaste size={12.5} />}
                                    onClick={() => void handlePasteAndConnect(acc.config.id, kind)}
                                  >
                                    粘贴并连接
                                  </Button>
                                  <Button size="sm" onClick={() => void handleSaveToken(acc.config.id, kind)}>
                                    保存
                                  </Button>
                                  {meta.keyUrl && (
                                    <button
                                      type="button"
                                      className="qg-link-btn"
                                      style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}
                                      onClick={() => void handleOpenExternal(meta.keyUrl!, false)}
                                    >
                                      获取 Key <ExternalLink size={11} />
                                    </button>
                                  )}
                                  {kind === 'grok' && (
                                    <Button
                                      size="sm"
                                      onClick={() => void handleImportFile(acc.config.id, 'import_grok_local', false)}
                                    >
                                      导入本机凭证
                                    </Button>
                                  )}
                                  {kind === 'muse' && (
                                    <Button
                                      size="sm"
                                      onClick={() => void handleImportFile(acc.config.id, 'import_muse_local', false)}
                                    >
                                      导入本机 Muse 凭证
                                    </Button>
                                  )}
                                </div>
                                {kind === 'grok' && (
                                  <div style={{ fontSize: 11, color: 'var(--text-tertiary)', lineHeight: 1.5 }}>
                                    {acc.config.google_browser_slot === 0
                                      ? '网页桥接回退已绑定到此账号（槽位 0）。Grok 网页桥接当前仅支持 1 个浏览器会话；如需监控更多 Grok 账号，请使用独立 API Token。'
                                      : 'Grok 网页桥接仅支持单个浏览器会话（槽位 0）；此账号请配置独立 Token 或 ~/.grok/auth.json。'}
                                  </div>
                                )}
                              </div>
                            )}

                            <div
                              style={{
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 8,
                                paddingTop: 6,
                                borderTop: '0.5px solid var(--glass-border-subtle)',
                              }}
                            >
                              {confirmAction?.id === acc.config.id ? (
                                <div
                                  style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'space-between',
                                    gap: 8,
                                    flexWrap: 'wrap',
                                    padding: '7px 10px',
                                    borderRadius: 8,
                                    background: 'rgba(248, 113, 113, 0.08)',
                                    border: '0.5px solid var(--quota-crit)',
                                    fontSize: 11.5,
                                  }}
                                >
                                  <span style={{ color: 'var(--text-primary)' }}>
                                    {confirmAction.type === 'delete'
                                      ? '确认删除？将清除凭据、缓存与历史记录，并停止自动重新导入该来源。'
                                      : '确认解除绑定？将清除本地凭据与缓存，并暂停自动重新导入（可手动「扫描本机」恢复）。'}
                                  </span>
                                  <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
                                    <Button
                                      size="sm"
                                      disabled={isBusy}
                                      onClick={() =>
                                        confirmAction.type === 'delete'
                                          ? void handleConfirmDelete(acc.config.id, acc.config.label)
                                          : void handleConfirmUnbind(acc.config.id, acc.config.kind)
                                      }
                                    >
                                      {confirmAction.type === 'delete' ? '确认删除' : '确认解绑'}
                                    </Button>
                                    <Button size="sm" onClick={() => setConfirmAction(null)}>
                                      取消
                                    </Button>
                                  </div>
                                </div>
                              ) : (
                                <div
                                  style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'flex-end',
                                    gap: 4,
                                  }}
                                >
                                  {acc.connected && (
                                    <button
                                      type="button"
                                      className="qg-ghost-danger"
                                      disabled={isBusy}
                                      onClick={() =>
                                        setConfirmAction({ id: acc.config.id, type: 'unbind' })
                                      }
                                    >
                                      解除绑定
                                    </button>
                                  )}
                                  <button
                                    type="button"
                                    className="qg-ghost-danger"
                                    disabled={isBusy}
                                    onClick={() =>
                                      setConfirmAction({ id: acc.config.id, type: 'delete' })
                                    }
                                  >
                                    <Trash2 size={12.5} />
                                    删除
                                  </button>
                                </div>
                              )}
                            </div>
                          </div>
                        </LiquidDisclosure>
                      </div>
                    );
                  })}
                </div>
                )}

                {/* Separated Advanced section (Proximity & Similarity laws) */}
                <div className="qg-section-label">高级</div>
                <div className="qg-inset-group">
                  <button
                    type="button"
                    className="qg-disclosure-row"
                    onClick={() => setShowOAuthClient((v) => !v)}
                    aria-expanded={showOAuthClient}
                  >
                    <span style={{ fontSize: 13.5, fontWeight: 540, color: 'var(--text-primary)' }}>
                      Google OAuth 客户端
                    </span>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <span
                        style={{
                          fontSize: 12,
                          color: dashboard.google_oauth_client_configured ? 'var(--quota-ok)' : 'var(--text-tertiary)',
                        }}
                      >
                        {dashboard.google_oauth_client_configured ? '已配置' : '可选'}
                      </span>
                      <span style={{ color: 'var(--text-tertiary)', display: 'flex' }}>
                        <LiquidChevron open={showOAuthClient} size={15} />
                      </span>
                    </div>
                  </button>
                  <LiquidDisclosure open={showOAuthClient}>
                    <div
                      style={{
                        borderTop: '0.5px solid var(--glass-border-subtle)',
                        padding: '13px 16px 14px',
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 10,
                        background: 'var(--glass-surface)',
                      }}
                    >
                      <p style={{ fontSize: 12, color: 'var(--text-tertiary)', margin: 0, lineHeight: 1.5 }}>
                        若未自动检测到本地客户端，可填入自建 Desktop OAuth Client ID 与 Secret。
                      </p>
                      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                        <input
                          className="qg-input"
                          placeholder="Client ID"
                          value={clientId}
                          onChange={(e) => setClientId(e.target.value)}
                        />
                        <input
                          className="qg-input"
                          type="password"
                          placeholder="Client Secret"
                          value={clientSecret}
                          onChange={(e) => setClientSecret(e.target.value)}
                        />
                      </div>
                      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                        <Button size="sm" onClick={() => void handleSaveOAuthClient()}>
                          保存客户端
                        </Button>
                        <Button
                          size="sm"
                          icon={<KeyRound size={12.5} />}
                          onClick={() => void handleImportGoogleClientJson()}
                        >
                          导入 client_secret.json
                        </Button>
                      </div>
                    </div>
                  </LiquidDisclosure>
                  {(dashboard.ignored_discovery_sources?.length ?? 0) > 0 && (
                    <>
                      <div className="qg-inset-divider-full" />
                      <div style={{ padding: '12px 16px', display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <div style={{ fontSize: 12.5, fontWeight: 560, color: 'var(--text-primary)' }}>
                          已忽略的自动发现来源 ({dashboard.ignored_discovery_sources!.length})
                        </div>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                          {dashboard.ignored_discovery_sources!.map((src) => (
                            <div
                              key={src}
                              style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, fontSize: 11.5 }}
                            >
                              <code style={{ color: 'var(--text-secondary)' }}>{src}</code>
                              <Button
                                size="sm"
                                onClick={() =>
                                  void invoke<DashboardState>('restore_ignored_discovery_source', {
                                    sourceKey: src,
                                  })
                                    .then((updated) => {
                                      setDashboard(updated);
                                      flash('ok', `已恢复自动发现来源：${src}`);
                                    })
                                    .catch((e) => flash('err', String(e)))
                                }
                              >
                                恢复
                              </Button>
                            </div>
                          ))}
                        </div>
                      </div>
                    </>
                  )}
                </div>
              </>
            )}

            {tab === 'appearance' && (
              <>
                <h1 style={{ fontSize: 22, fontWeight: 700, margin: '0 0 2px', letterSpacing: '-0.025em' }}>
                  外观
                </h1>

                <div className="qg-section-label">实时预览</div>
                <div className="qg-theme-preview">
                  <div className="qg-preview-pill">
                    <span
                      style={{
                        width: 14,
                        height: 14,
                        borderRadius: 999,
                        border: '2.5px solid var(--quota-short-ok)',
                        boxShadow: 'inset 0 0 0 2px var(--glass-bg)',
                      }}
                    />
                    <span
                      style={{
                        width: 14,
                        height: 14,
                        borderRadius: 999,
                        border: '2.5px solid var(--accent-focus)',
                        boxShadow: 'inset 0 0 0 2px var(--glass-bg)',
                      }}
                    />
                    <span
                      style={{
                        width: 14,
                        height: 14,
                        borderRadius: 999,
                        border: '2.5px solid var(--quota-ok)',
                        boxShadow: 'inset 0 0 0 2px var(--glass-bg)',
                      }}
                    />
                    <span
                      style={{
                        width: 6,
                        height: 6,
                        borderRadius: 999,
                        background: 'var(--accent-focus)',
                        marginLeft: 2,
                      }}
                    />
                  </div>
                  <div className="qg-preview-card">
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                      <span style={{ fontSize: 12.5, fontWeight: 620, color: 'var(--text-primary)' }}>
                        QuotaGlass · {GLASS_STYLES.find((g) => g.id === (dashboard.settings.glass_style ?? DEFAULT_GLASS_STYLE))?.name}
                      </span>
                      <span
                        style={{
                          fontSize: 11,
                          fontWeight: 600,
                          color: '#fff',
                          background: 'var(--accent-focus)',
                          boxShadow: 'var(--primary-btn-shadow)',
                          borderRadius: 999,
                          padding: '2px 9px',
                        }}
                      >
                        当前主题色
                      </span>
                    </div>
                    <div style={{ height: 5, borderRadius: 999, background: 'var(--glass-track)', overflow: 'hidden' }}>
                      <div style={{ width: '74%', height: '100%', borderRadius: 999, background: 'var(--accent-focus)' }} />
                    </div>
                    <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 11, color: 'var(--text-tertiary)' }}>
                      <span>玻璃不透明度 {Math.round(dashboard.settings.glass_opacity * 100)}%</span>
                      <span className="tabular-nums">{resolveAccentHex(dashboard.settings.accent_preset, dashboard.settings.accent_color).toUpperCase()}</span>
                    </div>
                  </div>
                </div>

                <div className="qg-section-label">主题配色</div>
                <div className="qg-inset-group" style={{ padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 14 }}>
                  <div className="qg-swatch-grid">
                    {COLOR_PRESETS.map((preset) => {
                      const active = (dashboard.settings.accent_preset ?? DEFAULT_ACCENT_PRESET) === preset.id;
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          className="qg-swatch-btn"
                          data-active={active}
                          onClick={() => {
                            if (colorCommitTimerRef.current != null) window.clearTimeout(colorCommitTimerRef.current);
                            setHexDraft(preset.hex);
                            void updateSettings({
                              accent_preset: preset.id as AccentPreset,
                              accent_color: preset.hex,
                            });
                          }}
                        >
                          <span className="qg-swatch-dot" style={{ background: preset.hex }}>
                            {active && <Check size={12} color="#fff" strokeWidth={2.8} />}
                          </span>
                          <span>{preset.name}</span>
                        </button>
                      );
                    })}
                  </div>

                  <div className="qg-inset-divider-full" style={{ marginLeft: 0 }} />

                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 9 }}>
                      <input
                        type="color"
                        aria-label="自定义主题色取色器"
                        className="qg-color-input"
                        value={resolveAccentHex(
                          dashboard.settings.accent_preset === 'custom' ? 'custom' : dashboard.settings.accent_preset,
                          hexDraft,
                        )}
                        onChange={(e) => {
                          const picked = normalizeHexColor(e.target.value, DEFAULT_ACCENT_COLOR);
                          setHexDraft(picked);
                          applyThemeWithSuppression(
                            dashboard.settings.theme,
                            dashboard.settings.glass_opacity,
                            dashboard.settings.enable_refraction,
                            {
                              accentPreset: 'custom',
                              accentColor: picked,
                              glassStyle: dashboard.settings.glass_style,
                            },
                          );
                          if (colorCommitTimerRef.current != null) window.clearTimeout(colorCommitTimerRef.current);
                          colorCommitTimerRef.current = window.setTimeout(() => {
                            void updateSettings({ accent_preset: 'custom', accent_color: picked });
                          }, 160);
                        }}
                      />
                      <input
                        className="qg-input tabular-nums"
                        aria-label="自定义主题色 Hex"
                        placeholder="#0a84ff"
                        value={hexDraft}
                        style={{ width: 96, padding: '5px 8px', fontSize: 12 }}
                        onChange={(e) => {
                          const raw = e.target.value;
                          setHexDraft(raw);
                          if (/^#?[0-9a-fA-F]{6}$/.test(raw.trim())) {
                            const normalized = normalizeHexColor(raw);
                            applyThemeWithSuppression(
                              dashboard.settings.theme,
                              dashboard.settings.glass_opacity,
                              dashboard.settings.enable_refraction,
                              {
                                accentPreset: 'custom',
                                accentColor: normalized,
                                glassStyle: dashboard.settings.glass_style,
                              },
                            );
                            if (colorCommitTimerRef.current != null) window.clearTimeout(colorCommitTimerRef.current);
                            colorCommitTimerRef.current = window.setTimeout(() => {
                              void updateSettings({ accent_preset: 'custom', accent_color: normalized });
                            }, 200);
                          }
                        }}
                        onBlur={() => {
                          const normalized = normalizeHexColor(
                            hexDraft,
                            resolveAccentHex(dashboard.settings.accent_preset, dashboard.settings.accent_color),
                          );
                          setHexDraft(normalized);
                        }}
                      />
                      <span style={{ fontSize: 12, color: 'var(--text-tertiary)' }}>
                        自由选色（自动平衡明暗对比）
                      </span>
                    </div>
                    <Button
                      size="sm"
                      onClick={() => {
                        if (colorCommitTimerRef.current != null) window.clearTimeout(colorCommitTimerRef.current);
                        setHexDraft(DEFAULT_ACCENT_COLOR);
                        void updateSettings({
                          accent_preset: DEFAULT_ACCENT_PRESET,
                          accent_color: DEFAULT_ACCENT_COLOR,
                          glass_style: DEFAULT_GLASS_STYLE,
                        });
                      }}
                    >
                      <RotateCcw size={12} /> 恢复默认
                    </Button>
                  </div>
                </div>

                <div className="qg-section-label">玻璃质感</div>
                <div className="qg-style-grid">
                  {GLASS_STYLES.map((style) => {
                    const active = (dashboard.settings.glass_style ?? DEFAULT_GLASS_STYLE) === style.id;
                    return (
                      <button
                        key={style.id}
                        type="button"
                        className="qg-style-card"
                        data-active={active}
                        onClick={() => void updateSettings({ glass_style: style.id as GlassStyle })}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: '100%' }}>
                          <span style={{ fontSize: 13, fontWeight: 620 }}>{style.name}</span>
                          {active && <Check size={13} style={{ color: 'var(--accent-focus)' }} strokeWidth={2.6} />}
                        </div>
                        <span style={{ fontSize: 11.5, color: 'var(--text-tertiary)', lineHeight: 1.4 }}>
                          {style.desc}
                        </span>
                      </button>
                    );
                  })}
                </div>

                <div className="qg-section-label">外观与材质</div>
                <div className="qg-inset-group">
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
                    <span>主题</span>
                    <SegmentedControl
                      aria-label="外观主题"
                      items={[
                        { value: 'system', label: '跟随系统' },
                        { value: 'dark', label: '深色' },
                        { value: 'light', label: '浅色' },
                      ]}
                      value={dashboard.settings.theme}
                      onValueChange={(v) => void updateSettings({ theme: v as ThemeMode })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px', display: 'flex', flexDirection: 'column', gap: 7, fontSize: 13 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                      <span>玻璃不透明度</span>
                      <span className="tabular-nums" style={{ color: 'var(--text-tertiary)' }}>
                        {Math.round(dashboard.settings.glass_opacity * 100)}%
                      </span>
                    </div>
                    <Slider
                      aria-label="玻璃不透明度"
                      min={45}
                      max={99}
                      step={1}
                      value={Math.round(dashboard.settings.glass_opacity * 100)}
                      onValueChange={(v) => void updateSettings({ glass_opacity: v / 100 })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="光学折射边缘"
                      checked={dashboard.settings.enable_refraction}
                      onChange={(v) => void updateSettings({ enable_refraction: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="默认紧凑视图"
                      checked={dashboard.settings.compact_default}
                      onChange={(v) => void updateSettings({ compact_default: v })}
                    />
                  </div>
                </div>

                <div className="qg-section-label">悬浮窗行为</div>
                <div className="qg-inset-group">
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
                    <span>展开方式</span>
                    <SegmentedControl
                      aria-label="展开触发方式"
                      items={[
                        { value: 'click', label: '点击' },
                        { value: 'hover', label: '悬停' },
                      ]}
                      value={dashboard.settings.expand_trigger}
                      onValueChange={(v) => void updateSettings({ expand_trigger: v as 'hover' | 'click' })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="屏幕边缘吸附"
                      checked={dashboard.settings.edge_docking}
                      onChange={(v) => void updateSettings({ edge_docking: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="全屏自动隐藏"
                      checked={dashboard.settings.fullscreen_auto_hide}
                      onChange={(v) => void updateSettings({ fullscreen_auto_hide: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="窗口置顶"
                      checked={dashboard.settings.always_on_top}
                      onChange={(v) => void updateSettings({ always_on_top: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="鼠标穿透"
                      checked={dashboard.settings.click_through}
                      onChange={(v) => void updateSettings({ click_through: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="隐私演示模式（隐藏邮箱、余额与标签）"
                      checked={Boolean(dashboard.settings.privacy_mode)}
                      onChange={(v) => void updateSettings({ privacy_mode: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
                    <span>多屏 / 异常位置恢复</span>
                    <Button
                      size="sm"
                      onClick={() =>
                        void invoke('rescue_island_window')
                          .then(() => flash('ok', '已将悬浮窗重置到主屏顶部'))
                          .catch((e) => flash('err', String(e)))
                      }
                    >
                      找回悬浮窗
                    </Button>
                  </div>
                </div>

                <div className="qg-section-label">本地工具</div>
                <div className="qg-inset-group" style={{ padding: '12px 16px' }}>
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 12.5, color: 'var(--text-secondary)' }}>
                    自定义 agy.exe 路径
                    <input
                      className="qg-input"
                      placeholder="留空自动检测"
                      value={dashboard.settings.agy_path ?? ''}
                      onChange={(e) => void updateSettings({ agy_path: e.target.value.trim() || null })}
                    />
                  </label>
                </div>
              </>
            )}

            {tab === 'notifications' && (
              <>
                <h1 style={{ fontSize: 22, fontWeight: 700, margin: '0 0 2px', letterSpacing: '-0.025em' }}>
                  通知
                </h1>

                <div className="qg-section-label">数据同步</div>
                <div className="qg-inset-group">
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
                    <span>刷新周期</span>
                    <select
                      className="qg-select"
                      value={dashboard.settings.refresh_interval_secs}
                      onChange={(e) =>
                        void updateSettings({ refresh_interval_secs: Number(e.target.value) })
                      }
                    >
                      <option value={120}>每 2 分钟</option>
                      <option value={300}>每 5 分钟</option>
                      <option value={600}>每 10 分钟</option>
                      <option value={900}>每 15 分钟</option>
                    </select>
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="开机自启"
                      checked={dashboard.settings.autostart}
                      onChange={(v) => void updateSettings({ autostart: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="暂停自动采集（仅保留手动刷新）"
                      checked={Boolean(dashboard.settings.pause_polling)}
                      onChange={(v) => void updateSettings({ pause_polling: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
                    <span>历史记录保留</span>
                    <SegmentedControl
                      aria-label="历史记录保留"
                      items={[
                        { value: '0', label: '仅最新' },
                        { value: '7', label: '7 天' },
                        { value: '30', label: '30 天' },
                      ]}
                      value={String(dashboard.settings.history_retention_days ?? 30)}
                      onValueChange={(v) => void updateSettings({ history_retention_days: Number(v) })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap', fontSize: 13 }}>
                    <span>数据管理</span>
                    <div style={{ display: 'flex', gap: 8 }}>
                      <Button
                        size="sm"
                        onClick={() =>
                          void invoke<string>('export_safe_preferences')
                            .then((json) => handleCopyText(json, '已复制脱敏偏好配置 JSON'))
                            .catch((e) => flash('err', String(e)))
                        }
                      >
                        导出偏好
                      </Button>
                      <Button
                        size="sm"
                        onClick={() =>
                          void invoke<number>('clear_quota_history')
                            .then((n) => flash('ok', `已清空 ${n} 条历史记录`))
                            .catch((e) => flash('err', String(e)))
                        }
                      >
                        清空历史
                      </Button>
                    </div>
                  </div>
                </div>

                <div className="qg-section-label">提醒通知</div>
                <div className="qg-inset-group">
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="低额度提醒"
                      checked={dashboard.settings.notify_low_quota}
                      onChange={(v) => void updateSettings({ notify_low_quota: v })}
                    />
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px', display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                      <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: 'var(--text-secondary)' }}>
                        预警阈值 (%)
                        <input
                          className="qg-input tabular-nums"
                          type="number"
                          min={0}
                          max={100}
                          value={dashboard.settings.low_quota_warning_pct}
                          onChange={(e) => {
                            const raw = Number(e.target.value);
                            if (!Number.isFinite(raw)) return;
                            const warn = Math.max(0, Math.min(100, Math.round(raw)));
                            const crit = Math.min(dashboard.settings.low_quota_critical_pct, warn);
                            void updateSettings({
                              low_quota_warning_pct: warn,
                              low_quota_critical_pct: crit,
                            });
                          }}
                        />
                      </label>
                      <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: 'var(--text-secondary)' }}>
                        危急阈值 (%)
                        <input
                          className="qg-input tabular-nums"
                          type="number"
                          min={0}
                          max={100}
                          value={dashboard.settings.low_quota_critical_pct}
                          onChange={(e) => {
                            const raw = Number(e.target.value);
                            if (!Number.isFinite(raw)) return;
                            const crit = Math.max(0, Math.min(100, Math.round(raw)));
                            const warn = Math.max(dashboard.settings.low_quota_warning_pct, crit);
                            void updateSettings({
                              low_quota_critical_pct: crit,
                              low_quota_warning_pct: warn,
                            });
                          }}
                        />
                      </label>
                    </div>
                    <div style={{ fontSize: 11, color: 'var(--text-tertiary)', lineHeight: 1.45 }}>
                      圆环、进度条、托盘图标颜色与系统通知共用此阈值（需满足 0 ≤ 危急 ≤ 预警 ≤ 100）。
                    </div>
                  </div>
                  <div className="qg-inset-divider-full" />
                  <div style={{ padding: '12px 16px' }}>
                    <SettingToggle
                      label="额度重置提醒"
                      checked={dashboard.settings.notify_reset}
                      onChange={(v) => void updateSettings({ notify_reset: v })}
                    />
                  </div>
                </div>
              </>
            )}

            {tab === 'bridge' && (
              <>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 16 }}>
                  <h1 style={{ fontSize: 22, fontWeight: 700, margin: 0, letterSpacing: '-0.025em' }}>
                    网页桥接
                  </h1>
                  <span
                    style={{
                      fontSize: 12,
                      fontWeight: 560,
                      color: dashboard.bridge_connected
                        ? 'var(--quota-ok)'
                        : dashboard.bridge_registered
                          ? 'var(--quota-warn)'
                          : 'var(--text-tertiary)',
                    }}
                  >
                    {dashboard.bridge_connected
                      ? '扩展已连通 ✓'
                      : dashboard.bridge_registered
                        ? '主机已就绪 · 等待加载扩展'
                        : '待注册'}
                  </span>
                </div>

                <div className="qg-inset-group" style={{ padding: '16px', display: 'flex', flexDirection: 'column', gap: 13 }}>
                  <p style={{ fontSize: 12.5, color: 'var(--text-secondary)', margin: 0, lineHeight: 1.6 }}>
                    仅用于读取 Gemini App (/u/0、/u/1、/u/2…) 与 Grok 网页端数字额度，Cookie 与 Token 不离开浏览器。扩展 ID：<code>bedomcgdflemoikefopdhhggdkjcebbj</code>。
                  </p>
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <Button variant="filled" size="sm" className="qg-primary-btn" icon={<FolderOpen size={13} />} onClick={() => void handleOpenExtensionsPage()}>
                      1. 打开扩展文件夹（拖入浏览器）
                    </Button>
                    <Button
                      size="sm"
                      onClick={() =>
                        void handleCopyText(
                          'chrome://extensions',
                          '已复制 chrome://extensions，请粘贴到 Chrome 地址栏',
                        )
                      }
                    >
                      2. 复制 chrome://extensions
                    </Button>
                    <Button size="sm" icon={<ExternalLink size={13} />} onClick={() => void handleOpenAllWebPages()}>
                      3. 打开全部网页槽位
                    </Button>
                    {!dashboard.bridge_registered && (
                      <Button size="sm" onClick={() => void handleRegisterBridge()}>
                        重新注册主机
                      </Button>
                    )}
                  </div>
                </div>

                <div className="qg-section-label">配置步骤</div>
                <div className="qg-inset-group" style={{ padding: '16px 18px' }}>
                  <div className="qg-step-rail">
                    {bridgeSteps.map((step, i) => (
                      <div key={step.title} className="qg-step-item">
                        <span className="qg-step-node tabular-nums">{i + 1}</span>
                        <div style={{ paddingTop: 1 }}>
                          <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--text-primary)' }}>
                            {step.title}
                          </div>
                          <div style={{ fontSize: 12, color: 'var(--text-tertiary)', lineHeight: 1.5, marginTop: 2 }}>
                            {step.detail}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              </>
            )}

            {tab === 'guide' && (
              <>
                <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap', marginBottom: 12 }}>
                  <div>
                    <h1 style={{ fontSize: 22, fontWeight: 700, margin: '0 0 4px', letterSpacing: '-0.025em' }}>
                      使用说明与页面指南
                    </h1>
                    <p style={{ fontSize: 12.5, color: 'var(--text-tertiary)', margin: 0 }}>
                      每个界面元素的含义、快捷操作、多账号机制与底层安全设计速查
                    </p>
                  </div>
                  <Button
                    size="sm"
                    onClick={() =>
                      void invoke('open_external_url', {
                        url: 'https://github.com/haoyuliu-hub/quotaglass/blob/main/docs/USER_AND_TECHNICAL_GUIDE.md',
                      })
                    }
                  >
                    <ExternalLink size={12} /> 完整技术文档
                  </Button>
                </div>

                <div style={{ marginBottom: 8 }}>
                  <SegmentedControl
                    aria-label="说明分类"
                    items={[
                      { value: 'all', label: '全部' },
                      { value: 'island', label: '悬浮岛与胶囊' },
                      { value: 'settings', label: '设置页说明' },
                      { value: 'shortcuts', label: '操作与托盘' },
                      { value: 'tech', label: '原理与安全' },
                    ]}
                    value={guideFilter}
                    onValueChange={(v) => setGuideFilter(v as GuideFilter)}
                  />
                </div>

                {(guideFilter === 'all' || guideFilter === 'island') && (
                  <>
                    <div className="qg-section-label">1. 悬浮胶囊（收缩态）</div>
                    <div className="qg-inset-group" style={{ padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12.5, lineHeight: 1.65 }}>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>WatchOS 同心双环（QuotaRing）：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          当账号同时具备短期窗口（如 5h）与长周期窗口（如 7d / 月度）时，<strong>外圈</strong>代表短期额度（默认薄荷青）、<strong>内圈</strong>代表长周期额度（默认翠绿）；任一有效窗口低于预警阈值变黄、低于危急阈值变红。若仅连接余额型接口，显示主题色微环。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>缓存角点与过重置点处理：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          显示缓存数据时环右上角带琥珀小点；若某个窗口已跨过重置时间点，系统将其视为「待刷新」，不再用过期百分比触发红灯报警或污染排序，并最多每 60 秒自动触发一次静默刷新。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>排序、数量与状态指示点：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          胶囊优先展示风险最高的实时账号（横置最多 5 个、竖置贴边最多 4 个），超出显示 <code>+N</code> 角标。底部/右侧圆点：<strong>蓝色脉冲</strong>=正在刷新，<strong>绿色</strong>=正常在线，<strong>红色</strong>=存在危急额度，<strong>琥珀三角</strong>=局部服务降级未更新，<strong>WifiOff</strong>=全局离线，<strong>锁图标</strong>=已开启鼠标穿透。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>6px 拖拽状态机与贴边变形：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          按住移动超过 6px 识别为拖拽，绝不误触展开；松手后自动吸附到最近屏幕边缘。贴合左/右边缘时自动变为竖向极简胶囊，展开时向屏内弹出，不会裁切出屏幕。
                        </span>
                      </div>
                    </div>

                    <div className="qg-section-label">2. 展开面板（动态岛）</div>
                    <div className="qg-inset-group" style={{ padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12.5, lineHeight: 1.65 }}>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>「全部」与「智能推荐」视图：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          「智能推荐」支持选择 <strong>30 / 60 / 90 分钟</strong>连续使用时长，严格分离<strong>订阅百分比池</strong>与<strong>API 余额池</strong>（绝不混排比较），自动降权已过重置点的账号，并结合置顶状态与最紧瓶颈窗口给出优先/谨慎/待刷新建议。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>筛选、搜索、置顶与密度：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          顶部按已连接平台自动生成筛选标签；按 <code>Ctrl+F</code> 或点搜索图标可按名称、邮箱、套餐关键词过滤。每张账号卡可点星标置顶，支持在详情视图与紧凑视图间切换。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>24h 趋势微图与诚实消耗预测：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          点击趋势图标展开历史曲线。遇到重置时间推进、向上回血（&gt;5%）或采样断档（&gt;90 分钟）自动分段；仅当满足 <strong>≥6 个真实样本且跨度 ≥25 分钟</strong>时才显示消耗速度与预计剩余可用时长，拒绝虚构预测。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>一键诊断与脱敏复制：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          当某服务超时、429 限流、401 过期、身份不一致或桥接断开时，可展开诊断抽屉查看结构化原因、建议操作与一键复制的脱敏诊断文本（自动剔除 Token、邮箱与敏感 URL 参数）。
                        </span>
                      </div>
                    </div>
                  </>
                )}

                {(guideFilter === 'all' || guideFilter === 'settings') && (
                  <>
                    <div className="qg-section-label">3. 设置工作室各页面说明</div>
                    <div className="qg-inset-group" style={{ padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12.5, lineHeight: 1.65 }}>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>账号管理：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          内置 24 类 AI 协议（订阅与编码 / 国产平台 / 海外账单 / 聚合网关），支持智能粘贴自动识别 Key 类型、一键扫描本机已登录凭证（只读不改原文件）。Google 多账号直接点「浏览器登录 Google 账号」即可隔离保存，无需 <code>client_secret.json</code>。手动删除自动发现的账号时，可在底部「已忽略的自动发现源」中随时恢复。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>外观工作室：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          参考 FlClash 动态种子色与液态玻璃体系：顶部实时预览条随选随变；提供 <strong>8 套精选配色</strong> + <strong>自由取色器 / Hex 输入</strong>（自动钳制深浅模式对比度，且不覆盖绿/黄/红额度风险色）；<strong>3 档玻璃质感</strong>（液态流光 / 清透磨砂 / 极简纯净）；支持 45%–99% 玻璃不透明度、光学折射边、点击/悬停展开、隐私演示模式与多屏位置找回。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>通知与数据：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          支持 2/5/10/15 分钟刷新周期、开机自启、暂停自动采集、低额度预警/危急双阈值（强制校验 <code>0 ≤ 危急 ≤ 预警 ≤ 100</code>）、重置恢复提醒（按窗口去重）。历史保留可选「仅最新 / 7 天 / 30 天」，支持一键清空历史与导出脱敏偏好配置 JSON。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>网页桥接：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          用于采集独立消费端 <strong>Gemini App / 网页端</strong>（槽位 <code>/u/0..15</code>）与 <strong>Grok 网页端</strong>（单会话槽位 <code>0</code>）。通过 Native Messaging 通信，仅传递数字额度与展示邮箱用于本地核对，不导出 Cookie 或 Token。加载扩展后显示绿色「扩展已连通 ✓」。
                        </span>
                      </div>
                    </div>
                  </>
                )}

                {(guideFilter === 'all' || guideFilter === 'shortcuts') && (
                  <>
                    <div className="qg-section-label">4. 快捷键、鼠标操作与托盘菜单</div>
                    <div className="qg-inset-group" style={{ overflow: 'hidden' }}>
                      <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12.5 }}>
                        <tbody>
                          {[
                            ['点击 / 悬停悬浮胶囊', '展开或收起动态岛（默认点击触发，可在外观页切换为悬停 300ms）'],
                            ['拖动胶囊 / 展开面板顶部', '移动位置并自动吸附到最近屏幕边缘（移动 ≥6px 不触发点击）'],
                            ['鼠标中键点击胶囊', '静默触发全部账号立即刷新'],
                            ['双击展开面板标题栏', '快速收起为收缩胶囊'],
                            ['Ctrl + F（展开态）', '打开并聚焦账号搜索框'],
                            ['Esc（展开态）', '清空非空搜索框，否则收起动态岛'],
                            ['点击面板外部 / 失焦', '未开启固定（Pin）时自动收起'],
                            ['系统托盘右键菜单', '显示/隐藏悬浮岛、找回悬浮窗（重置到主屏）、立即刷新、暂停采集、隐私演示模式、鼠标穿透、全屏自动隐藏、设置与退出'],
                          ].map(([key, desc], idx) => (
                            <tr
                              key={key}
                              style={{
                                borderTop: idx === 0 ? 'none' : '0.5px solid var(--glass-border-subtle)',
                              }}
                            >
                              <td style={{ padding: '10px 14px', fontWeight: 600, color: 'var(--text-primary)', whiteSpace: 'nowrap', width: '34%' }}>
                                {key}
                              </td>
                              <td style={{ padding: '10px 14px', color: 'var(--text-secondary)', lineHeight: 1.5 }}>
                                {desc}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </>
                )}

                {(guideFilter === 'all' || guideFilter === 'tech') && (
                  <>
                    <div className="qg-section-label">5. 核心技术原理与安全边界</div>
                    <div className="qg-inset-group" style={{ padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12.5, lineHeight: 1.65 }}>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>统一风险与并发防竞态：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          后端 <code>assess_account_risk</code> 与前端 <code>extractAccountRings</code> 共用一套风险口径，确保胶囊、展开卡片、托盘、排序与通知完全一致。刷新调度基于 <code>tokio::sync::watch</code> 单飞协调器 + 先按平台后全局信号量（防慢接口饿死其他平台）+ 120ms 流式刷新定时器；合并结果时校验 <code>config_version</code> 与单调序号 <code>last_applied_seq</code>，旧请求永不覆盖新读数。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>零明文凭证存储与隔离：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          所有 OAuth Token 与 API Key 仅分片加密写入 <strong>Windows 凭据管理器</strong>（服务名 <code>AIQuotaIsland</code>，自动突破 2,560 字节单条目上限）。Google 独立登录与轮询覆写 <code>ANTIGRAVITY_GEMINI_DIR</code> 并在 RAII 临时目录暂存凭据，异常退出超 10 分钟的残留目录会在下次启动自动清理。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>本地数据路径：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          SQLite WAL 数据库：<code>%LOCALAPPDATA%\AIQuotaIsland\data.db</code>（仅含标签、配置、快照与历史）；扩展桥接目录：<code>%LOCALAPPDATA%\AIQuotaIsland\bridge\extension</code>。零遥测、零云端同步。
                        </span>
                      </div>
                      <div>
                        <strong style={{ color: 'var(--text-primary)' }}>隐私演示模式：</strong>
                        <span style={{ color: 'var(--text-secondary)' }}>
                          开启后在胶囊提示、展开面板、系统托盘、Windows 通知与诊断导出全链路隐藏邮箱、余额与自定义标签，适合录屏、直播或投屏场景。
                        </span>
                      </div>
                    </div>
                  </>
                )}
              </>
            )}

            {tab === 'about' && (
              <>
                <h1 style={{ fontSize: 22, fontWeight: 700, margin: '0 0 16px', letterSpacing: '-0.025em' }}>
                  关于
                </h1>
                <div className="qg-inset-group" style={{ padding: 18, display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <div style={{ fontSize: 15, fontWeight: 680 }}>QuotaGlass v0.9.1</div>
                  <p style={{ fontSize: 12.5, color: 'var(--text-secondary)', margin: 0, lineHeight: 1.6 }}>
                    Windows 11 液态玻璃多 AI 额度监控悬浮组件，支持 24 类主流 AI 协议（含 Meta Muse Code、Cue / Manus、Poe、xAI API、ElevenLabs 等）与通用中转 / 自定义 JSON 接口，内置 FlClash 启发动态配色工作室、智能账号推荐、趋势预测与一键脱敏诊断。基于 Tauri 2、Rust、React 19、Motion 与 Glisse 构建，MIT 开源许可。所有凭证仅存储于 Windows 凭据管理器。
                  </p>
                  <div style={{ height: '0.5px', background: 'var(--glass-border-subtle)' }} />
                  <div style={{ fontSize: 12, color: 'var(--text-tertiary)', lineHeight: 1.8 }}>
                    <div>UI 材质与动效：0kzh/glisse (MIT) · motion/react</div>
                    <div>动态配色与玻璃风格灵感：chen08209/FlClash</div>
                    <div>停靠与 CLI 参考：SeptYagu/codex-usage-overlay (MIT)</div>
                    <div>协议与桥接参考：JoshuaWang2211/ai-quota-deck、steipete/CodexBar、akiiwa-games/usage-float (MIT)</div>
                  </div>
                </div>
              </>
            )}
              </motion.div>
            </AnimatePresence>
          </div>
        </main>
      </div>
    </div>
  );
}

function SettingToggle({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13, gap: 12 }}>
      <span>{label}</span>
      <Switch aria-label={label} checked={checked} onCheckedChange={onChange} />
    </div>
  );
}
