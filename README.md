<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="84" height="84" alt="QuotaGlass" />

# QuotaGlass

**A cross-platform (Windows & macOS) Liquid Glass Dynamic Island for monitoring unlimited AI subscriptions & API balances — with customizable palettes, smart account recommendations, and honest burn-rate forecasts.**

Built with **Tauri 2**, **Rust**, **React 19**, **Motion**, and **[Glisse](https://github.com/0kzh/glisse)**.

[![Latest Release](https://img.shields.io/github/v/release/haoyuliu-hub/quotaglass?style=flat-square&color=0a84ff)](https://github.com/haoyuliu-hub/quotaglass/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg?style=flat-square)](LICENSE)
[![CI](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml/badge.svg?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20%7C%20macOS%2012%2B-0078D6?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/releases/latest)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.85+-000000?style=flat-square&logo=rust)](https://www.rust-lang.org)

[English](README.md) · [简体中文](README.zh-CN.md) · [Download Latest Release](https://github.com/haoyuliu-hub/quotaglass/releases/latest) · [Full Technical Guide](docs/USER_AND_TECHNICAL_GUIDE.md)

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

## Key Capabilities

- **Dynamic Color Studio & Liquid Glass Materials** — inspired by FlClash's Material You seed-color theming: choose from **8 curated presets** (`Azure`, `Iris`, `Mint`, `Sakura`, `Amber`, `Emerald`, `Coral`, `Graphite`) or pick any custom `#RRGGBB` color with automatic dark/light contrast clamping and a live preview strip. Switch cleanly between **3 material styles** (`Liquid Flow`, `Frosted Acrylic`, `Pure Minimal`) with `45%–99%` opacity and optical rim refraction, while keeping green/amber/red quota risk colors unmistakably distinct.
- **Smart AI Resource Assistant** — get session-aware **account recommendations** (`30 / 60 / 90 min` work blocks, separating percentage subscriptions from currency balances and demoting past-reset windows), pin favorites, inspect **24h sparklines & honest burn-rate estimates** (displayed only when ≥6 continuous samples span ≥25 minutes), and open a **one-click diagnostics drawer** with strictly redacted copy export.
- **Unlimited Multi-Account & 1-Click Isolated Google Login** — add unlimited accounts per provider with natural naming (`ChatGPT`, `Gemini`, `Gemini 2`, ...). Sign into multiple concurrent Google Antigravity accounts with **zero `client_secret.json` setup** via isolated `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` profiles stored encrypted in Windows Credential Manager (never touching your primary Antigravity login).
- **Unified WatchOS Dual-Ring Risk Engine** — concentric dual rings (`outer 5h` + `inner weekly`), pill sorting, tray icon, and notifications all share one consistent risk assessment (`assess_account_risk` / `extractAccountRings`). Handles 3rd+ windows (e.g. `24h`), excludes past-reset stale windows, and isolates model-only exhaustion (`scoped_model_exhausted`).
- **24+ First-Class AI Protocols & Universal Gateways** — Subscriptions & Coding Plans (OpenAI, Google Gemini / Antigravity, Claude, Cursor, Grok Build/Bot, Meta Muse Code, Cue / Manus, GitHub Copilot), Domestic APIs (Zhipu GLM / Z.ai, MiniMax, DeepSeek, Moonshot / Kimi & Kimi Code, SiliconFlow), Enterprise Billing APIs (OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs, xAI API Console, ElevenLabs), plus OpenRouter, Poe, One-API / New-API relays, and Custom HTTPS JSON.
- **Privacy-First & Windows-Native Ergonomics** — built-in **Privacy Demo Mode** (masks emails, balances, and custom labels across pill, island, tray, notifications, and diagnostics), **Pause Polling**, **Tray Window Rescue** for multi-monitor DPI setups, click-through (`WS_EX_TRANSPARENT`), fullscreen auto-hide, **in-app Page Guide**, zero telemetry, and zero plaintext credentials.

---

## Accurate Late-2026 Quota Matrix

| Provider | What QuotaGlass Tracks | Shared vs Independent Pool Reality | Data Source |
|---|---|---|---|
| **OpenAI** | ChatGPT Plus / Pro / Team / Business & Codex | **Unified single pool** (Dec 2026 merger: ChatGPT high-reasoning / Work & Codex share one 5h + 7d allowance; Instant replies are exempt). Obsolete separate web-chat counter removed. | `GET chatgpt.com/backend-api/wham/usage` + OAuth refresh |
| **Google** | **Antigravity** (IDE & `agy` CLI) + **Gemini App / Web** | **Antigravity** (shared IDE + `agy` CLI pool) and **Gemini App / Web** (`/u/0`–`/u/15`) are **two independent pools**. Retired mid-2026 consumer *Gemini CLI* is **off by default** (opt-in toggle per Enterprise / Workspace account). | Cloud Code OAuth / official `agy usage --json` + Browser Bridge (`jSf9Qc`) |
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

> Detailed technical notes & limitations live in [`docs/QUOTA_API_MATRIX.md`](docs/QUOTA_API_MATRIX.md) and [`docs/USER_AND_TECHNICAL_GUIDE.md`](docs/USER_AND_TECHNICAL_GUIDE.md).

---

## Architecture

```mermaid
flowchart LR
  subgraph UI["React 19 + Glisse + Dynamic Theme Engine"]
    Pill["Collapsed Pill"]
    Island["Expanded Island\n(Recommend / Sparklines / Diagnostics)"]
    Settings["Lazy Settings Studio\n(Accounts / Appearance / Guide)"]
  end

  IPC["Tauri 2 IPC (38 Commands & Events)"]
  Coord["RefreshCoordinator\n(Mutex + watch single-flight\nkind-first semaphores · 120ms flush)"]
  Login["LoginOpCoordinator\n(Uncommitted login guard)"]
  Creds["Windows Credential Manager\n(Chunked encrypted secrets)"]
  DB["SQLite (WAL)\n(6 tables · history index · dedup)"]
  Bridge["Optional Chromium Browser Bridge\n(Native Messaging: Gemini /u/0-15 & Grok)"]
  APIs["24+ Official APIs & Isolated agy CLI"]

  UI <--> IPC
  IPC <--> Coord
  IPC <--> Login
  Coord --> Creds
  Coord --> DB
  Coord --> APIs
  Bridge --> Coord
```

---

## Measured Performance (Windows 11 x64, 150% DPI)

Real measurements collected over a 60-second idle window (**v0.1.0 baseline**, collapsed capsule, settings closed, 32 logical CPUs) — see [`docs/PERFORMANCE_REPORT.md`](docs/PERFORMANCE_REPORT.md). Re-measurement on the v0.9.x hardening branch is planned as noted in [`docs/KNOWN_ISSUES.md`](docs/KNOWN_ISSUES.md):

| Metric | Rust Core (`QuotaGlass.exe`) | Full Process Tree (incl. WebView2) |
|---|---:|---:|
| Idle CPU (60s avg) | **0.068%** | **0.284%** |
| Private Memory | **7.5 MB** | **189.8 MB** |
| Working Set | 35.4 MB | 446.7 MB |
| Cold Start to Visible Window | **577 ms** | — |
| Security Audit (`data.db` secret scan) | **0 hits** | — |

---

## Quick Start

### Install (Windows 10 / 11 x64 & macOS 12+)
Download from [GitHub Releases](https://github.com/haoyuliu-hub/quotaglass/releases/latest) and verify against `SHA256SUMS.txt`:
- **Windows x64**: `QuotaGlass_*_x64-setup.exe` (NSIS, per-user, no admin required) or `QuotaGlass_*_x64_en-US.msi`.
- **macOS 12+ (Apple Silicon & Intel)**: `QuotaGlass_*_aarch64.dmg` or `QuotaGlass_*_x64.dmg` (uses macOS Keychain, Finder reveal, `pbcopy`, and Chromium Native Messaging under `~/Library/Application Support/`). Because releases are unsigned, run `xattr -cr /Applications/QuotaGlass.app` if Gatekeeper warns on first open.

On first launch, QuotaGlass **read-only discovers** existing local sessions straight into Windows Credential Manager / macOS Keychain without modifying source files. Add additional accounts anytime in **Settings → 账号**, customize colors in **Settings → 外观**, or browse the built-in **Settings → 使用说明** guide.

### Build from Source

Prerequisites: Node.js 20+, Rust stable (`x86_64-pc-windows-gnu` or `msvc`), WebView2 Runtime.

```powershell
npm.cmd ci
npm.cmd audit
npm.cmd test
npm.cmd run build

# When building with MinGW-w64 from a path containing spaces, use a space-free CARGO_TARGET_DIR:
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
Push-Location src-tauri
cargo test --locked --lib
cargo test --locked --bin ai-quota-island-bridge-host
cargo check --locked --bins
Pop-Location

npx.cmd tauri build --bundles nsis,msi -c src-tauri/tauri.nobuild.conf.json
```

---

## Documentation

- **[Complete Page & Technical Guide (ZH)](docs/USER_AND_TECHNICAL_GUIDE.md)** — UI anatomy, algorithms, concurrency guards, SQLite schema & all 38 IPC commands
- [Setup & Account Configuration Guide](docs/SETUP_GUIDE.md)
- [Quota API Support Matrix](docs/QUOTA_API_MATRIX.md)
- [Known Issues & Roadmap](docs/KNOWN_ISSUES.md)
- [Performance Report](docs/PERFORMANCE_REPORT.md) · [Open-Source Research](docs/OPEN_SOURCE_RESEARCH.md)
- [Changelog](CHANGELOG.md) · [Third-Party Notices](THIRD_PARTY_NOTICES.md)

---

## Security & Privacy

- Zero telemetry, zero analytics, zero cloud sync.
- Secrets never touch SQLite, JSON configs, logs, diagnostic exports, or Browser Bridge caches.
- Read-only imports never mutate `~/.codex/auth.json`, `~/.claude/.credentials.json`, or `~/.grok/auth.json`.
- No scraping of undocumented local IDE process command lines or CSRF tokens.
- See [`SECURITY.md`](SECURITY.md), [`CONTRIBUTING.md`](CONTRIBUTING.md), and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md).

---

## Acknowledgments & License

Released under the [MIT License](LICENSE). Full upstream copyrights are preserved in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md):

- [`0kzh/glisse`](https://github.com/0kzh/glisse) (MIT) — Apple Liquid Glass components for React
- [`chen08209/FlClash`](https://github.com/chen08209/FlClash) — Dynamic seed-color & Liquid Glass theming inspiration
- [`SeptYagu/codex-usage-overlay`](https://github.com/SeptYagu/codex-usage-overlay) (MIT) — Windows multi-monitor edge docking & `agy` CLI patterns
- [`JoshuaWang2211/ai-quota-deck`](https://github.com/JoshuaWang2211/ai-quota-deck) (MIT) — OpenAI/Claude/Grok clients & Chromium Browser Bridge design
- [`steipete/CodexBar`](https://github.com/steipete/CodexBar) (MIT) — Google Cloud Code / Antigravity / Copilot / balance protocol designs
- [`akiiwa-games/usage-float`](https://github.com/akiiwa-games/usage-float) (MIT) — OAuth refresh conventions
