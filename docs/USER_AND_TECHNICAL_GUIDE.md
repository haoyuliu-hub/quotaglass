# QuotaGlass 页面使用说明与技术架构文档（v0.9.1）

> 本文档既是面向用户的**全页面操作与界面元素字典**，也是面向开发者与审查者的**核心引擎、并发控制、存储安全与 IPC 接口技术参考**。所有符号、阈值、表结构、命令名均与 `v0.9.1` 源码一一对应。

---

## 目录

1. [产品定位与整体架构](#1-产品定位与整体架构)
2. [页面与交互超详细说明](#2-页面与交互超详细说明)
   - [2.1 悬浮胶囊（收缩态 CollapsedPill）](#21-悬浮胶囊收缩态-collapsedpill)
   - [2.2 展开面板（动态岛 ExpandedIsland）](#22-展开面板动态岛-expandedisland)
   - [2.3 设置工作室（SettingsWindow 全部 6 页）](#23-设置工作室settingswindow-全部-6-页)
   - [2.4 系统托盘菜单与多屏找回](#24-系统托盘菜单与多屏找回)
   - [2.5 快捷键与鼠标交互速查表](#25-快捷键与鼠标交互速查表)
3. [核心引擎与算法原理](#3-核心引擎与算法原理)
   - [3.1 统一额度风险评估模型](#31-统一额度风险评估模型)
   - [3.2 并发轮询协调、防饥饿与竞态防护](#32-并发轮询协调防饥饿与竞态防护)
   - [3.3 结构化错误分类与局部降级](#33-结构化错误分类与局部降级)
   - [3.4 智能账号推荐引擎](#34-智能账号推荐引擎)
   - [3.5 历史趋势分段与条件消耗预测](#35-历史趋势分段与条件消耗预测)
   - [3.6 动态种子色与液态玻璃引擎](#36-动态种子色与液态玻璃引擎)
4. [多账号隔离与浏览器桥接原理](#4-多账号隔离与浏览器桥接原理)
5. [数据存储、安全与隐私架构](#5-数据存储安全与隐私架构)
6. [完整 Tauri IPC 命令索引（38 个）与事件清单](#6-完整-tauri-ipc-命令索引38-个与事件清单)
7. [常见问题排查与源码构建指南](#7-常见问题排查与源码构建指南)

---

## 1. 产品定位与整体架构

**QuotaGlass** 是一款面向 **Windows 10 / 11 x64 与 macOS 12+（Apple Silicon & Intel）** 的液态玻璃动态岛（Liquid Glass Dynamic Island）多 AI 订阅与 API 余额监控助手，支持 **24 类 AI 协议** 与无限多账号并发监控。

### 1.1 技术栈

| 层级 | 技术选型 | 关键职责 |
|---|---|---|
| 桌面壳与系统集成 | **Tauri 2** + **Rust** (`windows` 0.58 / macOS Cocoa API) | 窗口管理、跨平台边缘吸附与穿透（Win32 / `set_ignore_cursor_events`）、全屏检测（Windows）、系统托盘、单实例锁、原生通知 |
| 异步调度与网络 | **Tokio** + **Reqwest** (`rustls-tls`) | 单飞协调刷新、平台级/池级双信号量并发控制、120ms 流式推送、动态 `User-Agent` |
| 数据持久化 | **SQLite (WAL)** (`rusqlite` bundled) | 账号配置、快照缓存、历史趋势、通知去重、已忽略发现源（零凭证） |
| 凭据安全 | **系统钥匙串** (`keyring`: Windows Credential Manager / macOS Keychain / Secret Service) | 分片加密存储所有 OAuth Token 与 API Key（兼容 Windows 2,560 字节单条目上限） |
| 前端界面与动效 | **React 19** + **Vite 6** + **Glisse** + **Motion** | 动态岛胶囊/面板、懒加载设置工作室、`layoutId` 滑块、`ResizeObserver` 抽屉 |
| 浏览器桥接 | **Manifest V3 扩展** + Native Messaging 主机 | 仅传输 Gemini Web (`/u/0..15`) 与 Grok Web (`0`) 数字额度与本地核对邮箱（Windows 注册表 / macOS `~/Library/Application Support/.../NativeMessagingHosts`） |

### 1.2 双窗口按需懒加载架构

- **`island` 主窗口**：启动即创建，透明无边框置顶（`alwaysOnTop: true`, `skipTaskbar: true`），负责渲染收缩胶囊与展开面板。
- **`settings` 设置窗口**：通过 `React.lazy` 拆分至独立 JS chunk，且在 `commands::show_settings_window` 中**于非 GUI 主线程异步按需创建**，避免 Windows WebView2 COM 死锁，并在空闲态省去第二个隐藏 WebView2 渲染进程（v0.1.0 基线实测节省约 83 MB 内存）。

### 1.3 系统架构与数据流

```mermaid
flowchart LR
  subgraph UI["前端视图层 (React 19 + Glisse + Dynamic Theme)"]
    Pill["CollapsedPill\n收缩双环胶囊"]
    Island["ExpandedIsland\n动态岛 / 推荐 / 趋势 / 诊断"]
    Settings["SettingsWindow (Lazy)\n账号 / 外观 / 通知 / 桥接 / 说明"]
  end

  subgraph Core["Rust 核心层 (Tauri 2)"]
    IPC["38 个 IPC 命令 & Events"]
    Refresh["RefreshCoordinator\n(Mutex + watch 单飞 + 双信号量)"]
    Login["LoginOpCoordinator\n(未提交登录原子校验)"]
    Risk["assess_account_risk\n统一风险评估 + Health Summary"]
    Tray["TrayRenderCache\n托盘渲染缓存与找回"]
  end

  subgraph Storage["本地存储与外部源"]
    Creds["Windows 凭据管理器\n(AIQuotaIsland 分片加密)"]
    DB["SQLite WAL\n(data.db · 6 张表)"]
    Bridge["Browser Bridge\n(Native Messaging)"]
    Providers["24+ 官方 API / agy CLI"]
  end

  UI <--> IPC
  IPC <--> Refresh
  IPC <--> Login
  Refresh --> Risk
  Risk --> Tray
  Refresh --> Creds
  Refresh --> DB
  Refresh --> Providers
  Bridge --> Refresh
```

---

## 2. 页面与交互超详细说明

### 2.1 悬浮胶囊（收缩态 `CollapsedPill`）

源码：[CollapsedPill.tsx](file:///c:/Users/Liam/Desktop/AI%20Quota/src/components/CollapsedPill.tsx)、[QuotaRing.tsx](file:///c:/Users/Liam/Desktop/AI%20Quota/src/components/QuotaRing.tsx)、[format.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/format.ts)

#### (1) 动态尺寸与布局
- **水平模式（停靠上/下边缘）**：最多直接显示 **`5`** 个账号环；超出部分以 `+N` 胶囊角标展示。
- **竖直模式（停靠左/右边缘）**：自动变形为竖向微胶囊，最多显示 **`4`** 个账号环；超出部分以 `+N` 展示，展开时自动向屏幕内部弹出以免裁切。

#### (2) WatchOS 同心双环视觉编码
| 显示形态 | 触发条件 | 颜色与含义 |
|---|---|---|
| **双层同心环 (`dual`)** | 同时存在短期窗口（如 `5h`）与长周期窗口（如 `7d` / 月度），且均未过重置点 | **外环**：短期窗口（默认薄荷青 `--quota-short-ok`）；**内环**：长周期窗口（默认翠绿 `--quota-ok`）；任一窗口 ≤ 预警阈值变琥珀黄，≤ 危急阈值变珊瑚红 |
| **单环 (`single`)** | 仅存在单一窗口（如 Grok 周度池、Copilot 月度） | 跟随该窗口状态与阈值着色 |
| **微光余额环 (`balance`)** | 已连接的按量付费余额账号（如 DeepSeek、OpenRouter、SiliconFlow） | 显示平台主题强调色环，避免与百分比账号混淆 |
| **静音灰环 (`inactive`)** | 未授权、暂不可用，或**所有窗口均已过重置点等待刷新** | 弱化透明度，提示待连接或待刷新 |

#### (3) 隐藏高危窗口、缓存角点与过重置点规则
- **第 3 窗口兜底**：若账号除了外环 `5h` 和内环 `7d` 之外，还有第 3 个实时窗口（例如 `24h` 仅剩 `1%`），`extractAccountRings` 会将该窗口记录为 `hiddenUrgentMetric`，确保胶囊风险判定、红点预警与悬停提示均能捕捉到最低实时风险，不漏报。
- **缓存角点**：若显示的是缓存快照（`status === 'cached'`），环右上角会出现微小琥珀圆点。
- **已过重置点排除**：窗口一旦越过 `resets_at`，不再以过期的 `1%` 驱动危急红灯或抢占排序首位；若为实时窗口越过重置点，`CollapsedPill` 最多每 **60 秒**触发一次限频自动刷新以拉取新周期数据。
- **单模型耗尽标志 (`scoped_model_exhausted`)**：当某特定子模型（如 Opus）剩余 `0%` 而通用窗口仍剩余 `80%` 时，通用池风险保持 `80%`，并在提示/卡片中单独标注局部模型耗尽，避免误判整个账号不可用。

#### (4) 排序优先级与状态指示点
胶囊账号排序按严格分层规则（`rank` 升序）：
1. **Tier 0**：拥有未过重置点实时读数的账号（按最低实时风险百分比升序排列）。
2. **Tier 1**：仅有未过重置点缓存参考值的账号（按缓存百分比升序）。
3. **Tier 2**：已连接的余额型账号。
4. **Tier 3**：未激活或全部窗口均已过重置点等待刷新的账号（同层按 `sort_order` 排列）。

状态指示图标与圆点含义：
- **锁图标 (`Lock`)**：已开启 `WS_EX_TRANSPARENT` 鼠标穿透模式。
- **断开 Wi-Fi (`WifiOff`)**：全局离线（存在 `NetworkOffline` 且没有任何 `Live` 服务）。
- **琥珀三角 (`AlertTriangle`)**：非全局离线，但有 `degraded_count` 个服务超时、限流、过期或桥接断开。
- **底部/右侧圆点**：蓝色脉冲 = 刷新中；红色 = 存在危急额度（`isAccountCritical`）；绿色 = 正常在线；灰色 = 暂无连接。

#### (5) 6px 拖拽状态机
- 指针按下后移动距离 **`< 6px`**：判定为点击（默认点击展开，可选 `hover` 悬停 `300ms` 展开）。
- 指针按下后移动距离 **`≥ 6px`**：判定为原生 Win32 拖拽，抑制点击展开；松手后由 `WindowEvent::Moved` 防抖监听（`180ms` + 轮询鼠标左键抬起）执行吸附并写入 SQLite。

---

### 2.2 展开面板（动态岛 `ExpandedIsland`）

源码：[ExpandedIsland.tsx](file:///c:/Users/Liam/Desktop/AI%20Quota/src/components/ExpandedIsland.tsx)

#### (1) 顶部控制栏
- **居中抓手与标题区**：按住任意空白区域可拖动整个展开面板；双击标题栏快速收起。
- **刷新按钮**：手动触发全局 `refresh_now`（与后台自动刷新共享同一套并发协调器，不重复发请求）。
- **搜索图标 / `Ctrl+F`**：展开搜索框，支持按账号名、邮箱、套餐标签、平台类型实时过滤。
- **密度切换**：在详情视图与紧凑视图（`compact`）间切换，适合 10+ 多账号浏览。
- **固定按钮 (`Pin` / `PinOff`)**：开启后点击外部或失焦不会自动收起面板。
- **添加 (`+`) / 设置按钮**：异步拉起懒加载的设置工作室（支持直接定位到指定账号卡片）。
- **收起按钮 (`Minimize2`)**：回到收缩胶囊。

#### (2) 视图模式与筛选条
- **「全部」视图**：按平台生成带 `layoutId` 滑块动画的筛选标签（`全部` / `OpenAI` / `Google` / ...）。
- **「智能推荐」视图**：切换 Task Duration（**30 / 60 / 90 分钟**），调用 `recommendAccounts` 将账号严格拆分为 **订阅池推荐** 与 **API 余额池参考** 两组，详见第 [3.4 节](#34-智能账号推荐引擎)。

#### (3) 账号卡片组成
每张卡片展示：
- 左侧 `34px` 双环嵌套平台图标（`ProviderGlyph`）。
- 账号自然标签（开启隐私模式时替换为掩码）、套餐徽章（与标签不重名时显示）、邮箱副标题（隐私模式隐藏）。
- **置顶星标 (`Star`)**：调用 `toggle_pin_account` 写入 `pinned_account_ids`，影响智能推荐优先级。
- **服务行**：每项服务明确标示来源（`官方接口` / `agy CLI` / `浏览器桥接` / `缓存 · ...` / `未授权` / `暂不可获取` / `异常`）以及真实百分比进度条或真实货币余额（如 `¥42.50`、`$17.50`）。
- **独立倒计时组件**：重置倒计时与相对时间隔离在 `<CountdownText />` / `<RelativeTimeText />` 中，切后台时随 `visibilitychange` 暂停 1s 计时器，避免整面板与所有 SVG 圆环每秒重绘。
- **可选折叠抽屉**：
  - **子模型额度**：展开分模型桶（如 Claude Opus / Antigravity 分模型池）。
  - **24h 趋势微图与预测**：调用 `get_account_history` 拉取近 24 小时历史点并计算条件燃烧率。
  - **一键诊断与脱敏复制**：存在异常/降级时展示 `ErrorKind` 对应中文说明、建议操作与「复制脱敏诊断」按钮。

---

### 2.3 设置工作室（`SettingsWindow` 全部 6 页）

源码：[SettingsWindow.tsx](file:///c:/Users/Liam/Desktop/AI%20Quota/src/components/SettingsWindow.tsx)

| 侧边栏页签 | ID | 核心功能与配置项 |
|---|---|---|
| **账号** | `accounts` | 24 类 AI 协议分类选择器（`订阅与编码` / `国产平台` / `海外账单` / `聚合与通用`）+ 关键词搜索 + 智能粘贴识别 Key 类型 + 一键扫描本机（只读）+ 无限添加账号 + Google 一键隔离浏览器登录 / 高级 OAuth JSON 导入 + `/u/N` 槽位冲突检测与重绑确认 + 卡片重命名 / 解绑 / 级联删除 + **已忽略的自动发现源恢复** |
| **外观** | `appearance` | **实时预览条**（迷你胶囊 + 卡片 + 主题色与 Hex）、**8 套精选主题色预设**、**自由取色器 + Hex 输入**（拖动实时预览，160ms/200ms 防抖保存，一键恢复默认）、**3 档玻璃质感**（液态流光 / 清透磨砂 / 极简纯净）、主题（跟随系统/深色/浅色）、玻璃不透明度（`45%–99%`）、光学折射边缘、默认紧凑视图、展开方式（点击/悬停）、边缘吸附、全屏自动隐藏、窗口置顶、鼠标穿透、隐私演示模式、**找回悬浮窗**、自定义 `agy.exe` 路径 |
| **通知** | `notifications` | 刷新周期（2 / 5 / 10 / 15 分钟）、开机自启（`--hidden`）、暂停自动采集、历史记录保留（**仅最新 / 7 天 / 30 天**）、导出脱敏偏好配置 JSON、清空历史记录、低额度通知开关、预警与危急双阈值（强制校验 `0 ≤ 危急 ≤ 预警 ≤ 100`）、重置恢复提醒 |
| **网页桥接** | `bridge` | 实时桥接心跳状态（`扩展已连通 ✓` / 等待连接）、注册 Native Messaging 主机、一键复制 `chrome://extensions`、资源管理器高亮定位 `extension` 文件夹、3 步拖拽加载指引、一键打开全部已绑定的网页槽位 |
| **使用说明** | `guide` | **应用内页面速查指南**（`v0.9.1` 新增）：支持按「全部 / 悬浮岛与胶囊 / 设置页说明 / 操作与托盘 / 原理与安全」筛选，并附一键跳转本技术文档按钮 |
| **关于** | `about` | 版本号（`QuotaGlass v0.9.1`）、开源许可（MIT）与上游致谢（`glisse`、`motion`、`FlClash`、`codex-usage-overlay`、`ai-quota-deck`、`CodexBar`、`usage-float`） |

---

### 2.4 系统托盘菜单与多屏找回

源码：[tray.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/tray.rs)、[dock.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/window/dock.rs)

托盘图标是 32×32 动态绘制的深色圆盘状态环（绿/黄/红/灰对应最低有效剩余额度），由 **`TrayRenderCache`** 按 `(lowest_pct_int, warn_pct, crit_pct)` 与 tooltip 字符串缓存，数据无变化时跳过重绘。

右键菜单完整项：
1. **显示 / 隐藏悬浮岛**
2. **找回悬浮窗（重置到主屏）** — 调用 `rescue_island_window` / `dock::rescue_to_primary_monitor`，解决拔掉副屏或 DPI 变化导致窗口停留在屏外的问题
3. **立即刷新全部额度**
4. **暂停自动采集**（勾选项，实时通过 `poll_reschedule` 唤醒后台轮询循环）
5. **隐私演示模式**（勾选项，全链路同步掩码）
6. **鼠标穿透模式**（勾选项，切换 Win32 `WS_EX_TRANSPARENT`）
7. **全屏应用自动隐藏**（勾选项，每 `1.5s` 检测 D3D 全屏状态）
8. **账号与设置...**
9. **退出**

---

### 2.5 快捷键与鼠标交互速查表

| 触发位置 | 操作 | 行为 |
|---|---|---|
| 收缩胶囊 | 左键点击 / 悬停 `300ms`（可选） | 展开动态岛 |
| 收缩胶囊 / 展开面板顶部 | 左键按住拖动 `≥ 6px` | 移动窗口并在松手后自动吸附边缘并持久化坐标 |
| 收缩胶囊 | 鼠标中键点击 | 静默刷新全部账号 |
| 展开面板标题栏 | 左键双击 | 快速收起为胶囊 |
| 展开面板（任意焦点） | `Ctrl + F`（macOS `⌘ + F`） | 展开并聚焦账号搜索框 |
| 展开面板 | `Esc` | 若搜索框非空则保留焦点以便修改，否则收起动态岛 |
| 展开面板 | 点击外部 / 窗口失焦（140ms 防抖） | 未开启 Pin 时自动收起 |
| 展开面板键盘焦点 | `Enter` / `Space` | 触发聚焦按钮或展开胶囊 |

---

## 3. 核心引擎与算法原理

### 3.1 统一额度风险评估模型

源码：[models.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/models.rs)、[poller.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/poller.rs)、[format.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/format.ts)

Rust 端 `assess_account_risk(services, now)` 与前端 `extractAccountRings(account, now)` 遵守同一套口径：
1. **活跃实时最低值 (`active_lowest_percent` / `riskPercent`)**：仅聚合 `status == Live` 且未过重置点（`resets_at > now` 或 `None`）的所有窗口（包括第 3、第 4 个窗口，如 `24h`）。
2. **缓存参考值 (`reference_lowest_percent` / `referencePercent`)**：聚合 `status == Cached` 且未过重置点的窗口。
3. **过重置点排除 (`has_past_reset_window`)**：任何已越过 `resets_at` 的窗口（无论 `Live` 还是 `Cached`）都会被标记为待刷新并排除出风险与排序计算。
4. **单模型耗尽隔离 (`scoped_model_exhausted`)**：子模型 `0%` 不拉低通用窗口池的风险百分比，单独作为局部提示呈现。
5. **阈值一致性**：预警与危急阈值强制满足 `0 ≤ crit ≤ warn ≤ 100`；`notify.rs`、`tray.rs`、`QuotaRing.tsx`、`CollapsedPill.tsx` 与 `ExpandedIsland.tsx` 均共用此约束。

### 3.2 并发轮询协调、防饥饿与竞态防护

源码：[poller.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/poller.rs)、[commands.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/commands.rs)

| 机制 | 实现方式 | 解决的问题 |
|---|---|---|
| **单飞结果共享 (`RefreshCoordinator`)** | `std::sync::Mutex` + `tokio::sync::watch` | 彻底消除早期 `Notify::notify_waiters()` 造成的**唤醒丢失**与手动刷新永久等待；同一账号并发请求共享单次网络调用，Leader 异常丢弃时发送 `InFlightOutcome::Aborted` 唤醒全部 Follower |
| **双层信号量防饥饿** | **先**获取平台级 `kind` 信号量，**再**获取全局池信号量（HTTP / CLI 分池） | 防止某一个慢接口平台（如超时的 6 个同平台账号）占满全局池并饿死其他正常平台 |
| **120ms 流式推送 (`drain_streaming_join_set`)** | `JoinSet` + `tokio::select!` + `Duration::from_millis(120)` | 首个完成项立即推送，后续批量按最多 3 项或独立 `120ms` 定时器 flush，绝不等待 25s 慢任务 |
| **单调序号防覆盖 (`merge_account_result_with_seq`)** | 每账号递增 `seq`（`applied_fetch_seq`）+ `config_version` 乐观锁 | 拒绝较旧的全局刷新结果覆盖较新的手动读数，也拒绝已删除或已修改配置账号的迟到写回 |
| **未提交登录防护 (`LoginOpCoordinator`)** | `start_op` / `try_commit` / `invalidate` + `*_uncommitted` 登录函数 | 登录期间若用户删除、解绑或发起新登录，旧登录完成时校验失败并放弃写入凭据 |
| **热路径缓存** | `cached_slot_conflicts`（仅变更时重算）+ `cached_env`（**8s TTL**） | 避免流式刷新期间反复扫表、反复检测注册表与磁盘上的 `agy.exe` |

### 3.3 结构化错误分类与局部降级

源码：[models.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/models.rs)、[commands.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/commands.rs)、[diagnostics.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/diagnostics.ts)

`ErrorKind` 枚举包含 **9 种结构化错误**：
`auth_expired` · `rate_limited` · `bridge_disconnected` · `identity_mismatch` · `schema_changed` · `timeout` · `network_offline` · `config_required` · `unknown`。

- **`compute_health_summary`**：仅当**存在 `NetworkOffline` 且没有任何 `Live` 服务**时才将全局标为 `is_offline = true`；单个服务超时、429 限流或 401 过期仅累加 `degraded_count`，其他正常账号不受影响。
- **脱敏诊断**：`buildRedactedDiagnostic` 输出的复制文本仅含平台类型、脱敏账号占位符、状态、错误分类、建议动作与版本号，不含邮箱、Key、Token、Cookie 或查询参数。

### 3.4 智能账号推荐引擎

源码：[recommend.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/recommend.ts)

输入：`accounts`、`durationMins`（`30` / `60` / `90`）、`nowUnix`、`pinnedIds`、可选 `burnRatesPerHour`。

- **严禁跨池混排**：订阅百分比账号归入 `subscriptions`，按量余额账号归入 `balances`。
- **过重置点降权**：仅有过期窗口的账号归为 `wait_refresh`（基础分 `-10`），绝不排在实时账号之前。
- **状态标签**：`preferred`（优先推荐）、`caution`（谨慎使用）、`wait_refresh`（待刷新确认）。
- **置顶加成**：`pinnedIds` 中的账号在同池内优先考虑，但不会压过实时状态保护。

### 3.5 历史趋势分段与条件消耗预测

源码：[burnRate.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/burnRate.ts)

- **诚实预测门槛**（不满足即返回 `insufficient_data` 与具体原因，绝不编造时长）：
  - `MIN_SAMPLES = 6`（至少 6 个连续有效样本）
  - `MIN_SPAN_SECS = 25 * 60`（至少跨越 25 分钟）
- **自动分段规则 (`segmentHistoryPoints`)**：满足任一条件即断开为独立线段：
  1. 相邻采样间隔 **`> 90 分钟`**（`GAP_BREAK_SECS = 5400`）
  2. `resets_at` 跳变 **`> 60 秒`**（新周期重置）
  3. 剩余百分比向上回升 **`> 5%`**（`REFILL_BREAK_PCT = 5`，判定为充值或配额调整）
- **输出指标**：`recentDrop30m`、`recentDrop60m`、`dropPerHour`、`estimatedHoursLeft`、`projectedAtResetPct`、`willExhaustBeforeReset` 与用于绘制 SVG 微图的 `segments`。

### 3.6 动态种子色与液态玻璃引擎

源码：[theme.ts](file:///c:/Users/Liam/Desktop/AI%20Quota/src/utils/theme.ts)

参考 **FlClash**（Material You 动态取色 + 液态玻璃质感）设计，仅输入单个种子色 `#RRGGBB`、解析后明暗模式（`dark` / `light`）、玻璃质感（`liquid` / `frosted` / `pure`）与不透明度（`0.45–0.99`），实时输出全部 CSS 变量：

- **8 套内置预设**：`azure` (`#0a84ff`)、`iris` (`#7c5cff`)、`mint` (`#14b8a6`)、`sakura` (`#ec4899`)、`amber` (`#f59e0b`)、`emerald` (`#10b981`)、`coral` (`#f97316`)、`graphite` (`#64748b`)，以及 `custom` 任意 Hex。
- **RGB ↔ HSL 对比度自动钳制**：
  - 深色模式：彩色亮度钳制在 **`58%–68%`**（饱和度 `48%–92%`）；中性灰亮度钳制在 **`66%–80%`**。
  - 浅色模式：彩色亮度钳制在 **`40%–52%`**（饱和度 `50%–92%`）；中性灰亮度钳制在 **`32%–46%`**。
  - 自动偏移 `+28°` 色相生成角部焦散伴生光（`glowRgb`）。
- **3 档材质差异**：
  - `liquid`（液态流光）：玻璃底色微染种子色 + 双角部 `radial-gradient` 光晕 + 顶部增强高光边（`--lg-blur: 32px`）。
  - `frosted`（清透磨砂）：中性亚克力底色 + 线性柔光高光（`--lg-blur: 26px`）。
  - `pure`（极简纯净）：纯黑（`#040406` 画布）/ 纯白（`#ffffff` 画布）高对比模式，`--glass-sheen: none`（`--lg-blur: 14px`）。
- **语义色隔离**：`--quota-ok`、`--quota-short-ok`、`--quota-warn`、`--quota-crit` 始终独立，保证额度红黄绿状态永远清晰可辨。

---

## 4. 多账号隔离与浏览器桥接原理

### 4.1 Google 隔离 `agy` 登录与轮询
- 启动子进程时设置 `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` 并显式覆写 `ANTIGRAVITY_GEMINI_DIR` 指向每账号独立临时目录，避免读取宿主全局 `%USERPROFILE%\.gemini`。
- 交互登录（`headless = false`）时保留真实 `LOCALAPPDATA`、`APPDATA`、`XDG_CONFIG_HOME`，让 Chrome/Edge 在用户已登录的真实浏览器配置下打开授权页。
- 轮询时使用 RAII `TempDir` 暂存双文件名（`antigravity-oauth-token` 与兼容旧版 `antigravity-oauth-token-unified`），并发上限由 Tokio `Semaphore(3)` 控制，令牌轮换后自动加密写回凭据管理器。
- 若进程异常终止导致残留 `qg-agy-login-*` / `qg-agy-poll-*` 目录，超过 **10 分钟**的旧目录会在下次启动时由 `cleanup_stale_agy_temp_dirs` 自动清理。

### 4.2 槽位分配与身份核验
- **Gemini 网页端**：统一约束 `MAX_BROWSER_SLOT = 15`（支持 `/u/0` 至 `/u/15`）。后端通过 `next_free_browser_slot` 分配最小空闲槽位，通过 `detect_slot_conflicts` 实时检测冲突；写入或重绑需通过版本与冲突策略确认。
- **Grok 网页端**：强制单会话槽位 `0`；多账号请使用独立 API Token 或 `~/.grok/auth.json`。
- **身份隔离**：支持 JWT `sub` 提取（`provider_subject`）与浏览器展示邮箱核对；若网页端邮箱与账号配置不一致，隔离该网页读数并返回 `ErrorKind::IdentityMismatch`，防止串号。

### 4.3 Native Messaging 协议与扩展
- 固定扩展 ID：`bedomcgdflemoikefopdhhggdkjcebbj`（由 `browser-bridge/manifest.json` 内嵌公钥决定）。
- 通信主机名：`com.aiquotaisland.bridge`，注册于 `HKCU\Software\{Google\Chrome,Microsoft\Edge}\NativeMessagingHosts\`（无需管理员权限）。
- 通信帧采用 Chromium 标准 4 字节小端长度头 + UTF-8 JSON，仅校验并写入 `bridge_alive.json` 心跳与 `gemini_u{slot}.json` / `grok_u0.json` 快照；新鲜期 **5 分钟**，缓存最长保留 **7 天**，时钟容差 **60 秒**。

---

## 5. 数据存储、安全与隐私架构

### 5.1 SQLite WAL 数据库（`%LOCALAPPDATA%\AIQuotaIsland\data.db`）

启用 `WAL` 日志模式、`synchronous = NORMAL` 与 `foreign_keys = ON`。完整 **6 张表**：

| 表名 | 主键 / 索引 | 用途 |
|---|---|---|
| `accounts` | `id` (PK) | 账号元信息（`kind`, `label`, `email`, `plan_label`, `enabled`, `sort_order`, `google_browser_slot`, `agy_mode`, `enable_legacy_gemini_cli`, `region`, `custom_endpoint`, `custom_json_path`, `custom_unit`, `config_version`, `discovery_source`, `provider_subject`） |
| `quota_snapshots` | `(account_id, service_id)` (PK), FK `ON DELETE CASCADE` | 每账号各服务最新 JSON 快照与 `fetched_at` |
| `quota_history` | `id` (PK AUTOINCREMENT), 索引 `idx_history_lookup(account_id, service_id, sampled_at DESC)` & `idx_history_sampled_at(sampled_at)` | 去重批量写入的趋势历史点，按 `history_retention_days`（`0 / 7 / 30`）每日节流清理 |
| `app_settings` | `key` (PK) | `main` 配置 JSON 以及一次性幂等迁移标记（如 `migrated_legacy_v06_cleanup_v1`, `migrated_click_expand_v1`, `migrated_glass_opacity_v2`, `migrated_prune_seeded_placeholders_v1`） |
| `notification_state` | `dedup_key` (PK) | 低额度与重置通知去重锁状态（随账号删除级联清理） |
| `ignored_discovery_sources` | `source_key` (PK) | 记录用户显式忽略的自动发现源，可在设置页查看与恢复 |

### 5.2 凭据与隐私边界
- **零明文原则**：所有 OAuth Token 与 API Key 仅写入 **Windows Credential Manager**（服务名 `AIQuotaIsland`），按 UTF-8 字符边界自动分片突破 2,560 字节单条限制。
- **只读扫描**：自动发现绝不修改 `~/.codex/auth.json`、`~/.claude/.credentials.json` 或 `~/.grok/auth.json`。
- **删除手动账号不屏蔽全局源**：`derive_discovery_sources_for_account` 收窄范围，避免误屏蔽平台级 `local:*` 自动发现源。
- **隐私演示模式 (`privacy_mode`)**：在收缩胶囊提示、展开面板、系统托盘提示、Windows 通知与诊断导出全链路隐藏邮箱、金额与自定义标签。
- **脱敏配置导出 (`export_safe_preferences`)**：仅导出 `settings` 与去识别的账号摘要（不含 `id`、`label`、`email`、`custom_endpoint` 与任何密钥）。

---

## 6. 完整 Tauri IPC 命令索引（38 个）与事件清单

完整注册见 [lib.rs](file:///c:/Users/Liam/Desktop/AI%20Quota/src-tauri/src/lib.rs#L154-L193)：

| 分类 | IPC 命令 | 说明 |
|---|---|---|
| **状态与刷新** | `get_dashboard_state`, `refresh_now`, `refresh_account` | 获取完整快照、触发全量或单账号共享单飞刷新 |
| **设置与偏好** | `save_settings`, `export_safe_preferences`, `toggle_pin_account` | 校验阈值/外观并保存设置、导出脱敏偏好 JSON、切换账号置顶 |
| **账号管理** | `list_accounts`, `upsert_account`, `delete_account`, `remove_account_credentials`, `save_account_api_key` | 增删改账号（含版本锁、级联删除与可选忽略发现源）、解绑凭证、保存加密 API Key |
| **本机导入与扫描** | `import_codex_local`, `import_claude_local`, `import_grok_local`, `import_muse_local`, `scan_local_accounts`, `list_ignored_discovery_sources`, `restore_ignored_discovery_source` | 只读导入各工具本地凭证、全机扫描、查看与恢复已忽略发现源 |
| **Google OAuth & AGY** | `import_google_oauth_json`, `import_google_oauth_client_json`, `save_google_oauth_client_config`, `start_google_oauth_login`, `launch_agy_login` | 导入 JSON、保存客户端配置、启动带 `LoginOpCoordinator` 防护的隔离登录 |
| **浏览器桥接** | `register_browser_bridge`, `open_bridge_folder`, `open_browser_extensions_page`, `open_all_web_quota_pages` | 写入 Native Messaging 注册表、高亮打开 `extension` 目录、复制扩展页地址、打开全部已绑定槽位 |
| **历史记录** | `get_account_history`, `clear_quota_history` | 查询指定小时数的历史采样点（用于趋势微图与燃烧率预测）、一键清空历史 |
| **窗口与系统** | `take_focus_account_id`, `set_island_expanded`, `snap_island_to_edge`, `open_settings_window`, `set_click_through`, `hide_island`, `rescue_island_window` | 跳转聚焦账号、展开/收起原子 resize、边缘吸附、异步开设置窗、穿透切换、隐藏与多屏找回 |
| **工具** | `copy_text_to_clipboard`, `open_external_url` | 安全复制文本至剪贴板、调用系统默认浏览器打开外部链接 |

**主要后端推送事件**：
- `dashboard-updated`（`DashboardState`）：流式刷新推送、设置修改、账号变更或托盘切换后广播给所有窗口。
- `island-expanded-changed`（`boolean`）：同步展开/收起状态。
- `dock-edge-changed`（`DockEdge | null`）：同步停靠边缘方向以切换横/竖胶囊形态。
- `focus-account`（`string`）：从展开面板跳入设置页时自动展开目标账号卡片。

---

## 7. 常见问题排查与源码构建指南

### 7.1 常见问题
1. **网页端 Gemini 没有数据？**
   - 检查 `%LOCALAPPDATA%\AIQuotaIsland\bridge\` 是否同时存在 `bridge_alive.json` 与 `gemini_u0.json`。
   - 若缺失，请在 Chrome/Edge 开启开发者模式加载 `%LOCALAPPDATA%\AIQuotaIsland\bridge\extension`，并打开 `https://gemini.google.com` 点击扩展图标同步一次。
2. **重启或升级后桌面悬浮窗不见了？**
   - 先查看系统托盘图标；右键选择 **「找回悬浮窗（重置到主屏）」** 即可复位。
3. **趋势图提示「样本不足」？**
   - 为避免误导，预测引擎要求同一连续分段内至少 **6 个样本且跨度 ≥ 25 分钟**；刚添加账号或刚跨过重置点后等待几次周期轮询即可自动出现。
4. **MinGW 编译时报 `windres` 失败？**
   - 路径含空格（如 `AI Quota`）会触发 MinGW `windres` 缺陷，请将 `CARGO_TARGET_DIR` 指向无空格目录（如 `$env:LOCALAPPDATA\quotaglass-target`）。
5. **请勿用裸 `cargo build --release` 替换桌面正式版 EXE**：
   - 必须通过 `npx.cmd tauri build --no-bundle -c src-tauri/tauri.nobuild.conf.json` 构建，否则会漏掉 `custom-protocol` 特性导致窗口去连 `localhost:1420` 报错。

### 7.2 源码验证与打包命令

```powershell
# 1. 前端依赖、检查、测试与生产构建
npm.cmd ci
npm.cmd audit
npm.cmd test
npm.cmd run build

# 2. Rust 测试与二进制检查（指定无空格 target 目录以兼容 MinGW）
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\quotaglass-target"
Push-Location src-tauri
cargo test --locked --lib
cargo test --locked --bin ai-quota-island-bridge-host
cargo check --locked --bins
Pop-Location

# 3. 打包 Windows NSIS & MSI 安装包（复用 dist/）
npx.cmd tauri build --bundles nsis,msi -c src-tauri/tauri.nobuild.conf.json
```
