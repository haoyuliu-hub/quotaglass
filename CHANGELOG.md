# Changelog

All notable changes to **QuotaGlass** are documented in this file.

## [0.9.1] - 2026-12-21

### Added
- **Dynamic Color Studio & Liquid Glass Materials** (inspired by FlClash / Material You):
  - Added `src/utils/theme.ts` tonal engine converting a single seed color into harmonious glass bases, corner caustic glow, rims, borders, shadows, and accent controls while clamping extreme dark/light picks for contrast and keeping semantic quota colors (`ok`/`warn`/`crit`) strictly isolated.
  - Added **8 curated presets** (`azure`, `iris`, `mint`, `sakura`, `amber`, `emerald`, `coral`, `graphite`), a **custom color picker + `#RRGGBB` input** (live preview + debounced persistence), a **live preview card**, and **3 glass styles** (`liquid`, `frosted`, `pure`).
  - Expanded glass opacity slider range to `45%–99%` and added backwards-compatible `accent_preset`, `accent_color`, and `glass_style` fields with `AppSettings::sanitize_appearance`.
- **In-app Page Guide (`设置 → 使用说明`)**: filterable quick reference covering the collapsed pill, expanded island, settings studio, shortcuts, tray controls, and core security architecture, with one-click link to the full online guide.
- **Comprehensive Documentation**: added [`docs/USER_AND_TECHNICAL_GUIDE.md`](docs/USER_AND_TECHNICAL_GUIDE.md) documenting every UI element, risk/concurrency/forecasting/theming algorithm, isolated multi-account Google login, Native Messaging bridge, 6 SQLite tables, and all 38 Tauri IPC commands.
- **macOS compatibility (12+, Apple Silicon & Intel)**:
  - Enabled target-scoped `keyring` (`apple-native` on macOS Keychain, `sync-secret-service` on Linux, `windows-native` on Windows) and generated valid multi-size `src-tauri/icons/icon.icns` (`ic07`–`ic10`) with `macOSPrivateApi: true` for transparent frameless windows.
  - Added cross-platform `DockManager::work_area_for_window` (respecting macOS menu bar & Dock via `Monitor::work_area()`), `DockManager::apply_click_through` (`set_ignore_cursor_events`), `pbcopy` clipboard, Finder reveal (`open -R`), macOS Chromium Native Messaging registration (Chrome / Edge / Brave / Arc), and Unix CLI discovery (`agy`, `grok`, `muse`, Homebrew npm paths).
  - Extended CI (`.github/workflows/ci.yml`) with `macos-latest` checks and Release (`.github/workflows/release.yml`) with `aarch64-apple-darwin` & `x86_64-apple-darwin` `.dmg` builds plus unified `SHA256SUMS.txt`.

### Changed
- **Redesigned minimalist light-theme app icon**: replaced the dark icon with a pure mathematical SDF dual-arc light squircle icon across `16–256px` ICO and PNG assets.
- **GitHub release polish**: refreshed bilingual `README.md` / `README.zh-CN.md` with logo, Latest Release badge, clearer capability pillars, CI-verified build steps, and updated `docs/SETUP_GUIDE.md` & `docs/KNOWN_ISSUES.md`.

## [0.9.0] - 2026-12-21

### Fixed
- **Unified quota risk assessment & visual status parity**: introduced `assess_account_risk` so dual rings, collapsed pill, tray icon/tooltip, sorting, and notifications agree on the lowest active window (including 3rd+ windows such as 24h), ignore past-reset cached/live windows (`has_past_reset_window`), and isolate model-only exhaustion (`scoped_model_exhausted`).
- **Concurrency & race-condition hardening**:
  - Replaced `Notify`-based refresh coordination with `std::sync::Mutex` + `tokio::sync::watch` (`RefreshCoordinator`) to eliminate lost wakeups and duplicate in-flight requests, waking followers cleanly on abort.
  - Added monotonic per-account sequence tracking (`last_applied_seq` / `applied_fetch_seq`) and `merge_account_result_with_seq` so older global refreshes and mismatched `config_version` results never overwrite newer manual readings.
  - Added `LoginOpCoordinator` and uncommitted login flows (`run_isolated_agy_login_uncommitted` / `run_google_oauth_pkce_login_uncommitted`) so cancelled, superseded, or deleted accounts cannot write stale credentials back.
  - Narrowed `derive_discovery_sources_for_account` so deleting a manually created account does not ignore platform-wide local discovery sources, with UI to inspect and restore ignored sources.
- **Per-service error isolation & streaming efficiency**:
  - Added structured `ErrorKind` classification and `compute_health_summary` so a single provider timeout, rate-limit, or auth error reports `degraded_count` instead of marking the entire app offline.
  - Added an independent 120ms flush timer (`drain_streaming_join_set`) so completed account cards stream progressively without waiting behind slow tasks.
  - Acquired per-provider `kind` semaphores before the global pool semaphore to prevent cross-provider starvation; cached `slot_conflicts`, 8s TTL environment checks, and tray icon/tooltip rendering (`TrayRenderCache`); isolated 1s countdown updates into `<CountdownText />`.
- **Multi-account slot, identity & storage stability (Round 1)**:
  - Unified `MAX_BROWSER_SLOT = 15`, added backend slot allocation & conflict detection (`next_free_browser_slot`, `detect_slot_conflicts`), Grok single-session slot `0` enforcement, validated-only email extraction, JWT `sub` matching, and one-time transactional v0.6 migration.
  - Added `config_version` optimistic locking, cascading deletes, stale `agy` temp directory cleanup, `idx_history_sampled_at` index, batched deduplicated history writes, unified warning/critical thresholds, `vitest` upgrade (`0 vulnerabilities`), lazy-loaded `SettingsWindow`, and `src-tauri/tauri.nobuild.conf.json` for release builds.

### Added
- **Smart Account Recommender & Pinning**: ranks accounts for 30 / 60 / 90 minute sessions (separating subscription vs. balance pools and demoting past-reset windows) with `toggle_pin_account` support.
- **Quota History Sparkline & Conditional Burn-Rate Estimation**: `get_account_history` IPC with honest estimation thresholds (≥6 samples, ≥25m span, segmenting on reset/refill/90m gaps).
- **One-Click Diagnostic Drawer & Strict Redaction**: actionable troubleshooting guidance with redacted diagnostic export.
- **Privacy & Desktop Controls**: `privacy_mode` across pill/expanded/tray/notifications/diagnostics, `pause_polling`, tray `rescue_island_window`, history retention (`0 / 7 / 30` days) & `clear_quota_history`, `export_safe_preferences`, `Ctrl+F` search shortcut, and dynamic `User-Agent` from `CARGO_PKG_VERSION`.

## [0.8.1] - 2026-12-20

### Fixed
- **Fixed isolated multi-account `agy` polling when `ANTIGRAVITY_GEMINI_DIR` is set**:
  - Overrode `ANTIGRAVITY_GEMINI_DIR` inside `apply_isolated_agy_env` so isolated `agy.exe login` and `agy.exe usage --json` never inherit the host's global `%USERPROFILE%\.gemini` (`antigravity-unified-session`).
  - Added dual-filename staging (`stage_isolated_token_files`) so both newly captured tokens and already-saved v0.8.0 `antigravity-oauth-token-unified` credentials work immediately with zero re-login.
  - Normalized newly saved/refreshed isolated tokens to `antigravity-oauth-token` and checked both filenames for token rotation.
  - Preserved real `LOCALAPPDATA`, `APPDATA`, and `XDG_CONFIG_HOME` during interactive `agy login` (`headless = false`) so Chrome/Edge opens in the user's real signed-in browser profile instead of a blank first-run profile.

## [0.8.0] - 2026-12-20

### Added
- **1-click unlimited concurrent multi-account Google Antigravity login (zero `client_secret.json`)**:
  - Uses isolated per-account `agy.exe` homes with `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` (never touching your global Antigravity login or `%USERPROFILE%\.gemini`).
  - Encrypts each account's `agy` token JSON & `installation_id` exclusively inside **Windows Credential Manager** (`secrets::AgyProfileSecret`), staging them into an ephemeral RAII `TempDir` only during hidden `agy.exe usage --json` polls and persisting refreshed tokens back automatically (concurrency capped at 3 via Tokio `Semaphore`).
  - Clicking **`浏览器登录 Google 账号`** in Settings now opens the browser directly for `Gemini 2`, `Gemini 3`, `Gemini 10`, or any number of accounts — no Google Cloud Console or `client_secret.json` required.
  - Added **`切换 / 重新登录`** action for connected Google accounts and tucked legacy `client_secret.json` / `oauth_creds.json` imports inside a clean collapsible `高级：导入 OAuth JSON / 企业版凭据` section.

### Fixed
- **Clean credential unbinding for Google accounts**: `remove_account_credentials` now clears both `google:*:oauth` and `agy_profile:*:token` entries plus the cached `antigravity` snapshot.
- **Isolated-profile ownership guard**: `find_primary_agy_google_id` excludes Google accounts that already hold their own isolated `agy_profile` secret so they never steal the default shared `agy` session.

## [0.7.1] - 2026-12-20

### Fixed
- **Pruned legacy unconfigured default placeholders on upgrade**: added a one-time idempotent SQLite migration (`migrated_prune_seeded_placeholders_v1`) that deletes legacy v0.1 seeded placeholder rows (`openai-1`, `google-1`, `google-2`, `google-3`) only when they have no email, no cached snapshots, and no credentials in Windows Credential Manager (`secrets::has_any_account_secret`). Connected accounts and any user-created custom account IDs are always preserved.
- **Reduced unblurred desktop text bleed on Windows WebView2**: raised default `glass_opacity` from `0.96` to `0.985` (with one-time migration `migrated_glass_opacity_v2` for prior `0.88`/`0.96` defaults), raised the Settings opacity slider maximum to `99%`, and layered explicit `--glass-sheen` highlights onto both `CollapsedPill` and `ExpandedIsland` `<Glass>` surfaces.

### Changed
- **Actionable optional web-bridge row**: clicking `未开启 ›` on an unconfigured secondary service (such as `Gemini App / 网页端`) inside an active account card now jumps straight to that account's Settings drawer.

## [0.7.0] - 2026-12-20

### Fixed
- **Default click-to-expand interaction**: changed `ExpandTrigger` default to `Click` (with one-time SQLite migration `'migrated_click_expand_v1'` so existing installs stop popping open on hover). Optional hover mode now requires a **300ms dwell strictly on the pill surface**, never on outer transparent corners.
- **Bulletproof dragging in both expanded & collapsed states**:
  - Fixed the Windows Tauri `startDragging()` race where `.finally()` fired mid-drag and interrupted OS dragging via premature `snap_island_to_edge`. Post-drop edge-snapping and persistence now run from a debounced `WindowEvent::Moved` listener guarded by Win32 left-mouse-button state (`GetAsyncKeyState(VK_LBUTTON)`) and programmatic-move cooldown.
  - Added a unified `6px` click-vs-drag state machine in `IslandShell` so dragging the pill never accidentally expands it, and removed `<Glass interactive>` from the pill to eliminate stuck press stretch when Win32 takes mouse capture.
  - Expanded island can now be dragged smoothly from its top-center grab handle, `<header>`, or outer chrome bezel; preserves edge docking and anchors collapse to the **header midpoint** (using post-resize dimensions) so collapsing never teleports down the screen.
  - Replaced two-step `set_size` + `set_position` with an atomic Win32 `SetWindowPos` call (`set_window_bounds`) eliminating resize/move flicker.
- **Fixed unused `--glass-opacity` CSS bug**: wired `--glass-opacity` into `--glass-bg` and `--lg-glass` so the Glass Opacity slider in Settings actually takes effect.
- **Fixed 0% exhausted ring/bar dot artifact & search icon alignment**: omitted foreground arc when `<= 0.5%` (tinting the track `--quota-crit-track`) and centered the search magnifying glass cleanly across all DPI scales.

### Changed
- **WatchOS-style concentric dual rings (`QuotaRing`)**: accounts with both short-term (~5h) and weekly/long windows (ChatGPT, Antigravity, Claude, Zhipu GLM, MiniMax, Muse, Kimi Code) now render **outer 5h ring** (Mint/Teal `--quota-short-ok`) + **inner weekly ring** (Emerald `--quota-ok`), both overriding to amber/red at `≤30%` / `≤10%`. Connected balance-only accounts show a subtle accent ring instead of dead gray; cached rings carry a tiny amber corner dot.
- **Removed redundant single lowest-% text on `CollapsedPill`**: capsule now dynamically sizes to match actual account count (`84–206px` horizontal, `78–176px` vertical) with full status indicator parity (`Lock`, `WifiOff`, status dot) and rich multi-line hover tooltips (`外圈 5h / 内圈 周度`).
- **Unified `ExpandedIsland` header & color-coupled bars**: framed the left `ProviderGlyph` inside the `34px` concentric `QuotaRing` and replaced the ambiguous right single `%` with a compact color-keyed dual readout (`● 5h / ● 周`) that doubles as an instant legend; `WindowBar` fills now match the ring colors 1:1 (`5px` height, subtle specular highlight).
- **Desktop ergonomics polish**: added `Esc` and click-outside auto-collapse (`onFocusChanged`), a **Pin / Unpin** button in the expanded header, double-click header to collapse, middle-click pill to silently refresh, raw Chromium right-click menu suppression, crisp outer shadow contrast over bright wallpapers, and tactile hover zoom on individual pill rings.

## [0.6.0] - 2026-12-20

### Added
- **Expanded from 19 to 24 first-class AI protocols (late-2026 coverage)**:
  - **Meta Muse Code** (`muse usage --json` CLI + `POST https://api.meta.ai/muse-code/key` with `dca:` device-code token or `~/.config/muse/auth.json`).
  - **Cue / Manus** (`POST https://api.manus.im/user.v1.UserService/GetAvailableCredits` via `session_id` Cookie, showing total/monthly/periodic credits + daily refresh progress).
  - **Poe** (`GET https://api.poe.com/usage/current_balance` with `POE_API_KEY`).
  - **xAI API Console** (`GET https://management-api.x.ai/v1/billing/teams/{team_id}/prepaid/balance`, handling xAI's inverted negative-cent ledger, separated from consumer SuperGrok / Grok Build).
  - **ElevenLabs** (`GET https://api.elevenlabs.io/v1/user/subscription` via `xi-api-key`, exact character remaining `%` + reset countdown).
- **Grok Build / Grok Bot CLI upgrade**: added `grok usage --json` CLI fallback alongside `cli-chat-proxy.grok.com` and Browser Bridge, clarifying the unified SuperGrok / Grok Build / Grok Bot weekly pool.
- **1-click Google Cloud `client_secret_*.json` import**: parses downloaded Desktop/Web OAuth JSON directly into Windows Credential Manager inside any Google account drawer (plus direct link to Google Cloud Credentials), enabling **unlimited concurrent multi-account Google Cloud Code OAuth** for Antigravity.
- **Email-matched Antigravity ownership & cache preservation**: detects the active `agy` email (`app_storage.json`), attributes live readings only to the matching Google account, and preserves previously synced `antigravity` snapshots as `Cached` when switching accounts inside Antigravity.
- **Live Browser Bridge heartbeat (`bridge_alive.json`)**: `background.js` sends `provider: "ping"` on install/startup/boot/refresh, `bridge_host.rs` writes the heartbeat atomically, and Settings displays a real-time green **`扩展已连通 ✓`** pill (auto-polling every 2.5s while the 3-step guide is open). Also passes `window.WIZ_global_data?.oPEP7c` email from `gemini-interceptor.js` for instant per-slot email display.
- **Inviting empty states** in Collapsed Pill, Expanded Island, and Settings when zero accounts exist on fresh install.

### Changed
- **Zero hardcoded default accounts on fresh install**: removed the seeded `ChatGPT + Gemini 1/2/3` accounts from `AccountConfig::default_accounts()`; startup auto-discovery adds only tools actually detected on the user's machine (existing SQLite accounts are preserved).
- **Natural naming rule**: the **1st account** of any AI provider has **NO number** (`ChatGPT`, `Gemini`, `Claude`, `Muse`), and **2nd+** accounts append Arabic numerals (`Gemini 2`, `Gemini 3`, `Gemini 10`), filling gaps cleanly. Existing `ChatGPT 1` → `ChatGPT` and `Gemini 1` → `Gemini` migrate automatically.
- **Fixed Browser Bridge launch flow**: stopped passing `chrome://extensions` to `chrome.exe` (which Chrome drops when already running). Clicking **「安装网页桥接扩展」** now re-stages verified extension files (checking both `resource_dir` and `exe_dir`), opens **Windows Explorer directly highlighting the `extension` folder**, copies the path, and shows a persistent inline **3-step drag-and-drop guide** with a 1-click **「复制 chrome://extensions」** button.

## [0.5.0] - 2026-12-20

### Fixed
- **Strict single-owner isolation for global `agy` CLI**: secondary Google accounts (`Google 备用账号`, `Google 工作账号`, etc.) no longer mirror the primary account's `agy usage --json` quota; DB migration clears stale v0.4 `agy_profiles` directories & duplicate cached snapshots.
- **Eliminated confusing black CLI TUI**: removed interactive `agy` terminal window launching; primary `agy` login syncs silently in the background.
- **Real Google email display**: reads non-secret UI display email from `%APPDATA%\Antigravity\app_storage.json` (`agy.onboarding.lastLoginUsername`), fetches `/oauth2/v2/userinfo` when OAuth `id_token` omits email, and captures visible avatar `aria-label` emails per `/u/N` slot in Browser Bridge.
- **UI polish**: fixed `"即将重置重置"` duplicate suffix, localized `agy` bucket labels (`Gemini 周度额度`, `Gemini 5小时额度`, `Claude / GPT 周度额度`, `Claude / GPT 5小时额度`), and condensed `unavailable` secondary services on live account cards to a clean single-line `未开启` label.

### Changed
- Adopted **uniform Arabic-numeral natural naming** (`ChatGPT 1`, `Gemini 1`, `Gemini 2`, `Gemini 3`, `Claude 1`, ...) across all 19 AI providers (defaults, auto-discovery, DB migration, and gap-filling UI creation) with an inline **「备注名称」** rename input inside every account drawer.
- Fixed Settings account status dot color so `0%` renders red (`--quota-crit`) and low quotas render amber (`--quota-warn`).

## [0.4.0] - 2026-12-20

### Added
- **Zero-click local auto-discovery (`src-tauri/src/discovery.rs`)**: automatically scans read-only local configs & env vars on startup (and via the new **「扫描本机」** button): `~/.codex/auth.json`, `~/.claude/.credentials.json`, `~/.gemini/oauth_creds.json`, `~/.grok/auth.json`, GitHub Copilot (`hosts.json` / `apps.json` / `gh hosts.yml`), Browser Bridge caches, `agy.exe`, and 13 standard AI API env vars (`DEEPSEEK_API_KEY`, `OPENROUTER_API_KEY`, `ZHIPU_API_KEY`, `MINIMAX_API_KEY`, etc.).
- **1-click foolproof Google login & auto web pull**:
  - Redesigned Google account drawer into two numbered cards: **① Antigravity 开发池** (**「一键浏览器登录」** via official `agy` CLI with auto-isolated profile dirs for 2nd/3rd+ Google accounts and background auto-sync watcher — zero Client ID/Secret required!) and **② Gemini 网页端额度** (**「打开 /u/{slot} 自动拉取」** + **「安装网页桥接扩展」**).
  - Auto-registers Native Messaging Host silently on startup and promotes `nativeMessaging` to default `permissions` in `browser-bridge/manifest.json` so loading the unpacked extension once works forever with zero extra toolbar clicks.
  - Clicking **「一键打开扩展页」** copies the exact extension directory path to the clipboard and opens Chrome/Edge directly to the extensions page.
  - Added **「打开全部网页槽位」** on the Bridge tab to open every enabled Gemini `/u/N` and Grok page in one click.
- **Minimum-click onboarding for all 19 AI providers**:
  - **Smart Quick-Paste auto-detector** (`src/utils/keyDetect.ts`) inside `+ 添加账号`: paste `sk-or-v1-...`, `sk-ant-admin-...`, `sk-admin-...`, `ghp_`/`gho_`/`github_pat_`, or Cursor session cookies to auto-select and connect in one click.
  - Added **「粘贴并连接」** (1-click clipboard read → sanitize → save → verify) and **「获取 Key ↗」** official console links inside every token/API account drawer.
  - Clicking **「去配置 ›」** from the Expanded Island opens Settings directly expanded on that exact account.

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
