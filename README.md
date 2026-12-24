# Filide-Fluctus-Cursor

基于 Rust Cargo Workspace 的 Windows 动态光标覆盖层引擎，直接引用 [Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor) 的矢量光标包。

> *Fluctus*（波动 / 流动）：通过热点锚定二阶弹簧惯性、按键按压回弹与可插拔 SVG 光标包，在不注入目标进程的前提下提供克制、跟手的动态光标体验。

## 工作区结构

```text
crates/
├── cursor-core/          # 纯算法与状态机（#![forbid(unsafe_code)]，跨平台可测）
├── cursor-pack/          # 光标包加载器（原生适配 Filide-Cursor 的 manifest.json）
├── cursor-platform-win/  # 唯一允许 unsafe / Win32 API 的隔离层
├── cursor-render/        # resvg + tiny-skia SVG 渲染器与 Direct2D 占位实现
├── cursor-guard/         # 极简独立崩溃恢复进程（#![forbid(unsafe_code)]）
└── cursor-app/           # 主程序编排（运行时循环、托盘、配置与日志）
```

## 引用 Filide-Cursor 光标包

本仓库不重复拷贝 `Filide-Cursor` 的 SVG 资源，直接通过以下任意一种方式引用 [FloranceYeh/Filide-Cursor](https://github.com/FloranceYeh/Filide-Cursor)：

```powershell
# 方式一（推荐开发时使用）：运行拉取脚本到 assets/packs/Filide-Cursor
pwsh ./scripts/fetch-filide-cursor.ps1

# 方式二：作为 Git Submodule 添加到你自己的仓库
git submodule add https://github.com/FloranceYeh/Filide-Cursor.git assets/packs/Filide-Cursor
```

`cursor-pack` 会直接读取 `Filide-Cursor/manifest.json`，并按 `default-config.json` 中的 `theme`（`light` / `dark`）自动映射 `svg/{theme}/{id}.svg` 与热点坐标。

## 快速命令

```powershell
# 跨平台运行纯逻辑与光标包测试
cargo test -p cursor-core -p cursor-pack

# 格式与静态检查
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Windows Release 构建（包含主程序与恢复守护进程）
cargo build --release -p cursor-app -p cursor-guard
```

参见 [docs/architecture.md](docs/architecture.md) 与 [docs/recovery-protocol.md](docs/recovery-protocol.md)。
