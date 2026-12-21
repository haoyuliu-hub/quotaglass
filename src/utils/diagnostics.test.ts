import { describe, expect, it } from 'vitest';
import type { AccountState, DashboardState, ServiceQuota } from '../types';
import { buildRedactedDiagnostic, describeErrorKind } from './diagnostics';

describe('diagnostics helpers', () => {
  const svc: ServiceQuota = {
    service_id: 'openai_shared',
    display_name: 'ChatGPT',
    status: 'error',
    provenance: 'official_api',
    status_reason: 'HTTP 429',
    windows: [],
    models: [],
    credits: null,
    shared_note: null,
    fetched_at: 940,
    error_kind: 'rate_limited',
  };

  it('maps all structured error kinds to actionable copy', () => {
    expect(describeErrorKind('auth_expired', svc, 1000).actionType).toBe('relogin');
    expect(describeErrorKind('rate_limited', svc, 1000).title).toBe('服务限制请求');
    expect(describeErrorKind('bridge_disconnected', svc, 1000).actionType).toBe('open_slot');
    expect(describeErrorKind('identity_mismatch', svc, 1000).actionType).toBe('settings');
    expect(describeErrorKind('schema_changed', svc, 1000).summary).toContain('0%');
    expect(describeErrorKind('timeout', svc, 1000).title).toContain('超时');
    expect(describeErrorKind('network_offline', svc, 1000).title).toContain('网络不可用');
  });

  it('never leaks email, custom label, or local paths in redacted diagnostic text', () => {
    const account: AccountState = {
      config: {
        id: 'secret-id',
        kind: 'google',
        label: 'MySecretLabel',
        email: 'alice.private@example.com',
        plan_label: 'AI Pro',
        enabled: true,
        sort_order: 0,
        google_browser_slot: 0,
        agy_mode: 'auto',
        agy_profile_dir: 'C:\\Users\\Alice\\secret',
        enable_legacy_gemini_cli: false,
        region: null,
        custom_endpoint: 'https://private.internal/key',
        custom_json_path: null,
        custom_unit: null,
      },
      connected: true,
      last_updated: 940,
      lowest_remaining: null,
      balance_display: null,
      services: [svc],
      error_message: null,
    };
    const dashboard: DashboardState = {
      accounts: [account],
      settings: {} as DashboardState['settings'],
      is_refreshing: false,
      is_offline: false,
      last_global_refresh: 940,
      docked_edge: 'top',
      bridge_registered: true,
      bridge_connected: true,
      bridge_last_seen: 990,
      bridge_dir: 'C:\\Users\\Alice\\AppData\\Local\\AIQuotaIsland\\bridge',
      bridge_extension_dir: 'C:\\Users\\Alice\\ext',
      google_oauth_client_configured: false,
      agy_cli_detected: true,
      active_agy_email: 'alice.private@example.com',
      degraded_count: 1,
    };
    const text = buildRedactedDiagnostic(account, dashboard, 1000);
    expect(text).toContain('provider_kind: google');
    expect(text).toContain('error_kind=rate_limited');
    expect(text).not.toContain('alice.private@example.com');
    expect(text).not.toContain('MySecretLabel');
    expect(text).not.toContain('C:\\Users\\Alice');
    expect(text).not.toContain('private.internal');
  });
});
