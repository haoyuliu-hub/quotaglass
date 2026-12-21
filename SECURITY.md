# Security Policy

## Credential Storage Model

- All OAuth tokens, refresh tokens, and API keys are stored exclusively inside **Windows Credential Manager** via `keyring` (`windows-native`). Payloads larger than Windows' 2,560-byte blob limit are safely chunked on UTF-8 character boundaries (900 chars/chunk).
- SQLite (`%LOCALAPPDATA%\AIQuotaIsland\data.db`) stores non-secret account labels, metadata (optional email/plan/subject), window positions, ignored auto-discovery source keys, notification deduplication keys (with persistent latches for windows without reset timestamps), cached quota snapshots, and 30-day rolling `quota_history` records. Deleting an account removes its snapshots, history, and notification keys by default.
- Local tool credential imports (`~/.codex/auth.json`, `~/.claude/.credentials.json`, `~/.grok/auth.json`, `~/.config/muse/auth.json`, `~/.gemini/oauth_creds.json`) are strictly **read-only**.
- Isolated Antigravity (`agy`) login and polling sessions temporarily stage credentials in ephemeral OS temp directories (`qg-agy-login-*` / `qg-agy-poll-*`), deleted immediately via RAII drop on normal exit. Orphaned directories older than 10 minutes left behind after an abnormal crash are automatically cleaned up on the next app startup.
- Browser Bridge (`com.aiquotaisland.bridge`) relays numeric quota ratios, reset timestamps, tier codes, account slot indices (`gemini_u0`–`gemini_u15`, `grok_u0`), and — for Gemini Web only — an **optional displayed account email** solely for local identity matching and cross-account conflict isolation. Bridge JSON files are persisted locally under `%LOCALAPPDATA%\AIQuotaIsland\bridge\` and are never uploaded to external servers. Browser cookies and page tokens never leave the provider tab.
- QuotaGlass never scans third-party IDE command lines or private process memory.

## Reporting a Vulnerability

If you discover a security vulnerability, please open a private security advisory on GitHub (`haoyuliu-hub/quotaglass/security/advisories`) rather than posting secrets or exploit details in a public issue.
