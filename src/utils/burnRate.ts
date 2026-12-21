import type { QuotaHistoryPoint } from '../types';

export interface SparklinePoint {
  t: number;
  pct: number;
}

export interface BurnEstimate {
  status: 'estimating' | 'steady' | 'insufficient_data';
  reason: string;
  sampleCount: number;
  spanMinutes: number;
  recentDrop30m: number | null;
  recentDrop60m: number | null;
  dropPerHour: number | null;
  estimatedHoursLeft: number | null;
  projectedAtResetPct: number | null;
  willExhaustBeforeReset: boolean;
  segments: SparklinePoint[][];
}

const MIN_SAMPLES = 6;
const MIN_SPAN_SECS = 25 * 60;
const GAP_BREAK_SECS = 90 * 60;
const REFILL_BREAK_PCT = 5;

/**
 * Splits raw quota history rows into continuous segments broken at reset advances,
 * upward refills (>5%), or long sampling gaps (>90m).
 */
export function segmentHistoryPoints(points: QuotaHistoryPoint[]): SparklinePoint[][] {
  if (points.length === 0) return [];
  const sorted = [...points]
    .filter((p) => Number.isFinite(p.remaining_percent) && Number.isFinite(p.sampled_at))
    .sort((a, b) => a.sampled_at - b.sampled_at);

  // Deduplicate identical timestamps (keep last).
  const dedup: QuotaHistoryPoint[] = [];
  for (const p of sorted) {
    if (dedup.length > 0 && dedup[dedup.length - 1].sampled_at === p.sampled_at) {
      dedup[dedup.length - 1] = p;
    } else {
      dedup.push(p);
    }
  }

  const segments: SparklinePoint[][] = [];
  let cur: SparklinePoint[] = [];
  let prev: QuotaHistoryPoint | null = null;

  for (const p of dedup) {
    let breakSegment = false;
    if (prev) {
      if (p.sampled_at - prev.sampled_at > GAP_BREAK_SECS) breakSegment = true;
      if (
        prev.resets_at != null &&
        p.resets_at != null &&
        Math.abs(p.resets_at - prev.resets_at) > 60
      ) {
        breakSegment = true;
      }
      if (p.remaining_percent - prev.remaining_percent > REFILL_BREAK_PCT) breakSegment = true;
    }
    if (breakSegment && cur.length > 0) {
      segments.push(cur);
      cur = [];
    }
    cur.push({ t: p.sampled_at, pct: Math.max(0, Math.min(100, p.remaining_percent)) });
    prev = p;
  }
  if (cur.length > 0) segments.push(cur);
  return segments;
}

function netDropSince(segment: SparklinePoint[], nowUnix: number, lookbackSecs: number): number | null {
  if (segment.length < 2) return null;
  const last = segment[segment.length - 1];
  const cutoff = nowUnix - lookbackSecs;
  let anchor: SparklinePoint | null = null;
  for (const p of segment) {
    if (p.t <= cutoff) anchor = p;
    else if (!anchor) {
      anchor = p;
      break;
    }
  }
  if (!anchor || anchor.t >= last.t) return null;
  return Math.max(0, Math.round((anchor.pct - last.pct) * 10) / 10);
}

/**
 * Computes factual recent drops and a conservative conditional burn-rate estimate.
 * Never extrapolates from fewer than 6 distinct samples spanning at least 25 minutes.
 */
export function computeBurnEstimate(
  points: QuotaHistoryPoint[],
  currentPercent: number,
  resetsAt: number | null,
  nowUnix: number,
): BurnEstimate {
  const segments = segmentHistoryPoints(points);
  const active = segments.length > 0 ? segments[segments.length - 1] : [];
  const sampleCount = active.length;
  const spanSecs = sampleCount >= 2 ? active[sampleCount - 1].t - active[0].t : 0;
  const spanMinutes = Math.round(spanSecs / 60);
  const recentDrop30m = netDropSince(active, nowUnix, 30 * 60);
  const recentDrop60m = netDropSince(active, nowUnix, 60 * 60);

  if (sampleCount < MIN_SAMPLES || spanSecs < MIN_SPAN_SECS) {
    return {
      status: 'insufficient_data',
      reason: '样本不足（需 ≥6 次采样且覆盖 ≥25 分钟），仅展示实时余量',
      sampleCount,
      spanMinutes,
      recentDrop30m,
      recentDrop60m,
      dropPerHour: null,
      estimatedHoursLeft: null,
      projectedAtResetPct: null,
      willExhaustBeforeReset: false,
      segments,
    };
  }

  const first = active[0];
  const last = active[active.length - 1];
  const totalDrop = first.pct - last.pct;
  if (totalDrop <= 0.5) {
    return {
      status: 'steady',
      reason: '近期未见明显下降',
      sampleCount,
      spanMinutes,
      recentDrop30m,
      recentDrop60m,
      dropPerHour: 0,
      estimatedHoursLeft: null,
      projectedAtResetPct: resetsAt && resetsAt > nowUnix ? currentPercent : null,
      willExhaustBeforeReset: false,
      segments,
    };
  }

  const hoursElapsed = spanSecs / 3600;
  const dropPerHour = Math.round((totalDrop / hoursElapsed) * 10) / 10;
  const safeCurrent = Math.max(0, Math.min(100, currentPercent));
  const estimatedHoursLeft = dropPerHour > 0 ? Math.round((safeCurrent / dropPerHour) * 10) / 10 : null;
  let projectedAtResetPct: number | null = null;
  let willExhaustBeforeReset = false;
  if (resetsAt != null && resetsAt > nowUnix && dropPerHour > 0) {
    const hoursToReset = (resetsAt - nowUnix) / 3600;
    projectedAtResetPct = Math.round((safeCurrent - dropPerHour * hoursToReset) * 10) / 10;
    willExhaustBeforeReset = projectedAtResetPct <= 0;
  }

  return {
    status: 'estimating',
    reason: `按近期速率约 ${dropPerHour}%/小时（条件估算）`,
    sampleCount,
    spanMinutes,
    recentDrop30m,
    recentDrop60m,
    dropPerHour,
    estimatedHoursLeft,
    projectedAtResetPct,
    willExhaustBeforeReset,
    segments,
  };
}
