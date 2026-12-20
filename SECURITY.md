# Security Policy

## Credential Storage Model

- All OAuth tokens, refresh tokens, and API keys are stored exclusively inside **Windows Credential Manager** via `keyring` (`windows-native`). Payloads larger than Windows' 2,560-byte blob limit are safely chunked on UTF-8 character boundaries (900 chars/chunk).
- SQLite (`%LOCALAPPDATA%\AIQuotaIsland\data.db`) stores **only** non-secret account labels, metadata (optional email/plan), window positions, notification deduplication keys, and numeric quota snapshots.
- Local tool credential imports (`~/.codex/auth.json`, `~/.claude/.credentials.json`, `~/.grok/auth.json`) are strictly **read-only**.
- Browser Bridge relays **only** numeric quota ratios, reset timestamps, tier codes, and account slot indices (`u0`, `u1`, ...). Cookies and page tokens never leave the provider tab.
- QuotaGlass never scans third-party IDE command lines or private process memory.

## Reporting a Vulnerability

If you discover a security vulnerability, please open a private security advisory on GitHub (`haoyuliu1007/quotaglass/security/advisories`) rather than posting secrets or exploit details in a public issue.
