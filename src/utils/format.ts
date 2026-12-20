import type { AccountState, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota, ThemeMode } from '../types';

export type QuotaTone = 'ok' | 'warn' | 'crit' | 'muted';
export type AccountRingMode = 'dual' | 'single' | 'balance' | 'inactive';

export interface RingMetric {
  percent: number;
  label: string;
  resetsAt: number | null;
  sourceLabel: string;
}

export interface AccountRingSummary {
  mode: AccountRingMode;
  status: QuotaStatus;
  outer: RingMetric | null;
  inner: RingMetric | null;
  worstPercent: number | null;
}

const SHORT_WINDOW_MAX_SECS = 43_200; // <= 12h (covers 1h/3h/5h/6h/8h; excludes 24h daily)
const WEEKLY_MIN_SECS = 172_800; // >= 2d
const WEEKLY_MAX_SECS = 1_209_600; // <= 14d (prefers true 7d/weekly over 30d MCP tool limit)
const SHORT_FALLBACK_RE = /(5h|five_hour|5\s*小时|短周期|session)/i;
const WEEKLY_FALLBACK_RE = /(7d|week|seven_day|周|长周期)/i;
const MONTHLY_FALLBACK_RE = /(30d|month|月度|本月)/i;

export function classifyWindow(w: QuotaWindow): 'short' | 'weekly' | 'monthly' | 'other' {
  const s = w.window_seconds;
  if (s != null && Number.isFinite(s) && s > 0) {
    if (s <= SHORT_WINDOW_MAX_SECS) return 'short';
    if (s >= WEEKLY_MIN_SECS && s <= WEEKLY_MAX_SECS) return 'weekly';
    if (s > WEEKLY_MAX_SECS) return 'monthly';
    return 'other';
  }
  const haystack = `${w.id} ${w.label}`;
  if (SHORT_FALLBACK_RE.test(haystack)) return 'short';
  if (WEEKLY_FALLBACK_RE.test(haystack)) return 'weekly';
  if (MONTHLY_FALLBACK_RE.test(haystack)) return 'monthly';
  return 'other';
}

export function isShortWindow(w: QuotaWindow): boolean {
  return classifyWindow(w) === 'short';
}

export function extractAccountRings(account: AccountState): AccountRingSummary {
  const activeServices = account.services.filter(
    (svc) => svc.status === 'live' || svc.status === 'cached',
  );
  const effectiveStatus: QuotaStatus = activeServices.some((s) => s.status === 'live')
    ? 'live'
    : activeServices.length > 0
      ? 'cached'
      : account.connected
        ? 'unavailable'
        : 'auth_required';

  let bestShort: RingMetric | null = null;
  let bestWeekly: RingMetric | null = null;
  let bestMonthly: RingMetric | null = null;

  const pickLower = (cur: RingMetric | null, w: QuotaWindow, shortTag: string): RingMetric => {
    const candidate: RingMetric = {
      percent: w.remaining_percent,
      label: shortTag,
      resetsAt: w.resets_at ?? null,
      sourceLabel: w.label,
    };
    if (!cur || candidate.percent < cur.percent) return candidate;
    if (
      candidate.percent === cur.percent &&
      candidate.resetsAt &&
      (!cur.resetsAt || candidate.resetsAt < cur.resetsAt)
    ) {
      return candidate;
    }
    return cur;
  };

  for (const svc of activeServices) {
    for (const w of svc.windows) {
      if (!Number.isFinite(w.remaining_percent)) continue;
      const bucket = classifyWindow(w);
      if (bucket === 'short') {
        const hrs = w.window_seconds ? Math.max(1, Math.round(w.window_seconds / 3600)) : 5;
        bestShort = pickLower(bestShort, w, `${hrs}h`);
      } else if (bucket === 'weekly') {
        bestWeekly = pickLower(bestWeekly, w, '周');
      } else if (bucket === 'monthly') {
        bestMonthly = pickLower(bestMonthly, w, '月');
      }
    }
  }

  const bestLong = bestWeekly ?? bestMonthly;
  if (bestShort && bestLong) {
    return {
      mode: 'dual',
      status: effectiveStatus,
      outer: bestShort,
      inner: bestLong,
      worstPercent: Math.min(bestShort.percent, bestLong.percent),
    };
  }

  if (account.lowest_remaining != null && Number.isFinite(account.lowest_remaining)) {
    const primary = bestShort ?? bestLong;
    return {
      mode: 'single',
      status: effectiveStatus,
      outer: {
        percent: account.lowest_remaining,
        label: primary?.label ?? '额度',
        resetsAt: primary?.resetsAt ?? null,
        sourceLabel: primary?.sourceLabel ?? '剩余额度',
      },
      inner: null,
      worstPercent: account.lowest_remaining,
    };
  }

  if (account.connected && account.balance_display) {
    return { mode: 'balance', status: effectiveStatus, outer: null, inner: null, worstPercent: null };
  }

  return { mode: 'inactive', status: effectiveStatus, outer: null, inner: null, worstPercent: null };
}

export function formatAccountRingTooltip(
  account: AccountState,
  summary: AccountRingSummary,
  nowUnix: number,
): string {
  const headerBase = account.config.plan_label && !account.config.label.toLowerCase().includes(account.config.plan_label.toLowerCase())
    ? `${account.config.label} · ${account.config.plan_label}`
    : account.config.label;
  const header = summary.status === 'cached' ? `${headerBase} · 缓存` : headerBase;

  const fmtReset = (ts: number | null) => {
    const c = formatCountdown(ts, nowUnix);
    if (!c) return '';
    return c === '即将重置' ? '（即将重置）' : `（${c}后重置）`;
  };

  if (summary.mode === 'dual' && summary.outer && summary.inner) {
    return [
      header,
      `外圈 ${summary.outer.label}: ${formatPercent(summary.outer.percent)}${fmtReset(summary.outer.resetsAt)}`,
      `内圈 ${summary.inner.label}度: ${formatPercent(summary.inner.percent)}${fmtReset(summary.inner.resetsAt)}`,
    ].join('\n');
  }
  if (summary.mode === 'single' && summary.outer) {
    return [
      header,
      `${summary.outer.sourceLabel}: ${formatPercent(summary.outer.percent)}${fmtReset(summary.outer.resetsAt)}`,
    ].join('\n');
  }
  if (summary.mode === 'balance' && account.balance_display) {
    return `${header}\n当前余额: ${account.balance_display}`;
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

export function quotaTone(pct: number | null | undefined, status?: QuotaStatus): QuotaTone {
  if (status && status !== 'live' && status !== 'cached') return 'muted';
  if (pct == null || !Number.isFinite(pct)) return 'muted';
  if (pct <= 10) return 'crit';
  if (pct <= 30) return 'warn';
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
): 'dark' | 'light' {
  const resolved = resolveTheme(theme);
  const root = document.documentElement;
  root.classList.add('theme-switching');
  root.setAttribute('data-theme', resolved);
  root.setAttribute('data-glisse-refraction', enableRefraction ? 'on' : 'off');
  if (typeof glassOpacity === 'number' && Number.isFinite(glassOpacity)) {
    root.style.setProperty('--glass-opacity', String(Math.max(0.45, Math.min(0.96, glassOpacity))));
  }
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
