import { describe, expect, it } from 'vitest';
import type { AccountState } from '../types';
import { recommendAccounts } from './recommend';

const mkSub = (
  id: string,
  label: string,
  windows: { id: string; label: string; secs: number; pct: number; reset: number }[],
  sortOrder = 0,
): AccountState => ({
  config: {
    id,
    kind: 'open_ai',
    label,
    email: null,
    plan_label: null,
    enabled: true,
    sort_order: sortOrder,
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
  lowest_remaining: Math.min(...windows.map((w) => w.pct)),
  balance_display: null,
  services: [
    {
      service_id: 'openai_shared',
      display_name: 'ChatGPT',
      status: 'live',
      provenance: 'official_api',
      status_reason: null,
      fetched_at: 1000,
      models: [],
      credits: null,
      shared_note: null,
      windows: windows.map((w) => ({
        id: w.id,
        label: w.label,
        remaining_percent: w.pct,
        used_percent: 100 - w.pct,
        window_seconds: w.secs,
        resets_at: w.reset,
        is_shared: true,
      })),
    },
  ],
  error_message: null,
});

describe('recommendAccounts', () => {
  it('ranks balanced live B above tight-weekly A and past-reset C, separating balances', () => {
    const accA = mkSub(
      'a',
      'Account A',
      [
        { id: 'w5', label: '5h', secs: 18_000, pct: 82, reset: 5000 },
        { id: 'w7', label: '7d', secs: 604_800, pct: 3, reset: 90_000 },
      ],
      0,
    );
    const accB = mkSub(
      'b',
      'Account B',
      [
        { id: 'w5', label: '5h', secs: 18_000, pct: 56, reset: 5000 },
        { id: 'w7', label: '7d', secs: 604_800, pct: 68, reset: 90_000 },
      ],
      1,
    );
    const accC = mkSub(
      'c',
      'Account C',
      [{ id: 'w5', label: '5h', secs: 18_000, pct: 95, reset: 999 }],
      2,
    );
    const bal: AccountState = {
      ...mkSub('ds', 'DeepSeek', [], 3),
      config: { ...mkSub('ds', 'DeepSeek', [], 3).config, kind: 'deep_seek' },
      lowest_remaining: null,
      balance_display: '¥50.00',
      services: [],
    };

    const res = recommendAccounts([accA, accB, accC, bal], 90, 1000);
    expect(res.subscriptions.map((r) => r.account.config.id)).toEqual(['b', 'a', 'c']);
    expect(res.subscriptions[0].statusTag).toBe('preferred');
    expect(res.subscriptions[1].statusTag).toBe('caution');
    expect(res.subscriptions[2].statusTag).toBe('wait_refresh');
    expect(res.balances.map((r) => r.account.config.id)).toEqual(['ds']);
  });
});
