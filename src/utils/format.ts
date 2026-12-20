import type { AccountState, QuotaProvenance, QuotaStatus, ServiceQuota, ThemeMode } from '../types';

export type QuotaTone = 'ok' | 'warn' | 'crit' | 'muted';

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
