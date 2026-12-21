import { useNowUnix } from '../hooks/useCountdown';
import { formatCountdown, formatRelativeTime, formatResetClock } from '../utils/format';

export function CountdownText({
  resetsAt,
  isCached,
  remainingPercent,
}: {
  resetsAt: number | null | undefined;
  isCached: boolean;
  remainingPercent: number;
}) {
  const nowUnix = useNowUnix(resetsAt != null && resetsAt > 0, 1000);
  if (resetsAt == null || !Number.isFinite(resetsAt) || resetsAt <= 0) return null;

  const pastReset = resetsAt <= nowUnix;
  const resetClock = formatResetClock(resetsAt);

  if (pastReset) {
    return (
      <span
        className="tabular-nums tone-warn"
        title={resetClock ? `重置点 ${resetClock}` : undefined}
        style={{ fontSize: 10.5, whiteSpace: 'nowrap', flexShrink: 0 }}
      >
        {isCached ? '已过重置点 · 待刷新' : '到点待刷新'}
      </span>
    );
  }

  const countdown = formatCountdown(resetsAt, nowUnix);
  if (!countdown || (remainingPercent >= 99.9 && countdown === '即将重置')) return null;

  return (
    <span
      className="tabular-nums"
      title={resetClock ? `重置时间 ${resetClock}` : undefined}
      style={{ fontSize: 10.5, color: 'var(--text-tertiary)', whiteSpace: 'nowrap', flexShrink: 0 }}
    >
      {countdown === '即将重置' ? '即将重置' : `${countdown}后重置`}
    </span>
  );
}

export function RelativeTimeText({ timestamp }: { timestamp: number | null | undefined }) {
  const nowUnix = useNowUnix(true, 15_000);
  return (
    <span className="tabular-nums" style={{ fontSize: 10.5, color: 'var(--text-tertiary)', marginRight: 5 }}>
      {formatRelativeTime(timestamp, nowUnix)}
    </span>
  );
}
