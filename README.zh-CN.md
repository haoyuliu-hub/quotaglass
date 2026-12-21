<div align="center">

# QuotaGlass

**面向 Windows 11 的液态玻璃动态岛（Liquid Glass Dynamic Island）多 AI 订阅与 API 额度监控组件。**

基于 **Tauri 2**、**Rust**、**React 19**、**Motion** 与 **[Glisse](https://github.com/0kzh/glisse)**（iOS 26 / macOS Tahoe 光学液态玻璃）构建。

[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg?style=flat-square)](LICENSE)
[![CI](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml/badge.svg?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/haoyuliu-hub/quotaglass/releases)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.85+-000000?style=flat-square&logo=rust)](https://www.rust-lang.org)

[English](README.md) · [简体中文](README.zh-CN.md)

</div>

---

## 实机预览

| 深色收缩胶囊 | 深色展开面板 | 浅色展开面板 |
| :---: | :---: | :---: |
| ![Collapsed Pill](docs/screenshots/collapsed-dark.png) | ![Expanded Dark](docs/screenshots/expanded-dark.png) | ![Expanded Light](docs/screenshots/expanded-light.png) |

| Apple HIG Inset Grouped 设置界面（24 类 AI 协议） |
| :---: |
| ![Settings Studio](docs/screenshots/settings-accounts.png) |

| 分类协议选择器（24 类协议 + 智能粘贴 + 扫描本机） | 多账号 Google OAuth 导入与浏览器桥接 3 步引导 |
| :---: | :---: |
| ![Provider Picker](docs/screenshots/settings-providers.png) | ![Google Login](docs/screenshots/settings-google-login.png) |

---

## 为什么选择 QuotaGlass？

市面上的大多数额度工具要么写死 2～3 个平台，要么仍沿用 2025 年的旧额度拆分方式。**QuotaGlass** 严格对齐 **2026 年末真实订阅架构**，并可从 **1 个账号无缝扩展到 10 个、20 个甚至更多**：

- **不设账号数量上限** — 每个平台均可添加任意数量账号；收缩胶囊自动按最低剩余额度排序并展示 `+N` 溢出角标，展开面板提供平台筛选、搜索框（5+ 账号自动显现）与紧凑 / 详情视图切换。
- **一键无限多账号 Google Antigravity 并发监控（v0.8.0）** — 在 `Gemini 2`、`Gemini 3` 或任意新增账号中直接点击 **`浏览器登录 Google 账号`**，**无需 `client_secret.json` 或 Google Cloud 控制台**。每个账号使用独立隔离的 `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` 会话，凭据加密保存在 **Windows 凭据管理器**中，后台轮询时仅通过临时 RAII 目录静默执行 `agy usage --json`（绝不退出或覆盖当前主 Antigravity 登录态）。
- **默认点击展开 + WatchOS 双环胶囊（v0.7.1）** — 默认点击展开（杜绝鼠标划过误触），彻底修复展开态 / 收缩态原生 Win32 拖动与回缩定位，新增 `Esc` / 点击外部自动收起与 **固定按钮**；移除胶囊右侧冗余单一百分比，采用动态宽度 + **双层同心圆环（外圈薄荷青 5h / 内圈翠绿周度）**、自动清理遗留默认空占位账号，并将默认磨砂不透明度提升至 `0.985` 消除背景鬼影。
- **零预置默认账号与自然命名（v0.6.0）** — 首次安装绝不塞入演示账号，仅自动发现本机真实登录的工具；每个 AI 的首个账号不带数字（`ChatGPT`、`Gemini`、`Claude`、`Muse`），第 2 个起依次追加阿拉伯数字（`Gemini 2`、`Gemini 3`、`Gemini 10`）并自动补空位。
- **实时 Browser Bridge 与可选 OAuth 回退（v0.6.0）** — 修复 Chrome 吞掉 `chrome://extensions` 的问题，改为弹出并高亮 `extension` 文件夹、提供持久 3 步拖拽引导及实时 **`扩展已连通 ✓`** 心跳徽章；高级选项中仍保留可选 `client_secret.json` / `oauth_creds.json` 导入。
- **内置 24 类 AI 协议 + 通用网关** — 涵盖订阅与编码（OpenAI、Google Gemini / Antigravity、Claude、Cursor、Grok Build/Bot、**Meta Muse Code**、**Cue / Manus**、GitHub Copilot）、国产平台（智谱 GLM / Z.ai、MiniMax、DeepSeek、Moonshot / Kimi & Kimi Code、硅基流动）、海外账单（OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs、**xAI API Console**、**ElevenLabs**）以及 **OpenRouter / Poe / One-API & New-API 网关 / 自定义 HTTPS JSON**。
- **Glisse 液态玻璃光学与微动效** — 基于 [`0kzh/glisse`](https://github.com/0kzh/glisse)（MIT）与 `motion/react`，配备 `layoutId` 液态玻璃滑动透镜标签、`ResizeObserver` 实测高度平滑展开抽屉（`bounce: 0`）、边缘羽化滚动遮罩、`0.96` 统一按压回弹及完整的 `prefers-reduced-motion` 无障碍支持。
- **真实可信，零伪造数据** — 每项服务明确标注来源（`官方接口`、`agy CLI`、`浏览器桥接`、`缓存`、`未授权` 或 `暂不可获取`）；余额型接口只显示真实货币金额（如 `¥42.50`、`$17.50`），绝不编造百分比。
- **零明文凭证存储** — 所有 OAuth Token 与 API Key 均分片加密写入 **Windows 凭据管理器**（自动突破 Windows 2,560 字节单条目上限），SQLite 仅保存非敏感标签、元信息与额度缓存快照。

---

## 2026 年末真实额度池矩阵

| 平台 | 监控内容 | 共享与独立额度池真相 | 数据来源 |
|---|---|---|---|
| **OpenAI** | ChatGPT Plus / Pro / Team / Business & Codex | **单一统一额度池**（2026-12 合并后 ChatGPT 高级推理 / Work 与 Codex 共享 5h / 7d 额度，基础 Instant 对话不计入）。已移除过时的网页端独立聊天计数卡片。 | `GET chatgpt.com/backend-api/wham/usage` + OAuth 刷新 |
| **Google** | **Antigravity**（IDE & `agy` CLI）+ **Gemini App / 网页端** | **Antigravity**（IDE 与 `agy` CLI 共享开发池）与 **Gemini App / 网页端**（`/u/0`、`/u/1`...）为**两个完全独立的池**。个人消费级旧版 *Gemini CLI* 已于 2026 年中下线，默认关闭（企业版 / Workspace 可按账号手动开启）。 | Cloud Code OAuth / 官方 `agy usage --json` + Browser Bridge（`jSf9Qc`） |
| **Claude** | Claude Pro / Max & Claude Code | 统一 5h 会话、7d 周窗口及分模型桶（如 Opus）。 | `GET api.anthropic.com/api/oauth/usage`（`~/.claude/.credentials.json`） |
| **Grok** | SuperGrok / Grok Build / Grok Bot | 统一周度池，支持直连计费、`grok usage --json` CLI 与单会话 Browser Bridge（`grok.com`，槽位 0）。 | `GET cli-chat-proxy.grok.com/v1/billing?format=credits` + `grok` CLI + Bridge |
| **Meta Muse Code** | Muse Code 订阅（5h / 周度） | 官方 `muse usage --json` CLI 或 `dca:` 设备码 Token 接口。 | `muse usage --json` / `POST api.meta.ai/muse-code/key` |
| **Cue / Manus** | 可用积分与每日刷新进度 | 总积分、月度/周期积分及每日刷新窗口。 | `POST api.manus.im/user.v1.UserService/GetAvailableCredits` |
| **xAI API Console** | API 预付余额（`USD`） | 独立于 SuperGrok / Grok Build，正确解析负数美分账本。 | `GET management-api.x.ai/v1/billing/teams/{id}/prepaid/balance` |
| **ElevenLabs** | 字符配额与重置倒计时 | 精确剩余 `%`、剩余字数与月度重置时间。 | `GET api.elevenlabs.io/v1/user/subscription` |
| **Poe** | 官方计算点数余额 | `current_point_balance`（`pts`）。 | `GET api.poe.com/usage/current_balance` |
| **GitHub Copilot** | Premium interactions、Chat & Completions | 按月周期刷新。 | `GET api.github.com/copilot_internal/user` |
| **Cursor** | 个人套餐 / Team 账单 | 套餐 `%` + Auto/API 细分；团队返回消费或自定义月预算 `%` | `GET cursor.com/api/usage-summary` / `POST api.cursor.com/teams/spend` |
| **智谱 GLM / Z.ai** | GLM Coding Plan（`.cn` / `z.ai`） | 5h / 周 / MCP 工具调用额度 `%` | `GET open.bigmodel.cn/api/monitor/usage/quota/limit` |
| **MiniMax** | MiniMax / 海螺 Coding Plan | 5h / 周度窗口剩余 `%` | `GET api.minimaxi.com/v1/api/openplatform/coding_plan/remains` |
| **DeepSeek** | API 余额（`CNY` / `USD`） | 仅余额显示（不伪造百分比）。 | `GET api.deepseek.com/user/balance` |
| **Moonshot / Kimi** | 余额（`.cn` / `.ai`）& Kimi Code | 余额模式或 Kimi Code 5m/5h/周度 `%` | `GET api.moonshot.{cn\|ai}/v1/users/me/balance` / `api.kimi.com/coding/v1/usages` |
| **硅基流动 SiliconFlow** | 账户总余额（`.cn` / `.com`） | 真实金额 + 充值/赠金明细 | `GET api.siliconflow.{cn\|com}/v1/user/info` |
| **OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs** | 官方企业 / 组织账单消费 | 本月已用 `$`（选填月预算 USD 显示 `%`） | 官方 Costs / Cost Report / Admin Usage / Billing Usage |
| **OpenRouter** | 剩余 Credits 与总额 | 真实 `$` 余额与百分比。 | `GET openrouter.ai/api/v1/credits` |
| **One-API / New-API 网关** | 通用 OpenAI 兼容中转（VoAPI / AIHubMix / LiteLLM 等） | 剩余 `$` 与 `%`（自动回退 `/api/user/self`） | `{base}/v1/dashboard/billing/*` |
| **Custom AI** | 任意 HTTPS JSON 接口 | 按点号 JSON 路径（如 `data.balance`）提取数字或百分比。 | Bearer Token + 自定义 HTTPS URL |

> 详细技术限制与接口说明见 [`docs/QUOTA_API_MATRIX.md`](docs/QUOTA_API_MATRIX.md)。

---

## 系统架构

```mermaid
flowchart LR
  UI["React 19 + Glisse 液态玻璃\n(收缩胶囊 / 展开面板 / 懒加载设置窗)"]
  IPC["Tauri 2 IPC 命令与事件"]
  Poller["Tokio 并发轮询器\n(错峰抖动 + 自动重试 / 离线回退)"]
  Creds["Windows 凭据管理器\n(分片加密存储密钥)"]
  DB["SQLite (WAL)\n(账号配置 / 快照 / 历史 / 去重)"]
  Bridge["可选 Chromium Browser Bridge\n(Native Messaging: Gemini /u/N & Grok)"]
  APIs["官方平台接口 & agy CLI"]

  UI <--> IPC
  IPC <--> Poller
  Poller --> Creds
  Poller --> DB
  Poller --> APIs
  Bridge --> Poller
```

---

## 系统级集成

- **多屏边缘吸附与高 DPI**：支持 100%–250% DPI，吸附至上/下/左/右边缘，贴合左右边缘时自动变形为竖向极简胶囊并向屏内展开。
- **鼠标穿透与全屏自动隐藏**：托盘右键一键切换 `WS_EX_TRANSPARENT` 鼠标穿透；运行全屏游戏/视频/演示文稿时自动隐藏。
- **设置窗口按需懒加载**：仅在点击设置时于非 UI 主线程异步创建，空闲态节省约 **83 MB** WebView2 内存。
- **智能 Windows 通知**：支持低额度预警/危急阈值与重置恢复提醒，按重置窗口去重避免刷屏。
- **开机自启与离线缓存**：静默随系统启动；断网或受限流影响时回退显示最近一次 SQLite 快照。

---

## 实测性能（Windows 11 x64，150% DPI）

以下为 60 秒空闲基线实测数据（**v0.1.0 基线实测**，收缩胶囊态、设置窗关闭、32 逻辑核心），详见 [`docs/PERFORMANCE_REPORT.md`](docs/PERFORMANCE_REPORT.md)：

| 指标 | Rust 核心（`QuotaGlass.exe`） | 完整进程树（含 WebView2） |
|---|---:|---:|
| 空闲 CPU（60s 均值） | **0.068%** | **0.284%** |
| Private 内存 | **7.5 MB** | **189.8 MB** |
| Working Set 内存 | 35.4 MB | 446.7 MB |
| 冷启动至首窗可见 | **577 ms** | — |
| 安全扫描（`data.db` 凭证特征） | **0 命中** | — |

---

## 快速开始

### 安装使用（Windows 10 / 11 x64）
前往 [Releases](https://github.com/haoyuliu-hub/quotaglass/releases) 下载 `QuotaGlass_0.8.0_x64-setup.exe`（NSIS，推荐）或 `QuotaGlass_0.8.0_x64_en-US.msi`。

首次启动会自动**只读导入**本机 `~/.codex/auth.json`（如存在）到 Windows 凭据管理器，不会修改原文件；其余所有平台与多账号均可在 **设置 → 账号管理** 中自由添加。

### 从源码构建

前置依赖：Node.js 20+、Rust stable（`x86_64-pc-windows-gnu` 或 `msvc`）、WebView2 Runtime。

```powershell
npm.cmd install
npm.cmd run build
npm.cmd test

cd src-tauri
# 若使用 MinGW-w64 且项目路径含空格，请指定无空格的 CARGO_TARGET_DIR：
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
cargo test --lib
cargo run --bin probe-verify

cd ..
npx.cmd tauri build --bundles nsis,msi
```

---

## 安全与隐私

- 零遥测、零数据分析、零云端同步。
- 敏感凭证永不写入 SQLite、JSON、日志或 Browser Bridge 缓存。
- 只读导入绝不修改 `~/.codex/auth.json`、`~/.claude/.credentials.json` 等原始文件。
- 绝不扫描或窃取第三方 IDE 未文档化进程命令行或 CSRF Token。
- 漏洞反馈与参与规范请见 [SECURITY.md](SECURITY.md)、[CONTRIBUTING.md](CONTRIBUTING.md) 与 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。

---

## 文档导航

- [开源项目调研与选型报告](docs/OPEN_SOURCE_RESEARCH.md)
- [真实额度接口支持矩阵](docs/QUOTA_API_MATRIX.md)
- [安装与账号配置指南](docs/SETUP_GUIDE.md)
- [性能测试报告](docs/PERFORMANCE_REPORT.md)
- [已知问题与后续优化](docs/KNOWN_ISSUES.md)
- [更新日志](CHANGELOG.md) · [第三方许可](THIRD_PARTY_NOTICES.md)

## 致谢与许可证

以 [MIT License](LICENSE) 开源发布，完整上游版权声明保留于 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)：

- [`0kzh/glisse`](https://github.com/0kzh/glisse)（MIT）— Apple Liquid Glass React 组件库
- [`SeptYagu/codex-usage-overlay`](https://github.com/SeptYagu/codex-usage-overlay)（MIT）— Windows 多屏边缘吸附与 `agy` CLI 设计
- [`JoshuaWang2211/ai-quota-deck`](https://github.com/JoshuaWang2211/ai-quota-deck)（MIT）— OpenAI / Claude / Grok 客户端与 Browser Bridge 设计
- [`steipete/CodexBar`](https://github.com/steipete/CodexBar)（MIT）— Google Cloud Code / Antigravity / Copilot 协议设计
- [`akiiwa-games/usage-float`](https://github.com/akiiwa-games/usage-float)（MIT）— OAuth 刷新机制参考
