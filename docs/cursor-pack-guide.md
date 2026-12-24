# 光标包开发与使用指南（`.ffcpack`）

`Filide-Fluctus-Cursor` 使用自研的原生矢量光标包格式 **`.ffcpack`**（UTF-8 JSON）。内置的 **FIlide Cursor** 与用户导入的第三方光标包共享同一套语义结构、贝塞尔路径指令与 `material-colors`（HCT / Material Design 3）色板接口。

与直接导入静态 SVG 不同，`.ffcpack` 把**热点（`hotspot`）**、**几何中心（`center`）**、**变形中轴（`axis`）**和**语义色令牌（`palette.tokens`）**一并固化在包内，渲染器因此可以直接对控制点做惯性弯折、弧长重采样轮廓变形（`PathMorph`）、滚轮旋转与三键按压动效，同时保证静止状态下 1:1 还原设计稿。

## 1. 存放位置、导入与热切换

- **内置模板**：`assets/packs/filide-cursor.ffcpack`（编译时通过 `include_str!` 嵌入程序，作为默认光标包与缺失项回退源）。
- **外部光标包目录**：`%LOCALAPPDATA%\FilideFluctusCursor\packs\`（与 `default-config.json` 同级）。
- **在 GUI 中管理**：打开设置界面 → **「外观与光标包」**：
  - **「导入光标包」**：弹出文件选择框筛选 `*.ffcpack`，校验通过后会自动复制到 `packs/` 目录并立即启用。
  - **「导入并启用」**：在输入框粘贴 `.ffcpack` 文件的绝对路径后导入并启用。
  - **「刷新」 / 「打开目录」**：重新扫描 `packs/` 目录或直接打开文件夹拖放文件。
  - **一键热切换**：点击列表中的任意光标包即可实时切换预览，并自动写入 `config.pack_path`；后台 `ConfigWatcher` 会检测到配置变化并热重载覆盖层，无需重启。
- **回退机制**：如果自定义光标包缺少某个光标类型，或文件损坏/路径失效，程序会自动回退到内置 **FIlide Cursor** 对应项；无效包会在 GUI 列表中标记为 `（无效）`，悬停可查看解析错误。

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
- **`default_seed`**：`[r, g, b]` 默认种子色。在 GUI 点击种子色旁的「恢复默认」时，会重置为当前光标包的 `default_seed`。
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

### 支持的 13 种标准光标键名

在 `cursors.light` 与 `cursors.dark` 中使用以下键名：

`normal`、`pointer`、`text`、`progress`、`wait`、`help`、`not-allowed`、`crosshair`、`move`、`ew-resize`、`ns-resize`、`nwse-resize`、`nesw-resize`

### `PackCursor` 字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `hotspot` | `[f32, f32]` | 必填。逻辑热点坐标 |
| `center` | `[f32, f32]?` | 可选。省略时自动取所有路径包围盒中心 |
| `axis` | `[f32, f32]?` | 可选。省略时自动取 `normalize(center - hotspot)` |
| `radial` | `bool?` | 可选。是否视为径向对称图形（如 `wait` 转圈时不做刚体倾斜） |
| `shapes` | `PackShape[]` | 按绘制顺序排列的矢量图形数组 |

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
