# Filide Fluctus Cursor 重构日志

## 基线

- 日期：2026-12-28
- 分支：`refactor/cleanup-roadmap`
- 回退 tag：`backup/pre-refactor`
- 实际基准：`7fc371a` (`fix(macos): accept padded github contents responses`)
- `origin/main`：`441fe50`
- 说明：附件路线图以 `441fe50` 为基准，但当前仓库已经包含两个后续 macOS 修复提交。本次重构从当前 HEAD 开始，保留这些提交，不回退或覆盖它们。
- 平台：macOS 26.7.5，`x86_64-apple-darwin`
- Rust：`rustc 1.101.0`，Cargo `1.101.0`

## 基线门禁

以下命令均在 `7fc371a` 上通过：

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
| C11 | 延期 | — | 当前为 macOS 环境，未修改 Windows 原生轮询；待 Windows 原生门禁环境单独拆分和验证 |
| C12 | 已完成 | `4a2f136` | 新增 `CONTRIBUTING.md` 与 `docs/linux-architecture.md`，并补充架构文档交叉链接 |

## 执行规则

- 每个编号使用一个独立 Conventional Commit。
- 每个提交前运行该步骤规定的格式、编译、测试和 Clippy 门禁。
- 不修改 `cursor-core`、`cursor-platform`、`cursor-platform-desktop` 的稳态契约与算法区域。
- 不修改包格式、配置 schema、CLI 参数语义、Windows 圆角修复或 macOS 隐藏光标子进程机制。
- 同一提交连续两次修复仍无法通过门禁时，回滚该提交并在本文件记录原因。
