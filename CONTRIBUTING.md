# 贡献指南

感谢参与 Filide Fluctus Cursor。项目使用 GPL-3.0-only，提交代码前请保留现有的跨平台边界：包格式、配置、动效和渲染属于共享层，系统输入、光标所有权、窗口、权限和恢复属于平台后端。

## 开始开发

仓库要求 Rust stable、Rust 2021、rustfmt 和 Clippy。先在仓库根目录确认工具链可用：

```shell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

### 提交前自动格式化

仓库内置了 pre-commit 钩子 `.githooks/pre-commit`，提交时会执行 `cargo fmt --all --check`，格式不合格会直接阻止提交。每个克隆只需启用一次：

```shell
git config core.hooksPath .githooks
```

如果不想启用钩子，也可以在提交前手动运行 `cargo fmt --all`。

### 调试模式与自动重启

从仓库根目录启动源码监听，保存改动后会增量构建并在成功时重启调试程序；Linux 可传 `--gui` 打开设置窗口。

```shell
# macOS / Linux
scripts/dev.sh
scripts/dev.sh --gui

# Windows PowerShell
pwsh -File scripts/dev.ps1
pwsh -File scripts/dev.ps1 --gui
```

桌面运行时需要在目标系统上验证。macOS 和 Linux 可以构建共享设置界面与窗口内预览；Windows 原生光标、托盘、提权、守护进程和指纹功能需要 Windows 实机。Linux 原生光标接管仍按 X11 或 Wayland 会话分别评估，编译通过不代表系统桌面能力已实现。

## 修改边界

- 新的包、配置、动效、坐标归一化和渲染规则放在 `cursor-core` 或 `cursor-render`，不得引入原生句柄。
- 输入、呈现、桌面服务、能力和诊断通过 `cursor-platform` 的契约传递。
- 宿主服务组合放在 `cursor-platform-desktop`；系统 API 放在对应的 `cursor-platform-*` 后端。
- 共享设置页面放在 `cursor-gui/src/pages/`，通用控件放在 `widgets.rs`，启动和窗口壳层分别放在 `launch.rs` 与 `shell.rs`。
- 社区包下载必须继续执行 HTTPS、大小限制、JSON 校验、路径遍历防护、摘要校验和原子安装。
- 不把本地绝对路径、用户名、密钥或权限细节写入诊断文本和 GitHub Issue URL。

## 提交与验证

每个提交只包含一个可回退的主题，并使用 Conventional Commits，例如：

```text
feat(gui): add a settings page
fix(macos): restore cursor ownership on exit
refactor(platform): split native service composition
docs: update platform architecture
```

不要提交 `target/`、`scripts/__pycache__/`、本地配置或生成的诊断文件。修改完成后说明改动范围、运行过的门禁以及仍需目标系统实机验证的部分。发布版本还要同步更新 `Cargo.toml`、`Cargo.lock` 和 `CHANGELOG.md`。

## 平台变更

平台后端必须报告真实能力。无法获得全局光标控制、网络、文件对话框或权限时返回明确的 `Unsupported` 或失败结果，保留共享 GUI、预览和本地包工作流。跨平台设计约束见 [`docs/platform-architecture.md`](docs/platform-architecture.md)，Linux 会话约束见 [`docs/linux-architecture.md`](docs/linux-architecture.md)。
