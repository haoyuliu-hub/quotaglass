# Changelog

All notable changes to **QuotaGlass** are documented in this file.

## [0.3.0] - 2026-12-20

### Added
- **Expanded from 9 to 19 first-class AI protocols** (+ universal OpenAI-compatible gateway & custom JSON):
  - **Coding Plans**: **Cursor** (`cursor.com/api/usage-summary` personal + `api.cursor.com/teams/spend` team), **智谱 GLM / Z.ai** (`open.bigmodel.cn` / `api.z.ai` `/api/monitor/usage/quota/limit`), **MiniMax** (`api.minimaxi.com` / `api.minimax.io` `/v1/api/openplatform/coding_plan/remains`), and **Kimi Code** subscription mode (`api.kimi.com/coding/v1/usages`).
  - **Domestic & Balance APIs**: **SiliconFlow 硅基流动** (`.cn` / `.com` `/v1/user/info` with charge/gift split).
  - **Universal Gateways / Relays**: **One-API / New-API** (`custom_endpoint` with `/v1/dashboard/billing/subscription` + `/usage` and `/api/user/self` fallback — covers VoAPI, AIHubMix, LiteLLM, and self-hosted OpenAI relays).
  - **Enterprise / Org Spend APIs**: **OpenAI API (Org)** (`/v1/organization/costs`), **Anthropic API (Admin)** (`/v1/organizations/cost_report`), **Mistral AI (Admin)** (`/v1/admin/usage`), **Perplexity API** (`/v1/analytics/computer/usage`), and **Together AI** (`/v1/billing/usage`), each supporting an optional monthly USD budget cap to display truthful remaining percentages.
- **Categorized Add Account Picker**: organized all 19 protocols into 4 Miller's-Law categories (`订阅与编码`, `国产平台`, `海外账单`, `聚合与通用`) using Glisse `SegmentedControl` + instant protocol search + quick relay presets.
- **Apple Liquid Glass Motion Choreography** (`src/components/LiquidMotion.tsx`):
  - Sliding `layoutId` frosted glass lens indicators on the Settings sidebar (`qg-nav-lens`) and Expanded Island filter strip (`qg-filter-lens`).
  - Measured-height `ResizeObserver` `LiquidDisclosure` smooth spring unfolding (`bounce: 0`) for account drawers, pending account details, per-model drawers, Google OAuth client, and Add Account picker.
  - Smoothly rotating `LiquidChevron`, animated spring quota bars, cross-fade tab transitions, feathered optical scroll edges (`.island-scroll-fade`), live pulsing refresh dot, and unified `0.96` tactile press scale — all strictly respecting `prefers-reduced-motion`.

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
