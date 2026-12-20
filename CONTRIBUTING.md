# Contributing to QuotaGlass

Contributions are welcome — especially new AI provider adapters, parser fixtures, Windows DPI fixes, and UI polish.

## Development Setup

- Node.js 20+
- Rust stable (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`)
- WebView2 Runtime (pre-installed on Windows 11)

```powershell
npm.cmd install
npm.cmd run build
npm.cmd test
cd src-tauri
# If your checkout path contains spaces on MinGW-w64:
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
cargo test --lib
```

## Guidelines

1. **No fabricated quotas**: Never invent remaining percentages for balance-only APIs or boolean availability flags. Label provenance accurately (`OfficialApi`, `BrowserBridge`, `LocalCli`, `Cached`, `Unavailable`).
2. **Zero plaintext secrets**: Never store tokens, cookies, or API keys in SQLite, JSON config files, logs, or test snapshots. Use `src-tauri/src/secrets.rs` (Windows Credential Manager).
3. **License hygiene**: Do not copy code from GPL/AGPL or unlicensed repositories. Preserve MIT notices in `THIRD_PARTY_NOTICES.md`.
4. **Keep tests passing**: Add parser unit tests for every new provider or schema change.
