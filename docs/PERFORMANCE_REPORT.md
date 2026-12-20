# 性能测试报告（QuotaGlass v0.2.0）

> 文档更新日期：2026-12-20  
> 测试环境：Windows 11 x64，32 逻辑核心，150% DPI 缩放（`144 DPI`）  
> **说明**：第 1 节为 **`QuotaGlass v0.2.0`** 最新 Release 构建产物体积实测；第 2–5 节为 **`AI Quota Island v0.1.0`** 同构底座（Tauri 2 + Rust + WebView2，设置窗懒加载）的 60 秒空闲基线实测结果，v0.2.0 未重新执行长时自动化基准采样，均诚实标注来源。

## 1. 交付产物与体积（QuotaGlass v0.2.0 实测）

| 产物 | 体积 | 说明 |
|---|---:|---|
| `QuotaGlass_0.2.0_x64-setup.exe` | **3.48 MiB** | NSIS 安装包（当前用户模式，免管理员） |
| `QuotaGlass_0.2.0_x64_en-US.msi` | **5.88 MiB** | WiX MSI 安装包（内置 `WebView2Loader.dll`、`ai-quota-island-bridge-host.exe` 与 `browser-bridge/`） |
| `QuotaGlass.exe` | **9.09 MiB** | 主程序 Release 二进制（`lto = "thin"`, `opt-level = "s"`, `strip = true`） |
| `ai-quota-island-bridge-host.exe` | **0.43 MiB** | Chromium Native Messaging 主机程序（支持 Gemini & Grok） |
| `probe-verify.exe` | **2.69 MiB** | 实时额度接口命令行校验工具 |
| `WebView2Loader.dll` | **0.15 MiB** | WebView2 加载器（便携运行所需） |

相比 v0.1.0（NSIS `3.34 MiB` / MSI `5.71 MiB` / 主程序 `8.80 MiB`），v0.2.0 集成 `0kzh/glisse` 液态玻璃组件库与 9 类 Provider 后，安装包仅增加约 `0.14–0.17 MiB`。

## 2. 启动速度（v0.1.0 基线实测）

- **首窗可见耗时（冷启动至 HWND 可见）**：**`577 ms`**（`v0.1.0` 实测 `FIRST_WINDOW_MS: 577`）。
- 首次启动同时完成 SQLite WAL 初始化、只读自动导入 `~/.codex/auth.json` 至 Windows 凭据管理器（5 片分片存储）并异步发起首个 OpenAI 实时请求。

## 3. 60 秒空闲基准（v0.1.0 基线实测：收缩态胶囊，设置窗关闭）

测量方式：记录主进程及全部 `msedgewebview2.exe` 子进程在连续 60 秒空闲期间的 `TotalProcessorTime` 增量、`WorkingSet64` 与 `PrivateMemorySize64`。

| 进程 | PID | 60s CPU 增量 | 平均 CPU %（32 逻辑核心） | Working Set | Private Memory |
|---|---:|---:|---:|---:|---:|
| `ai-quota-island.exe`（Rust 核心） | 804 | 1,312.5 ms | **0.068%** | 35.4 MB | **7.5 MB** |
| `msedgewebview2.exe`（子进程 1） | 29312 | 1,500.0 ms | 0.078% | 109.7 MB | 81.7 MB |
| `msedgewebview2.exe`（子进程 2） | 36832 | 0.0 ms | 0.000% | 21.1 MB | 7.4 MB |
| `msedgewebview2.exe`（子进程 3） | 38792 | 1,140.6 ms | 0.059% | 137.7 MB | 37.8 MB |
| `msedgewebview2.exe`（子进程 4） | 42500 | 0.0 ms | 0.000% | 39.5 MB | 11.5 MB |
| `msedgewebview2.exe`（子进程 5） | 42532 | 1,468.8 ms | 0.076% | 89.9 MB | 40.6 MB |
| `msedgewebview2.exe`（子进程 6） | 46024 | 31.3 ms | 0.002% | 13.4 MB | 3.3 MB |
| **Rust 核心小计** | — | **1,312.5 ms** | **0.068%** | **35.4 MB** | **7.5 MB** |
| **完整进程树总计（含 WebView2）** | — | **5,453.1 ms** | **0.284%** | **446.7 MB** | **189.8 MB** |

## 4. 内存优化对比（v0.1.0 基线实测：设置窗口按需懒加载）

| 版本 | 进程数 | 完整树 Private Memory | Rust 核心 Private Memory | 变化 |
|---|---:|---:|---:|---:|
| 优化前（预创建隐藏设置窗） | 8 | ~272.8 MB | 7.7 MB | 基线 |
| 优化后（点击设置时才创建 WebView2） | 7 | **189.8 MB** | **7.5 MB** | **节省 ~83 MB（-30.4%）** |

## 5. 与目标值对比（诚实评估）

| 指标 | 目标 | 实测结果（v0.1.0 基线） | 达标情况 |
|---|---|---|---|
| 空闲 CPU 占用 | `< 1%` | Rust 核心 **`0.068%`**；完整进程树 **`0.284%`** | **达标**（远低于 1%） |
| 内存占用 | 尽量 `< 100 MB` | Rust 核心 **`7.5 MB`** Private（35.4 MB WS）；含 WebView2 完整进程树 **`189.8 MB`** Private | **部分达标**：Rust 后端远低于 100 MB，但 Windows WebView2 Chromium 多进程架构自身底噪约 182 MB Private |
| 动画帧率 | 目标 `60 FPS` | 已采用合成属性动画（`transform`/`opacity`、`bounce: 0` 弹簧）并避免高开销模糊 | **未做逐帧 FPS 自动化采样（Not verified）** |
| 安全性 | 零明文凭证 | 退出后扫描 `%LOCALAPPDATA%\AIQuotaIsland\`：`TOTAL_SECRET_PATTERN_HITS = 0`；OAuth / API Key 全量存入 Windows 凭据管理器 | **达标** |
