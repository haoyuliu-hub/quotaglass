# 已知问题与后续优化方向（QuotaGlass v0.2.0）

## 1. 已知技术限制（诚实记录）

1. **OpenAI 额度池合并（2026-12）**：ChatGPT 高级推理 / Work 与 Codex 已合并为单一共享额度池（基础 Instant 对话不计入）。v0.2.0 已移除过时的独立网页聊天卡片，仅展示 `ChatGPT & Codex（统一额度池）`。
2. **Google 额度池拆分与 Legacy Gemini CLI**：
   - `Antigravity` IDE 与 `agy` CLI 共享同一开发池；`Gemini App / 网页端` 为独立消费端额度。
   - 个人消费级 *Gemini CLI* 已于 2026 年中下线，默认关闭；仅 Enterprise / Workspace 账号可在设置中按账号手动开启。
   - 本机 `agy.exe` v1.5.22 当前处于未登录态；要实时采集 3 个 Gemini Pro 账号的 Antigravity 开发池额度，需导入各账号 `oauth_creds.json`、配置 OAuth Client ID/Secret 完成浏览器 PKCE 授权，或先登录本地 `agy`。
3. **Gemini / Grok 网页端 Browser Bridge 限制**：Google 未公开官方网页端额度 REST API。可选 Chromium Browser Bridge 扩展（ID `bedomcgdflemoikefopdhhggdkjcebbj`）需保持对应标签页打开才能推送 `gemini_u{slot}.json` / `grok_u{slot}.json`；未安装或未打开时界面诚实显示「暂不可获取」。
4. **Anthropic Claude 与 xAI Grok 本地检测现状**：本机 `~/.claude/.credentials.json` 仅含 `trustedDeviceToken`（缺少 `claudeAiOauth`），且未安装 `~/.grok` 凭证文件，因此默认不展示虚假额度数据，需在设置中导入有效凭证或配置 Browser Bridge。
5. **Windows WebView2 内存底噪**：v0.1.0 实测 Rust 核心仅占用 **7.5 MB** Private 内存，设置窗口懒加载已节省约 83 MB，但 Windows WebView2（Chromium 多进程运行时）底噪约 182 MB Private，使整树 Private 内存约 **189.8 MB**（高于理想目标 100 MB）。
6. **CSS `backdrop-filter` 跨桌面窗口限制**：在透明 WebView2 悬浮窗中，`backdrop-filter` 仅模糊 WebView2 内部像素，无法实时模糊其下方的其他 Windows 原生窗口。v0.2.0 已将深浅两套液态玻璃表面调高至 `95%` / `96%` 不透明度，并修复 `<Glass>` 上 `backgroundColor` 与 Glisse Fresnel `--lg-rim` 高光边缘叠加，避免桌面文字穿透并保持玻璃质感。
7. **前端打包体积警告**：接入 `glisse` 与 `motion` 后，Vite 提示主 JS chunk 约为 `620.80 kB`（gzip `188.07 kB`），超过 500 kB 默认阈值，不影响运行性能与启动速度。
8. **MinGW 构建路径含空格限制**：使用 `x86_64-pc-windows-gnu`（WinLibs GCC + `windres`）编译时，若 `CARGO_TARGET_DIR` 含空格（如 `AI Quota`），`windres` 会失败；需指定无空格路径（例如 `$env:LOCALAPPDATA\ai-quota-island-target`）。另外 MinGW 链接器会输出无害的 `.rsrc merge failure: multiple non-default manifests` 提示。
9. **未签名安装包**：当前 NSIS / MSI 安装包未进行 EV/OV 代码签名，首次安装时 Windows SmartScreen 可能提示未知发布者。

> 注：v0.1.0 中的 `com.aiquotaisland.app` Bundle Identifier 警告已在 v0.2.0 中通过修改为 `com.quotaglass.desktop` 完全解决。

## 2. 后续优化路线

1. **按需代码拆分（Code Splitting）**：将懒加载的 `SettingsWindow` 与图表依赖拆分为独立 Vite chunk，使悬浮胶囊首屏 bundle 进一步瘦身并消除 500 kB 警告。
2. **极致内存模式（可选纯原生渲染）**：可提供 Win32 + Direct2D/DirectComposition 收缩胶囊模式，仅在展开或打开设置时按需挂载 WebView2。
3. **60 FPS 逐帧 Telemetry 与长稳压测**：引入 `requestAnimationFrame` 帧间隔采样与 24 小时连续后台运行内存泄漏回归测试。
4. **用量趋势与燃烧率预测**：基于 SQLite `quota_history` 表绘制 5h/7d 消耗曲线与耗尽时间预估。
5. **真实跨窗口玻璃折射**：探索非拖拽静止态接入 Windows 11 `DWMWA_SYSTEMBACKDROP_TYPE` / Composition Backdrop（结合圆角 Region 裁剪避免矩形边框），拖拽期间自动降级维持流畅度。
6. **去除 `.rsrc merge failure` 链接器提示**：在 MinGW 目标下精简重复 manifest 资源嵌入。
