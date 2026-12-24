# Filide-Fluctus-Cursor

基于 Rust Cargo Workspace 的 Windows 动态光标覆盖层引擎，面向自定义 SVG 光标包（例如 **FIlide Cursor**）设计。

> *Fluctus*（波动 / 流动）：通过热点锚定二阶弹簧惯性、按键按压回弹与可插拔 SVG 光标包，在不注入目标进程的前提下提供克制、跟手的动态光标体验。

## 工作区结构

```text
crates/
├── cursor-core/          # 纯算法与状态机（#![forbid(unsafe_code)]，跨平台可测）
├── cursor-pack/          # 光标包 manifest.json 与 SVG 加载（#![forbid(unsafe_code)]）
├── cursor-platform-win/  # 唯一允许 unsafe / Win32 API 的隔离层
├── cursor-render/        # 渲染后端抽象、矩阵变换缓存与 Direct2D 占位实现
├── cursor-guard/         # 极简独立崩溃恢复进程（等待主进程退出后还原系统光标）
└── cursor-app/           # 主程序编排（运行时循环、托盘、配置与日志）
```

## 快速命令

```bash
# 跨平台运行纯逻辑与光标包测试
cargo test -p cursor-core -p cursor-pack

# 格式与静态检查
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Windows Release 构建（包含主程序与恢复守护进程）
cargo build --release -p cursor-app -p cursor-guard
```

## 当前状态

已完成完整工程骨架与 `cursor-core` 核心算法（状态机、弹簧、防坍缩锚定惯性、晃动寻针、帧率休眠、避让策略与配置 Schema）以及 `cursor-pack` 基础清单/SVG 解析；Windows 平台 API 与 Direct2D 渲染层已按模块边界搭建好接口，待在 Windows 环境接入 `windows` crate 实现。

参见 [docs/architecture.md](docs/architecture.md) 与 [docs/recovery-protocol.md](docs/recovery-protocol.md)。
