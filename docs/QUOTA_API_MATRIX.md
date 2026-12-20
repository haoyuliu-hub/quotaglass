# 真实额度接口支持矩阵（2026-12 更新版）

本文档如实记录 **QuotaGlass v0.6.0** 内置全部 **24 类 AI 协议**的数据来源、共享/独立额度池关系、认证方式与技术限制。对于没有公开普通 Key 余额查询接口的平台（如 Groq、阿里云百炼 DashScope、火山方舟），本文档如实注明限制，绝不虚构数据或抓取未文档化进程内存。

| 分类 | 平台 | 额度池 / 服务 | 实时接口 / 机制 | 认证方式 | 展示方式 |
|---|---|---|---|---|---|
| 订阅与编码 | **OpenAI** | ChatGPT & Codex（统一池） | `GET https://chatgpt.com/backend-api/wham/usage` + OAuth 续期 | `~/.codex/auth.json` | 剩余 `%` + 倒计时 + Credits |
| 订阅与编码 | **Google** | Antigravity（IDE & `agy` CLI）+ Gemini App 网页端（独立） | Cloud Code OAuth / `agy usage --json` + Browser Bridge (`jSf9Qc`) | OAuth / `agy` / 浏览器桥接 | 剩余 `%` + 分模型抽屉 |
| 订阅与编码 | **Claude** | Claude Pro / Max & Claude Code | `GET https://api.anthropic.com/api/oauth/usage` | `~/.claude/.credentials.json` | 5h / 7d `%` + 倒计时 |
| 订阅与编码 | **Cursor** | 个人套餐 / Team 账单 | `GET https://cursor.com/api/usage-summary`（个人） / `POST https://api.cursor.com/teams/spend`（团队） | `WorkosCursorSessionToken` / Team Admin Key | 套餐 `%` + Auto/API 细分（团队支持可选月预算 `%`） |
| 订阅与编码 | **Grok** | SuperGrok / Grok Build / Grok Bot | `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits` + `grok usage --json` + Browser Bridge | Token / CLI / `grok.com` 桥接 | 剩余 `%` + 倒计时 |
| 订阅与编码 | **Meta Muse Code** | Muse Code 订阅（5h / 周度） | `muse usage --json` + `POST https://api.meta.ai/muse-code/key` | `~/.config/muse/auth.json` / `dca:` Token / CLI | 剩余 `%` + 倒计时 |
| 订阅与编码 | **Cue / Manus** | 总积分 / 每日刷新积分 | `POST https://api.manus.im/user.v1.UserService/GetAvailableCredits` | `session_id` Cookie | 积分余额 + 刷新 `%` |
| 订阅与编码 | **GitHub Copilot** | Premium / Chat / Completions | `GET https://api.github.com/copilot_internal/user` | GitHub Token | 月度剩余 `%` |
| 国产平台 | **智谱 GLM / Z.ai** | GLM Coding Plan（`.cn` / `z.ai`） | `GET https://{open.bigmodel.cn\|api.z.ai}/api/monitor/usage/quota/limit` | API Key | 5h / 周 / MCP 调用 `%` + 倒计时 |
| 国产平台 | **MiniMax** | MiniMax / 海螺 Coding Plan | `GET https://{api.minimaxi.com\|api.minimax.io}/v1/api/openplatform/coding_plan/remains` | Coding Plan Key | 5h / 周度 `%` + 倒计时 |
| 国产平台 | **DeepSeek** | DeepSeek API 余额 | `GET https://api.deepseek.com/user/balance` | API Key | 精确金额（`¥` / `$`，不虚构 `%`） |
| 国产平台 | **Moonshot / Kimi** | 开放平台余额 & Kimi Code 订阅 | `GET api.moonshot.{cn\|ai}/v1/users/me/balance` 或 `GET api.kimi.com/coding/v1/usages` | API Key / Kimi Code Key | 余额或 5m/5h/周度 `%` |
| 国产平台 | **硅基流动 SiliconFlow** | 账户总余额（含充值与赠金） | `GET https://api.siliconflow.{cn\|com}/v1/user/info` | API Key | 总金额（`¥` / `$`）+ 充值/赠金明细 |
| 海外账单 | **OpenAI API (Org)** | Organization Costs | `GET https://api.openai.com/v1/organization/costs` | Admin Key (`sk-admin-...`) | 本月已用 `$`（填月预算后显示 `%`） |
| 海外账单 | **Anthropic API (Admin)** | Admin Cost Report | `GET https://api.anthropic.com/v1/organizations/cost_report` | Admin Key (`sk-ant-admin-...`) | 本月已用 `$`（填月预算后显示 `%`） |
| 海外账单 | **Mistral AI (Admin)** | Enterprise Admin Usage | `GET https://api.mistral.ai/v1/admin/usage` | Admin API Key (`x-api-key`) | 本月已用 `$`（填月预算后显示 `%`） |
| 海外账单 | **Perplexity API** | Org Analytics Credit Usage | `GET https://api.perplexity.ai/v1/analytics/computer/usage` | Org Analytics Key | 本月已用 `$`（填月预算后显示 `%`） |
| 海外账单 | **Together AI** | Billing Usage | `GET https://api.together.ai/v1/billing/usage` | Org Billing Key | 本月已用 `$`（填月预算后显示 `%`） |
| 海外账单 | **xAI API Console** | Team Prepaid Balance（独立于 SuperGrok） | `GET https://management-api.x.ai/v1/billing/teams/{team_id}/prepaid/balance` | Team ID + Management API Key | 预付余额 `$`（自动反转负美分账本） |
| 海外账单 | **ElevenLabs** | 字符配额与重置日期 | `GET https://api.elevenlabs.io/v1/user/subscription` | `xi-api-key` | 剩余 `%` + 剩余字数 + 倒计时 |
| 聚合与通用 | **OpenRouter** | Credits 余额与总额 | `GET https://openrouter.ai/api/v1/credits` | API Key | 真实 `$` + 剩余 `%` |
| 聚合与通用 | **Poe** | 计算点数余额 | `GET https://api.poe.com/usage/current_balance` | `POE_API_KEY` | 精确 `pts` |
| 聚合与通用 | **One-API / New-API 网关** | 兼容 OpenAI Billing 与 `/api/user/self`（VoAPI / AIHubMix / LiteLLM 等） | `GET {base}/v1/dashboard/billing/{subscription,usage}` 回退 `GET {base}/api/user/self` | Base URL + Key（可选 `New-Api-User`） | 剩余 `$` + 剩余 `%` |
| 聚合与通用 | **自定义 AI** | 任意 HTTPS JSON 余额 / 百分比接口 | 用户自定义 `https://...` + 点号 JSON 路径 | Bearer Token | 金额或 `%` |

## 暂不提供直连余额接口的平台（诚实说明）

以下平台截至 2026-12 **不向普通推理 API Key 开放公开 REST 余额查询端点**：

- **GroqCloud**：仅在推理响应头提供瞬时限流（`x-ratelimit-remaining-*`），无财务余额接口。
- **阿里云百炼 DashScope (Qwen)** / **火山方舟 Volcengine Ark (豆包)**：仅提供带 V4 签名的云控制面 OpenAPI（需主账号 AK/SK），不支持推理 Key 查余额。
- **xAI 普通推理 Key**：标准推理 Key 无法查询余额；管理账单请选用 **xAI API**（需 `XAI_MANAGEMENT_API_KEY` + Team ID），消费级订阅请选用 **Grok**。

如你自建了上述平台的代理网关（如 New-API / LiteLLM），可通过 **One-API 网关** 或 **自定义 AI** 接入。

## 账号数量与安全隔离

- 所有平台均**不设数量限制**（1 个、4 个、10 个或 50+ 个账号均可同时管理）。
- 凭证隔离保存在 Windows 凭据管理器中（按 `{provider}:{account_id}` 分片存储），绝不写入 SQLite 或日志文件。
