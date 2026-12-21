# 安装与账号配置指南（QuotaGlass v0.9.1）

> 想了解全部界面元素、快捷键、并发/风险引擎原理、SQLite 6 表结构与 38 个 IPC 命令，请查阅 **[页面使用说明与超详细技术架构文档](USER_AND_TECHNICAL_GUIDE.md)**。

## 1. 安装

- **推荐（NSIS 安装器）**：运行 `QuotaGlass_0.9.1_x64-setup.exe`（默认安装至当前用户，无需管理员权限）。
- **MSI 安装器**：运行 `QuotaGlass_0.9.1_x64_en-US.msi`（已内置 `WebView2Loader.dll`、`ai-quota-island-bridge-host.exe` 与 `browser-bridge/`）。

> **零预置默认账号 & 自然命名**：全新安装不会预置任何演示账号，而是只读扫描本机已登录凭证（Codex、Claude Code、Gemini OAuth、Antigravity `agy`、Grok、Muse、GitHub Copilot、`gh` 以及 19 个常见 AI 环境变量）。命名规则统一为：首个账号无编号（如 `ChatGPT`、`Gemini`、`Claude`、`Muse`），第 2 个起自动追加阿拉伯数字（如 `Gemini 2`、`Gemini 3`、`Gemini 10`）。
- **系统要求**：Windows 10 / 11 x64（Windows 11 预装 WebView2 Runtime）。

启动后，屏幕顶部会出现采用 `0kzh/glisse` 液态玻璃材质的悬浮胶囊，系统托盘同步显示当前最低额度状态环。所有账号均不设数量上限，可自由添加 1 个、4 个、10 个或更多账号。

> 本地 SQLite 目录沿用 `%LOCALAPPDATA%\AIQuotaIsland\` 以平滑兼容 v0.1.0 已有配置，但所有 OAuth Token 与 API Key 均分片加密存储于 Windows 凭据管理器（服务名 `AIQuotaIsland`），不会写入数据库或配置文件。

## 2. 配置 OpenAI（ChatGPT & Codex 统一额度池）

2026-12 起 OpenAI 将 ChatGPT 高级推理 / Work 与 Codex 合并为单一共享额度池（基础 Instant 对话不计入）。

1. 确保本机已在 Codex Desktop / CLI 中登录（存在 `%USERPROFILE%\.codex\auth.json`）。
2. 首次启动会自动只读导入默认账号 `openai-1`；多账号场景可在设置窗右上角 **「添加账号」** 选择 **OpenAI** 创建任意数量槽位，然后点击 **「从本机 Codex 导入」**。
3. 凭证写入 Windows 凭据管理器，绝不修改原文件。

## 3. 配置 Google（Gemini / Antigravity）

可添加任意数量的 Google 账号（默认预置 3 个独立槽位：`/u/0`、`/u/1`、`/u/2`）。 QuotaGlass 严格区分共享与独立额度池：

- **Antigravity（IDE & `agy` CLI 共享开发池）**：支持 Google OAuth / `oauth_creds.json` 导入，或切换为本地 `agy` CLI 模式。
- **Gemini App / 网页端（独立消费端额度）**：通过可选 Browser Bridge 扩展按 `/u/{slot}` 读取独立额度，不与开发池混淆。
- **Legacy Gemini CLI（可选）**：2026 年中面向个人消费级账号已下线，默认关闭；仅 Enterprise / Workspace 账号可在设置窗中按账号手动开启。

### 3.1 多账号 Antigravity / OAuth 配置

- **单机 `agy` 自动邮箱归属**：QuotaGlass 读取 `%APPDATA%\Antigravity\app_storage.json` 中的当前登录邮箱，仅将实时读数写入匹配的 Google 账号，并在你切换邮箱后保留上一个账号的历史缓存。
- **并发多账号独立登录（推荐 2 个及以上账号）**：在 Google 账号卡片中点击 **「导入 Google client_secret.json」**（从 Google Cloud Console 下载 Desktop OAuth 客户端 JSON，只需导入一次），即可为 `Gemini`、`Gemini 2`、`Gemini 3`……并发点击 **「浏览器登录此 Google 账号」**，独立保存至 Windows 凭据管理器。
- **直接导入凭证**：也可在任意 Google 账号卡片中点击 **「导入 oauth_creds.json」**。

### 3.2 Gemini / Grok 网页端 Browser Bridge（3 步拖入）

1. 在设置页 **「网页桥接」** 或任意 Google 账号卡片中点击 **「复制 chrome://extensions」**，粘贴到 Chrome / Edge 地址栏并回车，打开右上角 **「开发者模式」**。
2. 点击 **「安装网页桥接扩展」**（或 **「1. 打开扩展文件夹」**），资源管理器会自动弹出并高亮选中 `extension` 文件夹（路径也已自动复制）。直接将该文件夹拖入浏览器扩展管理页即可（或点「加载已解压的扩展程序」后 `Ctrl+V`）。
3. 扩展加载后会立即与本地通信主机握手，状态自动变为绿色 **「扩展已连通 ✓」**。再点击 **「打开全部网页槽位」** 打开 `/u/0`、`/u/1`、`/u/2` 或 `grok.com`，自动采集邮箱与 5h / 7d 数字额度。

> **说明**：`browser-bridge/manifest.json` 已锁定扩展 ID `bedomcgdflemoikefopdhhggdkjcebbj`，与原版 `ai-quota-deck` 扩展互不冲突。

## 4. 配置其他 AI 平台（共支持 24 类协议）

点击悬浮岛右上角 **`+`** 或打开 **账号与设置 → 添加账号**，可通过顶部分类选项卡（`订阅与编码` / `国产平台` / `海外账单` / `聚合与通用`）或关键词搜索快速添加任意数量账号：

| 平台 | 认证 / 配置方式 | 数据说明 |
|---|---|---|
| **Anthropic Claude** | 一键导入 `~/.claude/.credentials.json`（需含 `claudeAiOauth`） | 读取官方 `/api/oauth/usage` |
| **Cursor** | 个人模式粘贴 `WorkosCursorSessionToken` Cookie；团队模式切至 `Team Admin` 填 API Key | 个人套餐 `%` + Auto/API 细分；团队返回消费（选填月预算 USD） |
| **xAI Grok** | 导入 `~/.grok/auth.json` / Token、`grok usage --json` CLI，或启用 Browser Bridge | 统一 SuperGrok / Grok Build / Grok Bot 周度池 |
| **Meta Muse Code** | 导入 `~/.config/muse/auth.json`、粘贴 `dca:` Token 或安装 `muse` CLI | 5h / 周度剩余窗口百分比 |
| **Cue / Manus** | 粘贴 `session_id` Cookie 或设置 `MANUS_SESSION_TOKEN` | 总积分、月度/周期积分与每日刷新进度 |
| **Poe** | 填入 `POE_API_KEY` | 当前计算点数余额（`pts`） |
| **xAI API Console** | 填写 Team ID + `XAI_MANAGEMENT_API_KEY` | API 预付余额（`$ USD`，独立于 SuperGrok） |
| **ElevenLabs** | 填入 `xi-api-key` | 本月语音字符剩余 `%` 与重置时间 |
| **GitHub Copilot** | 填入 GitHub Token（存入 Windows 凭据管理器） | 读取 `api.github.com/copilot_internal/user` |
| **智谱 GLM / Z.ai** | 选择节点（`.cn` / `Global`）并填入 API Key | 5h / 周 / MCP 工具调用额度百分比 |
| **MiniMax** | 选择节点（`.cn` / `Global`）并填入 Coding Plan API Key | 5h / 周度剩余窗口百分比 |
| **DeepSeek** | 填入 DeepSeek API Key | 读取 `/user/balance` 实时余额 |
| **Moonshot / Kimi** | 选择模式（`.cn` / `.ai` / `Kimi Code`）并填入 Key | 余额或 Kimi Code 5m/5h/周度窗口 |
| **硅基流动 SiliconFlow** | 选择节点（`.cn` / `Global`）并填入 API Key | 总余额（含充值与赠金明细） |
| **OpenAI / Anthropic / Mistral / Perplexity / Together Org APIs** | 填入对应 Admin / Org Key（选填月预算 USD） | 官方消费账单；填月预算后计算真实剩余 `%` |
| **OpenRouter** | 填入 OpenRouter API Key | 读取 `/api/v1/credits` 剩余额度 |
| **One-API / New-API 网关** | 填写 Base URL（支持预设按钮）+ 可选 `New-Api-User` ID + Token | 自动适配 `/v1/dashboard/billing/*` 与 `/api/user/self` |
| **Custom AI（自定义）** | 填写 HTTPS 端点、JSON 路径（点号语法）、单位与 Bearer Token | 通用 HTTPS JSON 余额/百分比提取器 |

> 所有余额型接口均如实展示货币金额（如 `$12.50` / `¥48.00`），不会伪造百分比。

## 5. 悬浮岛交互与系统托盘

- **筛选与搜索**：展开面板顶部自动按已添加的平台生成筛选标签；账号达到 5 个及以上时自动显示搜索栏，并支持紧凑/详情视图切换。
- **拖动与吸附**：按住胶囊或展开面板顶部空白处拖动；靠近屏幕左/右/上/下边缘自动吸附，左右侧收起为竖向极简胶囊。
- **默认展开/收起**：默认点击展开（`Click`），可在外观页切换为悬停 `300ms` 展开；面板内支持 `Ctrl+F` 搜索、`Esc` 收起与固定（Pin）。
- **自由配色与视觉调节**：支持 8 套预设色 + 自由取色器 / `#RRGGBB` 输入、3 档玻璃质感（液态流光 / 清透磨砂 / 极简纯净）、`45%–99%` 不透明度、光学折射边缘、隐私演示模式及默认紧凑视图。
- **鼠标穿透、找回窗口与全屏隐藏**：可在系统托盘右键菜单随时切换 **「鼠标穿透模式」**、**「找回悬浮窗（重置到主屏）」**、**「暂停自动采集」** 与 **「全屏应用自动隐藏」**。
