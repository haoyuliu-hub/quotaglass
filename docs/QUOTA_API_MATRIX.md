# 真实额度接口支持矩阵（2026-12 更新版）

本文档如实记录 **QuotaGlass v0.2.0** 内置全部 9 类 AI 平台的数据来源、共享/独立额度池关系、认证方式与技术限制。

| 平台 | 额度池 / 服务 | 2026-12 真实共享与独立关系 | 实时接口 / 机制 | 是否需原应用常驻 | 展示方式 |
|---|---|---|---|---|---|
| **OpenAI** | **ChatGPT & Codex（统一额度池）** | **已合并为单一池**：2026-12 起 ChatGPT 高级推理 / Work 与 Codex 共用同一组 5h/7d 令牌额度窗口（基础 Instant 回复不计入）；旧版独立网页计数已移除。 | `GET https://chatgpt.com/backend-api/wham/usage` + `POST https://auth.openai.com/oauth/token` 自动续期 | 否 | 剩余 `%` + 倒计时 + 可选重置卡/Credits |
| **Google** | **Antigravity（开发池）** | **IDE 与 `agy` CLI 共享同一开发池**（内部 Gemini 模型按 API 权重合并为单一池，Claude/GPT 等第三方模型为独立池）；与 Gemini App 网页/移动端**完全独立**。 | Cloud Code OAuth `fetchAvailableModels` 或官方 `agy usage --json` | 否（需登录 OAuth 或 `agy`） | 剩余 `%` + 倒计时 + 可展开各模型独立额度 |
| **Google** | **Gemini App / 网页端（消费端）** | **独立于 Antigravity**；耗尽 Antigravity 不会锁定 Gemini App/网页端，反之亦然。按 `/u/0`、`/u/1`、`/u/2`... 槽位隔离。 | 可选 Chromium Browser Bridge (`jSf9Qc`，仅传比例与时间戳) | 需要浏览器保持对应 `/u/N` 标签页打开（离线回退缓存） | 5h + 7d 剩余 `%` + 倒计时（未配置时诚实显示「暂不可获取」） |
| **Google** | **Legacy Gemini CLI（可选）** | 个人版已于 2026 年中退役并由 Antigravity 接替；默认关闭，仅企业版 / Workspace 账号按需开启。 | `POST https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota` | 否 | 按模型池剩余 `%` |
| **Anthropic** | **Claude & Claude Code（统一额度池）** | Pro / Max 订阅与 Claude Code CLI 共享 5h 会话与 7d 周度窗口（含 Opus/Sonnet 细分桶）。 | `GET https://api.anthropic.com/api/oauth/usage` + `POST https://platform.claude.com/v1/oauth/token` | 否 | 剩余 `%` + 倒计时 |
| **xAI** | **SuperGrok / Grok Build** | 支持直连 CLI billing credits 或可选 Browser Bridge 读取 `grok.com`。 | `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits` 或 Browser Bridge (`GetGrokCreditsConfig` / `/rest/rate-limits`) | 直连否；网页桥接需开 `grok.com` | 剩余 `%` + 倒计时 |
| **GitHub** | **GitHub Copilot** | 高级请求、Chat、补全按月度周期独立统计（无上限项自动忽略）。 | `GET https://api.github.com/copilot_internal/user` | 否 | 剩余 `%` + 重置日期 |
| **DeepSeek** | **DeepSeek API 余额** | 按量计费余额账户（不虚构 `%`）。 | `GET https://api.deepseek.com/user/balance` | 否 | 精确金额（如 `¥42.50`） |
| **OpenRouter** | **OpenRouter Credits** | 总额与已用额可精确计算真实剩余金额与百分比。 | `GET https://openrouter.ai/api/v1/credits` | 否 | `$金额` + 剩余 `%` |
| **Moonshot** | **Kimi 开放平台余额** | 支持 `.cn`（CNY）与 `.ai`（USD）区域切换（不虚构 `%`）。 | `GET https://api.moonshot.{cn\|ai}/v1/users/me/balance` | 否 | 精确金额（`¥` / `$`） |
| **自定义 AI** | **任意 HTTPS JSON 接口** | 支持任意兼容 Bearer Auth 的余额/额度 JSON 接口，通过点号路径提取数值。 | 用户自定义 `https://...` + JSON 路径（如 `data.balance`）+ 单位（`USD` / `CNY` / `%`） | 否 | 数值金额或 `%` |

## 账号数量与多开隔离

- 所有平台均**不设数量限制**（1 个、4 个、10 个或 50+ 个账号均可同时管理）。
- 凭证隔离保存在 Windows 凭据管理器中（按 `{provider}:{account_id}` 独立分片存储）。
