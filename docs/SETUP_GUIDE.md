# 安装与账号配置指南（QuotaGlass v0.4.0）

## 1. 安装

- **推荐（NSIS 安装器）**：运行 `QuotaGlass_0.4.0_x64-setup.exe`（默认安装至当前用户，无需管理员权限）。
- **MSI 安装器**：运行 `QuotaGlass_0.4.0_x64_en-US.msi`（已内置 `WebView2Loader.dll`、`ai-quota-island-bridge-host.exe` 与 `browser-bridge/`）。

> **v0.4.0 自动发现**：首次启动会自动只读扫描本机 Codex、Claude Code、Gemini OAuth、Grok、GitHub Copilot、`gh` 以及 13 个常见 AI 环境变量，并自动注册 Browser Bridge 本地通信主机。你也可以随时在设置页点击 **「扫描本机」**。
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

### 3.1 OAuth / 本地 `agy` CLI 配置

- **导入凭证**：在账号卡片中点击 **「导入 oauth_creds.json」**。
- **浏览器 PKCE 授权**：若本机已安装官方 `@google/gemini-cli`，程序会自动发现 OAuth Client；否则在设置页底部填入你的 Google Cloud Desktop OAuth Client ID 与 Secret（存入 Windows 凭据管理器）后再执行授权。
- **本地 `agy` CLI 模式**：下拉切换至 **「仅本地 agy CLI」**，先在终端运行 `agy` 登录。

### 3.2 Gemini / Grok 网页端 Browser Bridge

1. 在设置页切换至 **Browser Bridge**。
2. 点击 **「一键注册 Native Messaging 主机」**（仅写入 `HKCU`，无需管理员权限）。
3. 点击 **「打开扩展 / 缓存文件夹」**，在 Chrome / Edge 打开 `chrome://extensions` 或 `edge://extensions` 开启开发者模式 → **加载已解压的扩展程序**，选择 `browser-bridge`（或 `%LOCALAPPDATA%\AIQuotaIsland\bridge\extension`）。
4. 点击工具栏扩展图标一次以授予 `nativeMessaging` 权限。
5. 打开 `https://gemini.google.com/u/0`、`/u/1`、`/u/2` 或对应 Grok 页面，扩展仅将数字额度推送至各自独立缓存文件（`gemini_u{slot}.json` / `grok_u{slot}.json`，不含 Cookie 或 Token）。

> **说明**：`browser-bridge/manifest.json` 已锁定扩展 ID `bedomcgdflemoikefopdhhggdkjcebbj`，与原版 `ai-quota-deck` 扩展互不冲突。

## 4. 配置其他 AI 平台（共支持 19 类协议）

点击悬浮岛右上角 **`+`** 或打开 **账号与设置 → 添加账号**，可通过顶部分类选项卡（`订阅与编码` / `国产平台` / `海外账单` / `聚合与通用`）或关键词搜索快速添加任意数量账号：

| 平台 | 认证 / 配置方式 | 数据说明 |
|---|---|---|
| **Anthropic Claude** | 一键导入 `~/.claude/.credentials.json`（需含 `claudeAiOauth`） | 读取官方 `/api/oauth/usage` |
| **Cursor** | 个人模式粘贴 `WorkosCursorSessionToken` Cookie；团队模式切至 `Team Admin` 填 API Key | 个人套餐 `%` + Auto/API 细分；团队返回消费（选填月预算 USD） |
| **xAI Grok** | 导入本地凭证 / API Key，或启用 Browser Bridge | 查询 `cli-chat-proxy.grok.com` 计费余额，或桥接网页端 `grok_u{slot}.json` |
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
- **展开/收起**：默认鼠标悬停展开，可在设置页改为「仅点击展开」。
- **视觉调节**：支持浅色 / 深色 / 跟随系统主题、光学折射边缘开关及默认紧凑视图。
- **鼠标穿透与全屏隐藏**：可在系统托盘右键菜单随时切换 **「鼠标穿透模式」** 与 **「全屏自动隐藏」**。
