import { describe, expect, it } from 'vitest';
import { detectProviderFromToken } from './keyDetect';

describe('detectProviderFromToken', () => {
  it('detects common API key prefixes and session cookies', () => {
    expect(detectProviderFromToken('sk-or-v1-abcdef123456')?.kind).toBe('open_router');
    expect(detectProviderFromToken('sk-ant-admin-xyz')?.kind).toBe('anthropic_api');
    expect(detectProviderFromToken('sk-admin-xyz')?.kind).toBe('open_ai_api');
    expect(detectProviderFromToken('ghp_1234567890')?.kind).toBe('copilot');
    expect(detectProviderFromToken('github_pat_abcdef')?.kind).toBe('copilot');
    expect(detectProviderFromToken('WorkosCursorSessionToken=user_abc%3A%3Atok')?.kind).toBe('cursor');
    expect(detectProviderFromToken('user_01ABC::eyJhbGciOi...')?.kind).toBe('cursor');
    expect(detectProviderFromToken('random-unknown-token')).toBeNull();
  });
});
