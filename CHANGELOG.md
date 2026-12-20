# Changelog

All notable changes to **QuotaGlass** are documented in this file.

## [0.2.0] - 2026-12-20

### Added
- **Unlimited multi-account architecture**: removed fixed account caps; supports 1, 4, 10, or unlimited accounts with SQLite schema auto-migration.
- **9 AI provider adapters**: added Anthropic **Claude** (`api/oauth/usage`), xAI **Grok** (`billing?format=credits` + Browser Bridge), **GitHub Copilot** (`copilot_internal/user`), **DeepSeek** (`/user/balance`), **OpenRouter** (`/api/v1/credits`), **Moonshot / Kimi** (`.cn` / `.ai`), and generic **Custom HTTPS JSON** provider.
- **Browser Bridge v0.2**: extended Chromium extension & Native Messaging host to support both Gemini Web (`/u/N`) and Grok Web (`grok.com`).
- **Glisse Liquid Glass UI redesign**: adopted `0kzh/glisse` (MIT) with `squircle` corners, optical refraction toggle, provider filter tabs, auto search bar (5+ accounts), compact density toggle, and `+N` capsule overflow indicator.
- **World-class OSS scaffolding**: bilingual `README.md` / `README.zh-CN.md`, `CONTRIBUTING.md`, `SECURITY.md`, and GitHub Actions CI workflow.

### Changed
- **Accurate late-2026 OpenAI pool model**: removed obsolete separate `chatgpt_web_chat` unavailable entry; ChatGPT high-reasoning / Work & Codex are reported as a single unified pool from `wham/usage`.
- **Accurate late-2026 Google pool model**: cleanly separates **Antigravity (IDE & `agy` CLI)** from **Gemini App / Web**, and makes retired consumer **Legacy Gemini CLI** opt-in per Enterprise/Workspace account.
- Rebranded from *AI Quota Island* to **QuotaGlass** (`com.quotaglass.desktop`, fixing the macOS `.app` identifier warning).

## [0.1.0] - 2026-12-20
- Initial Windows 11 Tauri 2 + Rust + React 19 Dynamic Island release with live OpenAI `wham/usage`, Google Cloud Code / Antigravity / `agy` CLI, Browser Bridge for Gemini Web `/u/0..2`, chunked Windows Credential Manager storage, lazy settings window, NSIS/MSI packaging, security audit, and 60s idle benchmark.
