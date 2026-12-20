import { Glass } from 'glisse';
import { Lock } from 'lucide-react';
import { motion } from 'motion/react';
import { type AccountState, type DockEdge, PROVIDER_META } from '../types';
import { accountMetricLabel, formatPercent, quotaTone } from '../utils/format';
import { ProviderGlyph } from './BrandIcons';
import { QuotaRing } from './QuotaRing';

interface CollapsedPillProps {
  accounts: AccountState[];
  dockedEdge: DockEdge | null;
  clickThrough: boolean;
  isOffline: boolean;
  isRefreshing: boolean;
  onExpand: () => void;
  onPointerDownDrag: (e: React.PointerEvent) => void;
}

export function CollapsedPill({
  accounts,
  dockedEdge,
  clickThrough,
  isOffline,
  isRefreshing,
  onExpand,
  onPointerDownDrag,
}: CollapsedPillProps) {
  const isVertical = dockedEdge === 'left' || dockedEdge === 'right';

  // Prioritize accounts with live readings (lowest % first) so the pill surfaces urgent quotas regardless of count.
  const ordered = [...accounts].sort((a, b) => {
    const av = a.lowest_remaining ?? 101;
    const bv = b.lowest_remaining ?? 101;
    return av - bv;
  });

  const lowestPct = accounts.reduce<number | null>((acc, item) => {
    if (item.lowest_remaining == null) return acc;
    return acc == null ? item.lowest_remaining : Math.min(acc, item.lowest_remaining);
  }, null);
  const lowestTone = quotaTone(lowestPct, lowestPct != null ? 'live' : 'unavailable');

  if (isVertical) {
    const maxVisible = 4;
    const overflow = Math.max(0, ordered.length - maxVisible);
    return (
      <motion.div
        key="pill-vertical"
        initial={{ opacity: 0, scale: 0.96 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0, scale: 0.97 }}
        whileTap={{ scale: 0.97 }}
        transition={{ type: 'spring', duration: 0.3, bounce: 0 }}
        style={{ width: '100%', height: '100%' }}
      >
        <Glass
          variant="regular"
          interactive
          onPointerDown={onPointerDownDrag}
          onClick={onExpand}
          role="button"
          tabIndex={0}
          aria-label="展开 QuotaGlass"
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
            cursor: 'grab',
            padding: '8px 4px',
            backgroundColor: 'var(--glass-bg)',
            border: '1px solid var(--glass-border)',
            boxShadow: 'inset 0 1px 0 var(--glass-rim-top), inset 0 -1px 0 var(--glass-rim-bottom)',
          }}
        >
          {ordered.slice(0, maxVisible).map((acc) => (
            <div
              key={acc.config.id}
              title={`${acc.config.label}: ${accountMetricLabel(acc)}`}
              style={{ position: 'relative', display: 'flex', alignItems: 'center', justifyContent: 'center' }}
            >
              <QuotaRing
                percent={acc.lowest_remaining}
                status={acc.connected ? (acc.lowest_remaining != null ? 'live' : 'unavailable') : 'auth_required'}
                size={21}
                strokeWidth={2.5}
              />
              <span
                style={{
                  position: 'absolute',
                  color: PROVIDER_META[acc.config.kind].accent,
                  opacity: acc.connected ? 0.95 : 0.42,
                  display: 'flex',
                }}
              >
                <ProviderGlyph kind={acc.config.kind} size={9} />
              </span>
            </div>
          ))}
          {overflow > 0 && (
            <span className="tabular-nums" style={{ fontSize: 9.5, fontWeight: 650, color: 'var(--text-tertiary)' }}>
              +{overflow}
            </span>
          )}
        </Glass>
      </motion.div>
    );
  }

  const maxVisible = 5;
  const shown = ordered.slice(0, maxVisible);
  const overflow = Math.max(0, ordered.length - maxVisible);

  return (
    <motion.div
      key="pill-horizontal"
      initial={{ opacity: 0, scale: 0.96 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.97 }}
      whileTap={{ scale: 0.97 }}
      transition={{ type: 'spring', duration: 0.3, bounce: 0 }}
      style={{ width: '100%', height: '100%' }}
    >
      <Glass
        variant="regular"
        interactive
        onPointerDown={onPointerDownDrag}
        onClick={onExpand}
        role="button"
        tabIndex={0}
        aria-label="展开 QuotaGlass"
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
          justifyContent: 'space-between',
          gap: 8,
          padding: '0 13px',
          cursor: 'grab',
          backgroundColor: 'var(--glass-bg)',
          border: '1px solid var(--glass-border)',
          boxShadow: 'inset 0 1px 0 var(--glass-rim-top), inset 0 -1px 0 var(--glass-rim-bottom)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          {ordered.length === 0 ? (
            <span style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-primary)', whiteSpace: 'nowrap' }}>
              QuotaGlass · 点击添加
            </span>
          ) : (
            shown.map((acc) => (
            <div
              key={acc.config.id}
              title={`${acc.config.label}: ${accountMetricLabel(acc)}`}
              style={{
                position: 'relative',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 23,
                height: 23,
                flexShrink: 0,
              }}
            >
              <QuotaRing
                percent={acc.lowest_remaining}
                status={acc.connected ? (acc.lowest_remaining != null ? 'live' : 'unavailable') : 'auth_required'}
                size={23}
                strokeWidth={2.4}
              />
              <span
                style={{
                  position: 'absolute',
                  display: 'flex',
                  color: PROVIDER_META[acc.config.kind].accent,
                  opacity: acc.connected ? 0.95 : 0.42,
                }}
              >
                <ProviderGlyph kind={acc.config.kind} size={9.5} />
              </span>
            </div>
          ))
          )}
          {overflow > 0 && (
            <span
              className="tabular-nums"
              style={{
                fontSize: 10,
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
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            borderLeft: '1px solid var(--glass-border-subtle)',
            paddingLeft: 9,
            flexShrink: 0,
          }}
        >
          {clickThrough && <Lock size={11} className="tone-warn" aria-label="穿透模式已开启" />}
          <span
            className={`tabular-nums tone-${lowestTone}`}
            style={{ fontSize: 13, fontWeight: 650, letterSpacing: '-0.02em' }}
          >
            {formatPercent(lowestPct)}
          </span>
          <span
            className={isRefreshing ? 'qg-live-pulse' : undefined}
            style={{
              width: 5,
              height: 5,
              borderRadius: 999,
              background: isRefreshing
                ? 'var(--accent-focus)'
                : isOffline
                  ? 'var(--quota-warn)'
                  : lowestPct != null
                    ? 'var(--quota-ok)'
                    : 'var(--quota-muted)',
            }}
          />
        </div>
      </Glass>
    </motion.div>
  );
}
