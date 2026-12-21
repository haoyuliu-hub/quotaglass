import type {
  AccentPreset,
  AccountState,
  GlassStyle,
  QuotaProvenance,
  QuotaStatus,
  QuotaWindow,
  ServiceQuota,
  ThemeMode,
} from '../types';
import { applyColorThemeVars } from './theme';

export type QuotaTone = 'ok' | 'warn' | 'crit' | 'muted';
export type AccountRingMode = 'dual' | 'single' | 'balance' | 'inactive';

export interface QuotaThresholds {
  warnPct: number;
  critPct: number;
}

export const DEFAULT_QUOTA_THRESHOLDS: QuotaThresholds = {
  warnPct: 20,
  critPct: 5,
};

export interface RingMetric {
  percent: number;
  label: string;
  resetsAt: number | null;
  sourceLabel: string;
  serviceId: string;
  serviceName: string;
  windowId: string;
  status: QuotaStatus;
  fetchedAt: number | null;
  expiredCache: boolean;
  pastReset: boolean;
}

export interface AccountRingSummary {
  mode: AccountRingMode;
  status: QuotaStatus;
  hasCachedRing: boolean;
  hasExpiredCache: boolean;
  hasPastReset: boolean;
  scopedModelExhausted: boolean;
  outer: RingMetric | null;
  inner: RingMetric | null;
  /** Lowest value among displayed ring(s). */
  worstPercent: number | null;
  /** Lowest value among ALL non-past-reset live windows (matches Rust tray & notify). */
  riskPercent: number | null;
  /** Lowest value among ALL non-past-reset cached windows. */
  referencePercent: number | null;
  accountLowestPercent: number | null;
  accountLowestLabel: string | null;
  /** Third non-past-reset live window worse than the fixed dual-ring pair (e.g. 24h at 1%). */
  hiddenUrgentMetric: RingMetric | null;
}

export function isAccountCritical(
  summary: AccountRingSummary,
  thresholds: QuotaThresholds = DEFAULT_QUOTA_THRESHOLDS,
): boolean {
  const crit = Math.max(0, Math.min(100, thresholds.critPct));
  return summary.riskPercent != null && Number.isFinite(summary.riskPercent) && summary.riskPercent <= crit;
}

export function displayAccountLabel(label: string, index: number, privacyMode = false): string {
  if (!privacyMode) return label;
  const letter = String.fromCharCode(65 + (index % 26));
  return `账号 ${letter}`;
}

export function displayAccountSubtitle(
  email: string | null | undefined,
  fallback: string,
  privacyMode = false,
): string {
  if (privacyMode) return fallback;
  return email ?? fallback;
}

export function displayBalance(balance: string | null | undefined, privacyMode = false): string {
  if (!balance) return '';
  return privacyMode ? '•••' : balance;
}

const SHORT_WINDOW_MAX_SECS = 43_200; // <= 12h (covers 1h/3h/5h/6h/8h; excludes 24h daily)
const WEEKLY_MIN_SECS = 172_800; // >= 2d
const WEEKLY_MAX_SECS = 1_209_600; // <= 14d (prefers true 7d/weekly over 30d MCP tool limit)
const SHORT_FALLBACK_RE = /(5h|five_hour|5\s*小时|短周期|session)/i;
const DAILY_FALLBACK_RE = /(24h|daily|日度|每日|每天|今日)/i;
const WEEKLY_FALLBACK_RE = /(7d|week|seven_day|周|长周期)/i;
const MONTHLY_FALLBACK_RE = /(30d|month|月度|本月)/i;

export function classifyWindow(w: QuotaWindow): 'short' | 'daily' | 'weekly' | 'monthly' | 'other' {
  const s = w.window_seconds;
  if (s != null && Number.isFinite(s) && s > 0) {
    if (s <= SHORT_WINDOW_MAX_SECS) return 'short';
    if (s < WEEKLY_MIN_SECS) return 'daily';
    if (s <= WEEKLY_MAX_SECS) return 'weekly';
    return 'monthly';
  }
  const haystack = `${w.id} ${w.label}`;
  if (SHORT_FALLBACK_RE.test(haystack)) return 'short';
  if (DAILY_FALLBACK_RE.test(haystack)) return 'daily';
  if (WEEKLY_FALLBACK_RE.test(haystack)) return 'weekly';
  if (MONTHLY_FALLBACK_RE.test(haystack)) return 'monthly';
  return 'other';
}

export function isShortWindow(w: QuotaWindow): boolean {
  return classifyWindow(w) === 'short';
}

function pickLowerMetric(cur: RingMetric | null, candidate: RingMetric): RingMetric {
  if (!cur) return candidate;
  if (candidate.percent < cur.percent) return candidate;
  if (candidate.percent === cur.percent) {
    // Prefer live over cached when tied.
    if (candidate.status === 'live' && cur.status !== 'live') return candidate;
    if (candidate.status === cur.status) {
      if (candidate.resetsAt && (!cur.resetsAt || candidate.resetsAt < cur.resetsAt)) {
        return candidate;
      }
    }
  }
  return cur;
}

export function extractAccountRings(account: AccountState, nowUnix?: number): AccountRingSummary {
  const activeServices = account.services.filter(
    (svc) => svc.status === 'live' || svc.status === 'cached',
  );

  let bestShort: RingMetric | null = null;
  let bestDaily: RingMetric | null = null;
  let bestWeekly: RingMetric | null = null;
  let bestMonthly: RingMetric | null = null;
  let bestOther: RingMetric | null = null;
  let bestOverall: RingMetric | null = null;
  let bestLiveActive: RingMetric | null = null;
  let bestCachedRef: RingMetric | null = null;
  let hasPastReset = false;
  let scopedModelExhausted = false;

  for (const svc of activeServices) {
    const svcName = svc.display_name.replace(/[（(][^）)]*[）)]/g, '').trim() || svc.display_name;
    let hasUsableWindow = false;
    for (const w of svc.windows) {
      if (!Number.isFinite(w.remaining_percent)) continue;
      const bucket = classifyWindow(w);
      const shortTag =
        bucket === 'short'
          ? `${w.window_seconds ? Math.max(1, Math.round(w.window_seconds / 3600)) : 5}h`
          : bucket === 'daily'
            ? '24h'
            : bucket === 'weekly'
              ? '周'
              : bucket === 'monthly'
                ? '月'
                : w.label;
      const pastReset =
        w.resets_at != null &&
        Number.isFinite(w.resets_at) &&
        w.resets_at > 0 &&
        nowUnix != null &&
        w.resets_at <= nowUnix;
      const expiredCache = svc.status === 'cached' && pastReset;
      if (pastReset) hasPastReset = true;
      else if (w.remaining_percent > 0.5) hasUsableWindow = true;

      const metric: RingMetric = {
        percent: w.remaining_percent,
        label: shortTag,
        resetsAt: w.resets_at ?? null,
        sourceLabel: w.label,
        serviceId: svc.service_id,
        serviceName: svcName,
        windowId: w.id,
        status: svc.status,
        fetchedAt: Number.isFinite(svc.fetched_at) ? svc.fetched_at : null,
        expiredCache,
        pastReset,
      };
      // Exclude past-reset windows from active risk, reference lows, and ring ranking.
      if (!pastReset) {
        bestOverall = pickLowerMetric(bestOverall, metric);
        if (svc.status === 'live') {
          bestLiveActive = pickLowerMetric(bestLiveActive, metric);
        } else {
          bestCachedRef = pickLowerMetric(bestCachedRef, metric);
        }
        if (bucket === 'short') bestShort = pickLowerMetric(bestShort, metric);
        else if (bucket === 'daily') bestDaily = pickLowerMetric(bestDaily, metric);
        else if (bucket === 'weekly') bestWeekly = pickLowerMetric(bestWeekly, metric);
        else if (bucket === 'monthly') bestMonthly = pickLowerMetric(bestMonthly, metric);
        else bestOther = pickLowerMetric(bestOther, metric);
      } else {
        // Still allow rendering a past-reset ring if NO fresh windows exist at all.
        if (bucket === 'short' && !bestShort) bestShort = metric;
        else if (bucket === 'weekly' && !bestWeekly) bestWeekly = metric;
      }
    }

    if (
      svc.windows.length > 0 &&
      hasUsableWindow &&
      svc.models.some((m) => Number.isFinite(m.remaining_percent) && m.remaining_percent <= 0.5)
    ) {
      scopedModelExhausted = true;
    }

    if (svc.windows.length === 0) {
      for (const m of svc.models) {
        if (!Number.isFinite(m.remaining_percent)) continue;
        const pastReset =
          m.resets_at != null &&
          Number.isFinite(m.resets_at) &&
          m.resets_at > 0 &&
          nowUnix != null &&
          m.resets_at <= nowUnix;
        const expiredCache = svc.status === 'cached' && pastReset;
        if (pastReset) {
          hasPastReset = true;
          continue;
        }
        const metric: RingMetric = {
          percent: m.remaining_percent,
          label: m.display_name,
          resetsAt: m.resets_at ?? null,
          sourceLabel: m.display_name,
          serviceId: svc.service_id,
          serviceName: svcName,
          windowId: m.model_id,
          status: svc.status,
          fetchedAt: Number.isFinite(svc.fetched_at) ? svc.fetched_at : null,
          expiredCache,
          pastReset,
        };
        bestOverall = pickLowerMetric(bestOverall, metric);
        if (svc.status === 'live') bestLiveActive = pickLowerMetric(bestLiveActive, metric);
        else bestCachedRef = pickLowerMetric(bestCachedRef, metric);
        bestOther = pickLowerMetric(bestOther, metric);
      }
    }
  }

  const bestLong = bestWeekly ?? bestMonthly;
  if (bestShort && bestLong && !bestShort.pastReset && !bestLong.pastReset) {
    const hasCachedRing = bestShort.status === 'cached' || bestLong.status === 'cached';
    const hasExpiredCache = bestShort.expiredCache || bestLong.expiredCache;
    const worstDisplayed = Math.min(bestShort.percent, bestLong.percent);
    const hiddenUrgentMetric =
      bestLiveActive &&
      bestLiveActive.windowId !== bestShort.windowId &&
      bestLiveActive.windowId !== bestLong.windowId &&
      bestLiveActive.percent < worstDisplayed
        ? bestLiveActive
        : null;
    return {
      mode: 'dual',
      status: hasCachedRing ? 'cached' : 'live',
      hasCachedRing,
      hasExpiredCache,
      hasPastReset,
      scopedModelExhausted,
      outer: bestShort,
      inner: bestLong,
      worstPercent: worstDisplayed,
      riskPercent: bestLiveActive?.percent ?? null,
      referencePercent: bestCachedRef?.percent ?? null,
      accountLowestPercent: bestOverall?.percent ?? worstDisplayed,
      accountLowestLabel: bestOverall?.sourceLabel ?? null,
      hiddenUrgentMetric,
    };
  }

  if (bestOverall) {
    const isCached = bestOverall.status === 'cached';
    return {
      mode: 'single',
      status: bestOverall.status,
      hasCachedRing: isCached,
      hasExpiredCache: bestOverall.expiredCache,
      hasPastReset,
      scopedModelExhausted,
      outer: bestOverall,
      inner: null,
      worstPercent: bestOverall.percent,
      riskPercent: bestLiveActive?.percent ?? null,
      referencePercent: bestCachedRef?.percent ?? null,
      accountLowestPercent: bestOverall.percent,
      accountLowestLabel: bestOverall.sourceLabel,
      hiddenUrgentMetric: null,
    };
  }

  const fallbackStatus: QuotaStatus = activeServices.some((s) => s.status === 'live')
    ? 'live'
    : activeServices.length > 0
      ? 'cached'
      : account.connected
        ? 'unavailable'
        : 'auth_required';

  // If every window has crossed its reset point, surface "pending refresh" without using stale %.
  if (hasPastReset) {
    return {
      mode: 'inactive',
      status: 'cached',
      hasCachedRing: true,
      hasExpiredCache: true,
      hasPastReset: true,
      scopedModelExhausted,
      outer: null,
      inner: null,
      worstPercent: null,
      riskPercent: null,
      referencePercent: null,
      accountLowestPercent: null,
      accountLowestLabel: null,
      hiddenUrgentMetric: null,
    };
  }

  if (account.lowest_remaining != null && Number.isFinite(account.lowest_remaining)) {
    const isCached = fallbackStatus === 'cached';
    return {
      mode: 'single',
      status: fallbackStatus,
      hasCachedRing: isCached,
      hasExpiredCache: false,
      hasPastReset: false,
      scopedModelExhausted,
      outer: {
        percent: account.lowest_remaining,
        label: '额度',
        resetsAt: null,
        sourceLabel: '剩余额度',
        serviceId: 'account',
        serviceName: account.config.label,
        windowId: 'lowest',
        status: fallbackStatus,
        fetchedAt: account.last_updated,
        expiredCache: false,
        pastReset: false,
      },
      inner: null,
      worstPercent: account.lowest_remaining,
      riskPercent: fallbackStatus === 'live' ? account.lowest_remaining : null,
      referencePercent: isCached ? account.lowest_remaining : null,
      accountLowestPercent: account.lowest_remaining,
      accountLowestLabel: '剩余额度',
      hiddenUrgentMetric: null,
    };
  }

  if (account.connected && account.balance_display) {
    return {
      mode: 'balance',
      status: fallbackStatus,
      hasCachedRing: fallbackStatus === 'cached',
      hasExpiredCache: false,
      hasPastReset: false,
      scopedModelExhausted: false,
      outer: null,
      inner: null,
      worstPercent: null,
      riskPercent: null,
      referencePercent: null,
      accountLowestPercent: null,
      accountLowestLabel: null,
      hiddenUrgentMetric: null,
    };
  }

  return {
    mode: 'inactive',
    status: fallbackStatus,
    hasCachedRing: false,
    hasExpiredCache: false,
    hasPastReset: false,
    scopedModelExhausted: false,
    outer: null,
    inner: null,
    worstPercent: null,
    riskPercent: null,
    referencePercent: null,
    accountLowestPercent: null,
    accountLowestLabel: null,
    hiddenUrgentMetric: null,
  };
}

export function formatAccountRingTooltip(
  account: AccountState,
  summary: AccountRingSummary,
  nowUnix: number,
  options?: { privacyMode?: boolean; index?: number },
): string {
  const privacy = Boolean(options?.privacyMode);
  const label = displayAccountLabel(account.config.label, options?.index ?? 0, privacy);
  const headerBase =
    !privacy &&
    account.config.plan_label &&
    !label.toLowerCase().includes(account.config.plan_label.toLowerCase())
      ? `${label} · ${account.config.plan_label}`
      : label;
  const header = summary.hasPastReset
    ? `${headerBase} · 部分窗口到点待刷新`
    : summary.hasCachedRing
      ? `${headerBase} · 含缓存`
      : headerBase;

  const fmtReset = (m: RingMetric) => {
    if (m.expiredCache || m.pastReset) return '（已过重置点，待刷新）';
    const c = formatCountdown(m.resetsAt, nowUnix);
    if (!c) return '';
    return c === '即将重置' ? '（即将重置）' : `（${c}后重置）`;
  };

  const fmtState = (m: RingMetric) => {
    if (m.status !== 'cached') return '';
    const sampled = formatRelativeTime(m.fetchedAt, nowUnix);
    return ` [缓存·${sampled}]`;
  };

  if (summary.mode === 'dual' && summary.outer && summary.inner) {
    const crossService = summary.outer.serviceId !== summary.inner.serviceId;
    const outerSrc = crossService ? `${summary.outer.serviceName} · ` : '';
    const innerSrc = crossService ? `${summary.inner.serviceName} · ` : '';
    const innerLabel =
      summary.inner.label === '周' || summary.inner.label === '月'
        ? `${summary.inner.label}度`
        : summary.inner.label;
    const lines = [
      header,
      `外圈 ${outerSrc}${summary.outer.label}: ${formatPercent(summary.outer.percent)}${fmtReset(summary.outer)}${fmtState(summary.outer)}`,
      `内圈 ${innerSrc}${innerLabel}: ${formatPercent(summary.inner.percent)}${fmtReset(summary.inner)}${fmtState(summary.inner)}`,
    ];
    if (summary.hiddenUrgentMetric) {
      lines.push(
        `优先注意 (${summary.hiddenUrgentMetric.sourceLabel}): ${formatPercent(summary.hiddenUrgentMetric.percent)}${fmtReset(summary.hiddenUrgentMetric)}`,
      );
    } else if (
      summary.accountLowestPercent != null &&
      summary.worstPercent != null &&
      summary.accountLowestPercent < summary.worstPercent
    ) {
      lines.push(
        `全账号最低 (${summary.accountLowestLabel ?? '其他窗口'}): ${formatPercent(summary.accountLowestPercent)}`,
      );
    }
    if (summary.scopedModelExhausted) {
      lines.push('提示：部分单独模型已耗尽，通用池仍可使用');
    }
    return lines.join('\n');
  }
  if (summary.mode === 'single' && summary.outer) {
    const lines = [
      header,
      `${summary.outer.sourceLabel}: ${formatPercent(summary.outer.percent)}${fmtReset(summary.outer)}${fmtState(summary.outer)}`,
    ];
    if (summary.scopedModelExhausted) {
      lines.push('提示：部分单独模型已耗尽，通用池仍可使用');
    }
    return lines.join('\n');
  }
  if (summary.mode === 'balance' && account.balance_display) {
    return `${header}\n当前余额: ${displayBalance(account.balance_display, privacy)}`;
  }
  if (summary.hasPastReset) {
    return `${header}\n窗口已过重置点，等待刷新确认最新额度`;
  }
  return `${header} · 未连接（点击展开配置）`;
}

export function serviceLowestRemaining(service: ServiceQuota): number | null {
  let min: number | null = null;
  for (const w of service.windows) {
    if (Number.isFinite(w.remaining_percent)) {
      min = min == null ? w.remaining_percent : Math.min(min, w.remaining_percent);
    }
  }
  for (const m of service.models) {
    if (Number.isFinite(m.remaining_percent)) {
      min = min == null ? m.remaining_percent : Math.min(min, m.remaining_percent);
    }
  }
  return min;
}

export function accountMetricLabel(account: AccountState): string {
  if (account.lowest_remaining != null && Number.isFinite(account.lowest_remaining)) {
    return formatPercent(account.lowest_remaining);
  }
  if (account.balance_display) {
    return account.balance_display;
  }
  return '—';
}

export function quotaTone(
  pct: number | null | undefined,
  status?: QuotaStatus,
  thresholds: QuotaThresholds = DEFAULT_QUOTA_THRESHOLDS,
): QuotaTone {
  if (status && status !== 'live' && status !== 'cached') return 'muted';
  if (pct == null || !Number.isFinite(pct)) return 'muted';
  const crit = Math.max(0, Math.min(100, thresholds.critPct));
  const warn = Math.max(crit, Math.min(100, thresholds.warnPct));
  if (pct <= crit) return 'crit';
  if (pct <= warn) return 'warn';
  return 'ok';
}

export function formatPercent(pct: number | null | undefined): string {
  if (pct == null || !Number.isFinite(pct)) return '—';
  const rounded = Math.round(pct);
  return `${Math.max(0, Math.min(100, rounded))}%`;
}

export function formatCountdown(resetsAtUnix: number | null | undefined, nowUnix: number): string {
  if (resetsAtUnix == null || !Number.isFinite(resetsAtUnix) || resetsAtUnix <= 0) return '';
  const diff = Math.max(0, Math.floor(resetsAtUnix - nowUnix));
  if (diff === 0) return '即将重置';
  const days = Math.floor(diff / 86_400);
  const hours = Math.floor((diff % 86_400) / 3_600);
  const mins = Math.floor((diff % 3_600) / 60);
  const secs = diff % 60;

  if (days > 0) return `${days}天 ${hours}小时`;
  if (hours > 0) return `${hours}小时 ${String(mins).padStart(2, '0')}分`;
  if (mins > 0) return `${mins}分 ${String(secs).padStart(2, '0')}秒`;
  return `${secs}秒`;
}

export function formatResetClock(resetsAtUnix: number | null | undefined): string {
  if (resetsAtUnix == null || !Number.isFinite(resetsAtUnix)) return '';
  const d = new Date(resetsAtUnix * 1000);
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  return `${mm}-${dd} ${hh}:${min}`;
}

export function formatRelativeTime(timestampUnix: number | null | undefined, nowUnix: number): string {
  if (timestampUnix == null || !Number.isFinite(timestampUnix)) return '尚未同步';
  const delta = Math.max(0, Math.floor(nowUnix - timestampUnix));
  if (delta < 10) return '刚刚更新';
  if (delta < 60) return `${delta} 秒前`;
  if (delta < 3600) return `${Math.floor(delta / 60)} 分钟前`;
  if (delta < 86_400) return `${Math.floor(delta / 3600)} 小时前`;
  return `${Math.floor(delta / 86_400)} 天前`;
}

export function provenanceLabel(provenance: QuotaProvenance, status: QuotaStatus): string {
  if (status === 'auth_required') return '未授权';
  if (status === 'unavailable') return '暂不可获取';
  if (status === 'error') return '异常';
  const base =
    provenance === 'official_api'
      ? '官方接口'
      : provenance === 'browser_bridge'
        ? '浏览器桥接'
        : provenance === 'local_cli'
          ? 'agy CLI'
          : '未连接';
  return status === 'cached' ? `缓存 · ${base}` : base;
}

export function resolveTheme(theme: ThemeMode): 'dark' | 'light' {
  if (theme === 'dark' || theme === 'light') return theme;
  if (typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: light)').matches) {
    return 'light';
  }
  return 'dark';
}

export function applyThemeWithSuppression(
  theme: ThemeMode,
  glassOpacity?: number,
  enableRefraction = true,
  options?: {
    accentPreset?: AccentPreset;
    accentColor?: string;
    glassStyle?: GlassStyle;
  },
): 'dark' | 'light' {
  const resolved = resolveTheme(theme);
  const root = document.documentElement;
  root.classList.add('theme-switching');
  root.setAttribute('data-theme', resolved);
  root.setAttribute('data-glisse-refraction', enableRefraction ? 'on' : 'off');
  const effectiveOpacity =
    typeof glassOpacity === 'number' && Number.isFinite(glassOpacity)
      ? Math.max(0.45, Math.min(0.99, glassOpacity))
      : 0.985;
  applyColorThemeVars(root, resolved, effectiveOpacity, options);
  void root.offsetHeight;
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      root.classList.remove('theme-switching');
    });
  });
  return resolved;
}

export function filterAccounts(
  accounts: AccountState[],
  providerFilter: string,
  searchQuery: string,
): AccountState[] {
  const q = searchQuery.trim().toLowerCase();
  return accounts.filter((acc) => {
    if (providerFilter !== 'all' && acc.config.kind !== providerFilter) return false;
    if (!q) return true;
    return (
      acc.config.label.toLowerCase().includes(q) ||
      (acc.config.email ?? '').toLowerCase().includes(q) ||
      (acc.config.plan_label ?? '').toLowerCase().includes(q) ||
      acc.config.kind.toLowerCase().includes(q)
    );
  });
}
