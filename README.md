# Taskly

一个用 Rust + eframe/egui 写的本地桌面任务管理应用：收集箱、清单、标签、日历、四象限、重复任务和 Windows 原生桌面提醒，数据只存在本机。

A local-first desktop task manager built with Rust and eframe/egui — inbox, lists, tags, calendar, Eisenhower matrix, recurring tasks and native Windows reminders. All data stays on your machine.

**[中文](#中文) · [English](#english)**

---

## 中文

### 特性

- **三栏布局**：44px 图标栏 + 视图导航 + 任务列表 + 详情面板，炭黑深色主题。
- **智能视图**：收集箱、今天、最近七天、全部待办、已完成、已放弃、笔记，外加自定义清单和标签导航，全部带实时计数。
- **日历**：月 / 周 / 日三种视图，任务条目可直接**拖拽改期**（保留原时间跨度与时分）。
- **四象限**：按「重要 × 紧急」自动归类，支持置顶与隐藏已完成；右上角勾选「显示新增」后，每个象限顶部会显示快捷输入框，可**直接输入标题、回车新建任务**，自动带上该象限的重要程度与到期日（重要且紧急 → 高、重要不紧急 → 中、不重要但紧急 → 低、不重要不紧急 → 无；紧急 → 今天到期，不紧急 → 七天后到期），默认不勾选；把任务**拖到另一个象限**即按目标象限改判重要程度与日期，改日期时整体平移、保留原有跨度。
- **番茄专注**：左侧图标栏或任务右键进入的整页专注：番茄倒计时 / 正计时两种模式、圆环进度、休息与长休息节奏（默认 25 / 5 / 15 分钟，每 4 个番茄一次长休息，可自定义）；右侧概览汇总今日与累计番茄数、专注时长，专注记录按日期分组，点击回到任务、右键删除，不足 1 分钟的误触不落记录；设置随数据一起保存。计时不依赖当前页面，回到列表继续干活时图标栏底部会留一圈进度，点它即可回到专注页。
- **统计**：最左侧图标栏的「统计」入口打开整页统计，分「总览 / 任务 / 专注」三页：总览含任务 / 已完成 / 清单 / 专注天数速览条与今日完成、专注时长、番茄数、累计数据和近 7 天完成、专注时长、番茄数趋势；任务页含今日 / 本周完成与上周环比、累计完成率、待办数、近 7 天完成趋势、已完成按清单分类的圆环图以及待办优先级分布；专注页含今日 / 累计番茄与专注时长的日环比、专注详情（按清单）圆环图、最近专注记录（点击可跳回任务）、近 7 天专注趋势、0–23 点最佳专注时间柱状图与过去 30 周专注热力图。完成任务时会记录完成时间（`done_at`）用于趋势统计，旧数据无完成时间的已完成任务仍计入累计；全部配色跟随当前皮肤。
- **导出 Excel**：今天、最近七天、收集箱、全部待办、已完成、已放弃、笔记以及自定义清单 / 标签等每个列表页签的标题旁都有「导出」按钮，可把当前页签展示的任务（含已完成折叠区）导出为 `.xlsx`，包含标题、状态、清单、优先级、开始 / 截止时间、提醒、重复、标签、子任务、描述与完成时间。
- **任务编辑**：标题、图文描述（支持粘贴截图 `Ctrl+V`、链接可点击）、便签、多级子任务（最多 5 层）、4 级优先级彩色旗子、标签、所属清单。
- **手动排序**：收集箱与自定义清单里的任务可按住拖动调整上下位置（子任务跟着父任务一起走），顺序随即写入数据文件；置顶任务仍固定在最前。
- **时间与提醒**：开始 / 截止时间、全天任务、提前 0～1440 分钟提醒、持续提醒、稍后提醒（Snooze）。
- **重复规则 12 档**：不重复、每天、工作日、每周、每月、每年、工作日（含调休）、休息日（含节假日）、农历每月、农历每年、艾宾浩斯记忆法、自定义间隔；结束条件支持「永不 / 按日期 / 按次数」。完成任务后自动生成下一期并重置提醒状态。
- **Windows 原生提醒**：独立线程 + 屏幕右下角置顶窗口，不依赖主窗口是否重绘，可「查看 / 延后 / 确认」。
- **全局搜索**（`Ctrl+K` / `Ctrl+F`）：按「全部 / 待办 / 完成 / 归档」过滤，结果按任务 / 笔记 / 清单 / 标签分组，支持 `↑` `↓` 选择、`Enter` 打开、`Esc` 关闭，命中词高亮。
- **右键菜单**：日期、优先级、添加 / 关联子任务、移动到清单、标签、开始专注（跳转番茄专注页）、复制任务链接（`taskly://task/ID`）、发送到 WorkBuddy（把任务标题、日期、优先级、清单、标签、子任务和图文描述整理成提示词复制到剪贴板，并打开 WorkBuddy，按 `Ctrl+V` 即可发送）、置顶、转为便签 / 笔记、放弃、删除。
- **本地优先**：单文件 JSON 存储 + 文件锁保证单实例，写入走「临时文件 + 原子重命名」，强杀进程也不丢数据。
- **低占用**：release 配置 `opt-level="z"` + LTO + `strip`，字体用 mmap 零拷贝共享，截图纹理按帧回收（使用 WGPU + Direct3D 12 渲染）。

### 截图

> 暂未附截图，欢迎补充到 `docs/` 目录。

### 下载安装

从 [GitHub Releases](https://github.com/AlexLee5hong/taskly/releases) 下载最新发行版（Windows 10 / 11 x64）：

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 绿色版 | `Taskly-<版本>-windows-x64-portable.zip` | 解压后双击 `Taskly.exe`，免安装、无需管理员权限 |
| 安装版 | `Taskly-<版本>-windows-x64-setup.exe` | 按向导安装到当前用户目录（默认 `%LOCALAPPDATA%\Programs\Taskly`），无需管理员权限 |

- 两个版本共用同一份本地数据（`%LOCALAPPDATA%\Taskly\taskly.json`），卸载安装版不会删除任务数据。
- 发行包未做商业代码签名，首次运行如遇 SmartScreen 提示，请核对 `SHA256SUMS.txt` 后选择「更多信息 → 仍要运行」。

### 快速开始

**环境要求**

- Windows 10 / 11（x64）——原生提醒、截图粘贴钩子依赖 Win32 API，其他平台可编译但未验证。
- Rust 工具链（edition 2021，建议 1.80+）。

```bash
git clone https://github.com/AlexLee5hong/taskly.git
cd taskly
cargo run --release
```

构建产物：`target/release/taskly.exe`。

> 本机若使用 `stable-x86_64-pc-windows-gnu` 工具链，请确认 `cargo` 在 `PATH` 中：
> `export PATH="$HOME/.cargo/bin:$PATH"`。

### 数据存储

| 项目 | 位置 |
| --- | --- |
| 数据文件 | `%LOCALAPPDATA%\Taskly\taskly.json` |
| 单实例锁 | `%LOCALAPPDATA%\Taskly\taskly.lock` |

- 备份：退出应用后复制 `taskly.json` 即可。
- 格式：UTF-8 JSON（`Data { seq, lists, tasks, sessions, focus }`），字段做了 `#[serde(default)]` 兼容，旧数据可直接读取（专注记录与设置缺省为空 / 25 分钟）。
- 同时只允许运行一个实例（文件锁），避免并发写坏数据。

### 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl+K` | 开关全局搜索 |
| `Ctrl+F` | 打开全局搜索 |
| `Ctrl+V` | 在描述 / 便签中粘贴剪贴板截图 |
| `Enter` | 新建任务、添加子任务 |
| `↑` `↓` / `Enter` / `Esc` | 搜索结果导航 / 打开 / 关闭 |

### 代码结构

| 文件 | 职责 |
| --- | --- |
| `src/main.rs` | 启动、字体加载（mmap）、应用状态、侧栏导航、任务行绘制与收集箱拖拽排序 |
| `src/model.rs` | 数据模型、视图过滤、重复推进、JSON 存储与文件锁 |
| `src/theme.rs` | 深色主题、图标绘制、优先级旗子等共享控件 |
| `src/detail.rs` | 右侧详情面板、`eframe::App::update` 布局与快捷键 |
| `src/schedule.rs` | 日期 / 时间 / 重复规则弹窗，农历与调休判定 |
| `src/boards.rs` | 日历（月 / 周 / 日、拖拽改期）与四象限视图（象限内新建任务、拖拽改判象限） |
| `src/focus.rs` | 番茄专注页：番茄 / 正计时、休息节奏、概览统计与专注记录 |
| `src/stats.rs` | 统计页：总览 / 任务 / 专注三分页、趋势图、圆环分布、最佳专注时间与 30 周热力图 |
| `src/task_menu.rs` | 任务右键菜单 |
| `src/export.rs` | 列表页签任务导出为 Excel（.xlsx，标准库手写最小 zip + SpreadsheetML，无额外依赖） |
| `src/search.rs` | 全局搜索：匹配排序、过滤、分组、键盘导航 |
| `src/rich_notes.rs` | 图文描述与便签编辑器（链接识别、PNG 图片块、纹理缓存） |
| `src/desktop_alert.rs` | Windows 原生提醒窗口（独立线程 + Win32 消息循环） |
| `src/tests.rs` | 视图、重复规则、存储等单元测试 |
| `packaging/` | Inno Setup 安装包脚本（`Taskly.iss`）、用户说明与一键打包脚本（`build-release.ps1`） |

主要依赖：`eframe` / `egui` 0.31（wgpu 后端，Direct3D 12）、`chrono`、`serde` / `serde_json`、`arboard`（剪贴板）、`image`（PNG）、`linkify`、`tyme4rs`（农历 / 节假日）、`memmap2`、`windows-sys`。

### 测试

```bash
cargo test
```

当前 68 个单元测试全部通过，覆盖周区间与跨天任务、标签过滤、多级任务树删除、提醒触发、重复规则（含农历 / 调休）、存储往返、日历拖拽改期、四象限拖拽改判与象限内新建任务、收集箱拖拽排序、搜索排序与渲染、右键菜单与发送到 WorkBuddy 的提示词整理、番茄完成与长休息节奏、专注统计与时长格式、专注页渲染与开始按钮、统计页聚合与分页切换渲染、完成时间记录等。

### 打包发行版

需要 [Inno Setup 6](https://jrsoftware.org/isinfo.php)（仅安装版需要）。版本号取自 `Cargo.toml`，并与 `packaging/Taskly.iss` 中的 `MyAppVersion` 保持一致：

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1
```

脚本会依次运行测试、构建 release、生成绿色版 zip 与安装版 exe，并在 `dist/v<版本>/` 下生成 `SHA256SUMS.txt`。

### 开发说明

- **避免需要 C 编译器的依赖**：项目在缺少 `cc1` 的 GNU 工具链上开发过，因此没有用 SQLite（`rusqlite`），改为 JSON 单文件存储。新增依赖时请避开 `rusqlite` / `ring` / `openssl` 等需要 C 构建的 crate。
- **离线构建**：网络不稳定时，可把依赖缓存放在项目内的 `target/cargo-local`，再执行
  `CARGO_HOME=target/cargo-local cargo build --release --offline`。
- **平台差异**：`desktop_alert`、粘贴截图钩子、中文字体路径都是 Windows 专用，用 `#[cfg(windows)]` 隔离。

### 许可证

仓库暂未添加开源许可证文件，默认保留所有权利。如需使用或分发，请先联系作者。

---

## English

### Features

- **Three-pane layout**: icon rail, navigation, task list and detail panel, in a charcoal dark theme.
- **Smart views**: Inbox, Today, Next 7 Days, All, Completed, Abandoned, Notes, plus custom lists and tags — all with live counts.
- **Calendar**: month / week / day views with **drag-and-drop rescheduling** that preserves duration and time of day.
- **Eisenhower matrix**: automatic importance × urgency quadrants, pinned tasks and optional hiding of completed items. Tick "显示新增" (Show add) at the top right to reveal an inline input in each quadrant — type a title and press Enter to create the task with that quadrant's importance and due date (important & urgent → high, important & non-urgent → medium, unimportant & urgent → low, unimportant & non-urgent → none; urgent → due today, non-urgent → due in seven days). Hidden by default. Drag a task to another quadrant to reassign its importance and due date accordingly.
- **Pomodoro focus**: a full-width focus page reached from the icon rail or a task's context menu, with a pomodoro countdown and a stopwatch, a progress ring, and a rest / long-rest rhythm (25 / 5 / 15 minutes by default, a long rest every 4 pomodoros, all configurable). The side panel summarises today's and all-time pomodoro counts and focus time, lists sessions grouped by day — click one to jump back to its task, right-click to delete — and ignores accidental starts under one minute. Settings are saved with your data. The timer keeps running outside the page; a small progress ring at the bottom of the icon rail brings you back.
- **Statistics**: the Statistics entry on the left icon rail opens a full page with Overview / Tasks / Focus tabs. Overview shows a quick strip of tasks, completed, lists and focus days, today's and all-time completions, focus time and pomodoros, plus 7-day completion, focus-time and pomodoro trends. Tasks shows today's / this week's completions with week-over-week comparison, overall completion rate, open count, a 7-day completion trend, completed tasks by list as a donut, and open tasks by priority. Focus shows today's / all-time pomodoros and focus time with day-over-day comparison, focus time by list, recent sessions (click to jump back to the task), a 7-day focus trend, a 24-hour best-focus-time bar chart and a 30-week focus heatmap. Completing a task records its completion time (`done_at`) for trends; older completed tasks without a timestamp still count toward totals, and every colour follows the active skin.
- **Export to Excel**: every list tab (Today, Next 7 Days, Inbox, All, Done, Abandoned, Notes, custom lists and tags) has an Export button next to its title that saves the currently displayed tasks (including the completed section) as a `.xlsx` workbook with title, status, list, priority, start / due times, reminder, repeat rule, tags, subtasks, description and completion time.
- **Rich tasks**: title, rich description (paste screenshots with `Ctrl+V`, clickable links), sticky notes, up to 5 levels of subtasks, 4 priority levels shown as colored flags, tags and list membership.
- **Manual ordering**: tasks in the inbox and custom lists can be dragged up and down (subtasks travel with their parent) and the order is saved with the data; pinned tasks stay on top.
- **Dates and reminders**: start / due times, all-day tasks, reminders 0–1440 minutes ahead, persistent alerts and snooze.
- **12 repeat rules**: none, daily, weekdays, weekly, monthly, yearly, workdays with Chinese holiday adjustments, rest days with public holidays, lunar monthly, lunar yearly, Ebbinghaus review schedule, and custom intervals. Each rule can end never / on a date / after N occurrences. Completing a task schedules the next occurrence and resets its alert state.
- **Native Windows reminders**: a dedicated thread and a top-most window in the bottom-right corner, independent of main-window repaints, with View / Snooze / Dismiss actions.
- **Global search** (`Ctrl+K` / `Ctrl+F`): filters for all / todo / done / archived, grouped results for tasks, notes, lists and tags, keyboard navigation (`↑` `↓`, `Enter`, `Esc`) and match highlighting.
- **Context menu**: dates, priority, subtasks, move to list, tags, start focusing (opens the pomodoro page), copy task link (`taskly://task/ID`), send to WorkBuddy (formats the title, dates, priority, list, tags, subtasks and rich description as a prompt, copies it to the clipboard and opens WorkBuddy — press `Ctrl+V` to send), pin, convert to note, abandon, delete.
- **Local-first storage**: a single JSON file guarded by a file lock (single instance), written via temp file + atomic rename, so even a hard kill won't corrupt data.
- **Small footprint**: release build with `opt-level="z"`, LTO and `strip`; fonts are memory-mapped with zero copy and screenshot textures are recycled per frame (rendered via WGPU on Direct3D 12).

### Screenshots

> No screenshots yet — contributions to `docs/` are welcome.

### Download & install

Grab the latest release from [GitHub Releases](https://github.com/AlexLee5hong/taskly/releases) (Windows 10 / 11 x64):

| Edition | File | Notes |
| --- | --- | --- |
| Portable | `Taskly-<version>-windows-x64-portable.zip` | Unzip and run `Taskly.exe`; no installation or admin rights |
| Installer | `Taskly-<version>-windows-x64-setup.exe` | Installs per-user (default `%LOCALAPPDATA%\Programs\Taskly`); no admin rights |

Both editions share `%LOCALAPPDATA%\Taskly\taskly.json`, and uninstalling keeps your task data. Builds are not code-signed: verify `SHA256SUMS.txt` and choose "More info → Run anyway" if SmartScreen warns you.

### Getting started

**Requirements**

- Windows 10 / 11 (x64). Native reminders and the paste hook rely on Win32 APIs; other platforms may compile but are untested.
- A Rust toolchain (edition 2021, 1.80+ recommended).

```bash
git clone https://github.com/AlexLee5hong/taskly.git
cd taskly
cargo run --release
```

Build output: `target/release/taskly.exe`.

> If you use the `stable-x86_64-pc-windows-gnu` toolchain, make sure `cargo` is on `PATH`:
> `export PATH="$HOME/.cargo/bin:$PATH"`.

### Data

| Item | Location |
| --- | --- |
| Data file | `%LOCALAPPDATA%\Taskly\taskly.json` |
| Single-instance lock | `%LOCALAPPDATA%\Taskly\taskly.lock` |

- Backup: quit the app and copy `taskly.json`.
- Format: UTF-8 JSON (`Data { seq, lists, tasks, sessions, focus }`) with `#[serde(default)]` on newer fields, so older files load fine (missing sessions start empty and focus settings default to 25 minutes).
- Only one instance can run at a time (file lock), preventing concurrent writes.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Toggle global search |
| `Ctrl+F` | Open global search |
| `Ctrl+V` | Paste a clipboard image into the description / note editor |
| `Enter` | Create a task or add a subtask |
| `↑` `↓` / `Enter` / `Esc` | Navigate / open / close search results |

### Project layout

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Startup, font loading (mmap), app state, sidebar navigation, task rows and inbox drag reordering |
| `src/model.rs` | Data model, view filtering, recurrence advancement, JSON store and file lock |
| `src/theme.rs` | Dark theme, icon painting, shared widgets such as priority flags |
| `src/detail.rs` | Detail panel, `eframe::App::update` layout and shortcuts |
| `src/schedule.rs` | Date / time / repeat pickers, lunar calendar and Chinese holiday handling |
| `src/boards.rs` | Calendar (month / week / day, drag rescheduling) and Eisenhower matrix (in-quadrant task creation, drag reassignment) |
| `src/focus.rs` | Pomodoro page: countdown / stopwatch, rest rhythm, overview stats and session log |
| `src/stats.rs` | Statistics page: Overview / Tasks / Focus tabs, trend charts, donut breakdowns, best focus hour and 30-week heatmap |
| `src/task_menu.rs` | Task context menu |
| `src/export.rs` | Excel (.xlsx) export for list tabs: minimal std-only zip + SpreadsheetML, no extra dependencies |
| `src/search.rs` | Global search: ranking, filters, grouping, keyboard navigation |
| `src/rich_notes.rs` | Rich description and note editor (links, PNG image blocks, texture cache) |
| `src/desktop_alert.rs` | Native Windows reminder window (dedicated thread + Win32 message loop) |
| `src/tests.rs` | Unit tests for views, recurrence and storage |
| `packaging/` | Inno Setup installer script (`Taskly.iss`), end-user notes and release packaging script (`build-release.ps1`) |

Main dependencies: `eframe` / `egui` 0.31 (wgpu backend, Direct3D 12), `chrono`, `serde` / `serde_json`, `arboard` (clipboard), `image` (PNG), `linkify`, `tyme4rs` (lunar calendar / holidays), `memmap2`, `windows-sys`.

### Tests

```bash
cargo test
```

All 68 unit tests currently pass, covering week bounds and spanning tasks, tag filtering, multi-level tree removal, reminder triggering, repeat rules (including lunar dates and holiday adjustments), storage round-trips, calendar drag rescheduling, quadrant drag reassignment and task creation inside a quadrant, inbox drag reordering, search ranking and rendering, the context menu and WorkBuddy prompt formatting, pomodoro completion and the long-rest rhythm, focus stats and duration formatting, focus-page rendering with the start button, statistics aggregation and tab switching / rendering, and completion-time recording.

### Packaging a release

Requires [Inno Setup 6](https://jrsoftware.org/isinfo.php) (installer only). The version comes from `Cargo.toml` and must match `MyAppVersion` in `packaging/Taskly.iss`:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1
```

The script runs tests, builds the release binary, creates the portable zip and installer, and writes `SHA256SUMS.txt` under `dist/v<version>/`.

### Development notes

- **Avoid dependencies that need a C compiler.** The project was developed on a GNU toolchain missing `cc1`, so SQLite (`rusqlite`) was replaced by a single JSON file. When adding crates, steer clear of `rusqlite` / `ring` / `openssl` and similar C-backed libraries.
- **Offline builds.** With an unstable network, point `CARGO_HOME` at the in-repo cache and build offline:
  `CARGO_HOME=target/cargo-local cargo build --release --offline`.
- **Platform specifics.** Native reminders, the paste-image hook and the Chinese font paths are Windows-only and gated behind `#[cfg(windows)]`.

### License

No license file has been added yet; all rights are reserved by default. Please contact the author before using or redistributing.
