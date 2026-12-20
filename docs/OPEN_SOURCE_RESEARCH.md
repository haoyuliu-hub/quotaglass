# 开源项目调研与选型报告

> 调研日期：2026-12-20  
> 调研目标：筛选综合质量最高、许可证兼容且适合 Windows 11 的 AI 订阅额度监控开源项目与 Liquid Glass UI 组件库，并明确跨项目复用边界。

## 1. 候选额度监控仓库对比矩阵

| 仓库 | Star | 主语言 / 技术栈 | 许可证 | 最近推送 | 状态 | 额度采集机制 | 多账号 | Windows 兼容 | 代码复用策略 |
|---|---:|---|---|---|---|---|---|---|---|
| [`SeptYagu/codex-usage-overlay`](https://github.com/SeptYagu/codex-usage-overlay) | 2 | Rust / Tauri 2 + React + TS | **MIT** | 2026-11-30 | 活跃 | Codex 直连/读取 + Antigravity 官方 `agy` CLI (`-p "/usage"`) | 有限（单主配置） | 原生 Windows 10/11（NSIS/MSI/便携） | **核心底座与窗口参考**（停靠几何、`agy` 子进程参数、窗口时长去重） |
| [`JoshuaWang2211/ai-quota-deck`](https://github.com/JoshuaWang2211/ai-quota-deck) | 17 | Rust / Tauri 2 + React + TS | **MIT** | 2026-09-17 | 活跃 | OpenAI `wham/usage` + Chromium Browser Bridge (`jSf9Qc`) + Antigravity 本地语言服务器 | 网页桥接含 `uN` 槽位 | 原生 Windows 10/11 | **核心复用**（`wham/usage` 直连客户端、Browser Bridge 扩展扩展至多槽位隔离与 Grok 桥接） |
| [`steipete/CodexBar`](https://github.com/steipete/CodexBar) | 23,848 | Swift | **MIT** | 2026-12-14 | 极活跃 | 100+ Provider：Cloud Code `loadCodeAssist` + `retrieveUserQuota`、`agy usage --json`、Codex、Claude 等 | 支持 | macOS 为主（协议跨平台） | **协议移植（Swift → Rust）**（Cloud Code Assist、Antigravity bucket 归一化、项目发现） |
| [`akiiwa-games/usage-float`](https://github.com/akiiwa-games/usage-float) | 2 | Python | **MIT** | 2026-12-11 | 活跃 | Codex `wham/usage` + `auth.openai.com/oauth/token`、官方 `agy` CLI | 支持多 `CODEX_HOME` | Windows 桌面 HUD | **常量与方案参考**（`CODEX_CLIENT_ID`、多目录隔离设计） |
| [`AxelDreemurr/WinAIUsage`](https://github.com/AxelDreemurr/WinAIUsage) | 4 | Rust / Tauri 2 + React | **MIT** | 2026-11-27 | 活跃 | Codex + Claude + Antigravity | 单账号 | 原生 Windows | **设计参考**（轻量托盘思路、80%/99% 阈值通知策略） |
| [`MDoots/AIQuotaBar`](https://github.com/MDoots/AIQuotaBar) | 2 | C# (.NET / WPF) | **MIT** | 2026-12-14 | 活跃 | 本地 CLI 适配器 | 单/多 Provider | 原生 Windows 11 | 备选评估（UI 动效与 Liquid Glass 表现力不如 Tauri 2 + React + Motion） |
| [`hfatih/ai-usage-hub`](https://github.com/hfatih/ai-usage-hub) | 3 | Rust / Tauri 2 + React | **GPL-3.0** | 2026-12-13 | 活跃 | Antigravity 多账号池 + 本地代理 + Codex | 支持 | Windows | **未复用代码**（GPL-3.0 强传染性与本项目 MIT 不兼容） |
| [`jlcodes99/cockpit-tools`](https://github.com/jlcodes99/cockpit-tools) | 22,123 | Rust / Tauri | **无许可证 (All Rights Reserved)** | 2026-12-19 | 极活跃 | 多 IDE 账号切换与配额监控 | 强 | 跨平台 | **严格排除**（无开源许可证，禁止复用任何源码） |
| [`rozsazoltan/quota-usage-monitor`](https://github.com/rozsazoltan/quota-usage-monitor) | 3 | Rust (Taskbar Widget + WinUI) | **AGPL-3.0** | 2026-11-15 | 活跃 | 多 Provider 托盘/任务栏组件 | 有限 | Windows | **未复用代码**（AGPL-3.0 与 MIT 不兼容） |

## 2. Liquid Glass UI 库选型（来自用户 GitHub 标星仓库）

| 仓库 | Star | 许可证 | 渲染方式 | 选型结论 |
|---|---:|---|---|---|
| [`0kzh/glisse`](https://github.com/0kzh/glisse) | 2,580 | **MIT** | CSS + 光学 Fresnel 边缘（按需增强 WebGL） | **已选用（npm `glisse@1.0.2`）**：提供 `<Glass>`、`Button`、`Switch`、`Slider`、`SegmentedControl`，体积轻、与 React 19 + Tailwind + Motion 无缝集成 |
| `bilalgursen/liquid-glass` | — | MIT | WebGL2 | 未选用（常驻 WebGL2 上下文在轻量悬浮窗中开销偏高） |
| `AndrewPrifer/liquid-dom` | — | MIT | WebGPU | 未选用（依赖 WebGPU 兼容性，不如 `glisse` 稳健） |
| `rdev/liquid-glass-react` | — | MIT | SVG/CSS 滤镜 | 备选（控件体系完整度低于 `glisse`） |
| `alexburlis/glassyui` | — | MIT | CSS | 备选（未选用） |

## 3. QuotaGlass v0.2.0 架构结论

综合**许可证合规性、Windows 11 原生悬浮体验、无限多账号与多平台可扩展性、2026-12 真实额度池准确性及 Liquid Glass 视觉水准**，本项目采用：

- **技术架构底座**：`Tauri 2 + Rust + React 19 + TypeScript + Motion + 0kzh/glisse + SQLite (rusqlite) + Windows Credential Manager (keyring)`。
- **9 类 Provider 模块化架构**：`OpenAI`（统一 ChatGPT & Codex 池）、`Google`（Antigravity 共享开发池 + 独立 Gemini App/Web 桥接 + 可选 Legacy Gemini CLI）、`Anthropic Claude`、`xAI Grok`、`GitHub Copilot`、`DeepSeek`、`OpenRouter`、`Moonshot/Kimi` 与 `Custom AI`。
- **模块来源**：以 `SeptYagu/codex-usage-overlay` (MIT) 的停靠与 `agy` 调度设计为骨架，整合 `JoshuaWang2211/ai-quota-deck` (MIT) 的 OpenAI 直连与 Browser Bridge（扩展为 Gemini/Grok 多槽位隔离），移植 `steipete/CodexBar` (MIT) 的 Google Cloud Code Assist / Antigravity 配额协议，并接入用户标星的 `0kzh/glisse` (MIT) 光学液态玻璃组件库。

## 4. 安全边界与合规原则

- 严禁扫描或读取第三方桌面应用的未文档化进程命令行（例如 `--csrf_token` 参数）或非公开内存状态。
- 严禁从 GPL-3.0、AGPL-3.0 或无许可证仓库拷贝任何源代码。
- 所有 MIT 复用项目的完整版权声明与许可证文本均保留在根目录 [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)。
