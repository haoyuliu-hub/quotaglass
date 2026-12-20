import { useEffect, useState } from 'react';
import { Glass } from 'glisse';
import { Lock, WifiOff } from 'lucide-react';
import { motion } from 'motion/react';
import { type AccountState, type DockEdge, PROVIDER_META } from '../types';
import {
  extractAccountRings,
  formatAccountRingTooltip,
} from '../utils/format';
import { ProviderGlyph } from './BrandIcons';
import { QuotaRing } from './QuotaRing';

interface CollapsedPillProps {
  accounts: AccountState[];
  dockedEdge: DockEdge | null;
  clickThrough: boolean;
  isOffline: boolean;
  isRefreshing: boolean;
  isDragging: boolean;
  lastGlobalRefresh: number | null;
  onExpand: () => void;
  onPillMouseEnter: () => void;
  onPillMouseLeave: () => void;
  onPointerDownDrag: (e: React.PointerEvent) => void;
}

export function CollapsedPill({
  accounts,
  dockedEdge,
  clickThrough,
  isOffline,
  isRefreshing,
  isDragging,
  lastGlobalRefresh,
  onExpand,
  onPillMouseEnter,
  onPillMouseLeave,
  onPointerDownDrag,
}: CollapsedPillProps) {
  const [nowUnix, setNowUnix] = useState(() => Math.floor(Date.now() / 1000));
  useEffect(() => {
    const id = window.setInterval(() => setNowUnix(Math.floor(Date.now() / 1000)), 60_000);
    return () => window.clearInterval(id);
  }, []);

  const isVertical = dockedEdge === 'left' || dockedEdge === 'right';
  const effectiveNow = lastGlobalRefresh ? Math.max(nowUnix, lastGlobalRefresh) : nowUnix;

  // Tier 0: active quota accounts (lowest % first), Tier 1: balance-only connected, Tier 2: inactive.
  const enriched = accounts
    .map((account) => ({ account, summary: extractAccountRings(account) }))
    .sort((a, b) => {
      const rank = (m: typeof a.summary.mode) =>
        m === 'dual' || m === 'single' ? 0 : m === 'balance' ? 1 : 2;
      const ra = rank(a.summary.mode);
      const rb = rank(b.summary.mode);
      if (ra !== rb) return ra - rb;
      if (ra === 0) {
        const av = a.summary.worstPercent ?? 101;
        const bv = b.summary.worstPercent ?? 101;
        if (av !== bv) return av - bv;
      }
      return a.account.config.sort_order - b.account.config.sort_order;
    });

  const hasCrit = enriched.some(
    (e) =>
      e.summary.worstPercent != null &&
      e.summary.worstPercent <= 10 &&
      (e.summary.status === 'live' || e.summary.status === 'cached'),
  );
  const hasConnected = enriched.some((e) => e.summary.mode !== 'inactive');

  const statusDotColor = isRefreshing
    ? 'var(--accent-focus)'
    : isOffline
      ? 'var(--quota-warn)'
      : hasCrit
        ? 'var(--quota-crit)'
        : hasConnected
          ? 'var(--quota-ok)'
          : 'var(--quota-muted)';

  const outerShadow =
    'var(--island-outer-shadow), inset 0 1px 0 var(--glass-rim-top), inset 0 -1px 0 var(--glass-rim-bottom)';

  if (isVertical) {
    const maxVisible = 4;
    const shown = enriched.slice(0, maxVisible);
    const overflow = Math.max(0, enriched.length - maxVisible);
    return (
      <motion.div
        key="pill-vertical"
        initial={{ opacity: 0, scale: 0.96 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0, scale: 0.97 }}
        transition={{ type: 'spring', duration: 0.28, bounce: 0 }}
        style={{ width: '100%', height: '100%' }}
      >
        <Glass
          variant="regular"
          className="qg-pill-shell"
          onPointerDown={onPointerDownDrag}
          onMouseEnter={onPillMouseEnter}
          onMouseLeave={onPillMouseLeave}
          role="button"
          tabIndex={0}
          aria-label="点击展开 QuotaGlass（拖动移动位置）"
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onExpand();
            }
          }}
          style={{
            width: '100%',
            height: '100%',
            borderRadius: 22,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 6,
            cursor: isDragging ? 'grabbing' : 'pointer',
            padding: '9px 4px',
            backgroundColor: 'var(--glass-bg)',
            backgroundImage: 'var(--glass-sheen)',
            border: '1px solid var(--glass-border)',
            boxShadow: outerShadow,
          }}
        >
          {shown.map(({ account, summary }) => {
            const isDual = summary.mode === 'dual';
            return (
              <div
                key={account.config.id}
                className="qg-pill-ring-item"
                title={formatAccountRingTooltip(account, summary, effectiveNow)}
              >
                <QuotaRing
                  summary={summary}
                  accentColor={PROVIDER_META[account.config.kind].accent}
                  size={26}
                  showCachedDot
                >
                  <span
                    style={{
                      display: 'flex',
                      color: PROVIDER_META[account.config.kind].accent,
                      opacity: summary.mode === 'inactive' ? 0.38 : 0.96,
                    }}
                  >
                    <ProviderGlyph kind={account.config.kind} size={isDual ? 9 : 10.5} />
                  </span>
                </QuotaRing>
              </div>
            );
          })}
          {overflow > 0 && (
            <span
              className="tabular-nums"
              style={{
                fontSize: 9.5,
                fontWeight: 650,
                color: 'var(--text-secondary)',
                background: 'var(--glass-surface-hover)',
                border: '1px solid var(--glass-border-subtle)',
                borderRadius: 999,
                padding: '1px 5px',
              }}
            >
              +{overflow}
            </span>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 3, marginTop: 1 }}>
            {clickThrough && <Lock size={10} className="tone-warn" aria-label="穿透模式已开启" />}
            {isOffline && <WifiOff size={10} className="tone-warn" aria-label="离线模式" />}
            <span
              className={isRefreshing ? 'qg-live-pulse' : undefined}
              style={{
                width: 5.5,
                height: 5.5,
                borderRadius: 999,
                background: statusDotColor,
                opacity: !isRefreshing && !isOffline && !hasCrit && hasConnected ? 0.78 : 1,
              }}
            />
          </div>
        </Glass>
      </motion.div>
    );
  }

  const maxVisible = 5;
  const shown = enriched.slice(0, maxVisible);
  const overflow = Math.max(0, enriched.length - maxVisible);

  return (
    <motion.div
      key="pill-horizontal"
      initial={{ opacity: 0, scale: 0.96 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.97 }}
      transition={{ type: 'spring', duration: 0.28, bounce: 0 }}
      style={{ width: '100%', height: '100%' }}
    >
      <Glass
        variant="regular"
        className="qg-pill-shell"
        onPointerDown={onPointerDownDrag}
        onMouseEnter={onPillMouseEnter}
        onMouseLeave={onPillMouseLeave}
        role="button"
        tabIndex={0}
        aria-label="点击展开 QuotaGlass（拖动移动位置）"
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            onExpand();
          }
        }}
        style={{
          width: '100%',
          height: '100%',
          borderRadius: 999,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 7,
          padding: '0 10px',
          cursor: isDragging ? 'grabbing' : 'pointer',
          backgroundColor: 'var(--glass-bg)',
          backgroundImage: 'var(--glass-sheen)',
          border: '1px solid var(--glass-border)',
          boxShadow: outerShadow,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
          {enriched.length === 0 ? (
            <span style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-primary)', whiteSpace: 'nowrap' }}>
              QuotaGlass · 点击添加
            </span>
          ) : (
            shown.map(({ account, summary }) => {
              const isDual = summary.mode === 'dual';
              return (
                <div
                  key={account.config.id}
                  className="qg-pill-ring-item"
                  title={formatAccountRingTooltip(account, summary, effectiveNow)}
                >
                  <QuotaRing
                    summary={summary}
                    accentColor={PROVIDER_META[account.config.kind].accent}
                    size={28}
                    showCachedDot
                  >
                    <span
                      style={{
                        display: 'flex',
                        color: PROVIDER_META[account.config.kind].accent,
                        opacity: summary.mode === 'inactive' ? 0.38 : 0.96,
                      }}
                    >
                      <ProviderGlyph kind={account.config.kind} size={isDual ? 10 : 11} />
                    </span>
                  </QuotaRing>
                </div>
              );
            })
          )}
          {overflow > 0 && (
            <span
              className="tabular-nums"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                height: 20,
                fontSize: 10,
                fontWeight: 650,
                color: 'var(--text-secondary)',
                background: 'var(--glass-surface-hover)',
                border: '1px solid var(--glass-border-subtle)',
                borderRadius: 999,
                padding: '0 6px',
              }}
            >
              +{overflow}
            </span>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, marginLeft: 1, flexShrink: 0 }}>
          {clickThrough && <Lock size={10.5} className="tone-warn" aria-label="穿透模式已开启" />}
          {isOffline && <WifiOff size={10.5} className="tone-warn" aria-label="离线模式" />}
          <span
            className={isRefreshing ? 'qg-live-pulse' : undefined}
            title={
              isRefreshing
                ? '正在同步...'
                : isOffline
                  ? '离线缓存模式'
                  : hasCrit
                    ? '有账号剩余额度低于 10%'
                    : '点击展开，拖动移动位置'
            }
            style={{
              width: 5.5,
              height: 5.5,
              borderRadius: 999,
              background: statusDotColor,
              opacity: !isRefreshing && !isOffline && !hasCrit && hasConnected ? 0.78 : 1,
            }}
          />
        </div>
      </Glass>
    </motion.div>
  );
}
