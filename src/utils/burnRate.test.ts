import { describe, expect, it } from 'vitest';
import type { QuotaHistoryPoint } from '../types';
import { computeBurnEstimate, segmentHistoryPoints } from './burnRate';

const mkPts = (pairs: [number, number][], resetsAt: number | null = 10_000): QuotaHistoryPoint[] =>
  pairs.map(([t, pct]) => ({
    service_id: 'openai_shared',
    window_id: 'w5',
    remaining_percent: pct,
    resets_at: resetsAt,
    sampled_at: t,
  }));

describe('burnRate factual & conditional estimator', () => {
  it('refuses to extrapolate when fewer than 6 samples or less than 25 minutes', () => {
    const tooFew = computeBurnEstimate(mkPts([[1000, 80], [1600, 75], [2200, 70]]), 70, 10_000, 2200);
    expect(tooFew.status).toBe('insufficient_data');
    expect(tooFew.estimatedHoursLeft).toBeNull();

    const tooShort = computeBurnEstimate(
      mkPts([
        [1000, 80],
        [1100, 79],
        [1200, 78],
        [1300, 77],
        [1400, 76],
        [1500, 75],
      ]),
      75,
      10_000,
      1500,
    );
    expect(tooShort.status).toBe('insufficient_data');
  });

  it('reports steady state when no meaningful drop occurred', () => {
    const steady = computeBurnEstimate(
      mkPts([
        [0, 80],
        [300, 80],
        [600, 80],
        [900, 80],
        [1200, 80],
        [1800, 80],
      ]),
      80,
      10_000,
      1800,
    );
    expect(steady.status).toBe('steady');
    expect(steady.reason).toContain('未见明显下降');
  });

  it('computes conditional burn rate matching the review example (30m: 72% -> 60%)', () => {
    const res = computeBurnEstimate(
      mkPts([
        [1000, 72],
        [1360, 69.6],
        [1720, 67.2],
        [2080, 64.8],
        [2440, 62.4],
        [2800, 60],
      ], 2800 + 3600),
      60,
      2800 + 3600,
      2800,
    );
    expect(res.status).toBe('estimating');
    expect(res.dropPerHour).toBeCloseTo(24, 1);
    expect(res.estimatedHoursLeft).toBeCloseTo(2.5, 1);
    expect(res.projectedAtResetPct).toBeCloseTo(36, 0);
    expect(res.willExhaustBeforeReset).toBe(false);
  });

  it('breaks sparkline segments on resets and large sampling gaps', () => {
    const pts = [
      ...mkPts([[0, 50], [300, 40]], 5000),
      ...mkPts([[600, 100], [900, 95]], 20_000),
      ...mkPts([[900 + 7200, 90], [900 + 7500, 85]], 20_000),
    ];
    const segs = segmentHistoryPoints(pts);
    expect(segs).toHaveLength(3);
  });
});
