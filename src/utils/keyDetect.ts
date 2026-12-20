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

  if (value.startsWith('dca:')) {
    return { kind: 'muse', label: 'Muse' };
  }
  if (value.includes('session_id=') && !value.includes('WorkosCursorSessionToken=')) {
    return { kind: 'manus', label: 'Manus' };
  }
  if (value.startsWith('sk-or-v1-')) {
    return { kind: 'open_router', label: 'OpenRouter' };
  }
  if (value.startsWith('sk-ant-admin-')) {
    return { kind: 'anthropic_api', label: 'Anthropic API' };
  }
  if (value.startsWith('sk-admin-')) {
    return { kind: 'open_ai_api', label: 'OpenAI API' };
  }
  if (value.startsWith('xai-')) {
    return { kind: 'xai_api', label: 'xAI API' };
  }
  if (
    value.startsWith('ghp_') ||
    value.startsWith('gho_') ||
    value.startsWith('github_pat_')
  ) {
    return { kind: 'copilot', label: 'Copilot' };
  }
  if (
    value.includes('WorkosCursorSessionToken=') ||
    /^user_[0-9A-Za-z]+(%3A%3A|::)/.test(value)
  ) {
    return { kind: 'cursor', label: 'Cursor', region: 'personal' };
  }
  if (value.includes('"claudeAiOauth"')) {
    return { kind: 'claude', label: 'Claude' };
  }
  if (value.includes('"tokens"') && value.includes('"access_token"')) {
    return { kind: 'open_ai', label: 'ChatGPT' };
  }
  return null;
}
