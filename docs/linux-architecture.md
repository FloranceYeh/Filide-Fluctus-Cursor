# Linux 平台架构

## 当前状态

Linux 当前接入共享基础：配置、`.ffcpack`、`.ffmpack`、动效计算、像素渲染、设置 GUI、窗口内预览和本地包导入复用 Windows 与 macOS 的共享层。`cursor-platform-linux` 已实现会话检测（区分 X11、Wayland 与未知 Linux 会话）、系统 `curl` HTTPS 拉取（供社区市场使用，含 jsDelivr / GitHub Contents API 回退）、`kdialog`/`zenity` 文件对话框、`xdg-open` 打开目录、诚实的 Wayland 能力探测以及通过 `dlopen` 动态加载的 X11 原型运行时（`--linux-x11-prototype` / `--linux-x11-runtime`）。

`BackendDescriptor` 仍保持 `NativeRuntimePlanned`，`PlatformCapabilities::cursor_overlay` 仍保持 `false`，直至在原生 Xorg 桌面会话完成完整实机验收。Wayland 会话下 `--linux-x11-prototype` 明确拒绝运行并引导使用 `--gui` 或切换至 X11 会话。

除此之外，本仓库在 Arch Linux + KDE Plasma 6 Wayland 上额外实现了基于 KWin 效果插件的桌面会话级动态光标路线：独立 Rust 引擎 `crates/cursor-kwin-engine`、薄显示层 KWin 效果插件 `poc/kwin-effect`、KDE 托盘 `poc/linux-tray` 与用户级桌面集成 `poc/linux-integration`（详见下文「KDE Plasma Wayland（KWin 效果插件路线）」）。该路线不改变共享 CLI 的后端声明：`--capabilities` 仍报告 `NativeRuntimePlanned` 与 `cursor_overlay: false`。

## 分层边界

```text
cursor-core       包、配置、动效状态和策略
cursor-render     场景动画、几何变换和 RGBA 帧
cursor-platform   输入、呈现、服务、能力和坐标契约
cursor-gui        共享设置与窗口内预览
cursor-kwin-engine              KDE Plasma Wayland 侧挂引擎（socket 输入 + 共享内存帧）
cursor-platform-linux           会话检测、curl、对话框、Wayland 能力探测与 X11 原型运行时
poc/kwin-effect                 KWin 效果插件（隐藏系统光标、转发输入、绘制引擎帧）
poc/linux-tray                  KDE 托盘（打开设置、暂停/恢复效果、开机自启）
poc/linux-integration           用户级桌面集成与系统组件安装脚本
```

Linux 后端不应把 X11 的 `Display`、XInput2 事件、Wayland 对象或 compositor 扩展类型带入 `cursor-core`、`cursor-render` 或共享 GUI。平台差异通过 `CursorInput`、`CursorPresenter`、`PlatformServices`、`BackendDescriptor` 和能力集合传递。

## X11 与 Wayland 的区别

### X11

X11 后端需要单独确认：

- 全局指针位置、按钮、滚轮和原生光标角色的输入来源，优先使用 XInput2 或等效的系统事件接口；
- 根窗口坐标、负坐标、多屏 RandR 布局和显示器缩放；
- 透明或合成窗口的呈现方式，以及窗口管理器、合成器、全屏窗口和锁屏时的行为；
- 原生光标隐藏或替换的所有权、退出恢复和异常退出清理。

X11 桌面差异较大，后端能力要按实际会话报告。不能把某个窗口管理器提供的全局光标行为宣称为所有 Linux 环境都支持。

### Wayland

Wayland 客户端通常不能任意读取全局指针位置、捕获其他应用的输入或替换整个桌面的光标。后端必须先确认目标 compositor 和协议扩展实际提供的权限，再决定是否支持：

- pointer constraints、relative pointer 或桌面门户提供的输入能力；
- layer-shell、桌面 shell 扩展或其他受支持的全屏透明呈现能力；
- 光标主题、光标表面和输入捕获的协议范围；
- 锁屏、屏幕共享、远程桌面和应用切换时的恢复语义。

无法获得所需权限时，保留共享设置、预览和本地包工作流，并把动态光标能力报告为不可用。不能通过未声明的 compositor 私有行为绕过这条边界。

## 统一坐标与缩放

共享动效使用逻辑单位。Linux 后端需要在 `CursorInput` 中声明输入倍率，在 `CursorPresenter` 中声明输出倍率，并把桌面协议的位置转换为连续逻辑位置。渲染器最终输出物理像素 RGBA 缓冲区，窗口定位保留桌面协议允许的小数和负坐标。

后端至少需要验证：

1. 多显示器、负坐标和显示器排列变化；
2. fractional scaling、整数缩放和显示器热插拔；
3. 指针热点、窗口定位与输出像素密度的一致性；
4. compositor 重新配置、屏幕锁定、睡眠唤醒和会话重连后的状态恢复。

## 接入顺序

1. 为 X11 或一个明确支持的 Wayland compositor 建立独立 crate，先实现只读输入和测试呈现器。
2. 接入 `SceneAnimator`、`RigVectorRenderer`、`FramePacer` 和 `PresentationGate`，验证包到帧的共享链路。
3. 实现透明窗口或协议表面，并记录线程、事件循环和 compositor 的约束。
4. 实现系统光标所有权、权限撤销、应用切换、锁屏、睡眠唤醒、正常退出和崩溃恢复。
5. 在 `cursor-platform-desktop` 中仅注册实际实现的能力，并为未实现的操作返回明确错误。
6. 在 CI 编译检查之外，保留真实桌面会话的验收记录。X11 和 Wayland 的验收结果分开记录。

## 验收矩阵

| 场景 | X11 | Wayland |
| --- | --- | --- |
| 共享 GUI、配置、包导入和预览 | 目标 | 目标 |
| 全局指针输入 | 需后端实现并按会话验证 | 取决于协议和 compositor |
| 动态光标呈现 | 需验证合成器与窗口管理器 | 需验证 layer-shell 或等效协议 |
| 系统光标隐藏或替换 | 需验证所有权与恢复 | 取决于协议，不能默认支持 |
| 多屏与缩放 | RandR、负坐标和缩放 | compositor 输出与 fractional scaling |
| 锁屏、睡眠唤醒和异常恢复 | 实机验收 | 实机验收 |

在后端完成这些验收前，Linux 的 `BackendDescriptor` 应继续保持 `NativeRuntimePlanned`，而不是报告动态光标已经可用。

## 实机验收记录（2026-12-28，Arch Linux）

### 测试环境

- **系统与内核**：Arch Linux（`Linux arch-lenovo 7.3.11-arch1-2 x86_64`）
- **桌面会话**：KDE Plasma 6 Wayland（`XDG_SESSION_TYPE=wayland`、`XDG_CURRENT_DESKTOP=KDE`、`WAYLAND_DISPLAY=wayland-1`、`kwin_wayland`）
- **X11 兼容层**：rootless `Xwayland`（`DISPLAY=:0`，`_NET_WM_CM_S0` 存在所有者 `0x200006`，`Xft.dpi: 129` ≈ 134% 缩放）；本机未安装原生 `Xorg` / `Xephyr` / `Xvfb`
- **系统工具与运行库**：`curl 8.24.0`、`kdialog 26.12.0`、`xdg-open`、`spectacle`；`libX11.so.6`、`libXfixes.so.3`、`libXext.so.6`、`libXi.so.6`、`libwayland-client.so.0`、`libEGL.so.1`、`libGL.so.1`、`libxkbcommon.so.0`（未安装 `zenity`、`xdotool`）
- **Rust 工具链**：`rustc 1.101.0` / `cargo 1.101.0` / `rustfmt 1.12.0-stable` / `clippy 0.1.101`（`rustup` 用户目录安装）

### 编译与静态检查

在修复以下 Linux 编译/测试/运行时问题后，`Cargo.lock` 保持零改动，三项门禁均退出码 `0`：

- `cargo fmt --all --check`：通过
- `cargo clippy --workspace --all-targets --locked -- -D warnings`：通过（零警告）
- `cargo test --workspace --locked`：通过

本轮发现并修复的问题：

1. `crates/cursor-platform-linux/src/x11.rs`：
   - 修复 union `XEvent` 编译错误 `E0740`（为 `XGenericEventCookie` 派生 `Clone, Copy`）；
   - 清理非 Linux 门控 `use crate::PlatformError`、未使用常量 `LSB_FIRST` 及 5 处 `clippy::manual_c_str_literals`（改为 `c"..."`）；
   - 抽取 `resolve_cursor_kind`，修复 `XFixesCursorImage.name` 非空指针但内容为 `""` 时跳过 `atom` 回退查询的问题（空名称与空 `atom` 仍诚实返回 `CursorKind::UnknownCustom` 让位，不伪装成 `Normal`）；
   - `X11CursorHider::set_hidden(false)` 恢复原生光标时改用 `XSync(display, 0)`，确保退出或断开连接前 X 服务器同步处理 `XFixesShowCursor`。
2. `crates/cursor-platform-linux/src/services.rs`：
   - 修复 `kdialog 26.12.0` `--getsavefilename` 仅传裸文件名导致地址栏解析为 `http: custom-fingerprints.json` 且文件名框为空的问题，改为传入 `<start_dir>/custom-fingerprints.json`（优先 `$HOME`）；
   - 修复旧式 `*.ext|Title` 过滤器在 `kdialog 26.12.0` 丢弃标签的问题，改为 Qt5/Qt6 语法 `Title (*.ext)`，并补充单元测试。
3. `crates/cursor-platform-desktop/src/lib.rs`：非 Linux 门控 `BackendId` 导入，消除 Linux 下 `-D warnings` 未使用导入错误。
4. `crates/cursor-app/src/settings.rs`：为 `load_or_default`、`ConfigWatcher` 及相关导入补全 `target_os = "linux"` `cfg` 门控，使 `linux_runtime.rs` 可正常编译。
5. `crates/cursor-platform-win/src/{http,ipc}.rs`：为 Windows 专用常量与函数补全 `#[cfg(any(windows, test))]` / `#[cfg(windows)]` 门控，使 Linux 上 `cargo clippy --workspace --all-targets --locked -- -D warnings` 零警告通过。
6. `crates/cursor-app/tests/shared_cli.rs`：测试 `XDG_SESSION_TYPE=""` 时移除 `WAYLAND_DISPLAY` 与 `DISPLAY`，避免在真实桌面会话中回退探测为 `LinuxWayland` 导致测试假阴性。

### Wayland 会话验收（KDE Plasma 6 / KWin）

| 项目 | 结果 | 说明 |
| --- | --- | --- |
| `--capabilities` | 通过 | `id: LinuxWayland`、`stage: NativeRuntimePlanned`、`cursor_overlay: false`、`file_dialogs: true`、`https: true` |
| `--linux-x11-prototype --seconds 15` | 通过（预期拒绝） | 退出码 `1`，明确提示 `KDE KWin` 下无法读取全局指针或替换系统光标，并引导使用 `--gui` 或 X11 会话 |
| 社区市场 HTTPS 拉取 | 通过 | 按 `http.rs` 完全相同的 `curl` 参数（强制 HTTPS / 禁降级重定向 / 超时）拉取 `index.json`：`HTTP=200`、`8706 bytes`、`0.215s`，解析 `schema_version=1`、共 `10` 个包 |
| 文件选择对话框（`kdialog 26.12.0`） | 通过 | 截图确认修复后：打开对话框显示 `Fluctus Cursor Pack` 过滤器标签；保存对话框位置栏显示 `> 主文件夹` 且文件名框预填 `custom-fingerprints.json`，stderr 均为空 |
| 打开目录（`xdg-open`） | 通过 | 成功拉起 `/usr/bin/dolphin` 打开测试目录，stdout/stderr 均为空 |
| `--gui` 启动、透明圆角与分数缩放 | 通过 | `Xft.dpi: 129`（≈134%）下 Wayland 与 Xwayland 对比截图均无圆角黑边/伪影，`FilideFontSC` 字体清晰，标准输出/错误日志为空 |
| 窗口尺寸持久化与重启稳定性 | 通过 | 默认尺寸两次启动 `gui_window_size` 均保持 `[960.0, 560.0]` 无漂移；窄尺寸 `[760.0, 560.0]` 布局正常无裁切 |
| 「关于」页布局与诊断 | 单元渲染通过 / 建议人工点开复核 | `about_page_renders_without_panic` 覆盖 `(760,560)`、`(1000,720)`、`(1280,860)` 均通过；由于无 Wayland UI 自动化工具，GUI 默认进入「主题与拓展」，「关于」页、社区市场卡片交互及拖拽缩放/点击文件对话框建议在桌面端快速人工点选复核 |

### Xwayland 兼容层验收（`XDG_SESSION_TYPE=x11`，取消 `WAYLAND_DISPLAY`）

> 注：本节验证的是 KDE Plasma 6 的 rootless `Xwayland` 兼容层，**不等同于原生 Xorg 会话验收**，因此 `BackendDescriptor` 保持 `NativeRuntimePlanned`，`cursor_overlay` 保持 `false`。

| 项目 | 结果 | 说明 |
| --- | --- | --- |
| `--capabilities` | 通过 | `id: LinuxX11`、`stage: NativeRuntimePlanned`、`cursor_overlay: false`、`file_dialogs: true`、`https: true` |
| `--linux-x11-prototype --seconds 15` 定时退出 | 通过（有兼容层限制） | `EXIT_CODE=0`、`ELAPSED_MS=15059`、`scale=1.34`（匹配 `Xft.dpi=129`）、`scroll_xi2=true`、`hide_native=true`、`frames=0`、`yielded=1764`，无 X11 协议错误 |
| 叠加 X11 客户端窗口短测（5s） | 通过（有兼容层限制） | 并行开启 `WINIT_UNIX_BACKEND=x11 --gui` 后运行：`EXIT_CODE=0`、`frames=0`、`yielded=589`；因指针未移动/rootless Xwayland 未暴露 cursor name/atom，持续安全让位 |
| `SIGINT`（Ctrl-C）中断与光标恢复 | 通过 | 3s 后发送 `SIGINT`，`STOP_LATENCY_MS=5`、`EXIT_CODE=0`，输出 `[linux-x11] stopped and restored cursor. frames=0 yielded=352`；退出后只读 `XOpenDisplay`/`XFixesGetCursorImage` 探测显示状态正常 |

### Xephyr 嵌套合成 X11 实机验收（`Xephyr + openbox + picom`）

在本机安装了 `xorg-server-xephyr 26.1.0`、`openbox 3.6.1`、`picom v13` 后，启动独立 `DISPLAY=:2`（`1280×800`，`Xft.dpi: 96`，`Xcursor.theme: breeze_cursors`、`Xcursor.size: 32`，`picom --backend xrender`），并取消 `WAYLAND_DISPLAY` 让 `--gui` 与 `--linux-x11-prototype` 均真正运行在合成 X11 服务器内：

| 项目 | 结果 | 说明 |
| --- | --- | --- |
| 合成器与光标名探测 | 通过 | `_NET_WM_CM_S0` 存在所有者；`XFixesGetCursorImage` 返回 `atom=333 name="left_ptr"`（`40×40`） |
| 15s 定时运行（含平滑扫动指针） | 通过 | `EXIT_CODE=0`、`scale=1.00`、`scroll_xi2=true`、`hide_native=true`、`frames=233`、`yielded=0`，无 X11 协议错误 |
| ARGB 透明叠层与 `picom` 阴影修复 | 通过（修复后复验） | 首次实测发现 `picom v13` 默认规则为 `128×128` 透明叠层绘制方形投影（`_NET_WM_WINDOW_TYPE_DOCK` 与仅设 `_NET_WM_WINDOW_TYPE_DND` / `_COMPTON_SHADOW=0` 均仍有 7px 投影，边沿 RGB `176..254`）；改为 `_NET_WM_WINDOW_TYPE_DND` + `_COMPTON_SHADOW=0` + 零值 `_GTK_FRAME_EXTENTS=[0,0,0,0]` 后，重新编译并从 `~/.local/bin/Filide-Fluctus-Cursor` 复验：`XGetImage` 放大图无方框/无阴影/无模糊/无 R/B 互换，四边 RGB 均为纯白 `(255, 255, 255)` |
| 叠加 X11 GUI 窗口 Z-order | 通过 | `XQueryTree` 确认叠层窗口（`depth=32, override_redirect=1, 128×128`）位于 GUI 窗口之上，矢量光标精准覆盖 `恢复默认` 按钮，背景完全透出 |
| `SIGINT`（Ctrl-C）中断与恢复 | 通过 | 停止延迟 **`3–8 ms`**，`EXIT_CODE=0`，输出 `[linux-x11] stopped and restored cursor. frames=27 yielded=0`；退出后截屏确认叠层完全消失 |

### 尚待原生 Xorg / 真人交互补齐的验收项

1. 原生 Xorg 全屏会话下的多屏 RandR、负坐标、整数/分数缩放热切换、锁屏与睡眠唤醒恢复；
2. 桌面端人工点选 `--gui` 的「社区市场」列表加载与下载安装、「导入光标包/动效包」取消/确定回调、「打开目录」及「关于」页诊断信息与模板交互。

> 说明：单屏合成 X11 渲染、透明度、无阴影、Z-order 与 `SIGINT` 恢复已在 `Xephyr + openbox + picom` 中通过真帧验收，但因本机是 Plasma 6.8 纯 Wayland（无原生 Xorg 桌面会话），按文档边界仍保持 `BackendDescriptor::NativeRuntimePlanned` 与 `PlatformCapabilities::cursor_overlay = false`。

## KDE Plasma Wayland（KWin 效果插件路线）

Wayland 客户端无法替换合成器绘制的系统光标，因此在 KDE Plasma 6（KWin）下采用「KWin 效果插件 + 独立 Rust 引擎」的组合，在桌面会话内部接管全局光标：

```text
KWin 效果插件（poc/kwin-effect，fluctuscursor.so）
  ├─ 隐藏系统光标（effects->hideCursor()）
  ├─ InputEventSpy 收集指针输入 → Unix socket → 引擎
  ├─ 每帧读取共享内存 → KWin 场景图 ImageItem 叠加在指针处
  └─ QProcess 启动 / 回收引擎进程
Rust 引擎（crates/cursor-kwin-engine，fluctuscursor-kwin-engine）
  └─ 复用 cursor-core / cursor-render / FramePacer / PresentationGate，
     读取与设置 GUI 相同的 default-config.json（每 500 ms 热重载）
```

- **传输**：Unix socket `$XDG_RUNTIME_DIR/fluctuscursor-kwin-<kwinpid>.sock`（效果为服务端、引擎为客户端，`[u32 type][u32 len][payload]` 小端分帧；效果→引擎 MOTION/BUTTON/AXIS/KIND/SUSPEND/RESUME/SCALE，引擎→效果 FRAME_READY/YIELD）与共享内存 `$XDG_RUNTIME_DIR/fluctuscursor-kwin-<kwinpid>.shm`（64 字节头 + 3 个 262144 字节槽位，预乘 RGBA8，`seq % 3` 选槽）。
- **让位与层级**：锁屏、`SUSPEND`、未知自定义光标形状或用户关闭 `hide_native_cursor` 时，引擎发送 `YIELD`，效果恢复系统光标并隐藏叠加项；引擎断开或效果析构时同样恢复系统光标。效果的 `ImageItem` 层级置于 `WorkspaceScene::cursorItem()` 之上（`z > 1`），保证在桌面概览 / 窗口视图等全屏 `QuickSceneEffect` 叠加层以及拖拽图标之上依然可见。
- **崩溃隔离**：引擎是独立进程，崩溃或重启不会带走 `kwin_wayland`；效果析构时先关闭 socket 让引擎以 0 退出，再等待/终止子进程。
- **设置**：共享 GUI（`Filide-Fluctus-Cursor --gui`）直接编辑 `~/.config/FilideFluctusCursor/default-config.json`，运行的引擎会在约 1 秒内热重载。托盘 `fluctus-cursor-tray` 提供打开设置、暂停/恢复动态光标（KWin DBus `org.kde.KWin /Effects` `loadEffect`/`unloadEffect`）、开机自启与退出并还原光标（退出前卸载当前会话的 `fluctuscursor` 效果以恢复原生光标）。

### Arch Linux 构建依赖

```bash
sudo pacman -S --needed base-devel rust pkgconf \
    kwin qt6-base qt6-declarative kstatusnotifieritem \
    wayland libxkbcommon mesa libx11 libxi libxcursor libxrandr libxinerama
```

- Rust 编译器：`rust`（或 rustup 的 stable 工具链）。
- 共享 GUI 构建/运行库：`wayland`、`libxkbcommon`、`mesa`、`libx11`、`libxi`、`libxcursor`、`libxrandr`、`libxinerama`（对应 CI 的 Ubuntu 依赖）。
- KWin 效果插件：`kwin`（提供 `/usr/include/kwin` 与 `libkwin.so`）、`qt6-base`、`qt6-declarative`（插件构建脚本用 pkg-config 取 Qt6Core/Gui/Widgets/DBus/Qml/Quick）。
- 托盘与桌面集成：`qt6-base`、`kstatusnotifieritem`，`pkgconf` 与 `gcc`（`base-devel`）。

### 构建与安装

```bash
# 主程序与引擎（release）
cargo build --release --locked -p filide-fluctus-cursor -p cursor-kwin-engine

# KWin 效果插件（输出 poc/kwin-effect/build/fluctuscursor.so）
poc/kwin-effect/build.sh

# KDE 托盘（输出 poc/linux-tray/build/fluctus-cursor-tray）
poc/linux-tray/build.sh

# 用户级桌面集成：托盘、图标、.desktop、托盘自启（无需 root）
poc/linux-integration/install.sh
cp target/release/Filide-Fluctus-Cursor ~/.local/bin/Filide-Fluctus-Cursor

# 系统级组件：引擎与 KWin 效果插件（需要 root）
sudo poc/linux-integration/install-system.sh

# 或一键构建并校验 Arch Linux 安装包（输出到 dist/Filide-Fluctus-Cursor-v<版本>-archlinux-x86_64.pkg.tar.zst 及 .sha256）
./scripts/package-arch.sh
sudo pacman -U dist/Filide-Fluctus-Cursor-v*-archlinux-x86_64.pkg.tar.zst

# 也可以直接在 packaging/arch 内调用 makepkg（使用 Arch 的 rust 包；若使用 rustup 加 --nodeps）
cd packaging/arch && makepkg -f && sudo pacman -U filide-fluctus-cursor-*.pkg.tar.zst
```

启用 / 暂停 / 卸载：

```bash
# 持久启用（写入 ~/.config/kwinrc [Plugins] fluctuscursorEnabled=true）
kwriteconfig6 --file kwinrc --group Plugins --key fluctuscursorEnabled true

# 立即加载 / 卸载当前会话中的效果
qdbus6 org.kde.KWin /Effects loadEffect fluctuscursor
qdbus6 org.kde.KWin /Effects unloadEffect fluctuscursor
qdbus6 org.kde.KWin /Effects isEffectLoaded fluctuscursor
```

- 效果查找引擎的顺序：环境变量 `FLUCTUS_KWIN_ENGINE` → `PATH` 中的 `fluctuscursor-kwin-engine`；配置路径可用 `FLUCTUS_CURSOR_CONFIG` 覆盖。
- 托盘查找设置程序的顺序：`FLUCTUS_CURSOR_APP` → `PATH` 中的 `Filide-Fluctus-Cursor` → `~/.local/bin/Filide-Fluctus-Cursor`。
- **ABI 绑定**：KWin 效果插件与 KWin 版本绑定（当前为 6.8.4），升级 KWin 后需重新构建并安装 `fluctuscursor.so`。
- **热替换限制**：Qt 会把已加载的插件 `.so` 保留在运行中的 `kwin_wayland` 内存里；替换磁盘上的插件文件后，`unloadEffect`/`loadEffect` 仍使用旧代码，需重启 KWin 或重新登录才生效。引擎是每次加载效果时新起的进程，重新加载效果即可生效。
- **单实例与窗口激活**：Linux `--gui` 通过 `$XDG_RUNTIME_DIR/filide-fluctus-cursor-gui.lock` 与 `filide-fluctus-cursor-gui.sock` 维持单实例，重复启动或导入 `.ffcpack`/`.ffmpack` 时转发 `FOCUS`/`IMPORT` 到已有窗口（Wayland 下附带 `RequestUserAttention` 触发 `xdg_activation_v1`）。KDE 托盘使用 `fluctus-cursor-tray.lock` 防多开，对「打开设置」做 400 ms 防抖并优先向现有 GUI socket 发 `FOCUS`，需要新建进程时优先通过 `systemd-run --user --scope --collect` 放入独立 scope，避免退出托盘（`KillMode=control-group`）连带结束设置窗口。应用菜单的 `filide-fluctus-cursor.desktop` 作为统一入口调用 `fluctus-cursor-tray --launch %f`：托盘未运行且 KWin 可用时在后台启动托盘并重新加载 `fluctuscursor` 动态光标效果；托盘已在运行时再次点击则直接打开/聚焦设置窗口（或转发包导入）；非 KDE 环境或效果加载失败时回退为直接打开设置窗口；右键快捷方式菜单保留「打开设置」动作（`[Desktop Action Settings]`）。
- 本路线仅在 KDE Plasma 6 Wayland 下可用；X11 等其他会话使用共享 GUI、X11 原型运行时或原生后端路线。

### 实机验收记录（2026-12-28，Arch Linux + KDE Plasma 6 Wayland）

- **环境**：Arch Linux，`kwin 6.8.4-3`、`plasma-workspace 6.8.4-1`、`qt6-base 6.12.1`、`kstatusnotifieritem 6.33.0`，`WAYLAND_DISPLAY=wayland-1`，eDP-1 逻辑 1746×982 @ 1.1x。
- **插件加载**：`metadata.json` 插件 id 为 `fluctuscursor`（文件名决定）；`qdbus6 org.kde.KWin /Effects loadEffect fluctuscursor` 返回 true，运行中的 `kwin_wayland` 日志出现 `[fluctuscursor] effect loaded` 与 `engine connected`，`isEffectLoaded fluctuscursor` 为 true。
- **引擎**：`fluctuscursor-kwin-engine --socket /run/user/1000/fluctuscursor-kwin-<kwinpid>.sock --shm ...shm` 由效果启动；真实移动/点击/滚轮事件驱动 Filide 光标在 KDE 桌面（含其他应用窗口、设置 GUI）上正常渲染，用户确认「看到了，正常」。
- **设置与热重载**：`Filide-Fluctus-Cursor --gui` 在 KDE Wayland 下正常显示与编辑，保存后引擎日志在 1 秒内出现 `configuration reloaded`，光标外观即时更新。
- **托盘与桌面集成**：`fluctus-cursor-tray` 注册 SNI，菜单可打开设置、暂停/恢复效果（DBus `unloadEffect`/`loadEffect`）、开关托盘自启；`install.sh` 写入 `.desktop`、256×256 图标与 autostart。
- **恢复语义**：效果卸载、引擎断开与屏幕锁定时恢复系统光标；效果析构时引擎 Clean exit（不再出现 `QProcess::Crashed` 日志；修复需重启 KWin/重新登录后加载新插件）。

#### Arch Linux 应用内更新

Arch Linux（`ID=arch` 或 `ID_LIKE=arch`，`x86_64`）且本机具备 `curl`、`pacman`、`pkexec` 与 `tar` 时，`PlatformCapabilities::in_app_update` 为 `true`。更新流程下载 GitHub Release 的 `Filide-Fluctus-Cursor-v<版本>-archlinux-x86_64.pkg.tar.zst` 并校验 SHA-256、`.PKGINFO` 与随包 `usr/share/filide-fluctus-cursor/kwin-abi-version`（旧版发布包缺少该文件时按兼容处理）；检测到 KWin 上游版本不一致或当前程序并非 pacman 包管理时改为打开目录手动处理。校验通过后通过 `pkexec /usr/bin/pacman -U --noconfirm -- <pkg>` 安装，由预复制的更新助手等待旧 GUI 退出后重载 KWin 效果、重启托盘并重开 GUI；若 `fluctuscursor.so` 发生变更，新 GUI 状态栏会提示重新登录或重启 KWin。
