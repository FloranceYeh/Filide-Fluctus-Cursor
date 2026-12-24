# Filide-Fluctus-Cursor

基于 Rust Cargo Workspace 的 Windows 动态光标覆盖层引擎，使用 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 原版矢量光标（**FIlide Cursor**）。

> *Fluctus*（波动 / 流动）：在不注入目标进程的前提下，静止时 1:1 还原 **FIlide Cursor** 原版矢量形状，运动时围绕 `CursorRig`（热点、中心、中轴）驱动热点锚定惯性变形、独立三键点击动画与极光绿流光动效。

## 核心特性

- **原版 SVG 构建期代码生成（1:1 还原）**：通过 `scripts/codegen_cursor_paths.py` 将 `assets/packs/Filide-Cursor/svg/{light,dark}/*.svg`（13 种光标 × 双主题）直接编译为 `crates/cursor-render/src/generated_paths.rs` 的精确贝塞尔控制点常量表，由 `RigVectorRenderer`（`tiny-skia`）零运行时解析渲染。
- **动态与曲线可定制**：
  - **移动动效种类**：支持 `锚定拖拽`（热点固定、尾部阻尼滞后）、`弹性弯折`（增强弯折与速度拉伸）、`轻盈倾侧`（刚性轻倾）、`转向跟随`（围绕热点实时旋转指向移动方向，停止后平滑回正）与 `关闭`。
  - **响应曲线**：支持 `线性`、`EaseOut`、`EaseInOut`、`清脆弹簧`、`Q 弹过冲`，并在 GUI 内实时预览曲线形态。
  - **左 / 中 / 右三键独立动画**：每个按键可分别配置动效种类（`轴向按压`、`中心收缩`、`侧翼内收`、`轻旋点按`、`无`）、响应曲线与独立强度（`0× ~ 2×`）。
  - **连续状态流光**：在 `Wait` 与 `Progress` 光标上保留并实时驱动极光绿 `stroke-dasharray` 扫掠动画。
- **单可执行文件架构**：统一构建为单个 `Filide-Fluctus-Cursor.exe`，内部通过 `--gui` 与 `--guard` 参数自拉起设置界面与崩溃恢复守护进程。
- **独立托盘线程与 MD3 设置界面**：托盘图标运行在独立线程，右键菜单不阻塞光标渲染循环；设置面板采用 Material Design 3 极光绿风格，无原生边框标题栏与主窗口无缝衔接，内嵌裁剪版 `FilideFontSC` CJK 字体，支持浅/深双色模式与配置热重载。

## 工作区结构

```text
crates/
├── cursor-core/          # 纯算法、配置、状态机与 CursorRig（#![forbid(unsafe_code)]）
├── cursor-pack/          # 光标包 manifest 加载器
├── cursor-platform-win/  # 唯一允许 unsafe / Win32 API 的隔离层（覆盖层、备份恢复、UIPI 避让）
├── cursor-render/        # RigVectorRenderer、代码生成贝塞尔表与渲染抽象
├── cursor-gui/           # eframe / egui MD3 设置界面（内嵌裁剪版 FilideFontSC）
├── cursor-guard/         # 独立崩溃恢复逻辑
└── cursor-app/           # 统一入口（主循环、托盘线程、--gui / --guard 分发与日志）
```

## 快速命令

```powershell
# 更新原版 SVG 后重新生成贝塞尔控制点常量表
python scripts/codegen_cursor_paths.py

# 修改 GUI 中文文案后重新裁剪内嵌字体（需先准备 FilideFontSC-Regular.ttf）
python scripts/subset_gui_font.py

# 跨平台运行纯逻辑与光标包测试
cargo test -p cursor-core -p cursor-pack

# 格式与静态检查
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Windows 单文件 Release 构建（输出 target/release/Filide-Fluctus-Cursor.exe）
cargo build --release -p cursor-app
```

## 日志与备份路径

- 运行日志：`%LOCALAPPDATA%\FilideFluctusCursor\app.log`
- 原生光标方案备份：`%LOCALAPPDATA%\FilideFluctusCursor\cursor-scheme-backup.json`

更多设计细节参见 [docs/architecture.md](docs/architecture.md) 与 [docs/recovery-protocol.md](docs/recovery-protocol.md)。
