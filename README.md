# Filide Fluctus Cursor

中文 | [English](README.en.md)

![Filide Fluctus Cursor Banner](assets/promo/hero-banner.png)

**Filide Fluctus Cursor**（简称 **Fluctus Cursor**）让 [Filide Cursor](https://github.com/FloranceYeh/Filide-Cursor) 的矢量光标随日常操作动起来。指针移动时，光标可以拖曳、弯折或随方向转动；切换光标时可以平滑变形；点击、双击、长按和滚动也都有对应动画。所有效果都能在设置里预览和调整。

项目内置 30 种浅色与深色光标角色，并提供多种移动、切换和交互动效。你可以叠加不同光标包与动效包，自选主题色，启用路径级光标反色，录制特殊光标并映射到喜欢的角色。还支持浏览社区市场、预览并安装社区拓展包。

Windows 提供完整的系统光标运行时。macOS 提供菜单栏运行时，启动时会自动启用动态光标。Linux 可使用设置、管理本地包并体验窗口内预览；在 KDE Plasma 6 Wayland 下另有基于 KWin 效果插件的全局动态光标路线（独立引擎进程 + 薄效果插件 + KDE 托盘），并通过 `packaging/arch/PKGBUILD` 与 `scripts/package-arch.sh` 面向 Arch Linux 构建安装包。其他 Linux 会话暂无系统光标运行时。平台支持范围和后端状态见[跨平台架构说明](docs/platform-architecture.md)与 [Linux 架构](docs/linux-architecture.md)。

> **Fluctus 交流群**　欢迎加入交流QQ群聊 **`1064359794`**，反馈问题、交流包制作与使用心得。

## 效果预览

![动态演示，PathMorph 轮廓变形、流光扫掠与滚轮旋转](assets/promo/motion-morph-demo.gif)

![移动动效演示，锚定拖拽、弹性弯折、轻盈倾侧与转向跟随](assets/promo/move-animation-demo.gif)

![左 / 中 / 右三键独立点击动效](assets/promo/click-animation-demo.gif)

![实时种子色切换演示](assets/promo/seed-cycle-demo.gif)

![拖拽 .ffcpack 光标包一键导入热切换](assets/promo/ffcpack-import-demo.gif)

![拖拽 .ffmpack 动效包一键导入热切换](assets/promo/ffmpack-import-demo.gif)

![社区市场，分页浏览、异步预览与一键安装](assets/promo/marketplace-demo.png)

![桌面多平台光标指纹与形状映射演示](assets/promo/fingerprint-mapping-demo.gif)

以上为效果示意。横幅、轮廓变形、点击和种子色演示由 [宣传素材脚本](scripts/generate_promo_assets.py) 生成。另有 [包导入演示脚本](scripts/generate_pack_import_gifs.py) 和 [社区市场宣传图脚本](scripts/generate_marketplace_promo.py)。

## 核心特性

- **主题与显示**　「主题与拓展」页拆分为 **「主题与显示」**、**「光标包」**、**「动效包」** 和 **「挂件包」** 四张独立卡片。「主题与显示」集中管理明暗主题、隐藏系统原生光标、系统界面备用模式、全局光标大小与静态回退光标同步。
- **光标包与能力体系**　内置 **Filide Cursor**（`.ffcpack`），包含 30 种光标角色（浅色 30 + 深色 30）。支持叠加多个光标包，后启用的包覆盖同名角色。程序会通过 `PackCapabilities` 自动识别当前生效光标包的能力，并在「光标包」卡片的 **「光标包能力」** 分组中统一管理：
  - **可变种子色（`supports_seed`）**：通过 Material Design 3（HCT）实时生成设置界面与光标可着色部分的深浅色阶；固定配色包会自动置灰并提示。
  - **路径级光标反色（Windows，`invert`）**：支持在光标包每条矢量路径上声明 `"invert": "none" | "fill" | "stroke" | "both"`，按背景像素实时反色（含中灰保护与预乘替换消除抗锯齿白缝，并在轮廓变形期间持续生效）。关闭「截图 / 录屏时隐藏光标」时自动改用透明边界环均值采样以避免 DWM 自捕获闪烁；如需逐像素反色，请保持开启捕获排除。
  - **反色触发阈值**　在「主题与拓展」设置亮度差阈值（0–255）。开启反色后，标记区域与背景的亮度差小于或等于阈值时才会反色。例如设为 40 时，亮度差为 40 会反色，差为 41 则保留原色。默认值 255 保持原有行为。Windows 在后台异步取色，没有可用样本时暂用原色。
- **动效包与事件绑定**　内置 **Fluctus Motion**（`.ffmpack`），提供 16 种动效和 13 个事件槽位的预设绑定。可叠加其他动效包，分别选择动效并调整参数。
  - **移动**　默认采用「锚定拖拽」，还可选择「弹性弯折」「轻盈倾侧」或「转向跟随」，调整响应曲线、强度和回正行为。
  - **彗星拖尾**　导入 [Fluctus Extra](assets/packs/fluctus-extra.ffmpack)，在「移动动画」选择「彗星拖尾」。尾迹默认跟随主题色，开启「自定义拖尾颜色」即可单独选色。Windows 下，热点圆点沿用光标首个图层的反色标记和触发阈值，尾迹不参与反色。查看[渲染对照图](assets/promo/comet-inversion.png)，从左到右依次为关闭反色、阈值 40、阈值 255、阈值 255 配合蓝色尾迹。
  - **切换**　默认用 220 ms 完成「轮廓变形」，保持热点对齐。也可选择「轴向展缩」「垂直展缩」或「缩放弹跳」，并调整形变中心和归位时间。
  - **按键、滚轮与寻针**　左、中、右键可分别绑定单击、双击和长按动效。滚轮旋转可设置角度与回正方式。快速来回晃动鼠标可触发寻针放大。
- **挂件包与系统信号（`.ffapack`）**　挂件包作为独立外部拓展包管理（采用紫色语义强调色），与光标包、动效包共用相同的导入、拖放、社区市场、启停与 Windows 文件关联流程：
  - **分层挂载与配置/应用模式**　挂件本质上是可挂载在主光标上的小矢量光标，支持 `behind` / `front` 图层、锚点定位（`hotspot` / `center` / `axis`）与独立动效绑定。可在「挂件设置」（位于「事件动画」之后）中按配置组合多个挂件，并分别指派给默认、指定光标角色或自定义指纹。
  - **声明式系统信号（`signals`）**　支持把系统状态直接绑定到挂件的矢量部件、条件显隐、圆弧叠加层与文本徽标（基于内置 `FilideFontSC` 渲染），涵盖时间（圆盘时钟/数字时钟）、输入法与 `Caps Lock`、电量/充电状态以及 CPU/内存占用等。可导入 [System HUD](assets/packs/system-hud.ffapack) 示例体验。
- **实时预览**　在「光标预览」中切换光标角色，在预览框内点击、按住左键拖动或滚动滚轮来测试动效。「显示热点标记」会在预览中用十字准星标出光标作用点。
- **指纹映射**　Windows 和 macOS 可抓取第三方应用的特殊光标并指定替代角色，支持倒计时抓取和 15 秒自动去重录制。Windows 还会从本机 `ole32.dll` 采样多种 DPI 下的拖放光标，用于识别系统拖放状态。
- **Windows 桌面适配**　覆盖层按指针所在显示器的 DPI 渲染，可跟随屏幕刷新率，并可在全屏或高权限窗口中避让。通过「主题与拓展」中的「同步静态光标」可生成静态回退光标，非居中热点的静态回退光标会按可见像素与热点裁切，避免被固定画布截断。
- **远程控制兼容（Windows）**　同时开启「截图 / 录屏时隐藏光标」和隐藏系统原生光标时，远程桌面（RDP）或持续注入式鼠标移动（Sunshine、UU远程、ToDesk、向日葵、RustDesk、Parsec 等）可能看不到指针。可在「辅助与性能」→「远程控制自动兼容」选择处理方式：
  - **放行捕获（推荐，`allow-capture`）**：检测到远程会话时临时放行捕获，让远端看到动态光标，回到本机物理鼠标移动后自动恢复。
  - **切回静态光标（`static-cursor`）**：远程会话期间改用可见的静态光标，便于远端客户端低延迟绘制指针。
  - **关闭（`off`）**：不做自动兼容，严格遵循捕获排除设置。旧配置若此前已开启捕获排除，迁移时默认保持「关闭」以免意外暴露动态光标。
- **设置、诊断与更新**　设置窗口支持拖动边缘缩放，macOS 使用原生窗口按钮。配置文件由 `config_store` 以跨进程锁与原子写入保存，设置窗口与运行时并发写入时按字段三方合并；读取失败或锁冲突时保留原文件并自动重试，界面显示恢复提示。「关于」页提供版本信息、开源协议与作者、Star / Releases 入口、打开配置目录，以及「漏洞报告」「功能请求」「使用咨询」模板。模板的「运行环境（自动填写）」会自动写入版本号、系统版本、管理员权限、系统 DPI、配置项与当前启用的包列表（不含本地路径）；提交 Issue 前必须填写包含实际内容的标题（只留模板前缀会被拦截），打开新建 Issue 页面时会附带对应的 `bug` / `enhancement` / `question` 标签。「应用更新」可从 GitHub Releases 检查稳定版本，也可启用打开设置时自动检查；下载的更新会校验 SHA-256，Windows x64 可自动替换程序，macOS 在应用目录可写时支持自动替换 `.app`，否则会准备好经校验的新版应用供手动替换。

## 社区拓展包

- **在线安装（Windows / macOS）**　在「社区市场」浏览、预览和下载 [Fluctus Community Packs](https://github.com/FloranceYeh/Fluctus-Community-Packs) 中的包。安装时会核对 SHA-256、检查包格式，并在索引声明最低版本时检查兼容性。光标包卡片显示浅色/深色角色数量与能力标签（支持种子色 / 固定配色、支持反色）。
- **本地导入（三端）**　将 `.ffcpack`、`.ffmpack` 或 `.ffapack` 拖入设置窗口，确认后导入并启用。也可以启动时传入 `--gui --import <包路径>`。Windows 和 macOS 还可在「主题与拓展」中选择文件。Windows 启用文件关联后可双击导入。
- **制作与投稿**　参阅 [光标包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/cursor-pack-guide.md)、[动效包开发与使用指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/motion-pack-guide.md)、[AI Agent 开发指南](https://github.com/FloranceYeh/Fluctus-Community-Packs/blob/main/docs/ai-agent-pack-guide.md) 和 [社区包投稿模板](https://github.com/FloranceYeh/Fluctus-Community-Packs/issues/new?template=submit-pack.yml)。

## 常用操作与快捷键

Windows 托盘和 macOS 菜单栏都提供打开设置、暂停或恢复动态光标、切换明暗主题和「退出并还原光标」。

| 操作 | Windows 默认快捷键 | macOS 默认快捷键 |
| --- | --- | --- |
| 暂停 / 恢复动态光标 | `Ctrl + Alt + M` | `Control + Option + M` |
| 采集当前光标 | 未绑定 | `Control + Option + C` |
| 切换截图 / 录屏隐藏 | 未绑定 | 不支持 |

在 Windows 上，左键双击托盘图标可打开设置或将已有窗口恢复到前台。右键菜单还提供 **「截图 / 录屏时隐藏光标」**、**「开机时启动」** 和 **「以管理员权限运行」** 快捷开关。可在「辅助与性能」中重新录制全局快捷键，并管理两种包的文件关联。

macOS 的全局快捷键由菜单栏进程单独注册。即使 `--capabilities` 显示 `global_hotkeys: false`，菜单栏进程运行时仍会尝试注册上表中的快捷键。

## 问题反馈与提问建议

欢迎通过 [GitHub Issues](https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues) 或交流群反馈问题、提出建议。本项目由开发者与社区贡献者在业余时间共同维护，一份清晰、具体的反馈往往能帮我们更快定位并修复问题：

- **先简单检索**　提交前建议先查看 [Issues](https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues) 和最新 [Releases](https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases)，确认问题是否已有讨论或在最新版中修复；若已有相同主题，欢迎在原 Issue 下补充你的环境与复现细节。
- **附上环境与复现信息**　推荐直接通过设置界面的 **「关于」→「漏洞报告 / 功能请求 / 使用咨询」** 入口发起（会自动填入版本、系统、DPI 与当前配置，不含本地路径）。尽量写明**具体软件或触发位置、复现步骤、实际现象与预期行为**；有条件的话，几秒短录屏、截图或触发时的 [`app.log`](#数据日志与备份路径) 都会非常有帮助（附日志前请留意隐去个人敏感信息）。
- **一条 Issue 聚焦一个问题**　如果同时遇到多个不相关的现象，分开提交更容易独立跟踪和验证。
- **友善、理性地交流**　大家的目标都是把软件做得更好，客观描述事实通常比情绪化催促更有助于问题尽快解决。也欢迎参考社区经典的 [《提问的智慧》](https://github.com/ryanhanwu/How-To-Ask-Questions-The-Smart-Way/blob/main/README-zh_CN.md)。

## 开发调试

运行程序时添加 `--debug`，GUI 会显示当前 Git SHA，便于确认构建版本。开发时可使用源码监听与热重启脚本：macOS / Linux 运行 `scripts/dev.sh`，Windows PowerShell 运行 `pwsh -File scripts/dev.ps1`；需要直接打开设置窗口时追加 `--gui`。完整用法见 [贡献指南](CONTRIBUTING.md#调试模式与自动重启)。

## 快速构建与测试

以下命令均在仓库根目录运行。项目使用 [Rust stable](rust-toolchain.toml)，工作区声明的最低 Rust 版本为 1.80。macOS 需要 Xcode 或 Xcode Command Line Tools。Ubuntu / Arch Linux 的依赖和四端检查命令见 [CI 工作流](.github/workflows/check.yml)（含 `Shared workspace on arch-latest`）。Arch Linux 的构建依赖（`base-devel rust pkgconf kwin qt6-base qt6-declarative kstatusnotifieritem wayland libxkbcommon mesa libx11 libxi libxcursor libxrandr libxinerama`）、KDE Plasma Wayland 的 KWin 效果插件路线与一键打包脚本（`scripts/package-arch.sh`、`poc/kwin-effect`、`poc/linux-integration`、`packaging/arch/PKGBUILD`）见 [Linux 架构](docs/linux-architecture.md#kde-plasma-waylandkwin-效果插件路线)。

### 运行程序

按需选择一条启动命令。GUI 和常驻进程退出后，终端才会返回。

```shell
# 查看当前平台后端声明的能力
cargo run --locked -p filide-fluctus-cursor -- --capabilities

# Windows、macOS 和 Linux 均可单独打开设置
cargo run --locked -p filide-fluctus-cursor -- --gui

# Windows 和 macOS 可无参数启动常驻进程
cargo run --locked -p filide-fluctus-cursor

# 在设置界面显示当前 Git SHA
cargo run --locked -p filide-fluctus-cursor -- --gui --debug
```

### 检查与构建

```shell
# 检查整个工作区
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 构建当前平台的优化版本
cargo build --release --locked -p filide-fluctus-cursor
```

本地构建的主程序位于 `target/release/`，Windows 文件名为 `Filide-Fluctus-Cursor.exe`，macOS 和 Linux 为 `Filide-Fluctus-Cursor`。系统光标接管、托盘和菜单栏行为需要在对应系统上验证。

[Release 工作流](.github/workflows/release.yml) 为 Windows x64、macOS Universal 2（Intel 与 Apple Silicon）以及 Arch Linux x86_64（`.pkg.tar.zst`）生成安装包与 SHA-256 校验文件。手动运行时取消勾选 `publish_release` 可仅构建产物。推送与 Cargo 版本匹配的 `vX.Y.Z` 标签会触发发布。在 Arch Linux 本机也可一条命令运行 `./scripts/package-arch.sh` 生成并校验 `dist/Filide-Fluctus-Cursor-v<版本>-archlinux-x86_64.pkg.tar.zst`（注意 KWin 效果插件 ABI 绑定编译时的 KWin 版本，系统升级 KWin 后需重新运行打包并安装）。其他 Linux 发行版目前需从源码构建。

macOS 发布包中的 `Filide Fluctus Cursor.app` 以 macOS 11.0 为最低部署目标，使用 ad-hoc 签名，未经 Apple 公证。首次打开可能受到 Gatekeeper 限制。若弹出「未打开“Filide Fluctus Cursor”，Apple 无法验证……」，先点完成/好，再打开**「系统设置」→「隐私与安全性」**，拉到最下面**「安全性」**一栏点击**「仍要打开」**即可；极少数情况下若提示「应用已损坏」，可将软件拖入「应用程序」后在终端执行 `xattr -dr com.apple.quarantine "/Applications/Filide Fluctus Cursor.app"`。

## 数据、日志与备份路径

| 平台 | 默认配置目录 | 日志目录 |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\FilideFluctusCursor` | 同默认配置目录 |
| macOS | `~/Library/Application Support/FilideFluctusCursor` | `~/Library/Logs/FilideFluctusCursor` |
| Linux | `~/.config/FilideFluctusCursor` | `~/.local/state/FilideFluctusCursor` |

Linux 优先使用 `XDG_CONFIG_HOME` 和 `XDG_STATE_HOME` 指定的绝对路径作为配置和日志的父目录。日志文件名为 `app.log`。

使用默认配置启动时，若 `default-config.json` 不存在，程序会用内嵌的 [默认配置](assets/default-config.json) 创建该文件。可用 `--gui --config <配置文件路径>` 编辑其他配置。外部光标包和动效包都保存在配置文件旁的 `packs/` 目录。

- Windows 自定义指纹保存在 `custom-fingerprints.json`，系统光标方案备份为 `cursor-scheme-backup.json`。
- macOS 自定义映射保存在 `macos-cursor-mappings.json`。

在 Windows 上需要采集光标指纹时，可在完成本地 Release 构建后用 PowerShell 运行以下命令，采集 45 秒并写入文本文件。

```powershell
Start-Process -FilePath ".\target\release\Filide-Fluctus-Cursor.exe" -ArgumentList "--dump-fingerprints","--seconds","45","--out","fingerprints-dump.txt" -Wait
```

## 工作区结构

```text
Filide-Fluctus-Cursor/
├── assets/                      # 默认配置、字体、应用图标、平台清单与宣传素材
│   └── packs/
│       ├── filide-cursor.ffcpack   # 内置光标包
│       ├── fluctus-motion.ffmpack  # 内置动效包
│       ├── fluctus-extra.ffmpack   # 可另行导入的动效包示例
│       └── system-hud.ffapack      # 可另行导入的挂件包示例（时钟/输入法/电量/性能 HUD）
├── crates/
│   ├── cursor-app/              # 启动参数、Windows 托盘、macOS 菜单栏与运行循环
│   ├── cursor-core/             # 配置、包格式、PackCapabilities、动作与事件调度
│   ├── cursor-render/           # 矢量渲染、反色掩码、几何变换与色板
│   ├── cursor-gui/              # 设置、预览、包管理和社区市场
│   ├── cursor-platform/         # 平台接口、能力声明、config_store 与数据路径
│   ├── cursor-platform-desktop/ # 桌面服务组合与后端选择
│   ├── cursor-platform-win/     # Windows 输入、覆盖层、远程兼容、指纹与系统光标恢复
│   ├── cursor-platform-macos/   # macOS 输入、光标识别、隐藏与浮层
│   ├── cursor-platform-linux/   # Linux 会话检测、curl、对话框与 X11 原型运行时
│   ├── cursor-kwin-engine/      # KDE Plasma Wayland 侧挂引擎（socket + 共享内存帧）
│   └── cursor-guard/            # Windows 崩溃恢复辅助程序
├── poc/
│   ├── kwin-effect/             # KWin 效果插件（薄显示层）
│   ├── linux-tray/              # KDE 托盘
│   └── linux-integration/       # 用户级桌面集成与系统组件安装脚本
├── packaging/arch/              # Arch Linux PKGBUILD
├── scripts/                     # 打包、调试、图标、宣传图与视频生成工具
└── docs/                        # 架构和平台验收说明
```

进一步了解 [跨平台架构](docs/platform-architecture.md)、[macOS 后端与验收](docs/macos-rebuild.md) 和 [Linux 架构](docs/linux-architecture.md)。

## 素材来源与开源许可

项目代码采用 [GPL-3.0-only](LICENSE)。内置矢量光标来自 [Filide Cursor](https://github.com/FloranceYeh/Filide-Cursor)，设置界面使用 [Filide Font](https://github.com/FloranceYeh/Filide-Font) 的 FilideFontSC Regular 和 SemiBold 字体。光标与字体的许可条款请参阅各自仓库。
