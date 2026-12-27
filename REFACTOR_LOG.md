# Filide Fluctus Cursor 重构日志

## 基线

- 日期：2026-12-28
- 分支：`refactor/cleanup-roadmap`
- 回退 tag：`backup/pre-refactor`
- 实际基准：`3f8a7dd` (`docs: add contribution and linux architecture guides`)
- `origin/main`：`441fe50`
- 说明：附件路线图以 `441fe50` 为基准，但当前仓库已经包含两个后续 macOS 修复提交。本次重构从当前 HEAD 开始，保留这些提交，不回退或覆盖它们。
- 平台：macOS 26.7.5，`x86_64-apple-darwin`
- Rust：`rustc 1.101.0`，Cargo `1.101.0`

## 基线门禁

本次 Windows 验证基于 `3f8a7dd`，C11 后复跑 GUI 定向门禁。

| 命令 | 结果 | 说明 |
| --- | --- | --- |
| `cargo fmt --all --check` | 未通过 | Windows 检出文件的换行与 `rustfmt.toml` 的 Unix 要求不一致；覆盖 workspace 多个 crate，未批量改写无关文件 |
| `cargo check --workspace --all-targets --locked` | 通过 | 有 macOS 未使用变量和 Windows unreachable 警告 |
| `cargo test --workspace --locked` | 通过 | 164 passed，0 failed，2 ignored（需要交互 Windows 桌面） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 未通过 | `cursor-platform-macos` 的 unused variable 与 needless return；该目录在本任务禁止修改范围内 |
| `cargo run -p filide-fluctus-cursor --locked -- --capabilities` | 通过 | Windows backend，能力输出正常 |
| `cargo fmt --check -p cursor-gui` | 未通过 | 同一检出换行差异，报错文件为 GUI crate 中未改动的既有文件 |
| `cargo clippy -p cursor-gui --all-targets --locked -- -D warnings` | 通过 | C11 后复跑 |
| `cargo test -p cursor-gui --locked --quiet` | 通过 | C11 后 26 passed |

GUI 冒烟启动命令成功编译并运行，但系统窗口清单未出现设置窗口，无法目视确认 14 px 圆角、边缘留白或最小化/关闭按钮。

既有 macOS 基线记录：

```text
cargo fmt --all --check                         PASS
cargo check --workspace --all-targets --locked  PASS
cargo test --workspace --locked --quiet         PASS
cargo clippy --workspace --all-targets --locked -- -D warnings  PASS
```

workspace 测试共通过 156 个非空测试用例，0 失败。测试分组包含：

| 组件 | 通过数 |
| --- | ---: |
| cursor-core | 56 |
| cursor-guard | 1 |
| cursor-gui | 26 |
| cursor-platform | 5 |
| cursor-platform-desktop | 2 |
| cursor-app | 13 + 2 |
| cursor-platform-win | 23 |
| cursor-render | 10 + 4 + 1 |
| 其他空测试目标 | 0 |

## 提交状态

| 编号 | 状态 | 提交 | 说明 |
| --- | --- | --- | --- |
| C01 | 已完成 | `d67f305` | 建立分支、回退 tag、记录基线 |
| C02 | 已完成 | `087090e` | Windows 模块命名对称化；门禁通过 |
| C03 | 已完成 | `429f7c7` | `macos_prototype` 改名为 `macos_runtime`；CLI 参数保持兼容 |
| C04 | 已完成 | `0689edf` | 移除无引用 D2D 占位实现；`cursor-render` 门禁通过 |
| C05 | 已完成 | `2662e36` | 集中 GUI 壳层布局常量；数值保持 14/18/40/176 |
| C06 | 已完成 | `157822f` | 抽取 `LaunchMode` 启动分发并补充路由测试 |
| C07 | 已完成 | `e3aa5a4` | 抽取 `SessionCommand`；保持 `G/R/F/T` 字节协议 |
| C08 | 已完成 | `7436461` | 文档记录独立入口与 `parse_arg` 保持本地的理由；门禁通过 |
| C09 | 已完成 | `4bfa5f0` | 拆出 `cursor-gui/src/launch.rs`，保留 GUI 公开入口和 signal 路径兼容；门禁通过 |
| C10 | 已完成 | `e683512` | 拆出 `cursor-gui/src/shell.rs`，保留背景层、面板、弹窗和前景边框绘制顺序；门禁通过 |
| C11 | 已完成 | `391dfa3` | 将指纹状态信号文件读取及 250ms 配置轮询原样拆至 Windows 专用 `win_polling.rs`；GUI Clippy 和测试通过，fmt 被既有换行差异阻塞 |
| C12 | 已完成 | `3f8a7dd` | 新增 `CONTRIBUTING.md` 与 `docs/linux-architecture.md`，并补充架构文档交叉链接 |

## 执行规则

- 每个编号使用一个独立 Conventional Commit。
- 每个提交前运行该步骤规定的格式、编译、测试和 Clippy 门禁。
- 不修改 `cursor-core`、`cursor-platform`、`cursor-platform-desktop` 的稳态契约与算法区域。
- 不修改包格式、配置 schema、CLI 参数语义、Windows 圆角修复或 macOS 隐藏光标子进程机制。
- 同一提交连续两次修复仍无法通过门禁时，回滚该提交并在本文件记录原因。
