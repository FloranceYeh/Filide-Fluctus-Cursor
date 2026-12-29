# 跨平台架构

## 范围与当前状态

本次拆分以主线 `9f9ea1c`、版本 `1.6.1` 为基线，目标覆盖 Windows、macOS 和 Linux。现有包格式、配置字段和 Windows 发布产物保持兼容。旧 macOS 早期代码保留在 `feat/macos`。

共同维护的产品功能包括 `.ffcpack`、`.ffmpack`、主题、种子色、包叠加、配置、动效计算、像素渲染、设置页面和市场安装校验。各系统后端负责原生输入、系统光标所有权、桌面呈现、权限、事件循环及恢复。

macOS 和 Linux 可以构建共享设置 GUI 与窗口内预览。macOS 默认启动菜单栏常驻进程，并在打开应用时启动动态光标；右键菜单可打开设置、暂停/恢复动画和退出。`--gui` 进入独立设置界面，`--capabilities` 输出能力和后端阶段。macOS 也可通过 `--macos-prototype` 以限时方式单独启动光标接管。

## 依赖方向

```text
cursor-core
    ↑                  ↑
cursor-render     cursor-platform
    ↑                  ↑
    │           cursor-platform-win
    │                  ↑
    │          cursor-platform-desktop
    │                  ↑
    └──────────── cursor-gui
                       ↑
                   cursor-app
```

`cursor-platform-win` 是 Windows 目标的依赖。`cursor-gui`、`cursor-app` 和 `cursor-guard` 的其他目标构建不会因此引入 Windows 后端。工作区测试仍可单独编译该 crate 中可在宿主机运行的算法与已有测试。

| 模块 | 负责内容 | 系统边界 |
| --- | --- | --- |
| `cursor-core` | 包、配置、语义角色、输入快照、动效、节奏与提交限频 | 不包含原生句柄与 OS 调用 |
| `cursor-render` | `SceneAnimator`、指针动画、查找放大、切换过渡、RGBA 光栅化 | 由调用方提供快照、时间步长、配置与包 |
| `cursor-platform` | `CursorInput`、`CursorPresenter`、`PlatformServices`、后端描述、能力与目录类型 | 无原生依赖，禁止 unsafe |
| `cursor-platform-desktop` | 选择和组合宿主服务、后端状态、原生文件对话框、打开目录 | 新系统服务在这里组合 |
| `cursor-platform-win` | Win32 输入、呈现、系统光标、DPI、shell、WinINet 和服务适配 | 保留 Windows 原生策略 |
| `cursor-platform-macos` | CoreGraphics 采样、AppKit 透明窗口、系统模板与隐藏计数 | 由 `cursor-app` 在 macOS 目标直接引用，接入菜单栏常驻运行时 |
| `cursor-gui` | 共用页面、预览、包管理、市场及设置状态 | 通用操作通过注入服务，Windows 页面单独编译 |
| `cursor-app` | 命令行分发、配置与启动组合 | `windows.rs`、`windows_runtime.rs`、`windows_tray.rs` 仅用于 Windows |
| `cursor-guard` | Windows 异常恢复辅助进程 | 其他平台明确返回失败 |

### 独立可执行入口

工作区保留三个有明确边界的可执行入口：

- `Filide-Fluctus-Cursor` 是产品运行时入口。它解析启动参数，选择菜单栏、GUI、Windows 运行时或 macOS 运行时，并组合配置、桌面服务和原生后端。
- `cursor-gui` 是可独立启动的共享设置入口。它负责创建 eframe 窗口、准备默认配置，并调用 `cursor_gui::run_gui`；产品入口则通过服务注入复用同一 GUI。
- `cursor-guard` 是 Windows 独立恢复进程。它只等待主进程退出，并在备份文件仍存在时恢复系统光标方案；其他系统会明确返回不可用。

`Filide-Fluctus-Cursor` 与 `cursor-guard` 都需要读取少量命令行参数。两者目前各自保留本地的 `parse_arg`，因为它们属于不同的可执行入口，参数集合、编译条件和失败行为也不同。提取共享 CLI crate 会把只有两个调用方的简单扫描提升为跨入口契约，并增加与平台条件编译无关的依赖面；在参数语义稳定且确实出现共享需求前，保持本地实现更容易回退和审查。

渲染 crate 在集成测试中以开发依赖使用平台契约，生产依赖保持独立。

## 输入、动画与呈现

原生后端把角色、位置、速度、按钮、滚轮、可见性和单调时间转换为 `CursorSnapshot`。`CursorInput` 提供统一采样接口，系统原生角色的识别与未知角色的回退由后端处理。

`SceneAnimator::step` 共用移动、拖尾、按钮、滚轮、查找放大和切换动画。`RigVectorRenderer` 使用相同包与变换生成像素。`PresentationGate` 允许保持动画与输入更新频率，同时降低画面提交频率。原生消息循环和线程亲和性由后端保留。

### 坐标与缩放基准

输入、动效和图像输出分别保留明确的单位。

| 边界 | macOS | Windows | 后续 Linux 后端 |
| --- | --- | --- | --- |
| 原生桌面位置与窗口定位 | pt，可含负数和小数 | DPI-aware 物理 px | 由桌面协议定义 |
| 每个逻辑单位对应的原生输入单位 | 1 | 所在显示器 DPI / 96 | 由后端提供 |
| 动效位置、速度、拖尾偏移 | 逻辑单位及逻辑单位/秒 | 逻辑单位及逻辑单位/秒 | 复用相同基准 |
| 每个逻辑单位对应的输出像素 | 指针采样点所属屏幕的 backing scale | 所在显示器 DPI / 96 | 由后端提供，可支持小数倍率 |
| 图像缓冲区 | 物理像素 | 物理像素 | 物理像素 |

一个逻辑单位在 macOS 对应一个屏幕 pt，在 Windows 对应一个 96 DPI DIP。这是共享动效的数值基准，不承诺不同显示器上的物理毫米大小一致。macOS 的系统鼠标速度和加速度已经反映在 CoreGraphics 给出的桌面点位置中，不能再把 Retina backing scale 乘到移动位移上；backing scale 只用于决定帧的输出像素密度。[Apple 高分辨率指南](https://developer.apple.com/library/archive/documentation/GraphicsAnimation/Conceptual/HighResolutionOSX/Explained/Explained.html)说明屏幕 pt 与物理英寸没有固定关系。[Microsoft DPI 指南](https://learn.microsoft.com/en-us/windows/win32/learnwin32/dpi-and-device-independent-pixels)定义 Windows DIP 与 DPI 的换算。这里不进行印刷 pt 的 72/96 换算。

`MotionCoordinates` 从原生采样生成独立的连续逻辑位置，供 `SceneAnimator` 使用。每次把相邻原生位置之差除以当前原生输入倍率，累计到逻辑位置，同时归一化速度。首次采样建立原点。显示器倍率改变而指针静止时，逻辑位置保持不变。桌面暂停恢复时可以丢弃原生位置历史并保留逻辑锚点。原生采样继续用于窗口定位、显示器选择及系统避让。

`RigVectorRenderer::set_base_scale` 只表示用户选择的光标大小，`set_output_scale` 表示每逻辑单位的图像像素数。包内几何、拖拽形变和切换中心继续使用 viewBox 单位。几何最终乘以用户大小和输出倍率，屏幕相对热点与拖尾偏移只乘输出倍率。拖尾半径跟随用户大小。SSAA 作为独立的内部采样倍率，在降采样后保持相同的输出尺寸。

`CursorFrame` 包含预乘 RGBA8、物理像素尺寸、浮点原生桌面位置和延迟采样许可，提交前检查尺寸、字节数及位置有限性。macOS 保留小数 pt，Windows 在调用整数原生窗口接口前取整。有拖尾时使用采样锚点，避免整条路径随延迟采样位移。macOS 延迟采样跨越 backing scale 边界时，沿用本帧采样位置，下一帧更新输出密度。

已有配置和包中的 `px`、`px/s` 标签及 `_px` 字段名继续兼容。动效速度阈值按逻辑单位/秒解释，包内长度按未缩放的几何单位解释。Windows 在高 DPI 下的速度触发与 100% 缩放对齐。Linux 尚无原生运行时，需要后端分别声明输入倍率和输出倍率。跨显示器真实桌面轨迹、负坐标、缩放与热点仍需要原生集成测试。

实时动画持续使用统一算法。静态图像注册与预先生成的帧动画无法单独证明原生后端已支持输入驱动的实时形变。

系统光标隐藏与恢复、暂停、失焦、锁屏、提权桌面、进程崩溃及初始化失败后的清理由原生运行时管理。Windows 原有租约、守护进程和恢复路径继续保留。实现新后端时应通过原生所有权对象和退出清理保证恢复。

## 桌面服务与设置界面

`run_gui_with_services` 接收 `Arc<dyn PlatformServices>`。市场工作线程复用同一服务实例，缓存目录也来自该实例。测试可以替换服务，无需网络、文件对话框或桌面光标权限。

服务覆盖目录、非识别性系统诊断、HTTPS 下载、文件选择及打开目录。对话框取消返回 `Ok(None)`。失败和未实现操作返回错误。下载实现必须限制响应大小、使用有限超时，并保持 HTTPS 和安全重定向约束。市场层继续执行包摘要、大小、JSON、扩展名、路径和原子安装校验。

能力描述表示已实现的操作，不能视为当前已获得权限。未实现能力返回 `Unsupported`。管理员权限和系统 DPI 使用可选诊断值，未知时显示“不适用”。诊断禁止携带本地路径、用户名和敏感数据。

Windows 指纹映射、shell 避让、登录启动、提权、文件关联与原生快捷键控件保留在专用页面模块，按目标编译。它们使用 Windows 后端 API。能力声明用于控制共享界面的呈现，尚未为所有系统定义同一套原生设置操作。新增后端可以增加自身设置扩展，同时复用通用页面与配置。

| 能力 | Windows | macOS | Linux |
| --- | --- | --- | --- |
| 包格式、配置、共享渲染和动画 | 已接入 | 已接入 | 已接入 |
| 通用设置与窗口内预览 | 已接入 | 可构建 | 可构建 |
| 桌面动态光标 | 保留现有实现 | 菜单栏运行时，已接入 | 待实现 |
| HTTPS 市场下载 | WinINet | 待实现 | 待实现 |
| 原生文件对话框 | 已接入 | rfd 已接入 | 待实现 |
| 打开包目录 | explorer | open | xdg-open，需要桌面提供该命令 |
| 系统指纹、静态主题安装等 Windows 设置 | 保留现有实现 | 不显示 | 不显示 |

Linux 当前可通过已有拖放、导入参数与本地包目录工作流加载包。后续可接入桌面门户文件选择。非 Windows HTTPS 实现仍需满足既有体积与安全约束，本次没有增加通用 HTTP/TLS 依赖。X11 与 Wayland 的原生边界、协议限制和接入顺序见 [Linux 平台架构](linux-architecture.md)。

## 应用目录

| 系统 | 配置 | 缓存 | 日志 |
| --- | --- | --- | --- |
| Windows | `%LOCALAPPDATA%/FilideFluctusCursor` | 配置目录下 `cache` | 配置目录 |
| macOS | `~/Library/Application Support/FilideFluctusCursor` | `~/Library/Caches/FilideFluctusCursor` | `~/Library/Logs/FilideFluctusCursor` |
| Linux | `$XDG_CONFIG_HOME/FilideFluctusCursor` | `$XDG_CACHE_HOME/FilideFluctusCursor` | `$XDG_STATE_HOME/FilideFluctusCursor` |

Linux 未设置相应变量时使用 `~/.config`、`~/.cache`、`~/.local/state`。相对路径环境变量会被忽略。没有可用主目录时回退到临时目录下的应用目录。显式 `--config` 路径仍优先，包目录继续跟随该配置位置。

## 后续平台接入

1. 为目标桌面环境提供 `CursorInput` 与 `CursorPresenter`，逐项验证角色、坐标、热点、缩放和可见性。
2. 建立独立原生运行循环，复用 `SceneAnimator`、`RigVectorRenderer`、`FramePacer` 和 `PresentationGate`。
3. 实现系统光标所有权、权限变化、失败回滚、正常退出与异常恢复。
4. 向桌面服务组合层注册实际支持的操作与能力。
5. 复用相同两类包、配置与 GUI，按需增加原生设置模块。
6. 在真实系统与显示服务器上验证应用切换、锁屏、全屏、唤醒、多屏、输入事件和恢复。

Linux 应分别评估 X11 与 Wayland，以及不同 compositor 提供的权限和协议。Wayland 的后端能力必须按实际会话报告。当前契约不假定整个 Linux 桌面拥有相同的全局光标控制能力。

macOS 原生运行时已接入，但跨应用角色来源、原生隐藏、实时画面更新、菜单交互与可靠恢复仍需按设备与系统版本持续验证，继续参考 [macOS 后端验证](macos-rebuild.md)。

## 验证

本轮包含不接触原生光标的完整链路测试，读取内置两类包，模拟移动、点击、滚轮和角色切换，通过共享动画和真实光栅化生成 180 帧，再交给内存呈现器验证。市场测试通过注入服务验证索引、预览、缓存目录、下载上限和校验安装。共享页面、取消和错误处理、诊断隐私、平台目录与帧数据边界也有自动化测试。

`.github/workflows/check.yml` 配置 Windows、macOS、Ubuntu 的全目标检查、工作区测试与 Clippy。工作流新增后仍需 CI 实际运行。宿主机上的算法测试和交叉编译检查均无法替代 Windows 原生桌面、macOS 全局光标或 Linux 显示服务器实测。
