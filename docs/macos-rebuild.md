# macOS 桌面光标运行时

`cursor-platform-macos` 在 [M0 共享架构](platform-architecture.md) 上实现 `CursorInput` 和 `CursorPresenter`。无参数启动会创建菜单栏常驻进程并自动启动动态光标，设置窗口、光标渲染和菜单分别运行在独立进程中。右键 **FFC** 可以打开设置、暂停/恢复动态光标、切换主题或退出并还原系统光标；`--gui` 仍可单独打开设置。`--macos-prototype` 保留为限时运行入口（命令行参数名保持兼容），`--capabilities` 报告 `NativeRuntimeAvailable` 与 `cursor_overlay: true`。旧分支 `feat/macos` 的 `be5aa04` 可供对照。

## 构建与验包

本机使用与 Windows 相同的 [Cargo 构建命令](../README.md#快速构建与测试)。[Release 工作流](../.github/workflows/release.yml) 在 macOS 上额外指定 Intel 和 Apple Silicon 两个目标，通过 `lipo` 合并，再打包、签名和归档。版本来自 Cargo，`Info.plist` 的最低系统版本与两个切片的部署目标一致。

将 ZIP 和对应的 `.sha256` 放在同一目录，运行 `shasum -a 256 -c *-macos-universal.zip.sha256` 验证下载。解压后可在该目录执行：

```sh
app='Filide Fluctus Cursor.app'
codesign --verify --strict --all-architectures "$app"
exe="$app/Contents/MacOS/Filide-Fluctus-Cursor"
lipo -archs "$exe"
"$exe" --capabilities
```

签名校验检查包的完整性，不代表已通过 Apple 公证。`lipo` 应列出 `x86_64` 和 `arm64`；运行命令只能测试当前机器实际执行的切片。

## 在已登录的桌面上试用

直接运行本机程序或双击 `.app` 后，菜单栏会出现 **FFC**，动态光标会自动启动。设置窗口关闭后渲染继续运行；选择“暂停动画”会释放原生光标隐藏计数，选择“退出并还原光标”会结束所有子进程并还原系统光标。

用 `--gui` 打开独立设置窗口，不会自动启动 macOS 光标接管。菜单进程只负责常驻、菜单事件和子进程生命周期，配置热加载由渲染进程完成。

设置页中的「指纹映射」提供自定义规则与内置指纹两个页签。单次采集有 3 秒倒计时，连续录制 15 秒时根据 `CGSCurrentCursorSeed` 变化采样；seed 不可用时退回每 250ms 采样。系统模板先于自定义规则匹配，采集和导入都会跳过内置光标；自定义图像按尺寸、热点和像素相似度去重。图像与热点写入配置旁的 `macos-cursor-mappings.json`，运行时会自动热加载。单条图像最多 256×256 像素，文件限制为 4 MiB。该识别链路使用现有的 CGS 私有光标数据接口，macOS 更新后仍需重新验证。

```sh
cargo run --locked -p filide-fluctus-cursor -- --macos-prototype --seconds 15
```

不指定时长时运行 60 秒。按 Control-C、单击菜单栏的 **FFC** 或等待超时可结束。程序还处理 SIGTERM。请先做短时间测试，避免同时启动多个实例。后台隐藏依赖私有接口，尚无崩溃守护。

程序启动时读取共享配置，可用 `--config <文件>` 指定路径。它按配置顺序加载 `.ffcpack` 和 `.ffmpack`，无法读取的包会输出警告。`hide_native_cursor` 设为 `false` 时保留系统光标，同时显示光标浮层，用于对照位置。设置更改后重新启动限时运行流程。

## 实现与 Apple 接口依据

- CoreGraphics 提供位置及左、中、右键状态。AppKit 在主线程使用[全局和本地事件监听](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/MonitoringEvents/MonitoringEvents.html)接收滚轮，退出时移除监听。无键盘监听或 AX 角色推断。普通滚轮每单位按 120 换算，精确滚动每点按 12 换算，后者是近似值。按键采样可能漏掉极短点击。
- 形状识别通过私有 `CGSCurrentCursorSeed` 跳过未变化的采样，通过 `CGSGetGlobalCursorData` 读取光标并与系统模板的尺寸、热点和 RGBA 图像比对。种子不可用时约每 45 ms 查询一次。启动时未匹配则保留系统光标，从已知角色切入未知时需要连续两次独立采样确认。图像相同的不同语义仍可能混淆，私有接口也可能随系统更新而变化。
- `SceneAnimator` 和 `RigVectorRenderer` 使用相同的共享包和动效。浮层是 128 × 128 逻辑点的透明 `NSWindow`，设置 `ignoresMouseEvents`。输入与动画使用逻辑单位，输出倍率独立于用户光标大小。热点和拖尾偏移在渲染边界一起转换为物理像素，`CALayer.contentsScale` 与图像密度保持一致。根据同一个指针采样点所属屏幕选择渲染尺寸，2× 时为 256 × 256 像素。没有拖尾时允许呈现前再次采样位置，若新位置的屏幕倍率与本帧不同则沿用原采样锚点。运行时循环将 `max_fps` 限制在 30 至 240。提交帧数不代表屏幕刷新次数。
- 首帧上传成功后才尝试隐藏。按 [CGDisplayHideCursor](https://developer.apple.com/documentation/coregraphics/cgdisplayhidecursor(_:)) 和 [CGDisplayShowCursor](https://developer.apple.com/documentation/coregraphics/cgdisplayshowcursor(_:)) 的计数规则，每个实例最多持有一次成功的隐藏。释放失败时保留重试状态。公开隐藏接口通常要求前台应用，后台隐藏通过动态解析的私有 SkyLight 属性 `SetsCursorInBackground` 尝试启用。首次需要隐藏时配置该属性，成功后在同一组连接 ID 上复用。连接改变或隐藏失败时清除缓存。启用失败会返回错误并清理浮层。系统升级可能改变这个行为。
- `Balanced hide count` 仅表示本进程没有未释放的成功隐藏调用。无法据此确定屏幕上是否有双光标。没有用已不受支持的 `CGCursorIsVisible` 判断可见性或重复隐藏。

## 可复现的本机测试

macOS 15 及以上的已登录桌面需要 Python 3、Rust 和含 macOS 15 或更新 SDK 的 Xcode 命令行工具。测试会短时切换系统光标，保持鼠标静止并让测试窗口在前台。窗口失去焦点会提前停止轮换。该测试不在无界面的 CI 中自动执行。

```sh
python3 tests/macos/smoke.py
```

脚本用临时配置加载 `filide-cursor.ffcpack` 和 `fluctus-extra.ffmpack`，分别检查保留与隐藏系统光标两种配置。独立 AppKit 进程直接设置 16 个测试光标，不合成鼠标输入。依次验证箭头、文本、链接、十字、抓手、自定义红圆、列、行、左、上、左上、右上、右下、左下、右、下，最后回到箭头。脚本还检查未知角色让回、超时退出和取得隐藏计数后的 SIGINT 与 SIGTERM。

交互验收时单独运行 `tests/macos/run-fixture.sh`，再从另一终端启动限时运行入口。点击、长按、拖动、滚动六个区域，对照窗口下方的 `clicks`、`drags`、`scroll` 与运行日志。检查红圆上是否仅保留原生图像，返回箭头区后是否恢复动效。单击 **FFC** 并检查原生指针是否可见。

## 2026-12-27 验证记录

- Intel x86_64，macOS 26.7.5（25G450），2× Retina。使用 `orderOut` 时在红圆后连续两次检测到额外的 `Normal`。改为切换窗口透明度后，连续三轮顺序匹配。随后加入的 `smoke.py` 在加载外部包的情况下也通过。
- 运行时记录过真实按键和滚轮采样。窗口自动化按名称、标识和路径均未取得可用窗口状态，尚未核对目标窗口计数。视觉验收仍需确认原生隐藏、退出恢复、单击菜单栏停止、点击穿透、灵敏度、热点和延迟。模板轮换无法覆盖真实窗口热区、Electron 或特定应用自定义图像。
- 工作区 140 项测试通过。Apple Silicon、Windows GNU 和 Linux GNU 仅通过交叉检查。尚未验收混合缩放、负坐标、Space、全屏、权限变化、切换应用、锁屏、睡眠唤醒和异常退出。Windows 专属的守护、全屏避让等策略没有在 macOS 后端中实现。


## 2026-12-27 切换卡顿排查

`python3 tests/macos/smoke.py` 用同样的 12 秒时限和轮换序列测试 `hide_native_cursor` 的两个取值。末尾箭头也停留 350 ms，减少窗口关闭后其他应用立即接管的影响。严格检查角色顺序和隐藏、恢复调用次数。运行中单步超过 20 ms 时记录 `slow stage=`，退出时按阶段汇总调用次数、超限次数和最大耗时。`startup_pump` 单独记录首次事件分发。`pump detail` 拆分事件分发、窗口更新、事务提交及释放对象的耗时。`sample detail` 拆分位置、形状和按键，`shape detail` 拆分系统查询和图像指纹。分段时间包含在外层时间中，不应相加。统计无法衡量屏幕实际显示延迟，也不能覆盖线程休眠期间的调度停顿。

在 Intel 2× 桌面上，计时基线 `035f5fc` 的关闭、开启隐藏两组各有一次事件泵超过 20 ms，分别为 37.511 和 31.409 ms。隐藏、恢复最大值分别为 1.074 和 0.042 ms。后续拆分曾记录首帧前分发事件耗时 30.211 ms，同次窗口更新 0.313 ms，事务提交 0.328 ms。另有采样达到 28.113 ms。未复现秒级卡死，尚不能归因于某个 API。多轮测试中出现过漏掉 Text、Pointer 或退出时插入其他角色，原因未确认。不要从单轮通过推断所有应用的映射都稳定。

形状匹配先按尺寸和热点排除无候选项的图像，再对可能匹配的图像执行 TIFF 精确比较。尚未验证私有 `CGSCurrentCursorSeed` 的调用签名与更新语义，未接入。保留每帧的图像上传及手动事件循环中的事务提交，位置不变时跳过窗口移动。

最后一次完整通过的 debug 轮换中，各阶段最大耗时如下，单位为 ms。

| 隐藏原生光标 | 采样 | 渲染 | 呈现 | 运行时事件泵 | 隐藏 | 恢复 |
|---|---:|---:|---:|---:|---:|---:|
| False | 6.474 | 4.242 | 7.941 | 4.402 | — | — |
| True | 9.288 | 3.987 | 8.385 | 6.316 | 1.423 | 0.047 |

## 2026-12-27 逻辑坐标与输出密度归一化

共享动效采用独立的逻辑单位。macOS 一个屏幕 pt 对应一个逻辑单位，Windows 物理像素输入按所在显示器的 DPI / 96 换算。`MotionCoordinates` 累计归一化后的相对位移，并归一化速度，原始桌面位置继续用于显示器选择与窗口定位。用户大小、输出像素密度和 SSAA 分别处理。旧配置与包格式保持兼容，Windows 高 DPI 下的动效速度阈值现在与 100% 缩放一致。

本次修复了 Retina 下拖尾偏移未乘输出倍率的问题，同时补齐位图路径的热点位移。原生帧位置保留浮点数，macOS 窗口尺寸明确使用 pt，图层 `contentsScale` 与上传图像密度一致。延迟采样跨越不同 backing scale 的显示器时，保留本帧采样锚点。有拖尾时关闭延迟采样，以维持路径的桌面相对位置。

验证在 Intel x86_64、macOS 26.7.5、2× Retina 上完成。

- 工作区 150 项测试通过，新增坐标与渲染回归覆盖 1×、1.25×、1.5×、2×，包括速度、负坐标、倍率切换、输入历史重置、拖尾长度与半径、热点、矢量形变、位图、缓存失效及 SSAA。
- `python3 tests/macos/smoke.py` 通过。保留和隐藏原生光标两组各运行相同的 12 秒角色轮换，同时检查外部光标包与动效包加载、未知角色交接及超时退出。SIGINT、SIGTERM 恢复测试也通过。
- 原生窗口日志实测 `128 × 128 pt`，上传图像 `256 × 256 px`，图层 `contentsScale = 2`。测试脚本已把此关系加入断言。
- 本轮 debug 构建保留原生光标时，采样最大 20.476 ms，渲染最大 4.113 ms，呈现最大 6.735 ms。隐藏原生光标时，相应最大值为 9.210、4.001、8.229 ms，隐藏和恢复最大 2.591、0.034 ms。未复现秒级卡死，其成因仍未确认。
- `cargo build --release --locked --offline -p filide-fluctus-cursor` 完成。用 release 程序重复同一套桌面测试，保留和隐藏原生光标、角色顺序、pt/px 关系及两种信号恢复检查全部通过。release 仍记录到一次采样 21.371 ms 和一次呈现 24.936 ms，未出现秒级停顿。
- 工作区 clippy 完成，仍有既有警告。全仓 `cargo fmt --check` 未通过，在 HEAD 临时副本上复核也未通过，包含既有压缩格式。本提交仅整理相关修改附近的格式，避免无关重排。
- Apple Silicon macOS、Windows GNU、Linux GNU 完成工作区全目标交叉检查。它们的原生桌面运行情况尚未验证，Linux 尚无原生光标运行时。

混合缩放多屏的真实跨屏轨迹、真实应用热区、视觉热点对齐、鼠标手感、Space 和睡眠唤醒仍需要对应场景验收。单屏自动轮换与渲染断言不能替代这些验收。隐藏链路的私有 API 与形状匹配限制保持不变。
