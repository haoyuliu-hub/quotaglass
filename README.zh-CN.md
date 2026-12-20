<div align="center">

# QuotaGlass

**面向 Windows 11 的液态玻璃动态岛（Liquid Glass Dynamic Island）多 AI 订阅与 API 额度监控组件。**

基于 **Tauri 2 + Rust + React 19 + Motion + [Glisse](https://github.com/0kzh/glisse)**（iOS 26 / macOS Tahoe 光学液态玻璃）构建。

[English](README.md) · [简体中文](README.zh-CN.md)

</div>

---

## 实机预览

| 深色收缩胶囊 | 深色展开面板 | 浅色展开面板 |
| :---: | :---: | :---: |
| ![Collapsed Pill](docs/screenshots/collapsed-dark.png) | ![Expanded Dark](docs/screenshots/expanded-dark.png) | ![Expanded Light](docs/screenshots/expanded-light.png) |

| Glisse 液态玻璃多账号管理中心（不限账号数量） |
| :---: |
| ![Settings Studio](docs/screenshots/settings-accounts.png) |

---

## 核心特性

- **不设账号数量上限**：无论是 1 个、4 个还是 10+ 个账号均可同时在线管理；收缩胶囊智能优先显示最低剩余额度账号并附带 `+N` 溢出角标，展开面板提供平台筛选、搜索框（5+ 账号自动显现）与紧凑/详情密度切换。
- **内置 9 类 AI 平台适配器**：OpenAI、Google（Gemini / Antigravity）、Anthropic Claude、xAI Grok、GitHub Copilot、DeepSeek、OpenRouter、Moonshot / Kimi 以及 **自定义 HTTPS JSON 接口**。
- **真实 2026-12 额度池模型**：
  - **OpenAI**：已合并为单一 `ChatGPT & Codex（统一额度池）`（5h / 7d 共享窗口，基础 Instant 对话不计入），移除过时的网页端独立计数卡片。
  - **Google**：明确区分 **Antigravity（IDE & `agy` CLI 共享开发池）** 与 **Gemini App / 网页端（独立消费端额度）**；2026 年中已对个人版退役的旧版 *Gemini CLI* 默认关闭（企业版 / Workspace 可按账号手动开启）。
- **Glisse 光学液态玻璃 UI**：引入用户 Star 的 [`0kzh/glisse`](https://github.com/0kzh/glisse)（MIT），支持 `squircle` 超椭圆圆角、可开关实时光学折射、深色/浅色/跟随系统主题与无弹跳弹簧动画。
- **安全零明文存储**：所有 OAuth Token 与 API Key 均按分片写入 **Windows 凭据管理器**（突破 2,560 字节单条目限制），SQLite 数据库零敏感凭证。
- **系统级体验**：边缘吸附（多屏高 DPI 自适应）、全局置顶、鼠标穿透、全屏游戏/演示自动隐藏、低额度与重置通知、开机自启、离线缓存。

## 文档导航

- [开源项目调研与选型报告](docs/OPEN_SOURCE_RESEARCH.md)
- [真实额度接口支持矩阵](docs/QUOTA_API_MATRIX.md)
- [安装与账号配置指南](docs/SETUP_GUIDE.md)
- [性能测试报告](docs/PERFORMANCE_REPORT.md)
- [已知问题与后续优化](docs/KNOWN_ISSUES.md)
- [更新日志](CHANGELOG.md) · [安全策略](SECURITY.md) · [贡献指南](CONTRIBUTING.md) · [第三方许可](THIRD_PARTY_NOTICES.md)

## 开源许可

[MIT License](LICENSE)
