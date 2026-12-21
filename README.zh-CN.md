<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="84" height="84" alt="QuotaGlass" />

# QuotaGlass

**面向 Windows 与 macOS 的液态玻璃动态岛（Liquid Glass Dynamic Island）多 AI 订阅与 API 额度管理助手 — 支持自由配色、智能推荐、趋势预测与一键脱敏诊断。**

基于 **Tauri 2**、**Rust**、**React 19**、**Motion** 与 **[Glisse](https://github.com/0kzh/glisse)** 构建。

[![Latest Release](https://img.shields.io/github/v/release/haoyuliu-hub/quotaglass?style=flat-square&color=0a84ff)](https://github.com/haoyuliu-hub/quotaglass/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg?style=flat-square)](LICENSE)
[![CI](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml/badge.svg?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20%7C%20macOS%2012%2B-0078D6?style=flat-square)](https://github.com/haoyuliu-hub/quotaglass/releases/latest)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.85+-000000?style=flat-square&logo=rust)](https://www.rust-lang.org)

[English](README.md) · [简体中文](README.zh-CN.md) · [下载最新版](https://github.com/haoyuliu-hub/quotaglass/releases/latest) · [完整页面与技术文档](docs/USER_AND_TECHNICAL_GUIDE.md)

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

## 核心特性

- **动态配色工作室与液态玻璃材质** — 参考 FlClash 动态种子色与液态玻璃设计：内置 **8 套精选配色**（天青蓝、暮山紫、极光青、樱花粉、暖琥珀、翡翠绿、珊瑚橙、星岩灰）与 **自由取色器 / `#RRGGBB` 输入**（深/浅模式自动钳制对比度，配实时预览栏）。支持 **3 档玻璃质感**（液态流光 / 清透磨砂 / 极简纯净）、`45%–99%` 不透明度调节与光学折射边，并严格隔离绿/黄/红额度风险语义色。
- **智能 AI 资源管理助手** — 支持按 **30 / 60 / 90 分钟**连续任务推荐账号（订阅池与余额池分离、自动降权过重置点账号）、星标置顶、**24h 历史微图与诚实消耗预测**（仅在 ≥6 个连续样本且跨度 ≥25 分钟时输出估算），以及**一键诊断抽屉与严格脱敏复制**。
- **无限多账号与一键隔离 Google 登录** — 不设账号数量上限，采用自然命名（`ChatGPT`、`Gemini`、`Gemini 2`...）。Google 多账号直接点击 **`浏览器登录 Google 账号`** 即可并发隔离登录（**无需 `client_secret.json`**，基于 `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` 加密保存在 Windows 凭据管理器中，绝不覆盖主账号登录态）。
- **WatchOS 双环与统一风险判定** — 收缩胶囊（外圈短期 5h / 内圈周度）、展开面板、排序、系统托盘与通知共用同一套风险评估（`assess_account_risk` / `extractAccountRings`）：纳入第 3+ 个窗口（如 24h）、排除已过重置点旧数据、单独标记单模型耗尽（`scoped_model_exhausted`）。
- **内置 24 类 AI 协议 + 通用网关** — 覆盖订阅与编码（OpenAI、Google Gemini / Antigravity、Claude、Cursor、Grok Build/Bot、Meta Muse Code、Cue / Manus、GitHub Copilot）、国产平台（智谱 GLM / Z.ai、MiniMax、DeepSeek、Moonshot / Kimi & Kimi Code、硅基流动）、海外账单（OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs、xAI API Console、ElevenLabs）及 OpenRouter / Poe / One-API & New-API 网关 / 自定义 HTTPS JSON。
- **隐私优先与 Windows 原生体验** — 提供**隐私演示模式**（全链路隐藏邮箱、余额与标签）、**暂停自动采集**、**托盘找回悬浮窗**（适配多屏与 DPI 切换）、鼠标穿透（`WS_EX_TRANSPARENT`）、全屏自动隐藏、**应用内「使用说明」指南页**，零遥测、零明文凭证。

---

## 2026 年末真实额度池矩阵

| 平台 | 监控内容 | 共享与独立额度池真相 | 数据来源 |
|---|---|---|---|
| **OpenAI** | ChatGPT Plus / Pro / Team / Business & Codex | **单一统一额度池**（2026-12 合并后 ChatGPT 高级推理 / Work 与 Codex 共享 5h / 7d 额度，基础 Instant 对话不计入）。已移除过时的网页端独立聊天计数卡片。 | `GET chatgpt.com/backend-api/wham/usage` + OAuth 刷新 |
| **Google** | **Antigravity**（IDE & `agy` CLI）+ **Gemini App / 网页端** | **Antigravity**（IDE 与 `agy` CLI 共享开发池）与 **Gemini App / 网页端**（`/u/0`～`/u/15`）为**两个完全独立的池**。个人消费级旧版 *Gemini CLI* 已于 2026 年中下线，默认关闭（企业版 / Workspace 可按账号手动开启）。 | Cloud Code OAuth / 官方 `agy usage --json` + Browser Bridge（`jSf9Qc`） |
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

> 详细技术限制与接口说明见 [`docs/QUOTA_API_MATRIX.md`](docs/QUOTA_API_MATRIX.md) 与 [`docs/USER_AND_TECHNICAL_GUIDE.md`](docs/USER_AND_TECHNICAL_GUIDE.md)。

---

## 系统架构

```mermaid
flowchart LR
  subgraph UI["React 19 + Glisse + 动态配色引擎"]
    Pill["收缩胶囊"]
    Island["展开动态岛\n(推荐 / 趋势 / 诊断)"]
    Settings["懒加载设置工作室\n(账号 / 外观 / 使用说明)"]
  end

  IPC["Tauri 2 IPC (38 个命令与事件)"]
  Coord["RefreshCoordinator\n(Mutex + watch 单飞\n先平台后全局信号量 · 120ms 推送)"]
  Login["LoginOpCoordinator\n(未提交登录原子防护)"]
  Creds["Windows 凭据管理器\n(分片加密存储密钥)"]
  DB["SQLite (WAL)\n(6 张表 · 历史索引 · 去重)"]
  Bridge["可选 Chromium Browser Bridge\n(Native Messaging: Gemini /u/0-15 & Grok)"]
  APIs["24+ 官方接口 & 隔离 agy CLI"]

  UI <--> IPC
  IPC <--> Coord
  IPC <--> Login
  Coord --> Creds
  Coord --> DB
  Coord --> APIs
  Bridge --> Coord
```

---

## 实测性能（Windows 11 x64，150% DPI）

以下为 60 秒空闲基线实测数据（**v0.1.0 基线实测**，收缩胶囊态、设置窗关闭、32 逻辑核心），详见 [`docs/PERFORMANCE_REPORT.md`](docs/PERFORMANCE_REPORT.md)；v0.9.x 分支复测计划见 [`docs/KNOWN_ISSUES.md`](docs/KNOWN_ISSUES.md)：

| 指标 | Rust 核心（`QuotaGlass.exe`） | 完整进程树（含 WebView2） |
|---|---:|---:|
| 空闲 CPU（60s 均值） | **0.068%** | **0.284%** |
| Private 内存 | **7.5 MB** | **189.8 MB** |
| Working Set 内存 | 35.4 MB | 446.7 MB |
| 冷启动至首窗可见 | **577 ms** | — |
| 安全扫描（`data.db` 凭证特征） | **0 命中** | — |

---

## 快速开始

### 安装使用（Windows 10 / 11 x64 & macOS 12+）
前往 [Releases 最新版本](https://github.com/haoyuliu-hub/quotaglass/releases/latest) 下载对应安装包，并通过同页附带的 `SHA256SUMS.txt` 校验文件完整性：
- **Windows x64**：`QuotaGlass_*_x64-setup.exe`（NSIS，推荐，无需管理员权限）或 `QuotaGlass_*_x64_en-US.msi`。
- **macOS 12+（Apple Silicon & Intel）**：`QuotaGlass_*_aarch64.dmg` 或 `QuotaGlass_*_x64.dmg`（原生接入 macOS 钥匙串 Keychain、Finder 定位、`pbcopy` 与 `~/Library/Application Support/` 浏览器桥接；因未做公证签名，首次打开如遇 Gatekeeper 提示可执行 `xattr -cr /Applications/QuotaGlass.app`）。

首次启动会自动**只读发现**本机已有登录态并加密写入 Windows 凭据管理器 / macOS 钥匙串，绝不修改原文件；随后可在 **设置 → 账号** 添加更多平台，在 **设置 → 外观** 切换主题色与玻璃质感，并在 **设置 → 使用说明** 查看页面与快捷键速查。

### 从源码构建

前置依赖：Node.js 20+、Rust stable（`x86_64-pc-windows-gnu` 或 `msvc`）、WebView2 Runtime。

```powershell
npm.cmd ci
npm.cmd audit
npm.cmd test
npm.cmd run build

# 若使用 MinGW-w64 且项目路径含空格，请指定无空格的 CARGO_TARGET_DIR：
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
Push-Location src-tauri
cargo test --locked --lib
cargo test --locked --bin ai-quota-island-bridge-host
cargo check --locked --bins
Pop-Location

npx.cmd tauri build --bundles nsis,msi -c src-tauri/tauri.nobuild.conf.json
```

---

## 文档导航

- **[页面使用说明与超详细技术架构文档](docs/USER_AND_TECHNICAL_GUIDE.md)** — 全页面元素解剖、核心算法、并发防护、SQLite 6 表结构与 38 个 IPC 命令完整索引
- [安装与账号配置指南](docs/SETUP_GUIDE.md)
- [真实额度接口支持矩阵](docs/QUOTA_API_MATRIX.md)
- [已知问题与后续优化](docs/KNOWN_ISSUES.md)
- [性能测试报告](docs/PERFORMANCE_REPORT.md) · [开源项目调研与选型报告](docs/OPEN_SOURCE_RESEARCH.md)
- [更新日志](CHANGELOG.md) · [第三方许可](THIRD_PARTY_NOTICES.md)

---

## 安全与隐私

- 零遥测、零数据分析、零云端同步。
- 敏感凭证永不写入 SQLite、JSON、日志、脱敏诊断导出或 Browser Bridge 缓存。
- 只读导入绝不修改 `~/.codex/auth.json`、`~/.claude/.credentials.json` 或 `~/.grok/auth.json`。
- 绝不扫描或窃取第三方 IDE 未文档化进程命令行或 CSRF Token。
- 漏洞反馈与参与规范请见 [SECURITY.md](SECURITY.md)、[CONTRIBUTING.md](CONTRIBUTING.md) 与 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。

---

## 致谢与许可证

以 [MIT License](LICENSE) 开源发布，完整上游版权声明保留于 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)：

- [`0kzh/glisse`](https://github.com/0kzh/glisse)（MIT）— Apple Liquid Glass React 组件库
- [`chen08209/FlClash`](https://github.com/chen08209/FlClash) — 动态种子色与液态玻璃主题灵感
- [`SeptYagu/codex-usage-overlay`](https://github.com/SeptYagu/codex-usage-overlay)（MIT）— Windows 多屏边缘吸附与 `agy` CLI 设计
- [`JoshuaWang2211/ai-quota-deck`](https://github.com/JoshuaWang2211/ai-quota-deck)（MIT）— OpenAI / Claude / Grok 客户端与 Browser Bridge 设计
- [`steipete/CodexBar`](https://github.com/steipete/CodexBar)（MIT）— Google Cloud Code / Antigravity / Copilot 协议设计
- [`akiiwa-games/usage-float`](https://github.com/akiiwa-games/usage-float)（MIT）— OAuth 刷新机制参考
