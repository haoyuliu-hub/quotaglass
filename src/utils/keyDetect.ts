import type { AccountKind } from '../types';

export interface DetectedProvider {
  kind: AccountKind;
  label: string;
  region?: string;
}

/**
 * Best-effort token prefix / payload sniffing so pasting an API key or cookie
 * in the Add Account drawer selects the right provider in one step.
 */
export function detectProviderFromToken(raw: string): DetectedProvider | null {
  const value = raw.trim();
  if (!value) return null;

  if (value.startsWith('sk-or-v1-')) {
    return { kind: 'open_router', label: 'OpenRouter' };
  }
  if (value.startsWith('sk-ant-admin-')) {
    return { kind: 'anthropic_api', label: 'Anthropic Org API' };
  }
  if (value.startsWith('sk-admin-')) {
    return { kind: 'open_ai_api', label: 'OpenAI Org API' };
  }
  if (
    value.startsWith('ghp_') ||
    value.startsWith('gho_') ||
    value.startsWith('github_pat_')
  ) {
    return { kind: 'copilot', label: 'GitHub Copilot' };
  }
  if (
    value.includes('WorkosCursorSessionToken=') ||
    /^user_[0-9A-Za-z]+(%3A%3A|::)/.test(value)
  ) {
    return { kind: 'cursor', label: 'Cursor Pro', region: 'personal' };
  }
  if (value.includes('"claudeAiOauth"')) {
    return { kind: 'claude', label: 'Claude Pro' };
  }
  if (value.includes('"tokens"') && value.includes('"access_token"')) {
    return { kind: 'open_ai', label: 'ChatGPT Plus' };
  }
  return null;
}
