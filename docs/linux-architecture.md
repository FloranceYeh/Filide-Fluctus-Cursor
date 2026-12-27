# Linux 平台架构

## 当前状态

Linux 当前接入共享基础：配置、`.ffcpack`、`.ffmpack`、动效计算、像素渲染、设置 GUI、窗口内预览和本地包导入可以复用 Windows 与 macOS 的共享层。`cursor-platform-desktop` 根据 `XDG_SESSION_TYPE` 区分 X11、Wayland 和未知 Linux 会话，并通过 `BackendDescriptor` 报告原生运行时仍处于计划阶段。

Linux 还没有正式的全局动态光标后端。`cursor-gui` 可以作为设置与预览应用运行，未实现的 HTTPS、系统光标接管和文件对话框能力必须继续返回明确的未支持结果。

## 分层边界

```text
cursor-core       包、配置、动效状态和策略
cursor-render     场景动画、几何变换和 RGBA 帧
cursor-platform   输入、呈现、服务、能力和坐标契约
cursor-gui        共享设置与窗口内预览
cursor-platform-linux-x11       X11 原生输入与呈现（待实现）
cursor-platform-linux-wayland   Wayland 原生输入与呈现（待实现）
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
