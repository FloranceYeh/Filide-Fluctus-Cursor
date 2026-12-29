# 多平台路线图

## 目标

让 Fluctus 的产品功能和桌面系统底层保持独立。`.ffcpack`、`.ffmpack`、配置、动效、渲染、设置界面和包安装流程由共享层维护。Windows、macOS、Linux X11、Linux Wayland 分别提供输入、呈现、权限、系统光标所有权、事件循环和恢复策略。

这条路线保留实时 Fluctus 动效。系统光标注册可以作为某个平台的实现手段，但不能替代共享动画管线，也不能让共享层依赖私有系统 API。

## 当前基线

- `cursor-core` 保存包模型、配置、输入快照、动效状态和呈现节奏。
- `cursor-render` 保存 `SceneAnimator` 与 `RigVectorRenderer`，可以脱离桌面 API 生成预乘 RGBA 帧。
- `cursor-platform` 保存 `CursorInput`、`CursorPresenter`、`PlatformServices`、能力、诊断、目录和后端描述契约。
- `cursor-platform-desktop` 负责按宿主系统组合服务。Windows 后端继续保留现有运行时、租约、守护进程、提权、DPI、shell 策略和恢复逻辑。
- `cursor-gui` 通过注入的服务完成共享设置、包导入、市场校验和预览。原生设置页面按目标编译。
- macOS 和 Linux 已经可以构建共享 GUI、读取配置和运行窗口内预览。macOS 已提供菜单栏常驻运行时与桌面动态光标，Linux 的正式桌面接管能力仍未开放。

`BackendDescriptor` 是后端状态的预留接口。它区分 Windows、macOS、Linux X11、Linux Wayland 和未知 Linux 会话，也区分共享层可用、原生后端计划中、原生运行时实验性和原生运行时可用。后续原生实现应挂在已有的 `CursorInput` 与 `CursorPresenter` 边界上，不把窗口句柄或平台事件类型带入 `cursor-core`、`cursor-render` 或共享 GUI。

## 里程碑

### M0 共享基础完成

状态为已完成。

- 抽出平台无关的动画、渲染和呈现限频逻辑。
- 引入注入式桌面服务，统一配置目录、缓存目录、日志目录、文件选择、打开目录、诊断和网络能力。
- 保留 Windows 原生光标恢复、安全边界、崩溃守护和现有 GUI 行为。
- 建立真实包到动画到像素帧到呈现器的自动化链路测试。
- 建立 Windows、macOS、Ubuntu 的 CI 检查矩阵。

### M1 Windows 回归收口

状态为进行中。

- 在真实 Windows 10 和 Windows 11 上验证主循环、托盘、UAC、提权桌面、全屏、切换用户输入桌面和异常退出恢复。
- 验证多显示器、负坐标、Per-Monitor DPI V2、刷新率变化和光标热点。
- 运行现有指纹采集、扩展光标映射、文件关联和市场下载回归。
- 把 CI 通过和真实桌面验收分别记录，交叉编译不能替代原生运行验证。

### M2 macOS 原生后端

状态为已完成：`BackendStage::NativeRuntimeAvailable`，菜单栏常驻运行时与动态光标已接入，`cursor_overlay: true`。详见 [本机验证记录](macos-rebuild.md)。

- 已接入独立 `cursor-platform-macos` 后端、共享包、动画、透明窗口、角色匹配和正常退出恢复。
- 持续验证真实窗口热区、逻辑点与 Retina 缩放、热点和多屏坐标。
- 持续验证后台隐藏可靠性，处理权限变化、应用切换、Space、睡眠唤醒和异常退出恢复。
- 在 Intel Mac 和 Apple Silicon 上分别完成真机验收。

### M3 Linux X11 原生后端

状态为已预留，未实现。

- 明确 X11 输入源、桌面坐标、XInput2 事件和屏幕缩放策略。
- 实现窗口呈现、系统光标隐藏或替换、窗口管理器兼容性和恢复。
- 验证 X11 多屏、负坐标、合成器、全屏、锁屏和应用切换。
- 将 X11 特有能力单独报告，不把它们宣称为全部 Linux 能力。

### M4 Linux Wayland 原生后端

状态为已预留，未实现。

- 先按 compositor 和协议能力确定可行范围，不假设 Wayland 会话拥有全局光标控制权限。
- 优先评估桌面门户、layer-shell、输入捕获和合成器扩展的实际可用性。
- 将不可用操作返回明确错误，保留共享 GUI、预览和本地包工作流。
- 在至少一个主流 compositor 上完成输入、呈现、缩放和恢复验收，再扩展其他环境。

### M5 共享桌面服务补齐

状态为计划中。

- 为 macOS 和 Linux 接入满足大小限制、HTTPS-only、有限超时和安全重定向约束的网络服务。
- 为 Linux 接入桌面门户文件选择，保留导入参数、拖放和本地目录作为无门户时的工作流。
- 按能力显示市场、文件对话框、启动注册、快捷键、捕获排除和提权设置。
- 不为了统一 API 而虚构各系统不存在的能力。

### M6 发布与兼容性

状态为计划中。

- 将共享测试、平台交叉编译、原生桌面验收和恢复演练分成独立门槛。
- 为每个后端记录支持的系统版本、桌面协议、权限、显示缩放和已知限制。
- 在发布说明中区分共享功能状态与系统光标接管状态。

## 每个原生后端的完成标准

1. `CursorInput` 和 `CursorPresenter` 已实现，并能使用相同包与 `SceneAnimator` 产生实时画面。
2. 坐标单位、缩放、热点、负坐标、多屏和晚采样行为有自动化或真机测试。
3. 初始化失败、权限撤销、应用切换、锁屏、睡眠唤醒、正常退出和崩溃恢复都不会遗留隐藏或替换后的系统光标。
4. `BackendDescriptor` 与 `PlatformCapabilities` 只报告已经实现的能力。
5. 共享 GUI、配置和包格式无需平台分支即可工作。平台专属设置放在后端页面或后端扩展中。
6. 真实系统验收记录与交叉编译结果同时保留。

## 当前验证边界

本轮已验证共享算法、真实内置包、动画光栅化、GUI 注入服务、目录解析、错误和取消处理，以及 Windows、macOS、Linux 目标的构建路径。Intel Mac 已验证限时运行的模板轮换、未知角色回退和隐藏计数释放。macOS 的更多真机场景验收、Linux 桌面接管、真实 Windows、X11、Wayland 桌面完整运行验收仍待完成。

## M0 变更与回退记录

2026-12-27 在 `refactor/macos-platform` 上从 `v1.6.1`（`9f9ea1c`）开始拆分。旧分支 `feat/macos` 的 `be5aa04` 仅作参考。下表按提交顺序排列，每次依赖变化都附带对应的 `Cargo.lock`。

| 提交 | 范围 | 回退时的依赖 |
| --- | --- | --- |
| `6f070d8` | 平台契约、桌面服务、Windows 适配和路径 | 渲染集成测试、GUI、应用入口依赖该层，最后撤销 |
| `eafa25e` | 共享场景动画、呈现节奏和真实包测试 | 先撤销应用接入 |
| `63beafe` | GUI 服务注入、能力开关与包安装测试 | 先撤销应用接入 |
| `978d957` | Windows 运行循环接入、非 Windows 启动行为及 CLI 回归测试 | 可先退到 `63beafe` 排查运行循环问题 |
| `d46e3b5` | 三平台检查矩阵与发布测试 | 撤销应用入口前同步撤销依赖 `--capabilities` 的检查 |
| `docs: record platform roadmap and rollback checkpoints` | 本路线图、架构说明与 macOS 验收清单 | 本轮终点，撤销文档不影响程序 |

### 本地验证记录

- Intel Mac 上执行 `cargo test --workspace --locked --offline`，130 个测试全部通过。内存呈现测试使用真实内置包生成 180 帧，未接管系统光标。
- `cargo check --workspace --all-targets --locked --offline` 在本机和指定 `--target x86_64-pc-windows-gnu`、`--target x86_64-unknown-linux-gnu` 时均通过。Windows 和 Linux 仅做编译检查。
- `--capabilities` 报告 macOS 为 `NativeRuntimePlanned`，`--once` 退出码为 1 并提示可用入口。普通构建曾因 `ConfigWatcher` 的实现缺少条件编译而失败，已在 `978d957` 对齐类型和实现的编译条件，并加入启动实际二进制文件的测试。
- Clippy 通过，仍有警告。本轮修改的 Rust 文件通过 rustfmt 检查。全工作区格式检查仍有未改动文件的既有差异。远程 CI 和原生桌面验收待执行。

### 如何回退

仅需查看或复测旧实现时，可在干净工作区用 `git switch -c inspect/pre-platform 9f9ea1c` 建立独立分支，保留重构分支。若要保留提交历史并整体撤销，在包含本轮原始提交的分支上先确认工作区干净，并检查下面列出的范围恰好只有表中六条提交。后续提交若依赖这些接口，需要先处理依赖。合并时若已压缩提交，改用实际合入的提交号。

```bash
git status --short
end=$(git log -1 --format=%H --fixed-strings --grep='docs: record platform roadmap and rollback checkpoints' -- docs/roadmap.md)
git log --oneline "9f9ea1c..${end:?}"
```

以下命令用于分支顶端恰好是本轮终点的情况。最后一步对比暂存区与原版本的全部文件，只有完全一致才提交。若有后续开发，请保留后续改动并单独评审差异。若发生冲突且决定放弃本次撤销，在撤销序列仍进行时执行 `git revert --abort`。

```bash
git switch -c rollback/platform-m0
git revert --no-commit "9f9ea1c..${end:?}"
git diff --cached --stat
git diff --cached --exit-code 9f9ea1c -- && git commit -m "revert: roll back the M0 platform refactor"
```

本轮在临时克隆中演练了整组撤销，暂存区文件树与 `9f9ea1c` 完全一致。旧版 `pack_io.rs` 的文件末尾含空行，恢复基线时保留该空行。

后续里程碑在各自的提交说明中记录变更范围、验证环境、未覆盖场景和回退依赖。将原生光标接管与恢复作为同一验收单元，单独记录真机结果。

## M2 回退记录

当前实现已把 macOS 原生运行时接入菜单栏常驻流程：菜单进程管理设置子进程和渲染子进程，设置窗口关闭不会结束渲染，退出路径通过关闭控制管道释放隐藏助手并恢复系统光标。`BackendStage::NativeRuntimeAvailable` 和 `cursor_overlay: true` 表示该能力已作为正式运行时接入；跨应用映射、私有隐藏接口与多屏场景仍需按系统版本持续验证，详见 [macOS 后端验证](macos-rebuild.md)。

2026-12-27 的 `a6f1672` 在 `de4bcbe` 上加入独立后端、限时入口和依赖锁定。后续的 `test(macos): exercise pack loading, role transitions and cursor release` 加入独立测试窗口、脚本与验收文档。需要整体撤销时先停止运行时，确认工作区干净并检查后续依赖，再按从新到旧的顺序分别用 `git revert` 撤销测试与实现。仅停用限时入口时省略 `--macos-prototype` 即可。

## 仓库格式与 lint 维护记录

2026-12-27 清理坐标归一化验证时发现的全仓格式差异和 Clippy 警告。本轮范围涵盖已暴露的维护问题，后续原生功能验收仍按各平台里程碑推进。

### 提交与范围

| 提交 | 维护内容 |
| --- | --- |
| `abc6cfb` | 独立应用全工作区 rustfmt，便于单独检查和回退格式变化 |
| `09c9b30` | 修正 Windows 条件编译、函数指针类型标注、渲染缓存访问、GUI 无用参数和测试错误处理，增加形状切换缓存像素回归测试 |
| `ci: enforce formatting and warning-free platform checks` | 三平台 CI 加入格式检查和 `-D warnings`，同步代理指南与本维护记录 |

已有测试中用于确认夹具和必需值的 `unwrap`、`expect` 保留在具体测试函数内，并附有局部 Clippy 豁免及说明。生产代码未增加警告豁免，工作区也未全局放宽 lint。本轮未修改依赖和锁文件。

### 验证结果

- `cargo fmt --all --check` 和 `git diff --check` 通过。
- Intel macOS 上 `cargo test --workspace --locked --offline` 通过，共 151 个测试，无失败。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 本机通过。显式指定 `x86_64-apple-darwin`、`aarch64-apple-darwin`、`x86_64-pc-windows-gnu` 和 `x86_64-unknown-linux-gnu` 的同等检查均通过。
- `cargo build --workspace --release --locked --offline` 在 Intel macOS 上通过。
- `python3 tests/macos/smoke.py` 通过，覆盖真实光标包和动效包、角色序列、未知自定义光标让出、原生隐藏开关、隐藏计数平衡，以及超时、SIGINT 和 SIGTERM 恢复。测试验证 128×128 pt 窗口对应 2× 下的 256×256 px 栅格。
- 本次冒烟测试未观察到秒级阻塞。隐藏开启时，采样、渲染和呈现的最大耗时分别约为 10.93 ms、3.97 ms 和 9.16 ms，启动事件泵仍记录到约 29 至 37 ms 的慢调用。

跨目标 Clippy 覆盖编译与静态检查。Apple Silicon、Windows 和 Linux 的原生桌面运行，以及任意第三方应用映射、物理鼠标灵敏度和真实混合 DPI 多显示器行为，仍需对应环境验收。更新后的远程 CI 待推送后执行。

### 回退顺序

需要撤销本轮时，先检查后续提交的依赖并确认工作区干净，再依次撤销 CI 门槛提交、`09c9b30` 代码修复，最后按需撤销 `abc6cfb` 格式整理。使用 `git revert` 保留维护历史。坐标归一化提交 `92cabd3` 属于前一轮功能修复，本轮回退范围不包含该提交。
