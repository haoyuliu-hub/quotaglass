import { describe, expect, it } from 'vitest';
import { type AccountKind, type AccountState, PROVIDER_META, nextNaturalAccountLabel } from '../types';
import { detectProviderFromToken } from './keyDetect';
import {
  accountMetricLabel,
  filterAccounts,
  formatCountdown,
  formatPercent,
  formatRelativeTime,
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
  it('maps quota percentages to semantic tones', () => {
    expect(quotaTone(85, 'live')).toBe('ok');
    expect(quotaTone(22, 'live')).toBe('warn');
    expect(quotaTone(5, 'live')).toBe('crit');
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
});
