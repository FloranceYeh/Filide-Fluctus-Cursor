# 更新日志

本文件记录项目的所有重要变更。

格式基于 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [2.7.4] - 2027-01-02

### 新增
- **问题反馈指南**：README 新增说明，介绍如何礼貌地反馈问题，以及如何提出清晰、便于处理的问题。

### 修复
- **Windows 光标交接**：避免 `YieldToNative` 将光标控制权交还给 Windows 时因 `SPI_SETCURSORS` 导致光标闪烁，并在空白光标状态失去同步时自动恢复。
- **平台构建**：仅在 Windows 构建和测试构建中编译 `blank_cursor_row_bytes`。

## [2.7.3] - 2027-01-02

### 新增
- **日志与诊断**：新增 2 MiB 日志轮转、panic 钩子和启动摘要。

### 变更
- **市场资源包更新**：更新时按语义化版本规则检查版本，支持批量更新，并保留资源包原有顺序。
- **文档清理**：移除不再适用的重构日志和过时的路线图。

### 修复
- **日志兼容性**：修正日志代码，使其兼容最低支持版本 Rust 1.80，并通过 `clippy::expect_used` 检查。

## [2.7.2] - 2027-01-02

### 变更
- **空闲动画时机**：空闲动画的启动延迟现在可以独立于休眠延迟进行设置。

### 修复
- **VirtualBox 中的 Windows**：改用 DirectX 12 渲染，并按圆角轮廓裁剪界面。

## [2.7.1] - 2027-01-02

### 变更
- **光标包格式**: 按照新的格式规则重新格式化了所有光标包。
- **GUI 测试**: SHA-256 单元测试不再依赖随附的光标包文件。

### 修复
- **Windows 提权窗口拖放**: 修复了导入管道的访问被拒绝错误，同时将客户端权限限制在最低必要范围内。改用 `WM_DROPFILES` 并更新 UIPI 消息筛选规则，使以管理员权限运行的窗口能够接收拖入的文件，并在文件放下时被唤醒。

## [2.7.0] - 2027-01-01

### 新增
- **英文与简体中文**：可在顶部栏切换语言。本地化覆盖设置、市场、关于页面、共享控件与对话框、内置包元数据及校验错误提示。
- **动效 v3.2 播放**：新增两阶段 `hold_at` 行为与 `ReleaseMode::Launch` 播放模式。
- **字体变体**：可通过选项标签选择 Basic、SC 或 CJK SC。其他字体可按需下载，无需重启即可加载；已下载的变体可通过右键菜单删除。
- **双语项目资料**：新增英文和简体中文的议题模板及发布说明，发布说明支持筛选贡献者。

### 变更
- **字体打包**：内置不可移除的 FilideFont Basic 基础字体，不再随应用打包简体中文 TTF 文件。精简字体变体可单独下载，CJK 字符可回退到系统字体。
- **扩展包翻译**：扩展包可通过可选的 `i18n` 字段自带翻译。应用的翻译目录内嵌于程序，并由 `cursor-core` 加载。

### 修复
- **预览与运行时本地化**：翻译了预览页的过渡样式标签，并修复了 Windows 和 macOS 上指纹错误消息的格式化问题。
- **字体下载**：移除了发布下载链接中重复的 `latest/download` 路径段。
- **跨平台构建**：将 Arch 更新模块中仅适用于 Linux 的翻译导入限制在 Linux 构建中。

## [2.6.0] - 2026-12-31

### 新增
- **系统 HUD 附件包**：在光标上显示系统指标，提供独立的 CPU 和内存组件、波浪形电量环和平滑的秒钟环。
- **系统信号驱动的附件**：可将系统信号绑定到单个部件，控制可见性、动效、叠加路径、状态变体和文字徽标。各平台均按需轮询系统信号。
- **附件包管理**：可在「外观」页面导入和管理外部 `.ffapack` 文件，并提供独立导航入口、紫色主题、市场支持和文件关联。
- **附件配置与测试**：在「配置」和「应用」两个选项卡中管理 v2 附件配置。可直接分配目标并避免冲突，查看当前启用的光标包类型和指纹，还可通过测试条预览不同情境。附件包和目标分组均可折叠。

### 变更
- **内置附件**：附件包改由外部 `.ffapack` 文件管理，移除了内置的猫耳附件包。
- **包图标**：统一各类包图标中的光标图形，并为 `.ffapack` 文件采用带星形和圆形标记的专用图标。

### 修复
- **附件加载与特效**：启动时加载附件包，去除重复的配置 ID，修正槽位映射，隔离运行时设置，并正确传递点击涟漪和火花特效。
- **布局与渲染**：修复「应用」选项卡中光标标签无法正常换行的问题，并将信号文字徽标对齐到整数像素。
- **运行与构建**：修复 macOS 上系统信号轮询的初始化，并同步 `Cargo.lock` 与渲染器的 `ab_glyph` 依赖。

## [2.5.0] - 2026-12-31

### 新增
- **自适应叠加层**：新增感知 DPI 的表面尺寸调整，支持自适应尺寸分档、边缘羽化和渲染器尺寸调整。macOS 上的叠加层现在可在运行时调整尺寸。
- **屏幕空间特效**：新增屏幕空间特效图层规划，合并重叠的重绘区域，并在全屏时暂停特效。
- **动效 v3.1**：新增叠加层与发射器的通用驱动和预设应用功能，并支持为各形状设置部件标签和枢轴，以及使用部件局部轨道。
- **设置重置**：可单独重置动效设置，也可将所有设置恢复为默认值。
- **光标包覆盖范围**：新增栅格示意图，展示光标包覆盖了哪些光标角色。

### 变更
- **叠加层性能**：增大叠加层的默认边长，限制 macOS 动态叠加层的最大尺寸，并在尺寸超过 512 像素时跳过多余的 Retina 超采样。
- **动效渲染**：优化叠加层与发射器的渲染性能。
- **Linux 启动入口**：统一桌面入口，在后台同时启动托盘和光标特效。

### 修复
- **动效槽位**：修正上下文槽位和按钮槽位对部件轨道、叠加层及发射器的采样。
- **随机种子支持**：修正图形界面对随机种子实际支持情况的判断。

## [2.4.1] - 2026-12-30

### 新增
- **发布自动化**：新增工作流，自动创建附有 AI 生成的变更日志的发布拉取请求。

### 变更
- **Windows 托盘图标**：使用 `Result::inspect` 简化托盘图标的可见性处理逻辑。

### 修复
- **Windows 启动与重新启动**：启动时若托盘图标创建失败，会重试；再次启动应用时，会将设置窗口切换到前台 (#73)。

## [2.4.0] - 2026-12-30

### 新增
- **分层时间窗、动态通道与混合模式（#71）**：为 `overlay_paths` 与 `emitters` 新增归一化时间窗 `window`（`[start, end]`）与窗外行为 `window_outside`（`hidden` / `hold`）；新增图层级动态轨道 `tracks`，包含 25 个 `OverlayChannel`（含 `stroke_scale`、`hue_shift_deg`、几何与 `wave_*` 通道）及 11 个 `EmitterChannel`（含 `opacity`、`hue_shift_deg`、变换、`angle_deg`、`spread_deg`、`speed_scale`、`size_scale`、`gravity_y`）；新增图层级 RGB `color` 覆盖、混合模式 `blend_mode`（`normal` / `screen` / `add`），以及用于持续粒子流的 `life_stagger`（`0.0..=0.95`）。
- **社区市场筛选与快捷操作（#70）**：在社区市场新增安装状态与能力筛选，并增加打开包目录与清理市场缓存快捷按钮。

### 变更
- **GUI 细节打磨（#70）**：移除未使用的预览响应曲线图，状态动画测试条保持全宽并右对齐跳转按钮，Issue 卡片默认高度对齐左侧卡片，活动滚动条手柄改用强调色，相关项目标签中的连字符改为空格。

## [2.3.2] - 2026-12-30

### 新增
- **社区市场下载量统计与热门排序（#68）**：支持后台懒加载并缓存社区 `stats.json`（来自滚动 Release `packs-dist`）；安装社区包时优先走 Release 资产下载并校验 SHA-256 与文件大小，失败时自动回退到 raw/外部链接；市场卡片显示累计下载次数，新增「默认 / 热门」排序与 `#N` 排名徽章，「关于」页展示软件累计下载量与最新正式版下载次数。

### 修复
- **Release 工作流更新日志提取**：修复 `.github/workflows/release.yml` 中 `$notes` 未在匹配循环内赋值的顺序问题，避免每次发版都回退到 GitHub 自动生成的 commit 记录，确保正确读取 `CHANGELOG.zh-CN.md`（回退 `CHANGELOG.md`）。

## [2.3.1] - 2026-12-30

### 新增
- **更新弹窗 Markdown 渲染（#66）**：为「关于」页更新卡片新增零依赖 Markdown 解析与 MD3 渲染器，支持标题、嵌套列表、引用、代码块、分割线、粗斜体/删除线/行内代码、安全的 `http`/`https` 链接校验，以及 GitHub PR / Issue / Compare 链接短标签显示。
- **状态动画快速测试条（#65）**：在「事件动画 → 状态动画」卡片底部新增快速测试栏，提供 `Wait`/`Progress`、`Pointer` 悬停胶囊、只读示例文本划选框、松手回中拖动滑块，以及一键「放大预览 ↗」跳转按钮。

### 修复
- **快速测试条对齐与提示框（#65）**：将标签、测试组件与「放大预览 ↗」按钮统一对齐到同一水平中轴线，移除文本划选框上重复叠加的工具提示，并将文本框与拖动滑轨宽度统一调至 200px。

## [2.3.0] - 2026-12-29

### 新增
- **动效引擎 V3（`.ffmpack` `format_version: 3`）**：新增分层叠加路径 `overlay_paths`、定向/内吸粒子发射器 `emitters`、伪 3D 倾角通道（`rotate_x_deg` / `rotate_y_deg`）、`overlay_progress` / `overlay_opacity`、坐标系 `OverlaySpace`（`world` / `cursor` / 对齐光标 `rig.axis` 的 `local`）、`LayerTransform`，以及统一播放生命周期 `PlaybackSpec` 与参数覆盖（`duration_ms`、`playback_direction`、`playback_repeat`、`playback_hold`、`release_mode`、`release_ms`）。
- **Arch Linux 应用内更新（#57）**：在 Arch Linux x86_64 上支持经 SHA-256 与 KWin ABI 校验的 `pkexec pacman -U` 应用内更新，并自动重载 KWin 效果、重启托盘和清理临时更新助手。
- **条件路径反色与彗星性能优化（#55）**：新增可配置亮度差阈值的 Windows 路径级反色、独立彗星配色与圆点反色继承、异步桌面采样（`screen_sampler`）、圆点层缓存与脏矩形优化，以及托盘双击打开/聚焦设置窗口。

### 变更
- **移除旧版 `long_press_hold_*` 全局开关**：长按保持与释放回退行为统一由动效自身的 `playback` 定义，并支持通过 `params` 自定义覆盖。
- **放宽特效通道限制**：`ripple_opacity` 与 `particle_opacity` 现可用于任意声明式动效（不再限于 `click`）。

### 修复
- **动效包头部版本预检（#61）**：在 `MotionPack::from_json_str` 完整 `serde` 反序列化前先预检 `format_version`（并在存在时附带 `min_ffc_version` 提示），避免高版本新通道只报 `unknown variant`。
- **dev 模式退出时清理 GUI 子进程**：在 `scripts/dev.ps1` 与 `scripts/dev.sh` 停止或重启时一并结束拉起的 `--gui` 子进程树。
- **位图光标移动变圆点保留（#55）**：修复位图光标在移动达到完整圆点时丢失显示的问题。

## [2.2.1] - 2026-12-29

### 新增
- **社区市场动效包能力标签**：在 `CommunityPackEntry` 解析 `index.json` 的可选字段 `events`、`uses_physical_inputs`、`uses_declarative_waves`、`uses_effects` 和 `uses_operators`，并在市场卡片元信息中展示事件覆盖范围（如 `覆盖：移动/切换/点击`）、能力标签（`声明式波形`、`物理输入`、`特效通道`、`内置算子`）以及不兼容时的最低版本提示。

## [2.2.0] - 2026-12-29

### 新增
- **动效引擎阶段一（架构收敛与稳定性）**：桌面运行时与设置预览统一共用 `SceneAnimator`，明确 `MotionSample` 多槽位合成顺序与夹紧规则；弹簧、惯性与滚轮统一为解析解，移动滤波采用 720 Hz 固定子步；补齐高曲率、不等子路径与反色遮罩下的 `PathMorph` 配对与插值一致性，并新增 60 / 144 / 240 Hz 回放级单元测试基准。
- **动效引擎阶段二（二级动效、状态循环与物理输入）**：支持矢量光标可选 `rig_anchors` 分层骨骼局部跟随（独立阻尼与父子位移继承）；新增 `busy`、`text-selecting`、`dragging`、`hover-link`、`idle` 五个上下文状态槽；新增 `click` 涟漪/粒子特效通道及 `move` 轨道物理输入映射（`speed`、`acceleration`、`angular_velocity`）。
- **动效引擎阶段三（`.ffmpack` v2 与创作基础）**：支持 `format_version: 2` 声明式波形轨 `WaveSpec`（`sine`、`triangle`、`damped_sine`、`pulse`），完整兼容 `format_version: 1`；新增 `ParamSchema::group` 参数分组、`MotionDef::presets` 预设（含键名校验）与 `MotionPackCapabilities` / `MotionPack::capabilities()`。
- **动效引擎阶段四（性能预算、脏矩形与跨平台降级）**：在 `cursor-render` 新增 `DirtyRect` / `compute_alpha_dirty_rect` 紧凑脏矩形计算、`BudgetScenario` / `FrameBudgetTracker` 四场景量化预算监控，以及 `PlatformCapabilitiesHint` / `PlatformDegradationPolicy` 跨平台优雅降级策略。
- **预览区响应轨迹对比图**：在「光标预览与切换动画」预览卡片底部新增「响应轨迹对比」实时折线图，展示最近 120 帧目标输入速度与实际动效响应幅度对比。

### 变更
- **事件动画与状态动画交互统一**：将「状态循环」从移动动画页迁移到事件动画页的「状态动画」标签页，统一使用虚线折叠 chip 框；所有动效启用卡片（切换动画、移动动画、单击、双击/长按、滚轮、Finder、状态动画）在关闭启用开关后均自动隐藏下方详细配置。
- **参数预设与重置按钮样式统一**：将 `render_motion_params` 中的预设与「恢复默认」按钮统一为 `chip_button` 样式，移至参数区底部固定右对齐行，无覆盖时置灰禁用，避免拖动滑块时页面高度跳动。

### 修复
- **上下文状态 `idle` 触发阻塞**：修复 `hover-link` 未绑定时阻塞 `idle` 状态动画播放的问题。

## [2.1.2] - 2026-12-29

### 新增
- **中英文 README 与中文更新日志**：新增英文版 `README.en.md` 并在 `README.md` 顶部添加语言切换链接；新增完整中文版 `CHANGELOG.zh-CN.md`。

### 变更
- **Release 发布说明提取顺序**：`.github/workflows/release.yml` 改为优先从 `CHANGELOG.zh-CN.md` 提取对应版本的发布说明，若未找到对应章节则回退至 `CHANGELOG.md`。

### 修复
- **Linux KDE 托盘退出与总览界面光标层级**：将传给 `KStatusNotifierItem::setContextMenu` 的 `QMenu` 改为堆分配以修复退出时的 `SIGSEGV`，禁用重复的默认菜单项，退出前通过 D-Bus 卸载 `fluctuscursor` KWin 效果插件以干净还原系统光标，并将 KWin D-Bus 超时提升至 3000 ms。将 `FluctusCursorEffect` 的 `ImageItem` 置于 `WorkspaceScene::cursorItem()` 之上（`z = max(1, cursorZ) + 1`），确保动态光标在桌面总览、窗口视图等全屏 QuickSceneEffect 界面以及拖放图标上方依然可见。

## [2.1.1] - 2026-12-29

### 变更
- **设置页提示框组件**：在 `cursor-gui` 中抽取可复用的提示框组件，并将 Windows `CursorBaseSize > 32` 提示统一到红色警告样式，同时确保非 Windows 构建下各严重度枚举保持可达。
- **宣传素材文案**：移除生成宣传素材中的 Windows/macOS 平台限定措辞。

### 修复
- **Windows 多屏静态回退光标缩放**：同步静态回退光标改为按系统 DPI 而非当前显示器 DPI 渲染，避免在更低 DPI 的副屏上变小，且不再做会导致发糊的位图预缩小。
- **GUI 中 Windows `CursorBaseSize` 转发**：通过桌面服务层转发 `system_cursor_base_size()`，使设置页在 Windows 鼠标指针大小大于默认（`32`）时能够正确显示提示。
- **宣传视频输出路径**：`generate_promo_video.py` 改为输出到仓库 `dist/` 目录，不再使用硬编码的临时路径。

## [2.1.0] - 2026-12-29

### 新增
- **Linux 后端、KDE Plasma 6 Wayland 路线与 Arch Linux 打包**：新增 `cursor-platform-linux`（会话检测、系统 `curl` HTTPS、`kdialog`/`zenity` 对话框与 X11 原型运行时）以及供 KWin 效果插件调用的 `cursor-kwin-engine` 侧挂引擎（Unix socket + 共享内存帧），并配套 KDE 托盘、桌面集成脚本、`packaging/arch/PKGBUILD` 与一键打包脚本 `scripts/package-arch.sh`。Release 工作流现已构建并发布 Arch Linux `archlinux-x86_64` 安装包（`pkg.tar.zst` + SHA-256），Arch Linux 检查已接入跨平台 CI。
- **Windows 远程控制自动兼容**：新增 `RemoteControlCompat`（`allow-capture` / `static-cursor` / `off`），解决开启捕获排除后在 RDP 或持续注入式鼠标移动（Sunshine、UU远程、ToDesk、向日葵、RustDesk、Parsec 等）环境下远端光标不可见的问题。配套托盘与设置开关、诊断信息输出，以及对旧版已开启捕获排除配置的一次性迁移（默认保持严格排除）。
- **共享原子配置存储**：新增 `config_store`，提供跨进程 OS 文件锁（Windows `share_mode(0)`、Unix `flock`）、临时文件原子替换写入与三方字段合并，避免 GUI 与运行时并发保存丢失更新或因读取错误覆盖有效配置。锁冲突或短暂读取失败时 GUI 会显示恢复提示并自动重试，同时保护原文件。
- **Issue 标题必填与标签预设**：「关于」页 Issue 表单现要求填写真实标题（拦截空标题或仅含模板前缀的标题），并在打开 GitHub 新建 Issue 页面时自动附加对应的 `bug` / `enhancement` / `question` 标签。

### 变更
- **GUI 文案与布局**：刷新「关于」页头部布局（更大应用图标、统一副标题、开源协议/作者行）和「辅助与性能」页分组标题（`性能` / `避让`），并保持分组标题使用主题主色。
- **README 与文档**：在 `README.md` 中补充路径级反色、Windows 桌面适配、远程控制兼容、配置存储、Issue 表单要求、KDE Plasma 6 Wayland 路线与 Arch Linux 打包说明。
- **macOS 运行时状态**：将 macOS 从 `NativeRuntimeExperimental` 升级为 `NativeRuntimeAvailable`（`cursor_overlay: true`），并同步更新 README、`AGENTS.md`、`docs/platform-architecture.md`、`docs/roadmap.md`（M2 完成）与 `docs/macos-rebuild.md`。
- **仓库工具**：新增 `rustfmt` pre-commit 钩子（`.githooks/pre-commit`）。

### 修复
- **Windows 静态回退光标裁切**：偏心静态回退光标（如左上角热点光标包）改为按可见像素与热点包围盒裁切，不再被固定居中画布截断。
- **Windows 远程兼容稳定性**：修复并发与状态一致性问题（先持久化再应用、保存失败回滚、原子指针活动追踪，以及配置签名校验防止 GUI/运行时 TOCTOU 偏差）。
- **GUI 与运行时启动**：增加启动配置加载冲突防护与显式重试状态，稳定远程输入压力测试，并使「关于」页 Issue 编辑器高度与设置窗口同步。

## [2.0.3] - 2026-12-28

### 新增
- **路径级光标反色（`invert`）**：为 `.ffcpack` 新增逐形状 `invert` 目标（`none` / `fill` / `stroke` / `both`），Windows 覆盖层可按标注路径下方真实背景像素实时反色；内置 Filide Cursor 包已标记 30 条可反色路径。
- **光标包能力汇总**：在「主题与拓展」→「光标包能力」中统一展示当前生效光标包的「支持种子色 / 固定配色」与「支持反色」状态。
- **社区市场光标包详情**：光标包卡片新增浅/深色光标数量（如 `亮色 30 + 暗色 30`）和能力标签（`支持种子色` / `固定配色` / `支持反色`）；仅当当前客户端版本不兼容时才显示最低版本要求。

### 变更
- **能力文案与卡片布局**：将反色能力文案统一为「支持反色」，拆分外观包卡片为可复用行并统一样式，对齐「全局光标大小」标题字重。
- **Windows 覆盖层性能**：收紧反色捕获矩形，并仅在启用 `invert_cursor_paths` 时执行掩码计算。

### 修复
- **Windows 应用内更新完整性级别**：在暂存更新包与 `.bak` 回滚副本上保留原可执行文件的强制完整性标签，避免在低完整性目录解压后以 Low IL 启动；受污染的可执行文件会自动提升回 Medium IL，并增加启动完整性守卫弹窗提示。
- **Windows 覆盖层自捕获**：关闭捕获排除时避免自捕获闪烁。
- **渲染与轮廓变形**：`PathMorph` 过渡期间保持反色遮罩并避免描边透明度短暂下降。

## [2.0.1] - 2026-12-28

### 新增
- **打开设置窗口全局快捷键（`open_gui`）**：Windows 与 macOS 新增可配置的全局快捷键以打开或聚焦设置窗口（默认未绑定），并接入现有快捷键冲突检测与菜单提示。
- **隐藏托盘 / 菜单栏图标（`hide_tray_icon`）**：Windows 与 macOS 支持隐藏系统托盘或菜单栏图标同时保持后台运行时存活，隐藏前弹出 MD3 确认提示建议先绑定打开设置快捷键。

### 变更
- **宣传素材与 README**：将全部 9 张 `assets/promo/` 图片统一为浅薄荷白主题，移除 `motion-morph-demo.gif` 中重复的拖曳/点击面板，更新 `fingerprint-mapping-demo.gif` 与 `generate_promo_video.py` 以覆盖全部 17 个内置模板和 macOS CGS 形状匹配，并刷新 `README.md` 中的 macOS Gatekeeper 与自动更新说明。

## [2.0.0] - 2026-12-28

> **致 v1.6.1 用户：** 新版应用内更新器随 `v2.0.0` 引入，请先手动下载安装一次 `v2.0.0`，之后即可在应用内直接更新。
>
> **macOS Gatekeeper 说明：** Universal 2 `.app` 应用包使用 ad-hoc 签名（`codesign --force --sign -`），未经 Apple 公证。若首次启动被拦截，可将 `Filide Fluctus Cursor.app` 拖入 `/Applications` 后执行：
> `xattr -dr com.apple.quarantine "/Applications/Filide Fluctus Cursor.app"`
> （升级时也可使用随附的 `.sha256` 文件核对校验和。）

### 新增
- **应用内更新检查与安全自更新**：支持 GitHub Releases 检查（含 `releases.atom` 回退）、强制 SHA-256 校验（`digest` 或 `.sha256` 旁路文件）、零 `unsafe` Central Directory ZIP 解压、macOS `codesign --verify --strict` 校验、独立 `--apply-update` 替换助手与原子回滚，以及 Windows 启动失败时的协调退出与回滚。
- **原生 macOS 体验与快捷键**：新增菜单栏单色模板图标、圆角矩形 `app-icon.icns`、原生左上角红黄绿窗口按钮、`--gui`/包导入启动时的 `Regular` 激活策略、自定义光标指纹映射与抓取流程，以及格式化显示的全局快捷键。
- **跨平台调试工作流**：新增 `--debug` 启动参数（`FFC_DEBUG_MODE=1`）、`cursor-gui` 编译期 8 位 Git SHA 注入（含 `-dirty` 检测），以及零依赖监听热重启脚本（`scripts/dev.sh`、`scripts/dev.ps1`）。
- **可缩放无边框设置窗口**：Windows/Linux 支持八方向边缘缩放、最大化/还原按钮与双击最大化，macOS 保持原生 AppKit 缩放与窗口按钮。

### 变更
- **架构清理与文档**：完成分阶段重构（`LaunchMode`、`SessionCommand`、`launch.rs`、`shell.rs`、`win_polling.rs`、`LayoutTokens`），新增 `CONTRIBUTING.md`、`docs/linux-architecture.md` 与 `.gitattributes`，并刷新 `README.md` 突出产品特性与准确的平台/构建指南。
- **GUI 与文案打磨**：统一操作按钮与指纹卡片布局，修复「关于」页双列溢出与响应式堆叠，DPI 变化时刷新窗口最小尺寸，统一 `Filide Cursor` 品牌大小写。

### 修复
- **Windows OLE 拖放与 `SysDragImage` 层级**：跨 Windows 版本与 DPI 识别 `ole32.dll` 私有拖放光标（`#1`–`#7`），在 `CursorFingerprint::similarity` 中增加 1 格跨 DPI 轮廓容差，有界重试将动态覆盖层提升至 `SysDragImage` 之上，并稳定资源管理器文本光标。
- **安全、IPC 与运行时可靠性**：加固 Windows 命名管道 SDDL，在系统光标备份不完整时快速失败，修复 `shell_guard.rs` 未对齐读取与提权 `CreateMutexW` `ERROR_ACCESS_DENIED`，新增 `raw.githubusercontent.com` → jsDelivr → GitHub Contents API 三级代理回退，对 macOS 隐藏助手的 `reassert_hidden` IPC 限流并在 drop 时清理子进程，修复 macOS `http.m` 超时竞态。
- **核心与渲染修复**：增加 PCA 非有限坐标保护、滚轮回正 ±180° 最短弧、单次应用过渡透明度与屏幕平移，以及声明式寻针缩放活动检测。

## [1.6.1] - 2026-12-27

### 修复
- 暂停桌面渲染或 UAC 提权重启时正确恢复可见系统光标，并在静态光标应用失败后保持状态同步。

## [1.6.0] - 2026-12-26

### 新增
- **社区拓展包市场**：内置基于 `Fluctus-Community-Packs` 的「社区市场」页面，支持 `index.json` 与预览 PNG 本地缓存、下载强制校验 `sha256` / `size_bytes`、分页（每页 `10` 个）、有界异步预览队列（并发 `3`）与失败重试、点击放大灯箱预览、大号筛选胶囊及动效包可折叠 `motion_names` 标签。
- **可选位图光标兼容**：在 `cursor-core` 中新增 `PackBitmap`、`PackBitmapFrame` 与可选 `PackCursor.bitmap`，并在 `cursor-render` 中实现零依赖 base64/PNG 解码与按热点直接贴图渲染（支持静态与类 `.ani` 多帧播放）。位图光标自动跳过矢量变形、拖曳/旋转、按压、`PathMorph` 与种子色重着色。
- **包管理与兼容性提示**：新增可选 `min_ffc_version` 仅警告校验（不拦截本地导入），支持右键删除外部 `.ffcpack` / `.ffmpack` 标签（含损坏包），匹配图标的亮/暗包角标颜色，以及 `Fluctus Extra` 的额外作者/元数据展示。
- **Issue 模板与宣传素材**：新增链接社区包投稿的 GitHub Issue 模板、`AGENTS.md`、社区市场宣传图（`assets/promo/marketplace-demo.png`）、README 链接与市场视频脚本。

### 变更
- **Release 工作流与文档拆分**：`.github/workflows/release.yml` 不再上传包文件，包文档直接链接到 `Fluctus-Community-Packs`，并通过 Compare API 解析真实 GitHub `@login` 贡献者（回退 `users.noreply.github.com`）。
- **GUI 结构与清理**：将庞大的 `cursor-gui` `lib.rs` 拆分为 `pages`、`widgets` 与 `pack_io`，锁定市场刷新按钮宽度，移除冗余曲线动画预览条与占位预览条，并补充应用设置、日志与 CLI 解析单元测试。

## [1.5.0] - 2026-12-26

### 新增
- **精简「关于」页与 Issue 反馈表单**：以位于导航栏底部的「关于」页替换原试验场页面，内置原生矢量光标图标、Star/Releases 按钮、相关项目链接、左侧快捷操作卡片（「打开配置目录」「复制诊断信息」）与右侧全高 Issue 表单（紧凑模板胶囊、可编辑标题与 URL 编码 GitHub 提交）。
- **实时环境诊断**：预填诊断信息中新增 `os_version_string()`（Windows 上通过 `RtlGetVersion` 准确报告 Windows 10/11）与内置/外部 `.ffcpack` / `.ffmpack` 包列表（仅文件名，不泄露本地路径）。
- **扩展动效引擎与曲线预览**：新增额外光标动效通道、同步中心过渡模式、显示器刷新率跟随模式，以及响应曲线的仅可见区域循环预览。
- **Release 工作流增强**：获取完整 Git 历史、在发布说明末尾追加贡献者列表，并随版本上传 `filide-cursor.ffcpack`、`fluctus-motion.ffmpack` 与 `fluctus-extra.ffmpack`。

### 变更
- 移除导航栏底部的全局「恢复默认设置」按钮。
- 将自定义原生回退窗口类名标签高度与样式对齐内置标签。
- 外观设置变更后提示同步静态光标。

### 修复
- 默认关闭 `exclude_from_capture` 以避免 DXGI/WGC 捕获窗口（如 Lossless Scaling）内光标隐身。
- 稳定动画期间的覆盖层原点、对 Z 序恢复限流、在 Alt+Tab 与更高 Z 序窗口遮挡时干净避让、兼容 UAC 桌面切换、降低呈现开销、改善拖曳响应，并缓存精确光标姿态、色板与变形轮廓。
- 避免滚轮钩子启动死锁，稳定滚动时的指纹预览，并修复「关于」页 Issue 编辑器 `NaN` 布局 panic。

## [1.4.0] - 2026-12-25

### 新增
- **`.ffmpack` 动效包格式与内置包**：新增解耦动效包支持（`format_version: 1`）与内嵌 `assets/packs/fluctus-motion.ffmpack`（`Fluctus Motion` v1.0.0），涵盖 5 类 `MotionEventKind`（`move`、`switch`、`click`、`scroll`、`finder`）与 7 个内置预设。
- **Windows `.ffmpack` 文件关联与拖放导入**：新增 HKCU（免管理员）`.ffmpack` 文件关联与独立多尺寸图标（`,2`）、单实例导入确认弹窗，以及两种包直接拖入设置窗口导入。
- **多包叠加**：支持同时启用多个 `.ffcpack` 与 `.ffmpack`（`enabled_cursor_packs` / `enabled_motion_packs`），后启用的包覆盖先启用的包。
- **`ParamSchema::enabled_when` 依赖语法**：新增声明式与/取反（`"!flag"`）参数依赖规则与校验测试。
- **解耦 `SlotPlayer` 独占调度**：引入独立槽位播放器 `SlotPlayer` 与 `Config::motion_bindings` / `motion_param_overrides`，移除运行时与 GUI 中硬编码的内置动效 ID 黑名单。
- **全局 `morph_by_center` 过渡选项**：为所有切换动画提供中心变形并对齐热点的全局选项。
- **解耦寻针动效与触发灵敏度**：新增 `MotionEventKind::Finder`、`magnify-focus`（`放大聚焦`）预设与可配置触发灵敏度（`0.5×–2.0×`，默认 `1.0×`）。
- **按包折叠虚线标签框与分组指纹下拉框**：在动效与光标选择视图中按来源包渲染可折叠虚线分组框，指纹目标下拉框按光标包分组。

### 变更
- 调整并重命名设置标签页：`主题与拓展`、`移动动画`、`事件动画`（含左/中/右键点击、滚轮动画、寻针动画）、`指纹映射` 与 `辅助与性能`。
- 滚轮与寻针参数改为按 `ParamSchema` 在独立行上渲染。
- 运行时与 GUI 改用分层光标包声明（`cursor_is_radial`、`cursor_rig`、`effective_cursor_counts`、`pack_supports_seed`、`pack_default_seed`）。
- 将 `寻针放大` 统一命名为 `寻针动画`，预设 `shake-magnify` / `晃动放大` 重命名为 `magnify-focus` / `放大聚焦`。
- 更新 `README.md`、`docs/motion-pack-guide.md` 与 `docs/cursor-pack-guide.md`。

### 修复
- 计算 `effective_move_style` 优先于转向跟随，防止 `follow_heading` 覆盖外部绑定的移动动画。
- 修复 `MotionSample` 中外部切换、滚轮与透明度采样。
- 切换或清除滚轮绑定时正确重置 `ScrollSpinner`。

### 移除
- 清理 `cursor-gui` 与 `cursor-app` 中 6 个未使用的死函数，并统一导入重载路径到 `load_motion_registry_paths_for_gui`。

## [1.3.0] - 2026-12-25

### 新增
- 32×32 归一化光标指纹（`1024` 位）与内部 `luma_mask` 匹配及哈希，可区分轮廓相同但内部图案不同的实心光标（如 `zoom-in` `+` 与 `zoom-out` `-`）。
- **10 个内置 Windows/Chromium 32×32 原生光标模板**：`grab`、`grabbing`、`copy`、`alias`、`col-resize`、`row-resize`、`vertical-text`、`cell`、`zoom-in`、`zoom-out`。
- 指纹采集时支持 Win32 单色光标 `(AND, XOR)` 真值表合成。
- 热键、倒计时与 15 秒录制采集路径自动过滤已知系统标准 `HCURSOR`。
- 设置页新增 32×32 指纹预览（同时展示轮廓与 `luma_mask` 内部细节）以及实时采集状态信号（`capture-status.signal`）。

### 变更
- Release 工作流新增 `cursor-platform-win` 单元测试、手动触发可选 `publish_release`，并在缺少对应 `CHANGELOG.md` 章节时回退到自动生成发布说明。
- `zoom-in` / `zoom-out` 直接通过 32×32 `luma_mask` 指纹匹配。

### 修复
- 启用静态回退光标时在启动阶段同步并初始化设置页指示状态。
- 热键采集指纹期间临时恢复系统原生光标并记录采集/解析警告。
- 15 秒自动录制的自定义指纹先保存为待分配状态。
- 隐藏映射到标准光标角色的自定义 `HCURSOR`。
- 修复设置 GUI 轮询重载新采集指纹的定时器。

## [1.2.0] - 2026-12-25

### 新增
- 内置 `assets/packs/filide-cursor.ffcpack` 与 `cursor_geometry.rs` 达到与 **Filide Cursor** **30/30** 完整对齐（浅色与深色双主题）。
- 统一 `CursorKind` ID / Windows 槽位 / 中文名称映射。
- 轻量 16×16 归一化轮廓指纹与有界 `HCURSOR` 缓存（`FingerprintRegistry`），内置 6 个 Chromium 模板。
- 通过动态加载 `magnification.dll`（`MagShowSystemCursor`）无注入隐藏扩展应用自定义光标。
- 根据当前 `.ffcpack` 主题动态加载设置页预览标签（`PackThemes::available_kinds`）。
- 新增一次性 `--dump-fingerprints [--seconds N] [--out path]` 采集模式。

### 变更
- 集中管理所有 Windows `OCR_*` / 注册表槽位映射与内置指纹至 `crates/cursor-platform-win/src/cursor_mappings.rs`。
- 更新 `README.md` 与 `docs/cursor-pack-guide.md`。
- 将工作区 `Cargo.toml` 协议元数据从 `MIT` 对齐至 `GPL-3.0-only`。
- Release 工作流改为从匹配章节直接提取发布说明。

### 修复
- 按指针所在显示器动态更新 DPI 缩放，不再锁定启动时的 `system_dpi()`。
- `--dump-fingerprints` 模式下不再安装全局 `WH_MOUSE_LL` 钩子。
- 修复 `fingerprint.rs` 中 `HCURSOR` 类型推断与设置页提示文案。

### 移除
- 移除 `.github/workflows/ci.yml`。

## [1.1.0] - 2026-12-25

### 新增
- 托盘菜单与设置界面新增可选 UAC 提权开关（「以管理员权限运行」），通过 `--wait-pid` 安全交接重启。

### 修复
- 将 `yield_on_fullscreen` 与 `yield_on_elevated` 配置真正接入 `AppRuntime::step`。
- 重建静态回退光标时同步应用当前启用的 `.ffcpack` 光标包。
- 调整 Windows 光标租约单元测试位置。

### 移除
- 移除未使用的旧版 SVG `cursor-pack` crate 与 `usvg` 依赖。

## [1.0.1] - 2026-12-25

### 修复
- `.ffcpack` 导入改用 Windows 原生文件选择器，避免启动 PowerShell 并改善 DPI 缩放。
- 启用命名管道导入所需的 Win32 I/O API。
- 移除 Windows 文件关联代码中未使用的注册表导入。

### 变更
- 将应用 Cargo 包名重命名为 `filide-fluctus-cursor` 并对齐 Windows 产品元数据与文件关联标签。

## [1.0.0] - 2026-12-24

### 新增
- 统一 `.ffcpack` 矢量光标包格式，内置 **Filide Cursor** 模板，支持目录扫描、导入与一键热切换。
- 基于 `material-colors`（HCT / MD3）动态生成光标与 Fluctus 面板浅/深色主题色板。
- Windows HKCU（免管理员）`.ffcpack` 文件关联（默认开启）、独立多尺寸图标（`,1`）、`SHChangeNotify` 刷新与命名管道单实例导入弹窗。
- 统一单可执行文件架构（`Filide-Fluctus-Cursor.exe`），分发 `--gui`、`--guard` 与 `--import`。
- Per-Monitor DPI V2 感知、`PathMorph` 光标变形、锚定拖拽/弹性/倾侧/转向惯性、滚轮旋转、三键独立动画、晃动寻针放大与静态回退光标同步。
- 原生 Win32 托盘线程、全局暂停/恢复快捷键（`Ctrl + Alt + M`）、开机自启与崩溃恢复守卫进程。
- `.github/workflows/release.yml` 自动化 `v*` 标签校验、Windows x64 打包、SHA-256 校验与 GitHub Release 发布。

### 修复
- 统一 `progress` / `wait` 发光亮度阶梯与等周长无缝虚线扫掠。
- 将所有光标轮廓与着色面统一为 MD3 语义令牌。
- 优化全部宣传 GIF 为 2× Retina 无缝循环。
