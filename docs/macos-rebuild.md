# macOS 桌面光标原型

`cursor-platform-macos` 在 [M0 共享架构](platform-architecture.md) 上实现 `CursorInput` 和 `CursorPresenter`。`--macos-prototype` 单独启用实验后端。`--gui` 仍用于设置和预览，`--capabilities` 保留 `NativeRuntimePlanned`。普通启动不接管光标。旧实验分支 `feat/macos` 的 `be5aa04` 可供对照。

## 在已登录的桌面上试用

```sh
cargo run --locked -p filide-fluctus-cursor -- --macos-prototype --seconds 15
```

不指定时长时运行 60 秒。按 Control-C、单击菜单栏的 **FFC** 或等待超时可结束。程序还处理 SIGTERM。请先做短时间测试，避免同时启动多个实例。后台隐藏依赖私有接口，尚无崩溃守护。

程序启动时读取共享配置，可用 `--config <文件>` 指定路径。它按配置顺序加载 `.ffcpack` 和 `.ffmpack`，无法读取的包会输出警告。`hide_native_cursor` 设为 `false` 时保留系统光标，同时显示实验浮层，用于对照位置。设置更改后重新启动原型。

## 实现与 Apple 接口依据

- CoreGraphics 提供位置及左、中、右键状态。AppKit 在主线程使用[全局和本地事件监听](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/MonitoringEvents/MonitoringEvents.html)接收滚轮，退出时移除监听。无键盘监听或 AX 角色推断。普通滚轮每单位按 120 换算，精确滚动每点按 12 换算，后者是近似值。按键采样可能漏掉极短点击。
- 每隔约 45 ms 读取 [NSCursor.currentSystem](https://developer.apple.com/documentation/appkit/nscursor/currentsystem)，比对系统模板的 TIFF、逻辑尺寸和热点。新系统的行列及边框缩放选择器按运行时可用性加载。方向取自 Apple SDK 的 `NSCursor.h`。图像相同的不同语义仍可能混淆。Apple 已不推荐全局查询，将来可能始终返回 nil。启动时未匹配则保留系统光标。已知角色切入未知时，需要连续两次独立的 AppKit 采样确认，再释放隐藏计数并让浮层透明。这会为真正的自定义光标增加约一个采样周期的等待。
- `SceneAnimator` 和 `RigVectorRenderer` 使用相同的共享包和动效。浮层是 128 × 128 逻辑点的透明 `NSWindow`，设置 `ignoresMouseEvents`，呈现前再次采样位置。根据指针所在屏幕的缩放选择渲染尺寸，2× 时为 256 × 256 像素。实验循环将 `max_fps` 限制在 30 至 240。提交帧数不代表屏幕刷新次数。
- 首帧上传成功后才尝试隐藏。按 [CGDisplayHideCursor](https://developer.apple.com/documentation/coregraphics/cgdisplayhidecursor(_:)) 和 [CGDisplayShowCursor](https://developer.apple.com/documentation/coregraphics/cgdisplayshowcursor(_:)) 的计数规则，每个实例最多持有一次成功的隐藏。释放失败时保留重试状态。公开隐藏接口通常要求前台应用，后台隐藏通过动态解析的私有 SkyLight 属性 `SetsCursorInBackground` 尝试启用。首次需要隐藏时配置该属性，成功后在同一组连接 ID 上复用。连接改变或隐藏失败时清除缓存。启用失败会返回错误并清理浮层。系统升级可能改变这个行为。
- `Balanced hide count` 仅表示本进程没有未释放的成功隐藏调用。无法据此确定屏幕上是否有双光标。没有用已不受支持的 `CGCursorIsVisible` 判断可见性或重复隐藏。

## 可复现的本机测试

macOS 15 及以上的已登录桌面需要 Python 3、Rust 和含 macOS 15 或更新 SDK 的 Xcode 命令行工具。测试会短时切换系统光标，保持鼠标静止并让测试窗口在前台。窗口失去焦点会提前停止轮换。该测试不在无界面的 CI 中自动执行。

```sh
python3 tests/macos/smoke.py
```

脚本用临时配置加载 `filide-cursor.ffcpack` 和 `fluctus-extra.ffmpack`，分别检查保留与隐藏系统光标两种配置。独立 AppKit 进程直接设置 16 个测试光标，不合成鼠标输入。依次验证箭头、文本、链接、十字、抓手、自定义红圆、列、行、左、上、左上、右上、右下、左下、右、下，最后回到箭头。脚本还检查未知角色让回、超时退出和取得隐藏计数后的 SIGINT 与 SIGTERM。

交互验收时单独运行 `tests/macos/run-fixture.sh`，再从另一终端启动原型。点击、长按、拖动、滚动六个区域，对照窗口下方的 `clicks`、`drags`、`scroll` 与原型日志。检查红圆上是否仅保留原生图像，返回箭头区后是否恢复动效。单击 **FFC** 并检查原生指针是否可见。

## 2026-12-27 验证记录

- Intel x86_64，macOS 26.7.5（25G450），2× Retina。使用 `orderOut` 时在红圆后连续两次检测到额外的 `Normal`。改为切换窗口透明度后，连续三轮顺序匹配。随后加入的 `smoke.py` 在加载外部包的情况下也通过。
- 原型记录过真实按键和滚轮采样。窗口自动化按名称、标识和路径均未取得可用窗口状态，尚未核对目标窗口计数。视觉验收仍需确认原生隐藏、退出恢复、单击菜单栏停止、点击穿透、灵敏度、热点和延迟。模板轮换无法覆盖真实窗口热区、Electron 或特定应用自定义图像。
- 工作区 140 项测试通过。Apple Silicon、Windows GNU 和 Linux GNU 仅通过交叉检查。尚未验收混合缩放、负坐标、Space、全屏、权限变化、切换应用、锁屏、睡眠唤醒和异常退出。Windows 专属的守护、全屏避让等策略没有在原型中实现。


## 2026-12-27 切换卡顿排查

`python3 tests/macos/smoke.py` 用同样的 12 秒时限和轮换序列测试 `hide_native_cursor` 的两个取值。末尾箭头也停留 350 ms，减少窗口关闭后其他应用立即接管的影响。严格检查角色顺序和隐藏、恢复调用次数。运行中单步超过 20 ms 时记录 `slow stage=`，退出时按阶段汇总调用次数、超限次数和最大耗时。`startup_pump` 单独记录首次事件分发。`pump detail` 拆分事件分发、窗口更新、事务提交及释放对象的耗时。`sample detail` 拆分位置、形状和按键，`shape detail` 拆分系统查询和图像指纹。分段时间包含在外层时间中，不应相加。统计无法衡量屏幕实际显示延迟，也不能覆盖线程休眠期间的调度停顿。

在 Intel 2× 桌面上，计时基线 `035f5fc` 的关闭、开启隐藏两组各有一次事件泵超过 20 ms，分别为 37.511 和 31.409 ms。隐藏、恢复最大值分别为 1.074 和 0.042 ms。后续拆分曾记录首帧前分发事件耗时 30.211 ms，同次窗口更新 0.313 ms，事务提交 0.328 ms。另有采样达到 28.113 ms。未复现秒级卡死，尚不能归因于某个 API。多轮测试中出现过漏掉 Text、Pointer 或退出时插入其他角色，原因未确认。不要从单轮通过推断所有应用的映射都稳定。

形状匹配先按尺寸和热点排除无候选项的图像，再对可能匹配的图像执行 TIFF 精确比较。尚未验证私有 `CGSCurrentCursorSeed` 的调用签名与更新语义，未接入。保留每帧的图像上传及手动事件循环中的事务提交，位置不变时跳过窗口移动。

最后一次完整通过的 debug 轮换中，各阶段最大耗时如下，单位为 ms。

| 隐藏原生光标 | 采样 | 渲染 | 呈现 | 运行时事件泵 | 隐藏 | 恢复 |
|---|---:|---:|---:|---:|---:|---:|
| False | 6.474 | 4.242 | 7.941 | 4.402 | — | — |
| True | 9.288 | 3.987 | 8.385 | 6.316 | 1.423 | 0.047 |
