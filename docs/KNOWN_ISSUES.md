# 已知问题与后续优化方向（QuotaGlass v0.9.1 说明）

## 1. 已知技术限制（诚实记录）

1. **OpenAI 额度池合并（2026-12）**：ChatGPT 高级推理 / Work 与 Codex 已合并为单一共享额度池（基础 Instant 对话不计入）。已移除过时的独立网页聊天卡片，仅展示 `ChatGPT & Codex（统一额度池）`。
2. **Google 额度池拆分与 Legacy Gemini CLI**：
   - `Antigravity` IDE 与 `agy` CLI 共享同一开发池；`Gemini App / 网页端` 为独立消费端额度。
   - 个人消费级 *Gemini CLI* 已于 2026 年中下线，默认关闭；仅 Enterprise / Workspace 账号可在设置中按账号手动开启。
   - 独立 Google 登录会在临时目录（`qg-agy-login-*` / `qg-agy-poll-*`）中暂存凭据，正常退出立即清理；若进程异常中止，残留超过 10 分钟的目录会在下次启动时自动清除。
3. **Browser Bridge 槽位范围与限制**：
   - **Gemini 网页端**：统一支持槽位 `/u/0` 至 `/u/15`（后端、数据库、原生消息主机与设置页范围一致）。扩展可附带页面展示邮箱用于本地身份核对，不会上传至外部服务器；若网页登录邮箱与当前账号不一致，系统会隔离该网页额度并提示核对槽位。
   - **Grok 网页端**：网页桥接当前仅支持单个浏览器会话（槽位 `0`）。如需监控多个 Grok 账号，请使用独立 API Token 或 `~/.grok/auth.json`。
   - 扩展（ID `bedomcgdflemoikefopdhhggdkjcebbj`）需保持对应标签页打开才能持续推送；缓存超过重置点后会标记「已过重置点 · 待刷新」。
4. **Windows WebView2 内存历史基线**：v0.1.0 历史实测 Rust 核心仅占用 **7.5 MB** Private 内存，设置窗口懒加载可节省约 83 MB，但 Windows WebView2（Chromium 多进程运行时）底噪约 182 MB Private，使整树 Private 内存约 **189.8 MB**（高于理想目标 100 MB）。**注意：上述内存数据为 v0.1.0 历史基线，尚未针对 v0.9.1 重新实机测量。**
5. **CSS `backdrop-filter` 跨桌面窗口限制**：在透明 WebView2 悬浮窗中，`backdrop-filter` 仅模糊 WebView2 内部像素，无法实时模糊其下方的其他 Windows 原生窗口。当前默认不透明度为 `0.985`（支持 `45%–99%` 自由调节），以避免桌面文字穿透并维持液态玻璃边缘质感。
6. **前端打包与设置页按需加载**：`SettingsWindow` 已改为 `React.lazy` 延迟加载，将设置页拆分至独立 JS chunk；入口 chunk 体积有所下降，但**冷启动耗时与首屏可读速度仍需在真实设备上进一步测量**。
7. **MinGW 构建路径含空格限制**：使用 `x86_64-pc-windows-gnu`（WinLibs GCC + `windres`）编译时，若 `CARGO_TARGET_DIR` 含空格（如 `AI Quota`），`windres` 会失败；需指定无空格路径（例如 `$env:LOCALAPPDATA\ai-quota-island-target`）。
8. **未签名安装包与实机验证边界**：当前 NSIS / MSI 安装包未进行 EV/OV 代码签名，首次安装时 Windows SmartScreen 可能提示未知发布者。真实账号登录、升级保留配置、浏览器扩展端到端与长期内存占用仍需在干净 Windows 环境下进一步实机验证。

## 2. 后续优化路线

1. **实机性能基准复测**：测量冷启动至首帧可读、首次打开设置页、空闲 10 分钟整树内存/CPU 及 24 小时稳定性表现，再决定是否进一步拆分依赖或引入原生胶囊模式。
2. **安装后自动化冒烟测试**：在干净 Windows CI 环境验证 EXE / MSI 安装、配置升级保留、桥接握手与卸载清理。
3. **真实跨窗口玻璃折射**：探索非拖拽静止态接入 Windows 11 `DWMWA_SYSTEMBACKDROP_TYPE` / Composition Backdrop。
4. **趋势与预测迭代**：基于已上线的 24h 趋势曲线与条件燃烧率估算（见 [USER_AND_TECHNICAL_GUIDE.md](USER_AND_TECHNICAL_GUIDE.md)），后续视实机数据评估周/月聚合视图。
