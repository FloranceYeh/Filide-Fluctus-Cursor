# 光标包开发与使用指南（`.ffcpack`）

`Filide-Fluctus-Cursor` 使用自研的原生矢量光标包格式 **`.ffcpack`**（UTF-8 JSON）。内置的 **FIlide Cursor** 与用户导入的第三方光标包共享同一套语义结构、贝塞尔路径指令与 `material-colors`（HCT / Material Design 3）色板接口。

与直接导入静态 SVG 不同，`.ffcpack` 把**热点（`hotspot`）**、**几何中心（`center`）**、**变形中轴（`axis`）**和**语义色令牌（`palette.tokens`）**一并固化在包内，渲染器因此可以直接对控制点做惯性弯折、弧长重采样轮廓变形（`PathMorph`）、滚轮旋转与三键按压动效，同时保证静止状态下 1:1 还原设计稿。

## 1. 存放位置、导入与多包叠层热切换

- **内置模板**：`assets/packs/filide-cursor.ffcpack`（编译时通过 `include_str!` 嵌入程序，作为默认光标包与缺失项回退源）。
- **外部光标包目录**：`%LOCALAPPDATA%\FilideFluctusCursor\packs\`（与 `default-config.json` 同级）。
- **导入方式**：
  - **拖放导入**：直接将 `.ffcpack` 文件拖入设置窗口即可校验并导入。
  - **双击关联打开**：默认启用 HKCU 免管理员 `.ffcpack` 文件关联（专属图标资源 `,1`），双击自动唤起主 GUI 并弹出确认框；可在「辅助与性能」页面开关。
  - **社区市场安装**：打开设置界面 → **「社区市场」**，可直接浏览并一键安装或更新社区光标包。
    - 索引与 PNG 预览图会缓存在 `%LOCALAPPDATA%\FilideFluctusCursor\cache\`（`index.json` 与 `previews/<sha256(url)>.png`，默认 7 天 TTL）。
    - 下载时强制校验 64 位 `sha256`、`size_bytes`（> 0 时）及 `min_ffc_version` 兼容性，不通过会拒绝安装。
    - 卡片预览支持 PNG（自动匹配主题的 `preview-light.png` / `preview-dark.png`，跳过 `.gif`），点击预览图可在灯箱中放大查看。
  - **在 GUI 中管理**：打开设置界面 → **「主题与拓展」**：
    - **「导入光标包」**：弹出文件选择框筛选 `*.ffcpack`，校验通过后会自动复制到 `packs/` 目录并启用。
    - **「刷新」 / 「打开目录」**：重新扫描 `packs/` 目录或直接打开文件夹拖放文件。
    - **右键删除**：在外部 `.ffcpack` 筹码（含解析失败的无效包）上右键选择「删除此光标包」，会删除文件、移出启用列表并自动重载。
- **多包叠层与动态解析**：
  - 通过 `enabled_cursor_packs` 支持同时启用多个光标包叠加生效，**后启用包覆盖先启用包**中的同名光标条目。
  - 运行时与设置界面统一按叠层结果动态解析：`effective_cursor_counts` 统计各包实际生效数量，`pack_supports_seed` 与 `pack_default_seed` 决定是否响应用户种子色及默认色，`cursor_is_radial` 与 `cursor_rig` 严格遵循生效光标包声明的径向对称（`radial`）与主轴（`axis`）。
  - 在「光标预览」页面中，不同来源包的光标以**独立虚线折叠标签盒**分组展示；在「指纹映射」页面中，目标光标下拉框同样按来源光标包分组。
  - 后台 `ConfigWatcher` 会检测到配置变化并热重载覆盖层，无需重启。
- **回退机制**：如果自定义光标包缺少某个光标类型，或文件损坏/路径失效，程序会自动回退到叠层中的前置包及内置 **FIlide Cursor** 对应项；无效包会在 GUI 列表中标记为 `（无效）`，悬停可查看解析错误。

## 2. 最小可用示例

```json
{
  "schema_version": 1,
  "name": "My Custom Cursor",
  "version": "1.0.0",
  "author": "Your Name",
  "canvas_size": 32.0,
  "palette": {
    "supports_seed": true,
    "default_seed": [5, 150, 105],
    "tokens": {
      "surface": { "mode": "fixed", "color": [255, 255, 255] },
      "outline": { "mode": "primary_tone", "tone": 18 },
      "accent": { "mode": "role", "role": "primary" },
      "danger": { "mode": "fixed", "color": [239, 68, 68] }
    }
  },
  "cursors": {
    "light": {
      "normal": {
        "hotspot": [6.0, 4.0],
        "shapes": [
          {
            "cmds": [
              { "op": "M", "p": [6.0, 4.0] },
              { "op": "L", "p": [20.0, 16.0] },
              { "op": "L", "p": [12.0, 17.0] },
              { "op": "Z" }
            ],
            "fill": "surface",
            "stroke": "outline",
            "stroke_width": 1.6,
            "opacity": 1.0,
            "recolorable": true
          }
        ]
      }
    },
    "dark": {}
  }
}
```

## 3. 顶层字段说明

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `schema_version` | `u32` | `1` | 格式版本号 |
| `name` | `string` | 必填 | 光标包显示名称 |
| `version` | `string` | `"1.0.0"` | 语义化版本号 |
| `author` | `string` | `""` | 作者名称 |
| `min_ffc_version` | `string?` | `null` | 可选。建议的最低客户端版本；本地导入低于该版本时仅发出警告，不会拦截 |
| `canvas_size` | `f32` | `32.0` | 逻辑画布尺寸（所有坐标均基于此坐标系） |
| `palette` | `PackPalette` | 默认支持种子色 | 语义色板与 `material-colors` 映射规则 |
| `cursors` | `PackThemes` | 空 | 分 `light` / `dark` 两套光标映射 |

## 4. `material-colors` 色板接口（`palette`）

```json
"palette": {
  "supports_seed": true,
  "default_seed": [5, 150, 105],
  "tokens": { ... }
}
```

- **`supports_seed`**：为 `true` 时，使用用户在 GUI 中选择的种子色通过 `material-colors`（HCT）实时生成色阶；为 `false` 时，忽略用户种子色，固定使用 `default_seed`（GUI 中会显示「固定配色」）。
- **`default_seed`**：`[r, g, b]` 默认种子色。在 GUI 点击种子色旁的「恢复默认」时，会重置为当前生效光标包的 `default_seed`。
- **`tokens`**：按名称定义的语义色令牌。每个令牌必须指定 `mode`：

| `mode` | 参数 | 说明 |
| --- | --- | --- |
| `fixed` | `color: [r, g, b]` | 固定 RGB 色值，不随种子色变化（适合纯白底色、警示红等） |
| `primary_tone` | `tone: 0..=100` | 从种子色 HCT `primary` 色阶中按明度 `tone` 取色 |
| `secondary_tone` | `tone: 0..=100` | 从种子色 HCT `secondary` 色阶中按明度 `tone` 取色 |
| `neutral_tone` | `tone: 0..=100` | 从种子色 HCT `neutral` 色阶中按明度 `tone` 取色 |
| `role` | `role: string` | 直接读取标准 Material Design 3 语义角色 |

支持的 `role` 取值：`primary`、`on_primary`、`primary_container`、`on_primary_container`、`secondary`、`outline`、`outline_variant`、`error`。

图形中的 `fill` 与 `stroke` 既可以写令牌名字符串（例如 `"accent"`、`"outline"`），也可以直接写原始 RGB 数组（例如 `[255, 255, 255]`）。如果某条路径设置了 `"recolorable": false`，即使包启用了 `supports_seed: true`，该路径仍会按 `default_seed` 解析，用于锁定需要保持固定视觉语义的局部。

## 5. 光标条目与矢量路径

### 支持的 30 种光标键名（17 标准 + 13 扩展）

所有键名与 `CursorKind::id()` 一一对应；`CursorKind::from_id()` 同时也支持常见别名（如 `arrow`、`ibeam`、`up`、`nwpen`、`pin`、`openhand`、`closedhand` 等）。

**Windows 标准 / 控制面板槽位（17）**

| 键名 | 中文名 | Windows 槽位 | `OCR_*` ID | 备注 |
| --- | --- | --- | --- | --- |
| `normal` | 常规 | `arrow` | `32512` | 默认箭头 |
| `text` | 文本 | `ibeam` | `32513` | 可编辑文本 / 选区 |
| `wait` | 等待 | `wait` | `32514` | 忙碌等待（径向对称） |
| `crosshair` | 十字 | `crosshair` | `32515` | 精确选择 |
| `alternate` | 备用选择 | `up` | `32516` | 上箭头选择 |
| `nwse-resize` | 左上右下 | `sizenwse` | `32642` | 斜向调整大小 |
| `nesw-resize` | 右上左下 | `sizenesw` | `32643` | 斜向调整大小 |
| `ew-resize` | 横向调整 | `sizewe` | `32644` | 水平调整大小 |
| `ns-resize` | 纵向调整 | `sizens` | `32645` | 垂直调整大小 |
| `move` | 移动 | `sizeall` | `32646` | 四向移动 |
| `not-allowed` | 禁止 | `no` | `32648` | 不可操作 |
| `pointer` | 链接 | `hand` | `32649` | 手形链接 |
| `progress` | 后台 | `appstarting` | `32650` | 后台运行 |
| `help` | 帮助 | `help` | `32651` | 问号帮助 |
| `location` | 位置选择 | `pin` | `32671` | Windows 10+ 位置 |
| `person` | 个人选择 | `person` | `32672` | Windows 10+ 联系人 |
| `pen` | 笔 | `nwpen` | 无公开 ID | 仅注册表备份与包内预留 |

**扩展光标（13）**

| 键名 | 中文名 | 当前内置指纹识别 | 备注 |
| --- | --- | --- | --- |
| `grab` | 张开抓手 | ✅ Chromium | 命中时通过 `MagShowSystemCursor` 隐藏原光标 |
| `grabbing` | 紧握抓手 | ✅ Chromium | 命中时通过 `MagShowSystemCursor` 隐藏原光标 |
| `copy` | 复制 | ✅ Chromium | 拖放复制箭头 |
| `alias` | 快捷方式 | ✅ Chromium | 拖放创建链接箭头 |
| `col-resize` | 列宽调整 | ✅ Chromium | `is_resize()` 已支持自动回正 |
| `row-resize` | 行高调整 | ✅ Chromium | `is_resize()` 已支持自动回正 |
| `vertical-text` | 竖排文本 | ✅ Chromium | 可编辑竖排选区 |
| `cell` | 单元格 | ✅ Chromium | 粗十字单元格 |
| `zoom-in` | 放大 | ✅ Chromium | 32×32 `luma_mask` `+` 区分 |
| `zoom-out` | 缩小 | ✅ Chromium | 32×32 `luma_mask` `-` 区分 |
| `context-menu` | 右键菜单 | 预留 | 可按需追加指纹 |
| `all-scroll` | 全向滚动 | 预留 | 可按需追加指纹 |
| `right-ptr` | 右向指针 | 预留 | 无标准 CSS 映射 |

### `PackCursor` 字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `hotspot` | `[f32, f32]` | 必填。逻辑热点坐标 |
| `center` | `[f32, f32]?` | 可选。省略时自动取所有路径包围盒中心 |
| `axis` | `[f32, f32]?` | 可选。非零向量会被自动归一化；省略时按三级规则解析：① 当 `|center - hotspot| > 1.5` 时取 `normalize(center - hotspot)`；② 热点与中心重合或接近时，对轮廓做中点均匀采样并执行 **2D PCA** 求主轴（自动识别斜向 `nwse-resize` / `nesw-resize` 与水平 `ew-resize` 等）；③ 接近各向同性（`λ1 <= 1.15 * λ2`）或几何退化时回退为垂直轴 `[0.0, 1.0]` |
| `radial` | `bool?` | 可选。是否视为径向对称图形（如 `wait` 转圈时不做刚体倾斜） |
| `shapes` | `PackShape[]` | 按绘制顺序排列的矢量图形数组 |

> **提示**：对于 `col-resize`、`row-resize` 等同时包含较长分隔线和双向箭头的复合图形，PCA 可能更偏向分隔线方向；如需强制对齐箭头方向，建议显式填写 `"axis": [1.0, 0.0]` 或 `"axis": [0.0, 1.0]`。

### `PackShape` 字段

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `cmds` | `PackCmd[]` | 必填 | 路径指令数组 |
| `fill` | `string \| [u8; 3] \| null` | `null` | 填充色令牌名或 RGB |
| `stroke` | `string \| [u8; 3] \| null` | `null` | 描边色令牌名或 RGB |
| `stroke_width` | `f32` | `0.0` | 描边宽度（逻辑单位） |
| `opacity` | `f32` | `1.0` | 不透明度（`0.0..=1.0`） |
| `recolorable` | `bool` | `true` | 是否响应用户种子色 |
| `dash` | `PackDash?` | `null` | 虚线扫掠动画参数：`{ "on": f32, "off": f32, "period_sec": f32 }` |

### `PackCmd` 路径指令

与 SVG `<path>` 指令一一对应，全部使用绝对坐标：

- `M`：移动到点 `{ "op": "M", "p": [x, y] }`
- `L`：直线到点 `{ "op": "L", "p": [x, y] }`
- `Q`：二次贝塞尔曲线 `{ "op": "Q", "c": [cx, cy], "p": [x, y] }`
- `C`：三次贝塞尔曲线 `{ "op": "C", "c1": [c1x, c1y], "c2": [c2x, c2y], "p": [x, y] }`
- `Z`：闭合路径 `{ "op": "Z" }`

## 6. 制作与调试建议

1. 可以直接复制内置的 `assets/packs/filide-cursor.ffcpack` 作为模板，先改动 `name`、`version` 和 `palette.tokens` 验证导入与热切换流程。
2. 在 GUI 中开启红色热点准星（`show_hotspot`），对照核查每个光标的 `hotspot` 是否精准落在指针尖端或十字中心。
3. `Wait` / `Progress` 的旋转流光环直接配置 `dash` 字段（`on`、`off`、`period_sec`），无需额外脚本或关键帧。
4. 保持 `shapes` 中的主轮廓路径长度最大，`PathMorph` 会自动挑选最长的路径作为轮廓变形主干进行均匀弧长插值。

## 7. 扩展光标映射与指纹采集

Windows 标准槽位表（`STANDARD_CURSOR_SLOTS`）与内置 Chromium 轮廓指纹（`BUILTIN_FINGERPRINTS`）统一集中在 **`crates/cursor-platform-win/src/cursor_mappings.rs`** 中维护；以后增删或调优映射只需修改这一个文件。

如需为尚未收录的软件采集自定义 `HCURSOR` 指纹：

```powershell
Start-Process -FilePath ".\target\release\Filide-Fluctus-Cursor.exe" -ArgumentList "--dump-fingerprints","--seconds","45","--out","$env:USERPROFILE\Downloads\fingerprints-dump.txt" -Wait
```

该模式不安装 `WH_MOUSE_LL` 全局鼠标钩子，也不占用单实例锁或改动系统光标。采集完成后，将生成的 `CursorFingerprint { ... }` 字面量填入 `BUILTIN_FINGERPRINTS` 即可生效。
