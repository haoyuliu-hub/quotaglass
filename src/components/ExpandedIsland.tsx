import { useMemo, useState } from 'react';
import { Glass } from 'glisse';
import { AnimatePresence, LayoutGroup, motion, useReducedMotion } from 'motion/react';
import { invoke } from '@tauri-apps/api/core';
import {
  Lock,
  Minimize2,
  Pin,
  PinOff,
  Plus,
  RefreshCw,
  ScanSearch,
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
  extractAccountRings,
  filterAccounts,
  formatAccountRingTooltip,
  formatCountdown,
  formatPercent,
  formatRelativeTime,
  formatResetClock,
  isShortWindow,
  provenanceLabel,
  quotaTone,
  serviceLowestRemaining,
} from '../utils/format';
import { useNowUnix } from '../hooks/useCountdown';
import { ProviderGlyph } from './BrandIcons';
import {
  LIQUID_FAST,
  LIQUID_SPRING,
  LiquidChevron,
  LiquidDisclosure,
} from './LiquidMotion';
import { QuotaRing } from './QuotaRing';

interface ExpandedIslandProps {
  dashboard: DashboardState;
  pinned: boolean;
  isDragging: boolean;
  onTogglePin: () => void;
  onRefresh: () => void;
  onOpenSettings: (focusAccountId?: string) => void;
  onCollapse: () => void;
  onPointerDownDrag: (e: React.PointerEvent) => void;
}

function shortServiceName(name: string): string {
  const cleaned = name.replace(/[（(][^）)]*[）)]/g, '').trim();
  return cleaned || name;
}

function shouldShowPlanPill(label: string, planLabel: string | null): boolean {
  if (!planLabel) return false;
  return !label.toLowerCase().includes(planLabel.toLowerCase());
}

function isAccountActive(account: AccountState): boolean {
  return account.connected || account.lowest_remaining != null || Boolean(account.balance_display);
}

export function ExpandedIsland({
  dashboard,
  pinned,
  isDragging,
  onTogglePin,
  onRefresh,
  onOpenSettings,
  onCollapse,
  onPointerDownDrag,
}: ExpandedIslandProps) {
  const [providerFilter, setProviderFilter] = useState<string>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [compact, setCompact] = useState(dashboard.settings.compact_default);
  const [expandedModels, setExpandedModels] = useState<Record<string, boolean>>({});
  const [expandedPending, setExpandedPending] = useState<Record<string, boolean>>({});
  const nowUnix = useNowUnix(true);
  const reduceMotion = useReducedMotion();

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

  const connectedAccounts = useMemo(
    () => visibleAccounts.filter(isAccountActive),
    [visibleAccounts],
  );

  const pendingAccounts = useMemo(
    () => visibleAccounts.filter((acc) => !isAccountActive(acc)),
    [visibleAccounts],
  );

  const toggleModelDrawer = (key: string) => {
    setExpandedModels((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const togglePendingDetail = (id: string) => {
    setExpandedPending((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  return (
    <motion.div
      key="island-expanded"
      initial={{ opacity: 0, scale: 0.98 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.98 }}
      transition={{ type: 'spring', duration: 0.34, bounce: 0 }}
      style={{ width: '100%', height: '100%' }}
    >
      <Glass
        variant="regular"
        onPointerDown={onPointerDownDrag}
        style={{
          width: '100%',
          height: '100%',
          borderRadius: 24,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
          backgroundColor: 'var(--glass-bg)',
          backgroundImage: 'var(--glass-sheen)',
          border: '1px solid var(--glass-border)',
          cursor: isDragging ? 'grabbing' : 'default',
          boxShadow: 'var(--island-outer-shadow), inset 0 1px 0 var(--glass-rim-top), inset 0 -1px 0 var(--glass-rim-bottom)',
        }}
      >
        {/* Header / drag bar with subtle top-center grab handle */}
        <header
          className="qg-expanded-header"
          onDoubleClick={(e) => {
            if ((e.target as HTMLElement).closest('button')) return;
            onCollapse();
          }}
          style={{
            position: 'relative',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '15px 14px 10px',
            borderBottom: '1px solid var(--glass-border-subtle)',
            cursor: isDragging ? 'grabbing' : 'grab',
          }}
        >
          <span
            aria-hidden="true"
            className="qg-grab-handle"
            style={{
              position: 'absolute',
              top: 6,
              left: '50%',
              transform: 'translateX(-50%)',
            }}
          />
          <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
            <span style={{ fontSize: 13.5, fontWeight: 680, letterSpacing: '-0.02em' }}>
              QuotaGlass
            </span>
            {dashboard.is_offline && (
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 3,
                  fontSize: 10.5,
                  color: 'var(--quota-warn)',
                }}
              >
                <WifiOff size={10} /> 离线
              </span>
            )}
            {dashboard.settings.click_through && (
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 3,
                  fontSize: 10.5,
                  color: 'var(--quota-warn)',
                }}
              >
                <Lock size={10} /> 穿透
              </span>
            )}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <span className="tabular-nums" style={{ fontSize: 10.5, color: 'var(--text-tertiary)', marginRight: 5 }}>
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
                onTogglePin();
              }}
              title={pinned ? '取消固定（点击外部自动收起）' : '固定展开（点击外部不收起）'}
              aria-label={pinned ? '取消固定展开' : '固定展开'}
              aria-pressed={pinned}
              style={{
                color: pinned ? 'var(--accent-focus)' : undefined,
                background: pinned ? 'var(--glass-surface-hover)' : undefined,
              }}
            >
              {pinned ? <Pin size={12.5} /> : <PinOff size={12.5} />}
            </motion.button>
            <motion.button
              whileTap={{ scale: 0.96 }}
              type="button"
              className="glass-icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                onOpenSettings();
              }}
              title="设置"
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
              title="收起"
              aria-label="收起悬浮岛"
            >
              <Minimize2 size={12.5} />
            </motion.button>
          </div>
        </header>

        {/* Provider filter strip */}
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
          <LayoutGroup id="island-filters">
            <nav className="filter-strip" aria-label="平台筛选">
              <button
                type="button"
                className="glass-tab"
                data-active={providerFilter === 'all'}
                onClick={() => setProviderFilter('all')}
              >
                {providerFilter === 'all' && (
                  <motion.span
                    layoutId="qg-filter-lens"
                    className="qg-filter-lens"
                    transition={reduceMotion ? { duration: 0.01 } : LIQUID_FAST}
                  />
                )}
                <span className="glass-tab-content">
                  全部
                  <span className="tabular-nums" style={{ fontSize: 10, color: 'var(--text-tertiary)' }}>
                    {dashboard.accounts.length}
                  </span>
                </span>
              </button>
              {activeProviders.map(([kind, count]) => (
                <button
                  key={kind}
                  type="button"
                  className="glass-tab"
                  data-active={providerFilter === kind}
                  onClick={() => setProviderFilter(kind)}
                >
                  {providerFilter === kind && (
                    <motion.span
                      layoutId="qg-filter-lens"
                      className="qg-filter-lens"
                      transition={reduceMotion ? { duration: 0.01 } : LIQUID_FAST}
                    />
                  )}
                  <span className="glass-tab-content">
                    <span style={{ color: PROVIDER_META[kind].accent, display: 'flex' }}>
                      <ProviderGlyph kind={kind} size={10.5} />
                    </span>
                    <span>{PROVIDER_META[kind].short}</span>
                    {count > 1 && (
                      <span className="tabular-nums" style={{ fontSize: 10, color: 'var(--text-tertiary)' }}>
                        {count}
                      </span>
                    )}
                  </span>
                </button>
              ))}
            </nav>
          </LayoutGroup>
          <button
            type="button"
            className="glass-tab"
            data-active={compact}
            onClick={() => setCompact((v) => !v)}
            title="切换紧凑 / 详情视图"
            style={{
              flexShrink: 0,
              padding: '3px 8px',
              background: compact ? 'var(--glass-surface-hover)' : 'transparent',
              borderColor: compact ? 'var(--glass-border)' : 'transparent',
            }}
          >
            <span className="glass-tab-content">{compact ? '详情' : '紧凑'}</span>
          </button>
        </div>

        {/* Search input surfaced automatically for 5+ accounts */}
        {dashboard.accounts.length >= 5 && (
          <div style={{ padding: '8px 14px 0' }}>
            <div style={{ position: 'relative' }}>
              <Search
                size={12}
                style={{
                  position: 'absolute',
                  left: 10,
                  top: '50%',
                  transform: 'translateY(-50%)',
                  color: 'var(--text-tertiary)',
                  pointerEvents: 'none',
                }}
              />
              <input
                type="search"
                className="qg-input"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape' && searchQuery.trim().length > 0) {
                    e.stopPropagation();
                    setSearchQuery('');
                  }
                }}
                placeholder="搜索账号名或邮箱..."
                aria-label="搜索账号"
                style={{ width: '100%', paddingLeft: 28, paddingTop: 5, paddingBottom: 5, fontSize: 11.5 }}
              />
            </div>
          </div>
        )}

        {/* Airy scrollable account feed with feathered optical edges */}
        <div
          className="island-scroll island-scroll-fade"
          style={{
            flex: 1,
            padding: '14px 16px 18px',
          }}
        >
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={compact ? 'view-compact' : 'view-detail'}
              initial={reduceMotion ? { opacity: 1 } : { opacity: 0, scale: 0.99 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 0.99 }}
              transition={{ duration: reduceMotion ? 0.01 : 0.16, ease: 'easeOut' }}
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: compact ? 8 : 16,
              }}
            >
              {dashboard.accounts.length === 0 ? (
                <div
                  className="qg-inset-group"
                  style={{
                    padding: '28px 18px',
                    textAlign: 'center',
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    gap: 10,
                  }}
                >
                  <div style={{ fontSize: 13.5, fontWeight: 620, color: 'var(--text-primary)' }}>
                    尚未添加 AI 账号
                  </div>
                  <div style={{ fontSize: 12, color: 'var(--text-tertiary)', lineHeight: 1.5, maxWidth: 260 }}>
                    支持自动扫描本机已登录凭证，或手动添加任意数量的 24 类 AI 平台。
                  </div>
                  <div style={{ display: 'flex', gap: 8, marginTop: 4 }}>
                    <button
                      type="button"
                      className="glass-tab"
                      style={{
                        padding: '6px 12px',
                        background: 'var(--accent-focus)',
                        color: '#fff',
                        borderColor: 'transparent',
                        fontWeight: 560,
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        void invoke('scan_local_accounts').then(() => onRefresh());
                      }}
                    >
                      <span className="glass-tab-content">
                        <ScanSearch size={12.5} /> 自动扫描本机
                      </span>
                    </button>
                    <button
                      type="button"
                      className="glass-tab"
                      style={{
                        padding: '6px 12px',
                        background: 'var(--glass-surface-hover)',
                        borderColor: 'var(--glass-border)',
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpenSettings();
                      }}
                    >
                      <span className="glass-tab-content">
                        <Plus size={12.5} /> 添加账号
                      </span>
                    </button>
                  </div>
                </div>
              ) : visibleAccounts.length === 0 ? (
                <div style={{ padding: '36px 12px', textAlign: 'center', fontSize: 12, color: 'var(--text-tertiary)' }}>
                  没有匹配的账号
                </div>
              ) : compact ? (
                <div className="qg-inset-group">
                  {visibleAccounts.map((acc, idx) => (
                    <div key={acc.config.id}>
                      {idx > 0 && <div className="qg-inset-divider" />}
                      <CompactAccountRow account={acc} nowUnix={nowUnix} onOpenSettings={onOpenSettings} />
                    </div>
                  ))}
                </div>
              ) : (
                <>
                  {connectedAccounts.map((acc, idx) => (
                    <ActiveAccountSection
                      key={acc.config.id}
                      account={acc}
                      nowUnix={nowUnix}
                      showDivider={idx < connectedAccounts.length - 1}
                      expandedModels={expandedModels}
                      onToggleModel={toggleModelDrawer}
                      onOpenSettings={onOpenSettings}
                    />
                  ))}

                  {pendingAccounts.length > 0 && (
                    <div style={{ marginTop: connectedAccounts.length > 0 ? 4 : 0 }}>
                      <div
                        style={{
                          fontSize: 11,
                          fontWeight: 560,
                          color: 'var(--text-tertiary)',
                          margin: '0 0 7px 4px',
                          letterSpacing: '0.01em',
                        }}
                      >
                        待连接
                      </div>
                      <div className="qg-inset-group">
                        {pendingAccounts.map((acc, idx) => (
                          <div key={acc.config.id}>
                            {idx > 0 && <div className="qg-inset-divider" style={{ marginLeft: 46 }} />}
                            <PendingAccountRow
                              account={acc}
                              expanded={Boolean(expandedPending[acc.config.id])}
                              onToggle={() => togglePendingDetail(acc.config.id)}
                              onOpenSettings={onOpenSettings}
                            />
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </>
              )}
            </motion.div>
          </AnimatePresence>
        </div>
      </Glass>
    </motion.div>
  );
}

function CompactAccountRow({
  account,
  nowUnix,
  onOpenSettings,
}: {
  account: AccountState;
  nowUnix: number;
  onOpenSettings: (focusAccountId?: string) => void;
}) {
  const meta = PROVIDER_META[account.config.kind];
  const summary = extractAccountRings(account);
  const metric = accountMetricLabel(account);
  const tone = quotaTone(summary.worstPercent, summary.status);
  const isDual = summary.mode === 'dual' && summary.outer && summary.inner;
  const shortTone = summary.outer ? quotaTone(summary.outer.percent, summary.status) : 'muted';
  const longTone = summary.inner ? quotaTone(summary.inner.percent, summary.status) : 'muted';

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        minHeight: 46,
        padding: '8px 13px',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
        <div title={formatAccountRingTooltip(account, summary, nowUnix)} style={{ display: 'flex', flexShrink: 0 }}>
          <QuotaRing summary={summary} accentColor={meta.accent} size={26} showCachedDot>
            <span style={{ color: meta.accent, opacity: summary.mode === 'inactive' ? 0.38 : 0.96, display: 'flex' }}>
              <ProviderGlyph kind={account.config.kind} size={isDual ? 9 : 10.5} />
            </span>
          </QuotaRing>
        </div>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 12.5, fontWeight: 580, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {account.config.label}
          </div>
          <div style={{ fontSize: 10.5, color: 'var(--text-tertiary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {account.config.email ?? (account.connected ? meta.name : '未连接')}
          </div>
        </div>
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
        {isDual && summary.outer && summary.inner ? (
          <>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 11 }} className="tabular-nums">
              <span
                style={{
                  width: 5.5,
                  height: 5.5,
                  borderRadius: 999,
                  background: shortTone === 'ok' ? 'var(--quota-short-ok)' : `var(--quota-${shortTone})`,
                }}
              />
              <span style={{ color: 'var(--text-tertiary)' }}>{summary.outer.label}</span>
              <span className={shortTone === 'ok' ? 'tone-short-ok' : `tone-${shortTone}`} style={{ fontWeight: 640 }}>
                {formatPercent(summary.outer.percent)}
              </span>
            </span>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 11 }} className="tabular-nums">
              <span
                style={{
                  width: 5.5,
                  height: 5.5,
                  borderRadius: 999,
                  background: `var(--quota-${longTone})`,
                }}
              />
              <span style={{ color: 'var(--text-tertiary)' }}>{summary.inner.label}</span>
              <span className={`tone-${longTone}`} style={{ fontWeight: 640 }}>
                {formatPercent(summary.inner.percent)}
              </span>
            </span>
          </>
        ) : account.lowest_remaining != null ? (
          <span className={`tabular-nums tone-${tone}`} style={{ fontSize: 12.5, fontWeight: 650, minWidth: 32, textAlign: 'right' }}>
            {metric}
          </span>
        ) : account.balance_display ? (
          <span className="tabular-nums tone-ok" style={{ fontSize: 12.5, fontWeight: 650 }}>
            {account.balance_display}
          </span>
        ) : (
          <button type="button" className="qg-link-btn" onClick={() => onOpenSettings(account.config.id)}>
            去配置 ›
          </button>
        )}
      </div>
    </div>
  );
}

function ActiveAccountSection({
  account,
  nowUnix,
  showDivider,
  expandedModels,
  onToggleModel,
  onOpenSettings,
}: {
  account: AccountState;
  nowUnix: number;
  showDivider: boolean;
  expandedModels: Record<string, boolean>;
  onToggleModel: (key: string) => void;
  onOpenSettings: (focusAccountId?: string) => void;
}) {
  const meta = PROVIDER_META[account.config.kind];
  const summary = extractAccountRings(account);
  const showPlan = shouldShowPlanPill(account.config.label, account.config.plan_label);
  const isDual = summary.mode === 'dual' && summary.outer && summary.inner;
  const shortTone = summary.outer ? quotaTone(summary.outer.percent, summary.status) : 'muted';
  const longTone = summary.inner ? quotaTone(summary.inner.percent, summary.status) : 'muted';

  return (
    <section
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 12,
        paddingBottom: showDivider ? 16 : 2,
        borderBottom: showDivider ? '0.5px solid var(--glass-border-subtle)' : 'none',
      }}
    >
      {/* Unified dual-ring header + passive color-keyed legend */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
          <div title={formatAccountRingTooltip(account, summary, nowUnix)} style={{ display: 'flex', flexShrink: 0 }}>
            <QuotaRing summary={summary} accentColor={meta.accent} size={34} showCachedDot>
              <span style={{ color: meta.accent, opacity: summary.mode === 'inactive' ? 0.38 : 0.96, display: 'flex' }}>
                <ProviderGlyph kind={account.config.kind} size={isDual ? 12.5 : 14} />
              </span>
            </QuotaRing>
          </div>
          <div style={{ minWidth: 0 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span style={{ fontSize: 13.5, fontWeight: 640, letterSpacing: '-0.015em' }}>
                {account.config.label}
              </span>
              {showPlan && (
                <span style={{ fontSize: 10.5, color: 'var(--text-tertiary)' }}>
                  {account.config.plan_label}
                </span>
              )}
            </div>
            <div
              style={{
                fontSize: 11,
                color: 'var(--text-tertiary)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {account.config.email ?? meta.name}
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 9, flexShrink: 0 }}>
          {isDual && summary.outer && summary.inner ? (
            <>
              <span
                title={`外圈 ${summary.outer.sourceLabel}`}
                style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 11.5 }}
                className="tabular-nums"
              >
                <span
                  style={{
                    width: 6,
                    height: 6,
                    borderRadius: 999,
                    background: shortTone === 'ok' ? 'var(--quota-short-ok)' : `var(--quota-${shortTone})`,
                  }}
                />
                <span style={{ color: 'var(--text-tertiary)', fontWeight: 500 }}>{summary.outer.label}</span>
                <span className={shortTone === 'ok' ? 'tone-short-ok' : `tone-${shortTone}`} style={{ fontWeight: 660 }}>
                  {formatPercent(summary.outer.percent)}
                </span>
              </span>
              <span
                title={`内圈 ${summary.inner.sourceLabel}`}
                style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 11.5 }}
                className="tabular-nums"
              >
                <span
                  style={{
                    width: 6,
                    height: 6,
                    borderRadius: 999,
                    background: `var(--quota-${longTone})`,
                  }}
                />
                <span style={{ color: 'var(--text-tertiary)', fontWeight: 500 }}>{summary.inner.label}</span>
                <span className={`tone-${longTone}`} style={{ fontWeight: 660 }}>
                  {formatPercent(summary.inner.percent)}
                </span>
              </span>
            </>
          ) : account.lowest_remaining != null ? (
            <span
              className={`tabular-nums tone-${quotaTone(account.lowest_remaining, summary.status)}`}
              style={{ fontSize: 14, fontWeight: 680, letterSpacing: '-0.02em' }}
            >
              {formatPercent(account.lowest_remaining)}
            </span>
          ) : account.balance_display ? (
            <span className="tabular-nums tone-ok" style={{ fontSize: 14, fontWeight: 680 }}>
              {account.balance_display}
            </span>
          ) : null}
        </div>
      </div>

      {/* Services rendered directly with whitespace & subtle hairline — no box-in-box */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        {account.services.map((svc, idx) => (
          <ServiceSection
            key={`${account.config.id}:${svc.service_id}`}
            service={svc}
            nowUnix={nowUnix}
            showDivider={idx > 0}
            hasOtherLive={account.services.some(
              (other) => other.service_id !== svc.service_id && other.status === 'live',
            )}
            modelsOpen={Boolean(expandedModels[`${account.config.id}:${svc.service_id}`])}
            onToggleModels={() => onToggleModel(`${account.config.id}:${svc.service_id}`)}
            onConfigure={() => onOpenSettings(account.config.id)}
          />
        ))}
      </div>
    </section>
  );
}

function PendingAccountRow({
  account,
  expanded,
  onToggle,
  onOpenSettings,
}: {
  account: AccountState;
  expanded: boolean;
  onToggle: () => void;
  onOpenSettings: (focusAccountId?: string) => void;
}) {
  const meta = PROVIDER_META[account.config.kind];
  const slotNote =
    (account.config.kind === 'google' || account.config.kind === 'grok') &&
    account.config.google_browser_slot != null
      ? `/u/${account.config.google_browser_slot}`
      : null;

  return (
    <div>
      <div
        style={{
          minHeight: 46,
          padding: '8px 12px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
        }}
      >
        <button
          type="button"
          onClick={onToggle}
          style={{
            flex: 1,
            display: 'flex',
            alignItems: 'center',
            gap: 9,
            border: 'none',
            background: 'transparent',
            color: 'inherit',
            padding: 0,
            cursor: 'pointer',
            textAlign: 'left',
            minWidth: 0,
          }}
        >
          <span style={{ color: meta.accent, opacity: 0.78, display: 'flex', flexShrink: 0 }}>
            <ProviderGlyph kind={account.config.kind} size={14} />
          </span>
          <div style={{ minWidth: 0 }}>
            <div style={{ fontSize: 12.5, fontWeight: 560, display: 'flex', alignItems: 'center', gap: 5 }}>
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {account.config.label}
              </span>
              {slotNote && (
                <span className="tabular-nums" style={{ fontSize: 10.5, color: 'var(--text-tertiary)', fontWeight: 450 }}>
                  {slotNote}
                </span>
              )}
            </div>
          </div>
          <span style={{ color: 'var(--text-tertiary)', display: 'flex', marginLeft: 2 }}>
            <LiquidChevron open={expanded} size={13} />
          </span>
        </button>

        <button type="button" className="qg-link-btn" onClick={() => onOpenSettings(account.config.id)}>
          去配置 ›
        </button>
      </div>

      <LiquidDisclosure open={expanded}>
        <div
          style={{
            padding: '0 12px 10px 35px',
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
          }}
        >
          {account.services.map((svc) => (
            <div
              key={svc.service_id}
              title={svc.status_reason ?? svc.shared_note ?? undefined}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                fontSize: 11,
              }}
            >
              <span style={{ color: 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {shortServiceName(svc.display_name)}
              </span>
              <span style={{ color: 'var(--text-tertiary)', flexShrink: 0 }}>
                {provenanceLabel(svc.provenance, svc.status)}
              </span>
            </div>
          ))}
        </div>
      </LiquidDisclosure>
    </div>
  );
}

function ServiceSection({
  service,
  nowUnix,
  showDivider,
  hasOtherLive,
  modelsOpen,
  onToggleModels,
  onConfigure,
}: {
  service: ServiceQuota;
  nowUnix: number;
  showDivider: boolean;
  hasOtherLive: boolean;
  modelsOpen: boolean;
  onToggleModels: () => void;
  onConfigure: () => void;
}) {
  const lowest = serviceLowestRemaining(service);
  const tone = quotaTone(lowest, service.status);
  const compactUnavailable = hasOtherLive && service.status === 'unavailable';
  const statusColor =
    service.status === 'live'
      ? service.credits?.balance_display && lowest == null
        ? 'var(--quota-ok)'
        : `var(--quota-${tone})`
      : service.status === 'cached'
        ? 'var(--quota-warn)'
        : 'var(--text-tertiary)';

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 9,
        paddingTop: showDivider ? 10 : 0,
        borderTop: showDivider ? '0.5px solid var(--glass-border-subtle)' : 'none',
      }}
    >
      <div
        title={service.shared_note ?? undefined}
        style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}
      >
        <span
          style={{
            fontSize: 12,
            fontWeight: 580,
            color: 'var(--text-secondary)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {shortServiceName(service.display_name)}
        </span>
        {/* Similarity law: static provenance text is borderless; unconfigured optional service links to Settings */}
        {compactUnavailable && service.provenance === 'none' ? (
          <button
            type="button"
            className="qg-link-btn"
            title={service.status_reason ?? '点击前往设置开启'}
            onClick={(e) => {
              e.stopPropagation();
              onConfigure();
            }}
            style={{
              fontSize: 10.5,
              fontWeight: 520,
              color: 'var(--text-tertiary)',
              padding: '0 2px',
            }}
          >
            未开启 ›
          </button>
        ) : (
          <span
            title={compactUnavailable ? (service.status_reason ?? undefined) : undefined}
            style={{
              fontSize: 10.5,
              fontWeight: 520,
              color: statusColor,
              whiteSpace: 'nowrap',
              flexShrink: 0,
            }}
          >
            {compactUnavailable ? '未开启' : provenanceLabel(service.provenance, service.status)}
          </span>
        )}
      </div>

      {service.windows.length > 0 && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          {service.windows.map((w) => (
            <WindowBar key={w.id} window={w} status={service.status} nowUnix={nowUnix} />
          ))}
        </div>
      )}

      {service.credits && (service.credits.balance_display || (service.credits.reset_credits_available ?? 0) > 0) && (
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.5, color: 'var(--text-secondary)' }}>
          <span>{service.credits.balance_display ? '当前余额' : '附加重置卡'}</span>
          <span className="tabular-nums" style={{ fontWeight: 640, color: 'var(--text-primary)' }}>
            {service.credits.balance_display ?? ''}
            {(service.credits.reset_credits_available ?? 0) > 0
              ? `${service.credits.balance_display ? ' · ' : ''}重置卡 ${service.credits.reset_credits_available}`
              : ''}
          </span>
        </div>
      )}

      {service.status_reason && service.status !== 'live' && !compactUnavailable && (
        <div style={{ fontSize: 10.5, color: 'var(--text-tertiary)', lineHeight: 1.4 }}>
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
              fontSize: 11,
              color: 'var(--text-secondary)',
            }}
          >
            <LiquidChevron open={modelsOpen} size={12} />
            <span>各模型独立额度 ({service.models.length})</span>
          </button>
          <LiquidDisclosure open={modelsOpen}>
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 5,
                marginTop: 6,
                paddingTop: 6,
                borderTop: '0.5px solid var(--glass-border-subtle)',
              }}
            >
              {service.models.map((m) => (
                <div
                  key={m.model_id}
                  style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11, gap: 8 }}
                >
                  <span style={{ color: 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {m.display_name}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                    {m.resets_at && (
                      <span className="tabular-nums" style={{ fontSize: 10, color: 'var(--text-tertiary)' }}>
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
          </LiquidDisclosure>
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
  const shortOk = tone === 'ok' && isShortWindow(w);
  const pct = Math.max(0, Math.min(100, w.remaining_percent));
  const countdown = formatCountdown(w.resets_at, nowUnix);
  const resetClock = formatResetClock(w.resets_at);
  const isExhausted = (status === 'live' || status === 'cached') && pct <= 0.5;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11.5, gap: 6 }}>
        <span style={{ color: 'var(--text-primary)', fontWeight: 520 }}>{w.label}</span>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          {countdown && !(w.remaining_percent >= 99.9 && countdown === '即将重置') && (
            <span
              className="tabular-nums"
              title={resetClock ? `重置时间 ${resetClock}` : undefined}
              style={{ fontSize: 10.5, color: 'var(--text-tertiary)', whiteSpace: 'nowrap', flexShrink: 0 }}
            >
              {countdown === '即将重置' ? '即将重置' : `${countdown}后重置`}
            </span>
          )}
          <span
            className={`tabular-nums ${shortOk ? 'tone-short-ok' : `tone-${tone}`}`}
            style={{ fontWeight: 660, minWidth: 34, textAlign: 'right' }}
          >
            {formatPercent(w.remaining_percent)}
          </span>
        </div>
      </div>
      <div
        style={{
          height: 5,
          borderRadius: 999,
          background: isExhausted ? 'var(--quota-crit-track)' : 'var(--glass-track)',
          overflow: 'hidden',
        }}
      >
        <motion.div
          className={shortOk ? 'bar-fill-short-ok' : `bar-fill-${tone}`}
          initial={false}
          animate={{ width: `${pct}%` }}
          transition={LIQUID_SPRING}
          style={{
            height: '100%',
            minWidth: pct > 0.5 ? 5 : 0,
            borderRadius: 999,
            boxShadow: 'inset 0 0.5px 0 rgba(255, 255, 255, 0.22)',
            transitionProperty: 'background-color',
            transitionDuration: '240ms',
            transitionTimingFunction: 'ease-out',
          }}
        />
      </div>
    </div>
  );
}
