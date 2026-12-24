# Filide-Fluctus-Cursor

基于 Rust Cargo Workspace 的 Windows 动态光标覆盖层引擎，使用 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 原版矢量光标（**FIlide Cursor**）与 [Filide-Font](https://github.com/FloranceYeh/Filide-Font) 字体（**FilideFontSC**）。

> *Fluctus*（波动 / 流动）：在不注入目标进程的前提下，静止时 1:1 还原 **FIlide Cursor** 原版矢量形状，运动时围绕统一的 `CursorPose` / `CursorRig`（热点、中心、中轴、旋转角）驱动热点锚定惯性变形、切换过渡动画、滚轮旋转与独立三键点击动效。

## 素材与设计来源

### 光标来源
- **项目仓库**：[FloranceYeh/Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor)
- **品牌名称**：**FIlide Cursor**
- **集成方式**：将 13 种光标 × 浅/深双主题的精确贝塞尔几何路径预生成为静态表（`crates/cursor-render/src/cursor_geometry.rs`），由 `RigVectorRenderer`（`tiny-skia`）在零运行时 SVG 解析下按物理像素实时光栅化渲染。
- **应用图标**：`assets/app-icon.{png,ico}` 与 `assets/app-icon-32.rgba` 均由 **FIlide Cursor** 默认箭头（`LIGHT_NORMAL`）贝塞尔轮廓以 `1024×1024` 超采样生成（高占比 `71.3% × 90.0%`），并包含 `16 / 24 / 32 / 48 / 64 / 128 / 256` 全尺寸 ICO。

### 字体来源
- **项目仓库**：[FloranceYeh/Filide-Font](https://github.com/FloranceYeh/Filide-Font)
- **内嵌字体**：`assets/fonts/FilideFontSC-Regular.ttf` 与 `assets/fonts/FilideFontSC-SemiBold.ttf`
- **集成方式**：在 `cursor-gui` 中通过 `include_bytes!` 直接完整内嵌双字重字体，支持任意中文与 ASCII 输入（无需 Python 或构建期裁剪脚本）。

## 核心特性

- **Per-Monitor DPI V2 与清晰渲染**：进程启动即启用 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` 并嵌入 `assets/app.manifest`，悬浮层按 `system_dpi() / 96.0` 以物理像素 1:1 缩放渲染；GUI 预览框使用 `320×320`（`2×` 超采样）输出到 `160×160` 区域。
- **统一姿态层（`CursorPose`）与叠加式旋转**：基础姿态（如 `转向跟随`）与叠加层（`滚轮旋转`）互不覆盖，保证动画衔接顺滑不突跳。
- **丰富的移动与响应曲线**：
  - **移动动效种类**：`锚定拖拽`（热点固定、尾部阻尼滞后）、`弹性弯折`（增强弯折与速度拉伸）、`轻盈倾侧`（刚性轻倾）、`转向跟随`（围绕热点旋转指向移动方向，支持「转向跟随不自动回正」）与 `关闭`。
  - **响应曲线**：`线性`、`EaseOut`、`EaseInOut`、`清脆弹簧`、`Q 弹过冲`，GUI 内提供实时曲线预览。
- **光标切换过渡动画**：默认启用 **`轮廓变形`（`PathMorph`）**（均匀弧长重采样与顶点/描边插值，默认 `220 ms`），同时支持 `轴向展缩`、`垂直展缩`、`缩放弹跳` 与 `关闭`。
- **滚轮旋转（`ScrollSpinner`）**：
  - 通过低级鼠标钩子监听滚轮顺/逆时针滚动，驱动当前光标旋转（`Wait` 保持径向对称不旋转；`NotAllowed` 与 `Crosshair` 可自由旋转）。
  - 支持「切换状态时自动回正」（静止持续滚动不回正，切换光标类型或移动鼠标后才回正）、「回正时原路倒转卸圈」与无限多圈旋转。
  - 提供「调整光标自动回正」与「文本光标自动回正」独立开关。
- **左 / 中 / 右三键独立动画**：每个按键可分别设置动效种类（`轴向按压`、`中心收缩`、`侧翼内收`、`轻旋点按`、`无`）、响应曲线与独立强度（`0× ~ 2×`）。
- **连续状态流光**：在 `Wait` 与 `Progress` 光标上实时驱动极光绿 `stroke-dasharray` 扫掠动效。
- **单可执行文件架构与托盘联动**：
  - 统一打包为 `Filide-Fluctus-Cursor.exe`，内部通过 `--gui` 与 `--guard` 分发设置界面与崩溃恢复守护进程。
  - 托盘运行在独立线程，右键菜单不阻塞覆盖层渲染；托盘退出时会同步关闭已打开的设置 GUI 窗口并自动还原系统光标。
  - Windows 构建通过 `crates/cursor-app/build.rs`（`winresource`）自动嵌入多尺寸应用图标与清单文件。
- **Material Design 3 设置界面（Fluctus Dashboard）**：
  - 采用 Windows 11 原生 DWM 圆角窗口、无原生边框自定义标题栏、浮动式极光绿滚动条与浅/深双色模式热重载。
  - 内置「关于与测试」双栏互动页面（Shakespeare *Sonnet 18* 文章、禁用/提示/加载态标签、可拖拽与八向缩放的浮窗及反馈输入框，点击「提交 Issue ↗」可直达 GitHub Issues）。

## 常用操作与快捷键

- **全局暂停 / 恢复**：`Ctrl + Alt + M`（暂停时自动隐藏覆盖层并还原原生系统光标）
- **托盘菜单**：打开设置、暂停 / 恢复、切换明暗主题、退出并还原光标
- **调试辅助**：设置中可开启红色热点准星（`show_hotspot`），方便核对光标热点对齐情况

## 工作区结构

```text
Filide-Fluctus-Cursor/
├── assets/
│   ├── app-icon.png / app-icon.ico / app-icon-32.rgba
│   ├── app.manifest
│   ├── default-config.json
│   └── fonts/
│       ├── FilideFontSC-Regular.ttf
│       └── FilideFontSC-SemiBold.ttf
├── crates/
│   ├── cursor-core/          # 纯算法、配置、CursorPose / CursorRig、ScrollSpinner 与状态机（#![forbid(unsafe_code)]）
│   ├── cursor-pack/          # 光标包 manifest 加载器
│   ├── cursor-platform-win/  # 唯一允许 unsafe / Win32 API 的隔离层（覆盖层、DPI V2、钩子、备份恢复、UIPI 避让）
│   ├── cursor-render/        # RigVectorRenderer、代码生成贝塞尔表与渲染抽象
│   ├── cursor-gui/           # eframe / egui MD3 设置界面（完整内嵌 FilideFontSC）
│   ├── cursor-guard/         # 独立崩溃恢复守护进程
│   └── cursor-app/           # 统一入口（主循环、托盘线程、--gui / --guard 分发、build.rs 图标嵌入）
└── docs/
    ├── architecture.md
    └── recovery-protocol.md
```

## 快速构建与测试

### 系统要求
- **运行环境**：Windows 10 / 11（64 位）；原生圆角窗口特性需要 Windows 11。
- **工具链**：Rust（`rust-toolchain.toml` 指定版本，含 Cargo）。

```powershell
# 跨平台运行核心与渲染测试
cargo test -p cursor-core -p cursor-pack -p cursor-render

# GUI 静态检查
cargo check -p cursor-gui

# 格式与静态检查
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Windows 单文件 Release 构建（输出 target/release/Filide-Fluctus-Cursor.exe）
cargo build --release -p cursor-app
```

> 若单独拉取了不含字体的精简源码包，请在构建前将 `FilideFontSC-Regular.ttf` 与 `FilideFontSC-SemiBold.ttf` 放入 `assets/fonts/` 目录。

## 数据、日志与备份路径

- 运行日志：`%LOCALAPPDATA%\FilideFluctusCursor\app.log`
- 原生光标方案备份：`%LOCALAPPDATA%\FilideFluctusCursor\cursor-scheme-backup.json`

如遇异常崩溃导致系统光标未即时恢复，重新启动一次主程序或守护进程会自动根据备份文件完成还原。更多设计细节参见 [docs/architecture.md](docs/architecture.md) 与 [docs/recovery-protocol.md](docs/recovery-protocol.md)。

## 相关链接与反馈

- **作者主页**：[github.com/FloranceYeh](https://github.com/FloranceYeh)
- **项目仓库**：[github.com/FloranceYeh/Filide-Fluctus-Cursor](https://github.com/FloranceYeh/Filide-Fluctus-Cursor)
- **问题反馈与建议**：[GitHub Issues](https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues)
- **配套字体**：[github.com/FloranceYeh/Filide-Font](https://github.com/FloranceYeh/Filide-Font)
- **配套光标**：[github.com/FloranceYeh/Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor)

## 开源许可

本项目采用 [MIT License](LICENSE) 开源；字体与光标资产的许可条款请分别参阅 [Filide-Font](https://github.com/FloranceYeh/Filide-Font) 与 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 仓库说明。
