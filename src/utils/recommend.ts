import type { AccountState } from '../types';
import { extractAccountRings, formatPercent } from './format';

export type TaskDurationMins = 30 | 60 | 90;

export interface AccountRecommendation {
  account: AccountState;
  poolGroup: 'subscription' | 'balance';
  score: number;
  statusTag: 'preferred' | 'caution' | 'wait_refresh';
  reason: string;
  pinned: boolean;
}

/**
 * Recommends comparable accounts for an upcoming work session (30 / 60 / 90 mins).
 * - Never mixes percentage subscriptions with currency API balances.
 * - Never lets past-reset stale percentages outrank fresh live readings.
 * - Penalizes accounts with any tight bottleneck window (including 24h / 7d).
 */
export function recommendAccounts(
  accounts: AccountState[],
  durationMins: TaskDurationMins,
  nowUnix: number,
  pinnedIds: string[] = [],
  burnRatesPerHour: Record<string, number> = {},
): { subscriptions: AccountRecommendation[]; balances: AccountRecommendation[] } {
  const pinnedSet = new Set(pinnedIds);
  const subscriptions: AccountRecommendation[] = [];
  const balances: AccountRecommendation[] = [];

  for (const acc of accounts) {
    if (!acc.connected) continue;
    const summary = extractAccountRings(acc, nowUnix);
    const pinned = pinnedSet.has(acc.config.id);

    if (summary.mode === 'balance' && acc.balance_display) {
      balances.push({
        account: acc,
        poolGroup: 'balance',
        score: pinned ? 100 : 50,
        statusTag: 'preferred',
        reason: `余额账户（${acc.balance_display}），按量计费与订阅池独立`,
        pinned,
      });
      continue;
    }

    if (summary.mode === 'inactive' && !summary.hasPastReset) continue;

    // Past-reset only accounts wait for refresh and never outrank live readings.
    if (summary.riskPercent == null && summary.hasPastReset) {
      subscriptions.push({
        account: acc,
        poolGroup: 'subscription',
        score: -10 + (pinned ? 1 : 0),
        statusTag: 'wait_refresh',
        reason: '窗口已过重置点，等待刷新确认后再使用',
        pinned,
      });
      continue;
    }

    const isLive = summary.riskPercent != null;
    const effectiveMin = summary.riskPercent ?? summary.referencePercent ?? 0;
    const burnRate = burnRatesPerHour[acc.config.id];
    const neededPct =
      burnRate != null && Number.isFinite(burnRate) && burnRate > 0
        ? (burnRate * durationMins) / 60
        : durationMins === 90
          ? 25
          : durationMins === 60
            ? 18
            : 10;

    let score = effectiveMin;
    if (isLive) score += 100;
    if (pinned) score += 12;
    if (summary.hasPastReset) score -= 20;
    if (effectiveMin < neededPct) score -= 35;

    let statusTag: AccountRecommendation['statusTag'] = 'preferred';
    const parts: string[] = [];

    if (!isLive) {
      parts.push(`缓存参考最低 ${formatPercent(effectiveMin)}`);
      statusTag = 'caution';
    } else if (effectiveMin <= 10 || effectiveMin < neededPct) {
      const label = summary.hiddenUrgentMetric?.sourceLabel ?? summary.accountLowestLabel ?? '瓶颈窗口';
      parts.push(`${label}仅剩 ${formatPercent(effectiveMin)}，未来 ${durationMins} 分钟可能吃紧`);
      statusTag = 'caution';
    } else {
      if (summary.mode === 'dual' && summary.outer && summary.inner) {
        parts.push(
          `外圈 ${summary.outer.label} ${formatPercent(summary.outer.percent)} · 内圈 ${summary.inner.label} ${formatPercent(summary.inner.percent)}`,
        );
      } else {
        parts.push(`当前可用最低 ${formatPercent(effectiveMin)}`);
      }
      if (burnRate != null && burnRate > 0) {
        parts.push(`预计消耗约 ${Math.round(neededPct)}%`);
      } else {
        parts.push(`状态实时，适合持续 ${durationMins} 分钟`);
      }
    }

    if (summary.scopedModelExhausted) {
      parts.push('个别模型已耗尽');
    }
    if (pinned) {
      parts.push('已置顶');
    }

    subscriptions.push({
      account: acc,
      poolGroup: 'subscription',
      score,
      statusTag,
      reason: parts.join('；'),
      pinned,
    });
  }

  subscriptions.sort((a, b) => b.score - a.score || a.account.config.sort_order - b.account.config.sort_order);
  balances.sort((a, b) => b.score - a.score || a.account.config.sort_order - b.account.config.sort_order);

  return {
    subscriptions: subscriptions.slice(0, 3),
    balances: balances.slice(0, 3),
  };
}
