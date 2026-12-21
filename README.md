<div align="center">

# QuotaGlass

**A Windows 11 Liquid Glass Dynamic Island for monitoring unlimited AI subscriptions & API balances.**

Built with **Tauri 2**, **Rust**, **React 19**, **Motion**, and **[Glisse](https://github.com/0kzh/glisse)** (Apple iOS 26 / macOS Tahoe Liquid Glass for the web).

[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg?style=flat-square)](LICENSE)
[![CI](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml/badge.svg?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/haoyuliu-hub/quotaglass/releases)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.85+-000000?style=flat-square&logo=rust)](https://www.rust-lang.org)

[English](README.md) · [简体中文](README.zh-CN.md)

</div>

---

## Preview

| Collapsed Island (Dark) | Expanded Multi-AI View (Dark) | Expanded View (Light) |
| :---: | :---: | :---: |
| ![Collapsed Pill](docs/screenshots/collapsed-dark.png) | ![Expanded Dark](docs/screenshots/expanded-dark.png) | ![Expanded Light](docs/screenshots/expanded-light.png) |

| Apple HIG Inset Grouped Settings (24 AI Protocols) |
| :---: |
| ![Settings Studio](docs/screenshots/settings-accounts.png) |

| Categorized Protocol Picker (24 Protocols + Smart Paste + Auto-Scan) | Multi-Account Google & Browser Bridge 3-Step Guide |
| :---: | :---: |
| ![Provider Picker](docs/screenshots/settings-providers.png) | ![Google Login](docs/screenshots/settings-google-login.png) |

---

## Why QuotaGlass?

Most quota trackers hard-code a fixed list of 2–3 tools or show outdated 2025 quota splits. **QuotaGlass** reflects the **actual late-2026 subscription architecture** and scales effortlessly from **1 account to 10, 20, or more**:

- **No account count limits** — add unlimited accounts per provider; the collapsed capsule prioritizes your most urgent readings with a `+N` overflow badge, while the expanded island offers provider filter tabs, instant search (`5+` accounts), and a compact density switch.
- **1-click unlimited concurrent Google Antigravity accounts (v0.8.0)** — click **`浏览器登录 Google 账号`** on `Gemini 2`, `Gemini 3`, or `Gemini 10` with **zero `client_secret.json` or Google Cloud Console setup**. Each account runs in an isolated `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` profile whose token is stored encrypted exclusively inside Windows Credential Manager, staged into an ephemeral RAII temp dir for hidden `agy usage --json` polls (never touching your main Antigravity login).
- **Click-to-expand & WatchOS concentric dual rings (v0.7.1)** — default click-to-expand (no accidental hover pop-ups), bulletproof expanded/collapsed Win32 dragging with `WindowEvent::Moved` post-drop snap, `Esc` / click-outside auto-collapse + Pin toggle, WatchOS-style concentric rings (**outer 5h Mint/Teal + inner weekly Emerald**) inside a dynamically sized capsule with zero redundant right `%` text, automatic cleanup of legacy unconfigured placeholders, and `0.985` zero-bleed frosted glass.
- **No hardcoded defaults & natural naming (v0.6.0)** — fresh installs start with zero fake accounts and auto-discover only what's present locally; the first account of any AI has no number (`ChatGPT`, `Gemini`, `Claude`, `Muse`), and 2nd+ append Arabic numerals (`Gemini 2`, `Gemini 3`, `Gemini 10`), filling gaps automatically.
- **Live Browser Bridge & optional OAuth fallback (v0.6.0)** — Browser Bridge opens Explorer highlighting the `extension` folder with a persistent 3-step drag-and-drop guide and live **`扩展已连通 ✓`** heartbeat; optional `client_secret.json` / `oauth_creds.json` imports remain tucked under `高级`.
- **24 first-class AI protocols + universal gateways** — Subscriptions & Coding (OpenAI, Google Gemini / Antigravity, Claude, Cursor, Grok Build/Bot, **Meta Muse Code**, **Cue / Manus**, GitHub Copilot), Domestic APIs & Coding Plans (Zhipu GLM / Z.ai, MiniMax, DeepSeek, Moonshot / Kimi & Kimi Code, SiliconFlow), Enterprise Spend & Billing APIs (OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs, **xAI API Console**, **ElevenLabs**), plus **OpenRouter, Poe, One-API / New-API relays, and Custom HTTPS JSON**.
- **Liquid Glass optics & choreography** — powered by [`0kzh/glisse`](https://github.com/0kzh/glisse) and `motion/react`: sliding `layoutId` frosted glass lens tabs, `ResizeObserver`-measured `LiquidDisclosure` drawers (`bounce: 0`), feathered optical scroll masks, rotating chevrons, unified `0.96` tactile press scale, and full `prefers-reduced-motion` support.
- **Honest data only** — every service displays its exact provenance (`Official API`, `agy CLI`, `Browser Bridge`, `Cached`, `Auth Required`, or `Unavailable`). API-balance accounts show exact currency balances (`¥42.50`, `$17.50`) rather than invented percentages.
- **Zero plaintext credentials** — all OAuth tokens and API keys are stored exclusively inside **Windows Credential Manager** (with automatic char-boundary chunking to bypass Windows' 2,560-byte blob limit). SQLite stores only non-secret account labels, metadata, and cached quota snapshots.

---

## Accurate Late-2026 Quota Matrix

| Provider | What QuotaGlass Tracks | Shared vs Independent Pool Reality | Data Source |
|---|---|---|---|
| **OpenAI** | ChatGPT Plus / Pro / Team / Business & Codex | **Unified single pool** (Dec 2026 merger: ChatGPT high-reasoning / Work & Codex share one 5h + 7d allowance; Instant replies are exempt). Obsolete separate web-chat counter removed. | `GET chatgpt.com/backend-api/wham/usage` + OAuth refresh |
| **Google** | **Antigravity** (IDE & `agy` CLI) + **Gemini App / Web** | **Antigravity** (shared IDE + `agy` CLI pool) and **Gemini App / Web** (`/u/0`, `/u/1`, ...) are **two independent pools**. Retired mid-2026 consumer *Gemini CLI* is **off by default** (opt-in toggle per Enterprise / Workspace account). | Cloud Code OAuth / official `agy usage --json` + Browser Bridge (`jSf9Qc`) |
| **Claude** | Claude Pro / Max & Claude Code | Unified 5h session, 7d weekly, and scoped model buckets (e.g. Opus). | `GET api.anthropic.com/api/oauth/usage` (`~/.claude/.credentials.json`) |
| **Grok** | SuperGrok / Grok Build / Grok Bot | Unified weekly pool via direct API, `grok usage --json` CLI, or single-session Browser Bridge (`grok.com`, slot 0). | `GET cli-chat-proxy.grok.com/v1/billing?format=credits` + `grok` CLI + Bridge |
| **Meta Muse Code** | Muse Code subscription (5h / weekly) | Official `muse usage --json` CLI or `dca:` device-code token mint endpoint. | `muse usage --json` / `POST api.meta.ai/muse-code/key` |
| **Cue / Manus** | Available credits & daily refresh | Total, monthly, periodic credits + daily refresh progress window. | `POST api.manus.im/user.v1.UserService/GetAvailableCredits` |
| **xAI API Console** | Prepaid team balance (`USD`) | Separate from SuperGrok / Grok Build; parses inverted signed-cent ledger. | `GET management-api.x.ai/v1/billing/teams/{id}/prepaid/balance` |
| **ElevenLabs** | Character quota & reset date | Exact remaining `%`, character count & monthly reset timestamp. | `GET api.elevenlabs.io/v1/user/subscription` |
| **Poe** | Compute point balance | Exact `current_point_balance` (`pts`). | `GET api.poe.com/usage/current_balance` |
| **GitHub Copilot** | Premium interactions, Chat & Completions | Monthly cycle per seat/plan. | `GET api.github.com/copilot_internal/user` |
| **Cursor** | Personal plan / Team spend | Plan `%` + Auto/API sub-windows; Team spend (optional budget `%`) | `GET cursor.com/api/usage-summary` / `POST api.cursor.com/teams/spend` |
| **Zhipu GLM / Z.ai** | GLM Coding Plan (`.cn` / `z.ai`) | 5h / weekly / MCP tool call `%` | `GET open.bigmodel.cn/api/monitor/usage/quota/limit` |
| **MiniMax** | MiniMax Coding Plan | 5h / weekly window remaining `%` | `GET api.minimaxi.com/v1/api/openplatform/coding_plan/remains` |
| **DeepSeek** | API Balance (`CNY` / `USD`) | Balance-only (no fabricated `%`). | `GET api.deepseek.com/user/balance` |
| **Moonshot / Kimi** | API Balance (`.cn` / `.ai`) & Kimi Code | Balance mode or Kimi Code 5m/5h/weekly `%` | `GET api.moonshot.{cn\|ai}/v1/users/me/balance` / `api.kimi.com/coding/v1/usages` |
| **SiliconFlow** | Total Balance (`.cn` / `.com`) | Real currency + charge/gift breakdown | `GET api.siliconflow.{cn\|com}/v1/user/info` |
| **OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs** | Official Org Spend / Billing APIs | Monthly spent `$` (optional USD budget cap for `%`) | Costs / Cost Report / Admin Usage / Billing Usage |
| **OpenRouter** | Credits remaining vs total purchased | Real remaining `$` and `%`. | `GET openrouter.ai/api/v1/credits` |
| **One-API / New-API Gateway** | Universal OpenAI-compatible relays (VoAPI, AIHubMix, LiteLLM) | Remaining `$` & `%` (fallback `/api/user/self`) | `{base}/v1/dashboard/billing/*` |
| **Custom AI** | Any HTTPS JSON endpoint | Extracts numeric balance or `%` via JSON dot-path (e.g. `data.balance`). | Bearer token + user-defined HTTPS URL |

> Detailed technical notes & limitations live in [`docs/QUOTA_API_MATRIX.md`](docs/QUOTA_API_MATRIX.md).

---

## Architecture

```mermaid
flowchart LR
  UI["React 19 + Glisse Liquid Glass\n(Collapsed Pill / Expanded Island / Lazy Settings)"]
  IPC["Tauri 2 IPC Commands & Events"]
  Poller["Tokio Concurrent Poller\n(Staggered jitter + Retry/Offline fallback)"]
  Creds["Windows Credential Manager\n(Chunked keyring secrets)"]
  DB["SQLite (WAL)\n(Accounts, snapshots, history, dedup)"]
  Bridge["Optional Chromium Browser Bridge\n(Native Messaging: Gemini /u/N & Grok)"]
  APIs["Official Provider APIs & agy CLI"]

  UI <--> IPC
  IPC <--> Poller
  Poller --> Creds
  Poller --> DB
  Poller --> APIs
  Bridge --> Poller
```

---

## System Integration & Features

- **Edge docking & multi-monitor DPI** — snaps cleanly to left, right, top, or bottom edges across 100%–250% DPI displays; collapses to a vertical micro-pill on left/right edges and expands inward without clipping.
- **Click-through & fullscreen auto-hide** — toggle `WS_EX_TRANSPARENT` click-through from the system tray; automatically hides during D3D fullscreen apps/games and presentations.
- **Lazy settings window** — created asynchronously off the GUI thread only when opened, saving ~83 MB of idle WebView2 RAM.
- **Smart Windows notifications** — configurable low-quota warning/critical thresholds and reset-recovery toasts (deduplicated per reset window).
- **Autostart & offline cache** — launch silently on Windows login; serve last SQLite snapshot when offline or rate-limited.

---

## Measured Performance (Windows 11 x64, 150% DPI)

Real measurements collected over a 60-second idle window (**v0.1.0 baseline**, collapsed capsule, settings closed, 32 logical CPUs) — see [`docs/PERFORMANCE_REPORT.md`](docs/PERFORMANCE_REPORT.md):

| Metric | Rust Core (`QuotaGlass.exe`) | Full Process Tree (incl. WebView2) |
|---|---:|---:|
| Idle CPU (60s avg) | **0.068%** | **0.284%** |
| Private Memory | **7.5 MB** | **189.8 MB** |
| Working Set | 35.4 MB | 446.7 MB |
| Cold Start to Visible Window | **577 ms** | — |
| Security Audit (`data.db` secret scan) | **0 hits** | — |

---

## Quick Start

### Install (Windows 10 / 11 x64)
Download `QuotaGlass_0.8.0_x64-setup.exe` (NSIS, per-user, no admin required) or `QuotaGlass_0.8.0_x64_en-US.msi` from [Releases](https://github.com/haoyuliu-hub/quotaglass/releases).

On first launch, QuotaGlass **read-only imports** your local `~/.codex/auth.json` (if present) straight into Windows Credential Manager without modifying the source file. Add any additional OpenAI, Google, Claude, Grok, Copilot, DeepSeek, OpenRouter, Moonshot, or Custom accounts inside **Settings → 账号管理**.

### Build from Source

Prerequisites: Node.js 20+, Rust stable (`x86_64-pc-windows-gnu` or `msvc`), WebView2 Runtime.

```powershell
npm.cmd install
npm.cmd run build
npm.cmd test

cd src-tauri
# Note: when building with MinGW-w64 from a path containing spaces, use a space-free CARGO_TARGET_DIR:
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
cargo test --lib
cargo run --bin probe-verify

cd ..
npx.cmd tauri build --bundles nsis,msi
```

---

## Security & Privacy

- Zero telemetry, zero analytics, zero cloud sync.
- Secrets never touch SQLite, JSON configs, logs, or Browser Bridge caches.
- Read-only imports never mutate `~/.codex/auth.json`, `~/.claude/.credentials.json`, or `~/.grok/auth.json`.
- No scraping of undocumented local IDE process command lines or CSRF tokens.
- See [`SECURITY.md`](SECURITY.md) for vulnerability reporting, [`CONTRIBUTING.md`](CONTRIBUTING.md) for contribution guidelines, and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) for community standards.

---

## Acknowledgments & License

Released under the [MIT License](LICENSE). Full upstream copyrights are preserved in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md):

- [`0kzh/glisse`](https://github.com/0kzh/glisse) (MIT) — Apple Liquid Glass components for React
- [`SeptYagu/codex-usage-overlay`](https://github.com/SeptYagu/codex-usage-overlay) (MIT) — Windows multi-monitor edge docking & `agy` CLI patterns
- [`JoshuaWang2211/ai-quota-deck`](https://github.com/JoshuaWang2211/ai-quota-deck) (MIT) — OpenAI/Claude/Grok clients & Chromium Browser Bridge design
- [`steipete/CodexBar`](https://github.com/steipete/CodexBar) (MIT) — Google Cloud Code / Antigravity / Copilot / balance protocol designs
- [`akiiwa-games/usage-float`](https://github.com/akiiwa-games/usage-float) (MIT) — OAuth refresh conventions
