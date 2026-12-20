import type { QuotaStatus } from '../types';
import { quotaTone } from '../utils/format';

interface QuotaRingProps {
  percent: number | null | undefined;
  status?: QuotaStatus;
  size?: number;
  strokeWidth?: number;
  label?: string;
}

export function QuotaRing({ percent, status, size = 22, strokeWidth = 2.6, label }: QuotaRingProps) {
  const radius = (size - strokeWidth) / 2;
  const circumference = 2 * Math.PI * radius;
  const clamped = percent != null && Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : 0;
  const tone = quotaTone(percent, status);
  const dashOffset = circumference * (1 - clamped / 100);

  const strokeVar =
    tone === 'ok'
      ? 'var(--quota-ok)'
      : tone === 'warn'
        ? 'var(--quota-warn)'
        : tone === 'crit'
          ? 'var(--quota-crit)'
          : 'var(--quota-muted)';

  const hasValue = percent != null && Number.isFinite(percent) && (status === undefined || status === 'live' || status === 'cached');

  return (
    <svg
      width={size}
      height={size}
      viewBox={`0 0 ${size} ${size}`}
      role="img"
      aria-label={label ?? (hasValue ? `${Math.round(clamped)}%` : '暂无数据')}
      style={{ flexShrink: 0, transform: 'rotate(-90deg)' }}
    >
      <circle
        cx={size / 2}
        cy={size / 2}
        r={radius}
        fill="none"
        stroke="var(--glass-track)"
        strokeWidth={strokeWidth}
      />
      {hasValue && (
        <circle
          cx={size / 2}
          cy={size / 2}
          r={radius}
          fill="none"
          stroke={strokeVar}
          strokeWidth={strokeWidth}
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={dashOffset}
          style={{
            transitionProperty: 'stroke-dashoffset, stroke',
            transitionDuration: '320ms',
            transitionTimingFunction: 'cubic-bezier(0.2, 0, 0, 1)',
          }}
        />
      )}
    </svg>
  );
}
