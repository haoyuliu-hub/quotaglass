import { useMemo, useState } from 'react';
import { Glass } from 'glisse';
import { motion } from 'motion/react';
import {
  ChevronDown,
  ChevronRight,
  Lock,
  Minimize2,
  Plus,
  RefreshCw,
  Search,
  Settings,
  WifiOff,
} from 'lucide-react';
import {
  type AccountKind,
  type AccountState,
  type DashboardState,
  PROVIDER_META,
  type QuotaWindow,
  type ServiceQuota,
} from '../types';
import {
  accountMetricLabel,
  filterAccounts,
  formatCountdown,
  formatPercent,
  formatRelativeTime,
  formatResetClock,
  provenanceLabel,
  quotaTone,
  serviceLowestRemaining,
} from '../utils/format';
import { useNowUnix } from '../hooks/useCountdown';
import { ProviderGlyph } from './BrandIcons';
import { QuotaRing } from './QuotaRing';

interface ExpandedIslandProps {
  dashboard: DashboardState;
  onRefresh: () => void;
  onOpenSettings: () => void;
  onCollapse: () => void;
  onPointerDownDrag: (e: React.PointerEvent) => void;
}

export function ExpandedIsland({
  dashboard,
  onRefresh,
  onOpenSettings,
  onCollapse,
  onPointerDownDrag,
}: ExpandedIslandProps) {
  const [providerFilter, setProviderFilter] = useState<string>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [compact, setCompact] = useState(dashboard.settings.compact_default);
  const [expandedModels, setExpandedModels] = useState<Record<string, boolean>>({});
  const nowUnix = useNowUnix(true);

  const activeProviders = useMemo(() => {
    const map = new Map<AccountKind, number>();
    for (const acc of dashboard.accounts) {
      map.set(acc.config.kind, (map.get(acc.config.kind) ?? 0) + 1);
    }
    return Array.from(map.entries());
  }, [dashboard.accounts]);

  const visibleAccounts = useMemo(
    () => filterAccounts(dashboard.accounts, providerFilter, searchQuery),
    [dashboard.accounts, providerFilter, searchQuery],
  );

  const toggleModelDrawer = (key: string) => {
    setExpandedModels((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  return (
    <motion.div
      key="island-expanded"
      initial={{ opacity: 0, scale: 0.98 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.98 }}
      transition={{ type: 'spring', duration: 0.36, bounce: 0 }}
      style={{ width: '100%', height: '100%' }}
    >
      <Glass
        variant="regular"
        style={{
          width: '100%',
          height: '100%',
          borderRadius: 26,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
          backgroundColor: 'var(--glass-bg)',
          border: '1px solid var(--glass-border)',
          boxShadow: 'inset 0 1px 0 var(--glass-rim-top), inset 0 -1px 0 var(--glass-rim-bottom)',
        }}
      >
        {/* Header / drag bar */}
        <header
          onPointerDown={onPointerDownDrag}
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '13px 14px 9px',
            borderBottom: '1px solid var(--glass-border-subtle)',
            cursor: 'grab',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
            <span style={{ fontSize: 13.5, fontWeight: 680, letterSpacing: '-0.02em' }}>
              QuotaGlass
            </span>
            <span
              className="tabular-nums"
              style={{
                fontSize: 10,
                padding: '1px 6px',
                borderRadius: 999,
                background: 'var(--glass-surface)',
                color: 'var(--text-tertiary)',
              }}
            >
              {dashboard.accounts.length} 账号
            </span>
            {dashboard.is_offline && (
              <span
                className="badge-warn"
                style={{ display: 'inline-flex', alignItems: 'center', gap: 3, fontSize: 10, padding: '1px 6px', borderRadius: 999 }}
              >
                <WifiOff size={10} /> 离线
              </span>
            )}
            {dashboard.settings.click_through && (
              <span
                className="badge-warn"
                style={{ display: 'inline-flex', alignItems: 'center', gap: 3, fontSize: 10, padding: '1px 6px', borderRadius: 999 }}
              >
                <Lock size={10} /> 穿透
              </span>
            )}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
            <span className="tabular-nums" style={{ fontSize: 10.5, color: 'var(--text-tertiary)', marginRight: 3 }}>
              {formatRelativeTime(dashboard.last_global_refresh, nowUnix)}
            </span>
            <motion.button
              whileTap={{ scale: 0.96 }}
              type="button"
              className="glass-icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                onOpenSettings();
              }}
              title="添加账号"
              aria-label="添加账号"
            >
              <Plus size={13.5} />
            </motion.button>
            <motion.button
              whileTap={{ scale: 0.96 }}
              type="button"
              className="glass-icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                onRefresh();
              }}
              disabled={dashboard.is_refreshing}
              title="立即刷新"
              aria-label="立即刷新全部额度"
            >
              <RefreshCw size={12.5} className={dashboard.is_refreshing ? 'spin-slow' : ''} />
            </motion.button>
            <motion.button
              whileTap={{ scale: 0.96 }}
              type="button"
              className="glass-icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                onOpenSettings();
              }}
              title="账号与设置"
              aria-label="打开账号与设置"
            >
              <Settings size={12.5} />
            </motion.button>
            <motion.button
              whileTap={{ scale: 0.96 }}
              type="button"
              className="glass-icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                onCollapse();
              }}
              title="收起悬浮岛"
              aria-label="收起悬浮岛"
            >
              <Minimize2 size={12.5} />
            </motion.button>
          </div>
        </header>

        {/* Provider category tabs + compact toggle */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            padding: '7px 12px',
            borderBottom: '1px solid var(--glass-border-subtle)',
          }}
        >
          <nav className="filter-strip" aria-label="平台筛选">
            <button
              type="button"
              className="glass-tab"
              data-active={providerFilter === 'all'}
              onClick={() => setProviderFilter('all')}
            >
              全部 ({dashboard.accounts.length})
            </button>
            {activeProviders.map(([kind, count]) => (
              <button
                key={kind}
                type="button"
                className="glass-tab"
                data-active={providerFilter === kind}
                onClick={() => setProviderFilter(kind)}
              >
                <span style={{ color: PROVIDER_META[kind].accent, display: 'flex' }}>
                  <ProviderGlyph kind={kind} size={10.5} />
                </span>
                <span>{PROVIDER_META[kind].short}</span>
                {count > 1 && (
                  <span className="tabular-nums" style={{ fontSize: 10, color: 'var(--text-tertiary)' }}>
                    {count}
                  </span>
                )}
              </button>
            ))}
          </nav>
          <button
            type="button"
            className="glass-tab"
            data-active={compact}
            onClick={() => setCompact((v) => !v)}
            title="切换紧凑 / 详情视图"
            style={{ flexShrink: 0, padding: '3px 7px' }}
          >
            {compact ? '详情' : '紧凑'}
          </button>
        </div>

        {/* Search input automatically surfaced when managing 5+ accounts */}
        {dashboard.accounts.length >= 5 && (
          <div style={{ padding: '7px 12px 0', position: 'relative' }}>
            <Search
              size={12}
              style={{
                position: 'absolute',
                left: 22,
                top: '50%',
                transform: 'translateY(-15%)',
                color: 'var(--text-tertiary)',
                pointerEvents: 'none',
              }}
            />
            <input
              type="search"
              className="qg-input"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="搜索账号名、邮箱或平台..."
              aria-label="搜索账号"
              style={{ width: '100%', paddingLeft: 28, paddingTop: 5, paddingBottom: 5, fontSize: 11.5 }}
            />
          </div>
        )}

        {/* Unlimited accounts scrollable feed */}
        <div
          className="island-scroll"
          style={{
            flex: 1,
            padding: '10px 13px 13px',
            display: 'flex',
            flexDirection: 'column',
            gap: compact ? 6 : 11,
          }}
        >
          {visibleAccounts.length === 0 ? (
            <div style={{ padding: '28px 12px', textAlign: 'center', fontSize: 12, color: 'var(--text-tertiary)' }}>
              没有匹配的账号。点击右上角 + 添加任意数量账号。
            </div>
          ) : (
            visibleAccounts.map((acc, idx) =>
              compact ? (
                <CompactAccountRow key={acc.config.id} account={acc} onOpenSettings={onOpenSettings} />
              ) : (
                <AccountSection
                  key={acc.config.id}
                  account={acc}
                  nowUnix={nowUnix}
                  showDivider={idx < visibleAccounts.length - 1}
                  expandedModels={expandedModels}
                  onToggleModel={toggleModelDrawer}
                  onOpenSettings={onOpenSettings}
                />
              ),
            )
          )}
        </div>
      </Glass>
    </motion.div>
  );
}

function CompactAccountRow({
  account,
  onOpenSettings,
}: {
  account: AccountState;
  onOpenSettings: () => void;
}) {
  const meta = PROVIDER_META[account.config.kind];
  const metric = accountMetricLabel(account);
  const tone = quotaTone(
    account.lowest_remaining,
    account.lowest_remaining != null ? 'live' : account.balance_display ? 'live' : 'auth_required',
  );
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        padding: '7px 10px',
        borderRadius: 12,
        background: 'var(--glass-surface)',
        border: '1px solid var(--glass-border-subtle)',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
        <span style={{ color: meta.accent, display: 'flex', flexShrink: 0 }}>
          <ProviderGlyph kind={account.config.kind} size={13} />
        </span>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 12, fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {account.config.label}
          </div>
          <div style={{ fontSize: 10.5, color: 'var(--text-tertiary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {account.config.email ?? (account.connected ? meta.name : '未授权')}
          </div>
        </div>
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
        {account.lowest_remaining != null ? (
          <>
            <QuotaRing percent={account.lowest_remaining} status="live" size={18} strokeWidth={2.3} />
            <span className={`tabular-nums tone-${tone}`} style={{ fontSize: 12, fontWeight: 650, minWidth: 32, textAlign: 'right' }}>
              {metric}
            </span>
          </>
        ) : account.balance_display ? (
          <span className="tabular-nums tone-ok" style={{ fontSize: 12, fontWeight: 650 }}>
            {account.balance_display}
          </span>
        ) : (
          <button
            type="button"
            className="glass-tab"
            onClick={onOpenSettings}
            style={{ border: '1px solid var(--glass-border)', padding: '2px 7px', fontSize: 10.5 }}
          >
            配置
          </button>
        )}
      </div>
    </div>
  );
}

interface AccountSectionProps {
  account: AccountState;
  nowUnix: number;
  showDivider: boolean;
  expandedModels: Record<string, boolean>;
  onToggleModel: (key: string) => void;
  onOpenSettings: () => void;
}

function AccountSection({
  account,
  nowUnix,
  showDivider,
  expandedModels,
  onToggleModel,
  onOpenSettings,
}: AccountSectionProps) {
  const meta = PROVIDER_META[account.config.kind];

  return (
    <section
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
        paddingBottom: showDivider ? 11 : 2,
        borderBottom: showDivider ? '1px solid var(--glass-border-subtle)' : 'none',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              width: 24,
              height: 24,
              borderRadius: 8,
              background: 'var(--glass-surface)',
              border: '1px solid var(--glass-border-subtle)',
              color: meta.accent,
              flexShrink: 0,
            }}
          >
            <ProviderGlyph kind={account.config.kind} size={13} />
          </span>
          <div style={{ minWidth: 0 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              <span style={{ fontSize: 12.5, fontWeight: 630 }}>{account.config.label}</span>
              {account.config.plan_label && (
                <span
                  style={{
                    fontSize: 10,
                    color: 'var(--text-tertiary)',
                    background: 'var(--glass-surface)',
                    padding: '1px 6px',
                    borderRadius: 999,
                  }}
                >
                  {account.config.plan_label}
                </span>
              )}
            </div>
            <div
              style={{
                fontSize: 10.5,
                color: 'var(--text-tertiary)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {account.config.email ?? (account.connected ? `${meta.name} 已连接` : '尚未授权')}
              {(account.config.kind === 'google' || account.config.kind === 'grok') &&
              account.config.google_browser_slot != null
                ? ` · 网页槽位 /u/${account.config.google_browser_slot}`
                : ''}
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
          {account.lowest_remaining != null ? (
            <>
              <QuotaRing percent={account.lowest_remaining} status="live" size={23} strokeWidth={2.5} />
              <span
                className={`tabular-nums tone-${quotaTone(account.lowest_remaining, 'live')}`}
                style={{ fontSize: 12.5, fontWeight: 660 }}
              >
                {formatPercent(account.lowest_remaining)}
              </span>
            </>
          ) : account.balance_display ? (
            <span className="tabular-nums tone-ok" style={{ fontSize: 13, fontWeight: 680 }}>
              {account.balance_display}
            </span>
          ) : (
            <button
              type="button"
              className="glass-tab"
              onClick={onOpenSettings}
              style={{ border: '1px solid var(--glass-border)', padding: '3px 8px', fontSize: 10.5 }}
            >
              去配置
            </button>
          )}
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
        {account.services.map((svc) => (
          <ServiceRow
            key={`${account.config.id}:${svc.service_id}`}
            service={svc}
            nowUnix={nowUnix}
            modelsOpen={Boolean(expandedModels[`${account.config.id}:${svc.service_id}`])}
            onToggleModels={() => onToggleModel(`${account.config.id}:${svc.service_id}`)}
          />
        ))}
      </div>
    </section>
  );
}

function ServiceRow({
  service,
  nowUnix,
  modelsOpen,
  onToggleModels,
}: {
  service: ServiceQuota;
  nowUnix: number;
  modelsOpen: boolean;
  onToggleModels: () => void;
}) {
  const lowest = serviceLowestRemaining(service);
  const tone = quotaTone(lowest, service.status);
  const badgeClass =
    service.status === 'live'
      ? service.credits?.balance_display && lowest == null
        ? 'badge-ok'
        : `badge-${tone}`
      : service.status === 'cached'
        ? 'badge-warn'
        : 'badge-muted';

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        padding: '8px 10px',
        borderRadius: 13,
        background: 'var(--glass-surface)',
        border: '1px solid var(--glass-border-subtle)',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <span
          style={{
            fontSize: 11.5,
            fontWeight: 600,
            color: 'var(--text-primary)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {service.display_name}
        </span>
        <span
          className={badgeClass}
          style={{
            fontSize: 9.5,
            fontWeight: 600,
            padding: '1.5px 6px',
            borderRadius: 999,
            whiteSpace: 'nowrap',
            flexShrink: 0,
          }}
        >
          {provenanceLabel(service.provenance, service.status)}
        </span>
      </div>

      {service.windows.length > 0 && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
          {service.windows.map((w) => (
            <WindowBar key={w.id} window={w} status={service.status} nowUnix={nowUnix} />
          ))}
        </div>
      )}

      {service.credits && (service.credits.balance_display || (service.credits.reset_credits_available ?? 0) > 0) && (
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11, color: 'var(--text-secondary)' }}>
          <span>{service.credits.balance_display ? '当前余额' : '附加重置卡'}</span>
          <span className="tabular-nums" style={{ fontWeight: 650, color: 'var(--text-primary)' }}>
            {service.credits.balance_display ?? ''}
            {(service.credits.reset_credits_available ?? 0) > 0
              ? `${service.credits.balance_display ? ' · ' : ''}重置卡 ${service.credits.reset_credits_available}`
              : ''}
          </span>
        </div>
      )}

      {service.shared_note && (
        <div style={{ fontSize: 10.2, color: 'var(--text-tertiary)', lineHeight: 1.38 }}>
          {service.shared_note}
        </div>
      )}

      {service.status_reason && service.status !== 'live' && (
        <div style={{ fontSize: 10.2, color: 'var(--text-tertiary)', lineHeight: 1.38 }}>
          {service.status_reason}
        </div>
      )}

      {service.models.length > 0 && (
        <div>
          <button
            type="button"
            onClick={onToggleModels}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              background: 'transparent',
              border: 'none',
              padding: 0,
              cursor: 'pointer',
              fontSize: 10.5,
              color: 'var(--text-secondary)',
            }}
          >
            {modelsOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
            <span>各模型独立额度 ({service.models.length})</span>
          </button>
          {modelsOpen && (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 4,
                marginTop: 5,
                paddingTop: 5,
                borderTop: '1px solid var(--glass-border-subtle)',
              }}
            >
              {service.models.map((m) => (
                <div
                  key={m.model_id}
                  style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 10.8, gap: 8 }}
                >
                  <span style={{ color: 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {m.display_name}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                    {m.resets_at && (
                      <span className="tabular-nums" style={{ fontSize: 9.8, color: 'var(--text-tertiary)' }}>
                        {formatCountdown(m.resets_at, nowUnix)}
                      </span>
                    )}
                    <span className={`tabular-nums tone-${quotaTone(m.remaining_percent, service.status)}`} style={{ fontWeight: 620 }}>
                      {formatPercent(m.remaining_percent)}
                    </span>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function WindowBar({
  window: w,
  status,
  nowUnix,
}: {
  window: QuotaWindow;
  status: ServiceQuota['status'];
  nowUnix: number;
}) {
  const tone = quotaTone(w.remaining_percent, status);
  const pct = Math.max(0, Math.min(100, w.remaining_percent));
  const countdown = formatCountdown(w.resets_at, nowUnix);
  const resetClock = formatResetClock(w.resets_at);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 10.8, gap: 6 }}>
        <span style={{ color: 'var(--text-secondary)' }}>{w.label}</span>
        <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
          {countdown && (
            <span
              className="tabular-nums"
              title={resetClock ? `重置时间 ${resetClock}` : undefined}
              style={{ fontSize: 10, color: 'var(--text-tertiary)' }}
            >
              {countdown}重置
            </span>
          )}
          <span className={`tabular-nums tone-${tone}`} style={{ fontWeight: 660, minWidth: 32, textAlign: 'right' }}>
            {formatPercent(w.remaining_percent)}
          </span>
        </div>
      </div>
      <div style={{ height: 5, borderRadius: 999, background: 'var(--glass-track)', overflow: 'hidden' }}>
        <div
          className={`bar-fill-${tone}`}
          style={{
            height: '100%',
            width: `${pct}%`,
            borderRadius: 999,
            transitionProperty: 'width, background-color',
            transitionDuration: '320ms',
            transitionTimingFunction: 'cubic-bezier(0.2, 0, 0, 1)',
          }}
        />
      </div>
    </div>
  );
}
