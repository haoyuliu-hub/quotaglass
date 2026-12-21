import type { ReactNode } from 'react';
import type { QuotaStatus } from '../types';
import {
  type AccountRingSummary,
  DEFAULT_QUOTA_THRESHOLDS,
  type QuotaThresholds,
  isAccountCritical,
  quotaTone,
} from '../utils/format';

interface QuotaRingProps {
  /** Backwards-compatible single-ring percentage. */
  percent?: number | null;
  status?: QuotaStatus;
  /** Structured dual/single/balance/inactive summary (WatchOS-style concentric rings). */
  summary?: AccountRingSummary;
  /** Shared user-configured warning/critical thresholds. */
  thresholds?: QuotaThresholds;
  /** Used for balance-only connected ring tint. */
  accentColor?: string;
  size?: number;
  strokeWidth?: number;
  label?: string;
  showCachedDot?: boolean;
  children?: ReactNode;
}

interface RingGeometry {
  outerR: number;
  outerSw: number;
  innerR: number;
  innerSw: number;
  singleR: number;
  singleSw: number;
}

function getGeometry(size: number, customSw?: number): RingGeometry {
  if (size >= 33) {
    return {
      outerR: 15.2,
      outerSw: 2.6,
      innerR: 11.0,
      innerSw: 2.2,
      singleR: 15.1,
      singleSw: customSw ?? 2.8,
    };
  }
  if (size >= 27) {
    return {
      outerR: 12.4,
      outerSw: 2.2,
      innerR: 8.85,
      innerSw: 1.9,
      singleR: 12.25,
      singleSw: customSw ?? 2.5,
    };
  }
  if (size >= 24) {
    return {
      outerR: 11.45,
      outerSw: 2.1,
      innerR: 8.1,
      innerSw: 1.8,
      singleR: 11.3,
      singleSw: customSw ?? 2.4,
    };
  }
  const sw = customSw ?? 2.4;
  return {
    outerR: (size - sw) / 2,
    outerSw: sw,
    innerR: Math.max(2, (size - sw) / 2 - sw - 1.4),
    innerSw: Math.max(1.5, sw - 0.4),
    singleR: (size - sw) / 2,
    singleSw: sw,
  };
}

function strokeColorForRing(
  percent: number,
  status: QuotaStatus,
  isShortOuter: boolean,
  thresholds: QuotaThresholds,
): string {
  const tone = quotaTone(percent, status, thresholds);
  if (tone === 'crit') return 'var(--quota-crit)';
  if (tone === 'warn') return 'var(--quota-warn)';
  if (tone === 'ok') return isShortOuter ? 'var(--quota-short-ok)' : 'var(--quota-ok)';
  return 'var(--quota-muted)';
}

function RingCircle({
  cx,
  cy,
  r,
  sw,
  percent,
  status,
  isShortOuter,
  thresholds,
  expiredCache = false,
  trackOpacity = 1,
}: {
  cx: number;
  cy: number;
  r: number;
  sw: number;
  percent: number;
  status: QuotaStatus;
  isShortOuter: boolean;
  thresholds: QuotaThresholds;
  expiredCache?: boolean;
  trackOpacity?: number;
}) {
  const clamped = Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : 0;
  const hasValue = status === 'live' || status === 'cached';
  const exhausted = hasValue && clamped <= 0.5;
  const circumference = 2 * Math.PI * r;
  const dashOffset = circumference * (1 - clamped / 100);
  const stroke = strokeColorForRing(clamped, status, isShortOuter, thresholds);

  return (
    <>
      <circle
        cx={cx}
        cy={cy}
        r={r}
        fill="none"
        stroke={exhausted ? 'var(--quota-crit-track)' : 'var(--glass-track)'}
        strokeOpacity={exhausted ? 1 : trackOpacity}
        strokeWidth={sw}
      />
      {hasValue && clamped > 0.5 && (
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="none"
          stroke={stroke}
          strokeOpacity={expiredCache ? 0.34 : status === 'cached' ? 0.58 : 0.94}
          strokeWidth={sw}
          strokeLinecap="round"
          strokeDasharray={expiredCache ? '2.5 2.5' : circumference}
          strokeDashoffset={expiredCache ? 0 : dashOffset}
          style={{
            transitionProperty: 'stroke-dashoffset, stroke, stroke-opacity',
            transitionDuration: '320ms',
            transitionTimingFunction: 'cubic-bezier(0.2, 0, 0, 1)',
          }}
        />
      )}
    </>
  );
}

export function QuotaRing({
  percent,
  status,
  summary,
  thresholds = DEFAULT_QUOTA_THRESHOLDS,
  accentColor,
  size = 28,
  strokeWidth,
  label,
  showCachedDot = false,
  children,
}: QuotaRingProps) {
  const geo = getGeometry(size, strokeWidth);
  const half = size / 2;

  const isDual = summary?.mode === 'dual' && summary.outer && summary.inner;
  const isBalance = summary?.mode === 'balance';
  const isInactive = summary?.mode === 'inactive';

  const singlePct = summary?.mode === 'single' && summary.outer ? summary.outer.percent : percent;
  const singleStatus = summary?.outer?.status ?? summary?.status ?? status ?? 'live';
  const singleExpired = summary?.mode === 'single' && Boolean(summary.outer?.expiredCache);
  const singleHasValue =
    singlePct != null &&
    Number.isFinite(singlePct) &&
    (singleStatus === 'live' || singleStatus === 'cached');
  const critLimit = Math.max(0, Math.min(100, thresholds.critPct));
  const isCrit = summary
    ? isAccountCritical(summary, thresholds)
    : singleHasValue && (singlePct ?? 100) <= critLimit;

  const ariaLabel =
    label ??
    (isDual && summary?.outer && summary?.inner
      ? `外圈${summary.outer.label} ${Math.round(summary.outer.percent)}%${summary.outer.status === 'cached' ? '（缓存）' : ''}，内圈${summary.inner.label} ${Math.round(summary.inner.percent)}%${summary.inner.status === 'cached' ? '（缓存）' : ''}`
      : isBalance
        ? '已连接余额账户'
        : singleHasValue && singlePct != null
          ? `${Math.round(Math.max(0, Math.min(100, singlePct)))}%`
          : '暂无数据');

  const svg = (
    <svg
      width={size}
      height={size}
      viewBox={`0 0 ${size} ${size}`}
      shapeRendering="geometricPrecision"
      role="img"
      aria-label={ariaLabel}
      className={isCrit ? 'qg-ring-crit-aura' : undefined}
      style={{ flexShrink: 0, transform: 'rotate(-90deg)', display: 'block' }}
    >
      {isDual && summary?.outer && summary?.inner ? (
        <>
          <RingCircle
            cx={half}
            cy={half}
            r={geo.outerR}
            sw={geo.outerSw}
            percent={summary.outer.percent}
            status={summary.outer.status}
            isShortOuter={true}
            thresholds={thresholds}
            expiredCache={summary.outer.expiredCache}
            trackOpacity={1}
          />
          <RingCircle
            cx={half}
            cy={half}
            r={geo.innerR}
            sw={geo.innerSw}
            percent={summary.inner.percent}
            status={summary.inner.status}
            isShortOuter={false}
            thresholds={thresholds}
            expiredCache={summary.inner.expiredCache}
            trackOpacity={0.68}
          />
        </>
      ) : isBalance ? (
        <circle
          cx={half}
          cy={half}
          r={size / 2 - 1.5}
          fill="none"
          stroke={accentColor ?? 'var(--quota-ok)'}
          strokeOpacity={0.48}
          strokeWidth={1.6}
        />
      ) : isInactive ? (
        <circle
          cx={half}
          cy={half}
          r={size / 2 - 1.5}
          fill="none"
          stroke="var(--glass-track)"
          strokeOpacity={0.85}
          strokeWidth={1.6}
          strokeDasharray="2 2.6"
        />
      ) : (
        <RingCircle
          cx={half}
          cy={half}
          r={geo.singleR}
          sw={geo.singleSw}
          percent={singlePct ?? 0}
          status={singleHasValue ? singleStatus : 'unavailable'}
          isShortOuter={false}
          thresholds={thresholds}
          expiredCache={singleExpired}
          trackOpacity={1}
        />
      )}
    </svg>
  );

  if (!children && !showCachedDot) {
    return svg;
  }

  return (
    <div
      style={{
        position: 'relative',
        width: size,
        height: size,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
      }}
    >
      {svg}
      {children && (
        <span
          style={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            pointerEvents: 'none',
          }}
        >
          {children}
        </span>
      )}
      {showCachedDot && (summary?.hasCachedRing || summary?.status === 'cached') && (
        <span
          title={summary?.hasExpiredCache ? '缓存已过重置点，待刷新' : '含缓存数据'}
          style={{
            position: 'absolute',
            right: -0.5,
            bottom: -0.5,
            width: 5.5,
            height: 5.5,
            borderRadius: 999,
            background: summary?.hasExpiredCache ? 'var(--quota-crit)' : 'var(--quota-warn)',
            border: '1.2px solid var(--glass-bg)',
            pointerEvents: 'none',
          }}
        />
      )}
    </div>
  );
}
