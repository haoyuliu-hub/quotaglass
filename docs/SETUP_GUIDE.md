# 安装与账号配置指南（QuotaGlass v0.2.0）

## 1. 安装

- **推荐（NSIS 安装器）**：运行 `QuotaGlass_0.2.0_x64-setup.exe`（默认安装至当前用户，无需管理员权限）。
- **MSI 安装器**：运行 `QuotaGlass_0.2.0_x64_en-US.msi`（已内置 `WebView2Loader.dll`、`ai-quota-island-bridge-host.exe` 与 `browser-bridge/`）。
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

## 4. 配置其他 AI 平台（共支持 9 类 Provider）

点击悬浮岛右上角 **`+`** 或打开 **账号与设置 → 添加账号**，选择对应平台即可添加无限账号：

| 平台 | 认证 / 配置方式 | 数据说明 |
|---|---|---|
| **Anthropic Claude** | 一键导入 `~/.claude/.credentials.json`（需含 `claudeAiOauth`） | 读取官方 `/api/oauth/usage` 与 `/api/oauth/profile` |
| **xAI Grok** | 导入本地凭证 / API Key，或启用 Browser Bridge | 查询 `cli-chat-proxy.grok.com` 计费余额，或桥接网页端 `grok_u{slot}.json` |
| **GitHub Copilot** | 填入 GitHub Token（存入 Windows 凭据管理器） | 读取 `api.github.com/copilot_internal/user`（`premium_interactions` / `chat` / `completions`） |
| **DeepSeek** | 填入 DeepSeek API Key | 读取 `/user/balance` 实时余额 |
| **OpenRouter** | 填入 OpenRouter API Key | 读取 `/api/v1/credits` 剩余额度 |
| **Moonshot / Kimi** | 选择区域（`.cn` / `.ai`）并填入 API Key | 读取 `/v1/users/me/balance` 余额 |
| **Custom AI（自定义）** | 填写 HTTPS 端点、JSON 路径（点号语法）、单位与 Bearer Token | 通用 HTTPS JSON 余额/百分比提取器 |

> 所有余额型接口均如实展示货币金额（如 `$12.50` / `¥48.00`），不会伪造百分比。

## 5. 悬浮岛交互与系统托盘

- **筛选与搜索**：展开面板顶部自动按已添加的平台生成筛选标签；账号达到 5 个及以上时自动显示搜索栏，并支持紧凑/详情视图切换。
- **拖动与吸附**：按住胶囊或展开面板顶部空白处拖动；靠近屏幕左/右/上/下边缘自动吸附，左右侧收起为竖向极简胶囊。
- **展开/收起**：默认鼠标悬停展开，可在设置页改为「仅点击展开」。
- **视觉调节**：支持浅色 / 深色 / 跟随系统主题、光学折射边缘开关及默认紧凑视图。
- **鼠标穿透与全屏隐藏**：可在系统托盘右键菜单随时切换 **「鼠标穿透模式」** 与 **「全屏自动隐藏」**。
