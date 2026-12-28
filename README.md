# Filide-Fluctus-Cursor

![Filide-Fluctus-Cursor Banner](assets/promo/hero-banner.png)

基于 Rust Cargo Workspace 的动态光标引擎，Windows 提供当前完整的系统光标运行时，macOS 已接入实验性的菜单栏常驻运行时，Linux 复用共享功能与预览管线。项目使用 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 原版矢量光标（**Filide Cursor**）与 [Filide-Font](https://github.com/FloranceYeh/Filide-Font) 字体（**FilideFontSC**）。

> **命名说明**：**Filide** 代表静态视觉风格（如 **Filide Cursor**、**Filide Font**）；*Fluctus*（波动 / 流动）代表这套风格动起来的动态语言。**Filide Fluctus Cursor**（可简称 **Fluctus Cursor**，请勿简称为 **Filide Cursor**）是基于纯 Rust 打造的动态光标引擎，不注入目标进程，**不开 GUI 时后台常驻内存仅约 5 MB**，光标静止时自动休眠。

## 效果预览

![动态演示：PathMorph 轮廓变形、流光扫掠与惯性旋转](assets/promo/motion-morph-demo.gif)

![移动动效演示：锚定拖拽、弹性弯折、轻盈倾侧与转向跟随](assets/promo/move-animation-demo.gif)

![左 / 中 / 右三键独立点击动效](assets/promo/click-animation-demo.gif)

![实时种子色切换演示](assets/promo/seed-cycle-demo.gif)

![拖拽 .ffcpack 光标包一键导入热切换](assets/promo/ffcpack-import-demo.gif)

![拖拽 .ffmpack 动效包一键导入热切换](assets/promo/ffmpack-import-demo.gif)

![社区市场：分页浏览、异步预览与一键安装](assets/promo/marketplace-demo.png)

![32×32 指纹映射演示](assets/promo/fingerprint-mapping-demo.gif)

以上素材均由项目内置脚本直接从 `assets/packs/filide-cursor.ffcpack` 与 `FilideFontSC` 实时渲染生成，重新生成命令：

```shell
python3 scripts/generate_promo_assets.py
```

## 核心特性

- **统一 `.ffcpack` 矢量光标包、多包叠层与热切换**：内置 **Filide Cursor**（`assets/packs/filide-cursor.ffcpack`）完整收录 **30 个光标**（17 个 Windows 标准槽位 + 13 个扩展光标，含深浅色主题）；支持启用多个光标包叠加生效（后启用项覆盖前者），预览标签、指纹映射目标下拉框、径向对称（`radial`）与主轴（`rig`）以及种子色支持均按当前叠层动态解析。支持 HKCU 免管理员文件关联（内嵌专属图标 `,1`）、双击弹出确认框导入与**直接拖拽到设置窗口导入**，详见 [光标包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/cursor-pack-guide.md)。
- **解耦 `.ffmpack` 动效包与多包叠层**：内置 **Fluctus Motion**（`assets/packs/fluctus-motion.ffmpack`），覆盖 `move`、`switch`、`click`、`scroll`、`finder` 五类事件与 7 个预设动效。动效定义与事件绑定彻底解耦，通过独立槽位播放器（`SlotPlayer`）互斥调度，并支持 `ParamSchema` 声明式参数依赖（`enabled_when`）自动渲染独立行控件、每个来源包独立的虚线折叠标签盒。支持 HKCU 免管理员 `.ffmpack` 文件关联（内嵌专属图标 `,2`）、双击导入及拖拽导入，详见 [动效包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/motion-pack-guide.md)。
- **扩展光标轮廓指纹识别与原生隐藏**：集中维护于 `crates/cursor-platform-win/src/cursor_mappings.rs`。采用 **32×32 归一化轮廓 + `luma_mask` 明暗掩码**（1024 bit，支持彩色及 Win32 单色 `(AND, XOR)` 光标）与 `HCURSOR` 句柄缓存，内置 **10 个** Chromium / Windows 常见扩展光标模板（`grab`、`grabbing`、`copy`、`alias`、`col-resize`、`row-resize`、`vertical-text`、`cell`、`zoom-in`、`zoom-out`）。设置界面提供指纹管理、按光标包分组的目标下拉框、32×32 轮廓与内部明暗叠加预览，支持全局热键、倒计时及 15 秒自动采集（自动跳过已知标准系统光标，未指定目标的条目先存为待分配）；命中自定义或扩展光标时按需动态加载系统 `magnification.dll`（`MagShowSystemCursor`）无注入隐藏原生光标，退出或切回标准光标时自动恢复。
- **`material-colors`（HCT / MD3）动态色板**：用户选择种子色后，由 `material-colors` 统一驱动光标语义色令牌与设置界面（Fluctus Dashboard）的浅/深色 MD3 主题；固定色（如警示红）与 `recolorable: false` 局部保持不变，点击「恢复默认」可重置为当前生效光标包的 `default_seed`。
- **Per-Monitor DPI V2 与清晰渲染**：进程启动即启用 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` 并嵌入 `assets/app.manifest`，悬浮层按当前指针所在显示器的 DPI 以物理像素 1:1 缩放渲染；GUI 预览框使用 `320×320`（`2×` 超采样）输出到 `160×160` 区域。
- **统一姿态层（`CursorPose`）与叠加式旋转**：基础姿态（如 `转向跟随`）与叠加层（`滚轮动画`）互不覆盖，保证动画衔接顺滑不突跳。
- **丰富的移动动画与响应曲线**：
  - **移动动效种类**：`锚定拖拽`（热点固定、尾部阻尼滞后）、`弹性弯折`（增强弯折与速度拉伸）、`轻盈倾侧`（刚性轻倾）、`转向跟随`（围绕热点旋转指向移动方向，支持「转向跟随不自动回正」）与 `关闭`；绑定外部移动动效时会自动抑制内置移动通道避免覆盖。
  - **响应曲线**：`线性`、`EaseOut`、`EaseInOut`、`清脆弹簧`、`Q 弹过冲`，GUI 内提供实时曲线预览。
- **光标切换过渡动画与自动主轴解析**：默认启用 **`轮廓变形`（`PathMorph`）**（均匀弧长重采样与顶点/描边插值，默认 `220 ms`），支持 **`center_mode` 三选一胶囊**（热点固定、同步移动中心、形变后归位），形变后归位支持独立的归位时长，同时提供 `轴向展缩`、`垂直展缩`、`缩放弹跳` 与 `关闭`。`CursorRig` 支持三级主轴解析：优先使用 `.ffcpack` 显式 `axis`，有方向光标取 `normalize(center - hotspot)`，热点与中心重合的对称光标通过 **2D PCA** 自动提取主轴，各向同性形状兜底为垂直轴。
- **事件动画（左 / 中 / 右键、滚轮动画与寻针动画）**：
  - **左键 / 中键 / 右键点击**：分别设置动效种类（`轴向按压`、`中心收缩`、`侧翼内收`、`轻旋点按`、`无`）、响应曲线与独立强度（`0× ~ 2×`）。
  - **滚轮动画（`ScrollSpinner`）**：按 `ParamSchema` 自动渲染独立行控件（`curve`、`step_deg`、`unlimited`、`max_deg`、`invert`、`auto_return`、`unwind_turns`），支持 `enabled_when` 条件显隐/禁用；提供「切换状态时自动回正」「回正时原路倒转卸圈」与无限多圈旋转。
  - **寻针动画（`magnify-focus` / `放大聚焦`）**：晃动鼠标作为触发事件，动效与触发逻辑完全解耦；支持配置最大放大倍数（`2.0× ~ 7.0×`）与**触发灵敏度**（`0.5× ~ 2.0×`，默认 `1.0×`）。
- **连续状态流光**：在 `Wait` 与 `Progress` 光标上按精确路径周长驱动恒定弧长、匀速连续无缝循环的 `dash`（`stroke-dasharray`）扫掠动效（内层高光细丝领跑前端，零停顿跳变）。
- **单次同步静态回退光标**：设置界面提供「同步静态光标」按钮与 `● 已同步 / ● 未同步` 状态徽章，可按当前光标包、主题色与大小将渲染结果写入静态回退光标（启用后启动时自动同步）；暂停或退出仍自动还原系统原光标。
- **单可执行文件架构与托盘联动**：
  - 统一打包为 `Filide-Fluctus-Cursor.exe`，内部通过 `--gui`、`--debug`、`--guard`、`--import`、`--wait-pid` 与 `--dump-fingerprints` 分发设置界面、调试标识、崩溃恢复守护进程、导入请求、UAC 提权等待及指纹采集模式；调试模式在 GUI 中显示当前 Git SHA。
  - 托盘运行在独立线程，右键菜单不阻塞覆盖层渲染；托盘退出时会同步关闭已打开的设置 GUI 窗口并自动还原系统光标。
  - Windows 构建通过 `crates/cursor-app/build.rs`（`winresource`）自动嵌入多尺寸应用图标（`,0`）、`.ffcpack` 专属文件图标（`,1`）、`.ffmpack` 专属文件图标（`,2`）与清单文件。
- **Material Design 3 设置界面（Fluctus Dashboard）**：
  - 采用 Windows 11 原生 DWM 圆角窗口、无原生边框自定义标题栏、浮动式极光绿滚动条与浅/深双色模式热重载。
  - 导航栏包含 `光标预览`、`关于与测试`、`主题与拓展`、`移动动画`、`事件动画`、`指纹映射` 与 `辅助与性能`。
  - 内置「关于与测试」双栏互动页面（Shakespeare *Sonnet 18* 文章、禁用/提示/加载态标签、可拖拽与八向缩放的浮窗及反馈输入框，点击「提交 Issue ↗」可直达 GitHub Issues）。

## 社区拓展包

Filide Fluctus Cursor 支持通过 `.ffcpack` 光标包和 `.ffmpack` 动效包扩展内置内容。社区拓展包统一收录在 [Fluctus Community Packs](https://github.com/FloranceYeh/Fluctus-Community-Packs) 仓库。

- **Issue 投稿**：无需 Fork 或克隆仓库，直接填写 [社区包投稿 Issue 模板](https://github.com/FloranceYeh/Fluctus-Community-Packs/issues/new?template=submit-pack.yml)，将 `.ffcpack` 或 `.ffmpack` 打包成 zip，并附上预览图。
- **自动预检**：Bot 会在 Issue 创建或编辑时下载附件，检查 zip 路径安全、文件大小、JSON 格式、包名、版本和包内数量，并把结果评论到 Issue。
- **人工入库**：维护者确认包内容、预览图和分发协议后添加 `approved` 标签，包会自动写入社区仓库并更新索引。
- **PR 备用入口**：需要批量维护或直接使用 Git 的开发者，可以按社区仓库说明提交 PR。

社区仓库中的包可以在设置界面的「主题与拓展」中导入，也可以通过文件关联或拖拽导入。包格式和字段说明见 [光标包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/cursor-pack-guide.md) 与 [动效包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/motion-pack-guide.md)。
更多社区开发资源详见 [Fluctus Community Packs](https://github.com/FloranceYeh/Fluctus-Community-Packs) 仓库。

## 常用操作与快捷键

- **全局暂停 / 恢复**：`Ctrl + Alt + M`（暂停时自动隐藏覆盖层并还原原生系统光标）
- **托盘菜单**：打开设置、暂停 / 恢复、开机自启、以管理员权限运行、切换明暗主题、退出并还原光标
- **开机自启**：可在设置中的「辅助与性能」页面或托盘菜单中切换
- **文件关联**：默认开启，可在「辅助与性能」页面分别切换 `.ffcpack` 与 `.ffmpack` 文件关联（关闭后会清理对应 HKCU 注册表项且后续启动不再自动写回）
- **调试辅助**：设置中可开启红色热点准星（`show_hotspot`），方便核对光标热点对齐情况

## 开发调试

运行程序时添加 `--debug`，GUI 会显示当前 Git SHA，便于确认正在运行的构建版本。开发时可使用源码监听与热重启脚本：macOS / Linux 运行 `scripts/dev.sh`，Windows PowerShell 运行 `pwsh -File scripts/dev.ps1`；需要直接打开设置窗口时追加 `--gui`。完整用法见 [贡献指南](CONTRIBUTING.md#调试模式与自动重启)。

## 素材与设计来源

### 光标来源
- **项目仓库**：[FloranceYeh/Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor)
- **品牌名称**：**Filide Cursor**

### 字体来源
- **项目仓库**：[FloranceYeh/Filide-Font](https://github.com/FloranceYeh/Filide-Font)
- **内嵌字体**：`assets/fonts/FilideFontSC-Regular.ttf` 与 `assets/fonts/FilideFontSC-SemiBold.ttf`

## 工作区结构

```text
Filide-Fluctus-Cursor/
├── assets/
│   ├── app-icon.png / app-icon.ico / app-icon-32.rgba
│   ├── ffcpack-file-icon.ico       # .ffcpack 文件专属多尺寸图标（资源索引 ,1）
│   ├── ffmpack-file-icon.ico       # .ffmpack 文件专属多尺寸图标（资源索引 ,2）
│   ├── app.manifest
│   ├── default-config.json
│   ├── fonts/
│   │   ├── FilideFontSC-Regular.ttf
│   │   └── FilideFontSC-SemiBold.ttf
│   ├── packs/
│   │   ├── filide-cursor.ffcpack   # 内置 Filide Cursor 原生矢量光标包模板
│   │   └── fluctus-motion.ffmpack  # 内置 Fluctus Motion 默认动效包
│   └── promo/                      # README 宣传图与动图素材
│       ├── hero-banner.png
│       ├── motion-morph-demo.gif
│       ├── move-animation-demo.gif
│       ├── click-animation-demo.gif
│       ├── seed-cycle-demo.gif
│       ├── ffcpack-import-demo.gif
│       ├── ffmpack-import-demo.gif
│       ├── marketplace-demo.png
│       └── fingerprint-mapping-demo.gif
├── scripts/
│   ├── generate_promo_assets.py    # README 宣传图 / 动图生成脚本
│   ├── generate_pack_import_gifs.py # .ffcpack / .ffmpack 导入演示 GIF 生成脚本
│   ├── generate_marketplace_promo.py  # 社区市场宣传图与视频场景脚本
│   └── generate_promo_video.py      # 宣传视频生成脚本
├── crates/
│   ├── cursor-core/          # 纯算法、配置、.ffcpack / .ffmpack 模型、SlotPlayer、CursorPose / CursorRig 与状态机（#![forbid(unsafe_code)]）
│   ├── cursor-platform/      # OS 无关的平台契约、能力、目录和坐标边界
│   ├── cursor-platform-desktop/ # 宿主服务组合与后端状态探测
│   ├── cursor-platform-macos/ # macOS 实验后端（输入、光标识别、隐藏与浮层）
│   ├── cursor-platform-win/  # Win32 API 隔离层（覆盖层、DPI V2、钩子、cursor_mappings 映射表、轮廓指纹匹配、MagShowSystemCursor 隐藏、备份恢复、UIPI 避让、HKCU 文件关联与 IPC）
│   ├── cursor-render/        # SceneAnimator、RigVectorRenderer、material-colors 色板解析与渲染抽象
│   ├── cursor-gui/           # eframe / egui MD3 设置界面（多包叠层热切换、ParamSchema 自动渲染、完整内嵌 FilideFontSC）
│   ├── cursor-guard/         # 独立崩溃恢复守护进程
│   └── cursor-app/           # 统一入口（主循环、托盘线程、--gui / --guard / --import 分发、build.rs 多图标嵌入）
└── docs/
    ├── platform-architecture.md # 跨平台边界与能力说明
    ├── roadmap.md               # 多平台里程碑与验收标准
    └── macos-rebuild.md         # macOS 原生后端验收清单
```

## 跨平台架构

共享功能与系统底层的边界、macOS/Linux 接入状态和后续里程碑见 [跨平台架构](docs/platform-architecture.md) 与 [多平台路线图](docs/roadmap.md)。[M0 变更与回退记录](docs/roadmap.md#m0-变更与回退记录) 列出了各层提交及回退顺序。macOS 和 Linux 支持共享 GUI、配置、包管理与窗口内预览；macOS 还提供可手动启用的[实验性菜单栏运行时](docs/macos-rebuild.md)。

## 快速构建与测试

### 系统要求
- **Rust 工具链**：Rust stable，最低版本为 1.80；仓库通过 `rust-toolchain.toml` 启用 `rustfmt` 和 `clippy`。
- **桌面构建**：Windows、macOS 与 Linux 都可构建工作区和共享设置 GUI。macOS 原生构建需要 Xcode 或 Xcode Command Line Tools；Windows 系统光标运行时需在 Windows 上验证。Linux 目前提供共享 GUI 与预览，不提供原生光标接管运行时。

```shell
# 在当前操作系统构建主程序
cargo build --locked -p filide-fluctus-cursor

# 完整工作区检查
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo check --workspace --all-targets --locked
cargo test --workspace --locked

# 构建优化后的主程序
cargo build --release --locked -p filide-fluctus-cursor

# 仅打开设置 GUI
cargo run --locked -p filide-fluctus-cursor -- --gui

# 调试模式会在 GUI 版本标签中显示当前 Git SHA
cargo run --locked -p filide-fluctus-cursor -- --gui --debug
```

开发时可以使用源码监听与热重启脚本：macOS / Linux 运行 `scripts/dev.sh`，Windows PowerShell 运行 `pwsh -File scripts/dev.ps1`；脚本会在成功构建后启动或重启调试程序。完整说明见 [贡献指南](CONTRIBUTING.md#调试模式与自动重启)。

GitHub Actions 的 [Release 工作流](.github/workflows/release.yml)构建 Windows x64 和 macOS Universal 2 产物，并生成 ZIP 与 SHA-256 校验文件。手动运行工作流并关闭 `publish_release` 可仅构建产物；推送匹配 Cargo 版本的 `vX.Y.Z` 标签会发布 GitHub Release。Linux 可构建共享 GUI，但目前没有对应的发布压缩包或原生光标运行时。

macOS 下双击 `.app` 或无参数启动会进入菜单栏常驻进程，右键 **FFC** 菜单可以打开设置、启用/暂停动态光标、切换主题和退出并还原系统光标。关闭设置窗口不会停止常驻进程；需要单独打开设置时使用 `--gui`。发布包的部署目标为 macOS 11.0，目前仅做 ad-hoc 签名，未经 Developer ID 签名和 Apple 公证，下载后可能受 Gatekeeper 限制。

## 数据、日志与备份路径

macOS 的配置和外部包位于 `~/Library/Application Support/FilideFluctusCursor/`，日志位于 `~/Library/Logs/FilideFluctusCursor/app.log`。以下为 Windows 路径：

- 配置文件：`%LOCALAPPDATA%\FilideFluctusCursor\default-config.json`
- 外部光标包目录：`%LOCALAPPDATA%\FilideFluctusCursor\packs\`
- 运行日志：`%LOCALAPPDATA%\FilideFluctusCursor\app.log`
- 原生光标方案备份：`%LOCALAPPDATA%\FilideFluctusCursor\cursor-scheme-backup.json`

默认配置会嵌入可执行文件。首次启动时会将其展开到上述配置路径；后续启动不会覆盖已有配置，并始终优先读取该文件。
如需使用外部配置，可通过 `--config "C:\path\to\config.json"` 启动；如需直接唤起导入确认框，可通过 `--import "C:\path\to\pack.ffcpack"` 或 `--import "C:\path\to\pack.ffmpack"`（或直接将包文件作为参数传入）启动；如需采集新应用的自定义 `HCURSOR` 轮廓指纹（不安装全局鼠标钩子，可安全在无消息泵终端运行），可运行：

```powershell
Start-Process -FilePath ".\target\release\Filide-Fluctus-Cursor.exe" -ArgumentList "--dump-fingerprints","--seconds","45","--out","$env:USERPROFILE\Downloads\fingerprints-dump.txt" -Wait
```

## 开源许可

本项目采用 [GPLv3](LICENSE) 开源；字体与光标资产的许可条款请分别参阅 [Filide-Font](https://github.com/FloranceYeh/Filide-Font) 与 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 仓库说明。
