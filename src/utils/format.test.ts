import { describe, expect, it } from 'vitest';
import { type AccountKind, type AccountState, PROVIDER_META, nextNaturalAccountLabel } from '../types';
import { detectProviderFromToken } from './keyDetect';
import {
  accountMetricLabel,
  displayAccountLabel,
  displayBalance,
  extractAccountRings,
  filterAccounts,
  formatAccountRingTooltip,
  formatCountdown,
  formatPercent,
  formatRelativeTime,
  isAccountCritical,
  provenanceLabel,
  quotaTone,
} from './format';

const mockAccount = (id: string, kind: AccountState['config']['kind'], label: string, rem: number | null, bal: string | null = null): AccountState => ({
  config: {
    id,
    kind,
    label,
    email: null,
    plan_label: null,
    enabled: true,
    sort_order: 0,
    google_browser_slot: null,
    agy_mode: 'auto',
    agy_profile_dir: null,
    enable_legacy_gemini_cli: false,
    region: null,
    custom_endpoint: null,
    custom_json_path: null,
    custom_unit: null,
  },
  connected: true,
  last_updated: 1000,
  lowest_remaining: rem,
  balance_display: bal,
  services: [],
  error_message: null,
});

describe('format and multi-account helpers', () => {
  it('maps quota percentages to semantic tones with default and custom thresholds', () => {
    expect(quotaTone(85, 'live')).toBe('ok');
    expect(quotaTone(20, 'live')).toBe('warn');
    expect(quotaTone(5, 'live')).toBe('crit');
    expect(quotaTone(8, 'live')).toBe('warn');
    expect(quotaTone(8, 'live', { warnPct: 25, critPct: 10 })).toBe('crit');
    expect(quotaTone(12, 'live', { warnPct: 25, critPct: 10 })).toBe('warn');
    expect(quotaTone(85, 'unavailable')).toBe('muted');
  });

  it('formats countdowns, percentages, and relative timestamps', () => {
    expect(formatCountdown(1000 + 2 * 86_400 + 5 * 3_600, 1000)).toBe('2天 5小时');
    expect(formatCountdown(1000 + 12 * 60 + 9, 1000)).toBe('12分 09秒');
    expect(formatCountdown(0, 1000)).toBe('');
    expect(formatCountdown(1000, 1000)).toBe('即将重置');
    expect(formatPercent(86.4)).toBe('86%');
    expect(formatRelativeTime(1000, 1180)).toBe('3 分钟前');
    expect(provenanceLabel('official_api', 'cached')).toBe('缓存 · 官方接口');
  });

  it('formats API balance vs subscription percentages and filters unlimited accounts', () => {
    const list = [
      mockAccount('o1', 'open_ai', 'ChatGPT Plus', 86),
      mockAccount('d1', 'deep_seek', 'DeepSeek Prod', null, '¥42.50'),
      mockAccount('c1', 'claude', 'Claude Max', 52),
    ];
    expect(accountMetricLabel(list[0])).toBe('86%');
    expect(accountMetricLabel(list[1])).toBe('¥42.50');
    expect(filterAccounts(list, 'deep_seek', '')).toHaveLength(1);
    expect(filterAccounts(list, 'all', 'claude')).toHaveLength(1);
  });

  it('defines metadata and filters for all 24 supported AI protocols', () => {
    const kinds: AccountKind[] = [
      'open_ai',
      'google',
      'claude',
      'grok',
      'copilot',
      'cursor',
      'zhipu',
      'mini_max',
      'deep_seek',
      'open_router',
      'moonshot',
      'silicon_flow',
      'one_api',
      'open_ai_api',
      'anthropic_api',
      'mistral',
      'perplexity',
      'together',
      'muse',
      'manus',
      'poe',
      'xai_api',
      'eleven_labs',
      'custom',
    ];
    expect(Object.keys(PROVIDER_META)).toHaveLength(24);
    for (const k of kinds) {
      expect(PROVIDER_META[k].name.length).toBeGreaterThan(0);
    }
    const list = [
      mockAccount('cu1', 'cursor', 'Cursor', 78),
      mockAccount('zp1', 'zhipu', '智谱 GLM', 82),
      mockAccount('gw1', 'one_api', 'New-API Gateway', 55, '$12.50'),
      mockAccount('mu1', 'muse', 'Muse', 71),
    ];
    expect(filterAccounts(list, 'cursor', '')).toHaveLength(1);
    expect(filterAccounts(list, 'one_api', 'gateway')).toHaveLength(1);
    expect(filterAccounts(list, 'muse', '')).toHaveLength(1);
  });

  it('assigns natural labels without a number on first account and fills deleted gaps', () => {
    expect(nextNaturalAccountLabel('google', [])).toBe('Gemini');
    expect(nextNaturalAccountLabel('open_ai', [])).toBe('ChatGPT');
    expect(nextNaturalAccountLabel('muse', [])).toBe('Muse');
    const accounts = [
      mockAccount('g1', 'google', 'Gemini', 80),
      mockAccount('g2', 'google', 'Gemini 2', 60),
      mockAccount('g3', 'google', 'Gemini 3', 40),
      mockAccount('o1', 'open_ai', 'ChatGPT', 86),
    ];
    expect(nextNaturalAccountLabel('google', accounts)).toBe('Gemini 4');
    expect(nextNaturalAccountLabel('open_ai', accounts)).toBe('ChatGPT 2');
    expect(nextNaturalAccountLabel('deep_seek', accounts)).toBe('DeepSeek');
    const withGap = accounts.filter((a) => a.config.id !== 'g2');
    expect(nextNaturalAccountLabel('google', withGap)).toBe('Gemini 2');
    const withoutBase = accounts.filter((a) => a.config.id !== 'g1');
    expect(nextNaturalAccountLabel('google', withoutBase)).toBe('Gemini');
    const nine = [
      mockAccount('g1', 'google', 'Gemini', 50),
      ...Array.from({ length: 8 }, (_, i) =>
        mockAccount(`g${i + 2}`, 'google', `Gemini ${i + 2}`, 50),
      ),
    ];
    expect(nextNaturalAccountLabel('google', nine)).toBe('Gemini 10');
  });

  it('detects new late-2026 provider tokens from quick paste', () => {
    expect(detectProviderFromToken('dca:abc123')?.kind).toBe('muse');
    expect(detectProviderFromToken('foo=1; session_id=xyz789')?.kind).toBe('manus');
    expect(detectProviderFromToken('xai-mgmt-demo')?.kind).toBe('xai_api');
  });

  it('extracts concentric dual-ring metrics (outer 5h, inner weekly) and ignores 30d MCP when 7d exists', () => {
    const dual = mockAccount('o1', 'open_ai', 'ChatGPT', 72);
    dual.services = [
      {
        service_id: 'openai_shared',
        display_name: 'ChatGPT & Codex',
        status: 'live',
        provenance: 'official_api',
        status_reason: null,
        fetched_at: 1000,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'w5', label: '5小时窗口', remaining_percent: 82, used_percent: 18, window_seconds: 18_000, resets_at: 5000, is_shared: true },
          { id: 'w7', label: '7天窗口', remaining_percent: 72, used_percent: 28, window_seconds: 604_800, resets_at: 90000, is_shared: true },
          { id: 'mcp30', label: '30天 MCP', remaining_percent: 15, used_percent: 85, window_seconds: 2_592_000, resets_at: 900000, is_shared: false },
        ],
      },
    ];
    const sumDual = extractAccountRings(dual, 1000);
    expect(sumDual.mode).toBe('dual');
    expect(sumDual.outer?.label).toBe('5h');
    expect(sumDual.outer?.percent).toBe(82);
    expect(sumDual.inner?.label).toBe('周');
    expect(sumDual.inner?.percent).toBe(72);
    expect(sumDual.accountLowestPercent).toBe(15);
    const tip = formatAccountRingTooltip(dual, sumDual, 1000);
    expect(tip).toContain('外圈 5h: 82%');
    expect(tip).toContain('内圈 周度: 72%');
    expect(tip).toContain('优先注意 (30天 MCP): 15%');

    const single = mockAccount('gr1', 'grok', 'Grok', 90);
    single.services = [
      {
        service_id: 'grok_quota',
        display_name: 'Grok',
        status: 'live',
        provenance: 'official_api',
        status_reason: null,
        fetched_at: 1000,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'gw', label: '周度池', remaining_percent: 90, used_percent: 10, window_seconds: 604_800, resets_at: 90000, is_shared: true },
        ],
      },
    ];
    expect(extractAccountRings(single, 1000).mode).toBe('single');

    const bal = mockAccount('ds1', 'deep_seek', 'DeepSeek', null, '¥42.50');
    expect(extractAccountRings(bal).mode).toBe('balance');

    const off = mockAccount('c1', 'claude', 'Claude', null);
    off.connected = false;
    expect(extractAccountRings(off).mode).toBe('inactive');
  });

  it('keeps per-ring live/cached status, daily windows, and expired cache flags exact', () => {
    const mixed = mockAccount('g1', 'google', 'Gemini', 3);
    mixed.services = [
      {
        service_id: 'antigravity',
        display_name: 'Antigravity',
        status: 'live',
        provenance: 'local_cli',
        status_reason: null,
        fetched_at: 2000,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'agy_5h', label: '5小时额度', remaining_percent: 80, used_percent: 20, window_seconds: 18_000, resets_at: 20_000, is_shared: false },
        ],
      },
      {
        service_id: 'gemini_web',
        display_name: 'Gemini App / 网页端',
        status: 'cached',
        provenance: 'browser_bridge',
        status_reason: null,
        fetched_at: 1400,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'web_7d', label: '7天窗口', remaining_percent: 3, used_percent: 97, window_seconds: 604_800, resets_at: 600_000, is_shared: false },
        ],
      },
    ];
    const mixedSum = extractAccountRings(mixed, 2000);
    expect(mixedSum.mode).toBe('dual');
    expect(mixedSum.outer?.status).toBe('live');
    expect(mixedSum.inner?.status).toBe('cached');
    expect(mixedSum.hasCachedRing).toBe(true);
    expect(mixedSum.status).toBe('cached');
    const mixedTip = formatAccountRingTooltip(mixed, mixedSum, 2000);
    expect(mixedTip).toContain('Antigravity');
    expect(mixedTip).toContain('Gemini App / 网页端');
    expect(mixedTip).toContain('[缓存·10 分钟前]');

    // Live 5h (80%) + live 24h (3%) must surface 24h's own label and reset time, NOT 5h's.
    const dailyAcc = mockAccount('d1', 'custom', 'Daily', 3);
    dailyAcc.services = [
      {
        service_id: 'svc_a',
        display_name: 'Svc A',
        status: 'live',
        provenance: 'official_api',
        status_reason: null,
        fetched_at: 2000,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'w5', label: '5小时窗口', remaining_percent: 80, used_percent: 20, window_seconds: 18_000, resets_at: 18_000, is_shared: false },
          { id: 'w24', label: '24小时窗口', remaining_percent: 3, used_percent: 97, window_seconds: 86_400, resets_at: 86_400, is_shared: false },
        ],
      },
    ];
    const dailySum = extractAccountRings(dailyAcc, 2000);
    expect(dailySum.mode).toBe('single');
    expect(dailySum.outer?.percent).toBe(3);
    expect(dailySum.outer?.label).toBe('24h');
    expect(dailySum.outer?.sourceLabel).toBe('24小时窗口');
    expect(dailySum.outer?.resetsAt).toBe(86_400);

    // Cached window past resets_at must be flagged as expired cache.
    const expiredAcc = mockAccount('e1', 'open_ai', 'ChatGPT', 20);
    expiredAcc.services = [
      {
        service_id: 'openai_shared',
        display_name: 'ChatGPT',
        status: 'cached',
        provenance: 'official_api',
        status_reason: null,
        fetched_at: 1000,
        models: [],
        credits: null,
        shared_note: null,
        windows: [
          { id: 'w5', label: '5小时窗口', remaining_percent: 20, used_percent: 80, window_seconds: 18_000, resets_at: 1500, is_shared: true },
        ],
      },
    ];
    const expSum = extractAccountRings(expiredAcc, 2000);
    expect(expSum.hasExpiredCache).toBe(true);
    expect(expSum.riskPercent).toBeNull();
    expect(isAccountCritical(expSum, { warnPct: 20, critPct: 5 })).toBe(false);
    expect(formatAccountRingTooltip(expiredAcc, expSum, 2000)).toContain('已过重置点');
  });

  it('aligns pill risk judgment across all 5 second-round review scenarios and privacy masking', () => {
    const mkSvc = (status: 'live' | 'cached', hours: number, pct: number, resetsAt = 2000) => ({
      service_id: `svc_${hours}_${status}`,
      display_name: 'Sim',
      status,
      provenance: 'official_api' as const,
      status_reason: null,
      fetched_at: 1000,
      models: [],
      credits: null,
      shared_note: null,
      windows: [
        {
          id: `w_${hours}`,
          label: `${hours}h`,
          remaining_percent: pct,
          used_percent: 100 - pct,
          window_seconds: hours * 3600,
          resets_at: resetsAt,
          is_shared: false,
        },
      ],
    });
    const th = { warnPct: 20, critPct: 5 };

    // Case 3: live 5h 80% + live 168h 70% + live 24h 1% => fixed dual ring kept, BUT critical MUST be true!
    const c3 = mockAccount('c3', 'open_ai', 'Work', 1);
    c3.services = [mkSvc('live', 5, 80), mkSvc('live', 168, 70), mkSvc('live', 24, 1)];
    const r3 = extractAccountRings(c3, 1000);
    expect(r3.outer?.label).toBe('5h');
    expect(r3.inner?.label).toBe('周');
    expect(r3.riskPercent).toBe(1);
    expect(r3.hiddenUrgentMetric?.label).toBe('24h');
    expect(isAccountCritical(r3, th)).toBe(true);

    // Case 4: live 5h 80% + cached 168h 1% past reset => excluded from risk & NOT critical!
    const c4 = mockAccount('c4', 'open_ai', 'Work', 1);
    c4.services = [mkSvc('live', 5, 80), mkSvc('cached', 168, 1, 999)];
    const r4 = extractAccountRings(c4, 1000);
    expect(r4.hasPastReset).toBe(true);
    expect(r4.riskPercent).toBe(80);
    expect(isAccountCritical(r4, th)).toBe(false);

    // Case 5: live 5h 1% past reset => excluded from risk, flagged pending refresh!
    const c5 = mockAccount('c5', 'open_ai', 'Work', 1);
    c5.services = [mkSvc('live', 5, 1, 999)];
    const r5 = extractAccountRings(c5, 1000);
    expect(r5.hasPastReset).toBe(true);
    expect(r5.riskPercent).toBeNull();
    expect(isAccountCritical(r5, th)).toBe(false);

    // Case 6: model 0% while general window is 80% => account NOT critical, scoped flag set!
    const c6 = mockAccount('c6', 'google', 'Gemini', 80);
    c6.services = [
      {
        ...mkSvc('live', 5, 80),
        models: [
          { model_id: 'opus', display_name: 'Opus', family: 'claude', remaining_percent: 0, resets_at: 2000 },
        ],
      },
    ];
    const r6 = extractAccountRings(c6, 1000);
    expect(r6.riskPercent).toBe(80);
    expect(r6.scopedModelExhausted).toBe(true);
    expect(isAccountCritical(r6, th)).toBe(false);

    // Privacy demo mode helpers
    expect(displayAccountLabel('My Private Work', 0, true)).toBe('账号 A');
    expect(displayBalance('¥123.45', true)).toBe('•••');
  });
});
