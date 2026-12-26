# 动效包开发与使用指南（`.ffmpack`）

`format_version: 1` 将**动效定义**与**事件绑定 / 时长 / 用户参数覆盖**彻底解耦，并与 `.ffcpack`（静态光标形状包）正交：所有形变均基于 `CursorRig` 局部坐标系（`hotspot` / `center` / `axis` / `perp_axis`），因此同一套动效包可适用于任意光标包。

## 1. 存放位置、导入与多包叠层

- **内置模板**：`assets/packs/fluctus-motion.ffmpack`（`Fluctus Motion` v1.0.0，编译时嵌入程序，作为默认动效包与缺失项回退源）。
- **外部动效包目录**：与 `.ffcpack` 同级存放在 `%LOCALAPPDATA%\FilideFluctusCursor\packs\`。
- **导入方式**：
  - **拖放导入**：直接将 `.ffmpack` 文件拖入设置窗口即可校验并导入。
  - **双击关联打开**：默认启用 HKCU 免管理员 `.ffmpack` 文件关联（专属图标资源 `,2`），双击文件自动唤起主 GUI 并弹出确认框；可在「辅助与性能」页面开关。
  - **在 GUI 中管理**：前往 **「主题与拓展」** 管理已安装的动效包，支持启用多个动效包**叠加生效**（`enabled_motion_packs`，后启用项覆盖前者）。
- **独立槽位播放器（`SlotPlayer`）**：运行与 GUI 预览统一通过各事件槽位独立的 `SlotPlayer` 互斥调度，切换为外部动效时会自动抑制对应槽位的内置通道，不再依赖内置 ID 黑名单。
- **分包折叠标签盒**：在「移动动画」与「事件动画」各子页中，候选动效按来源动效包拆分为独立的虚线折叠标签盒展示。

## 2. 三层模型

1. **`MotionDef`（动效资产）**
   - 仅描述归一化时间 `u ∈ [0.0, 1.0]` 下的形变逻辑，不强绑定具体按键或固定时长。
   - 通过 `applies_to` 声明适用的事件大类（`move`、`switch`、`click`、`scroll`、`finder`），GUI 下拉菜单与标签盒按该字段自动过滤候选列表。
   - 可选 `operator` 字段指定引擎内置算子（如 `anchored_drag`、`elastic_bend`、`glide_tilt`、`follow_heading`、`path_morph`、`wing_tuck`、`scroll_spinner`、`magnify_focus`）。
   - 通过 `params` 声明可调参数（`float`、`bool`、`enum`、`curve`），GUI 按 `ParamSchema` 自动在独立行渲染滑条、开关、下拉框与曲线选择器。
2. **`EventBinding`（事件绑定）**
   - 由用户配置（`motion_bindings` 与 `motion_param_overrides`）或动效包 `presets` 决定哪个事件槽位使用哪条 `motion`、播放时长 `duration_ms` 以及参数覆盖映射 `params`。
   - 缺失的 `key` 自动回退到 `ParamSchema.default`，未知或过期 `key` 自动忽略。
3. **`MotionPack`（顶层文档）**
   - 包含 `format_version`、`name`、可选 `version`（默认 `"1.0.0"`）、可选 `author`、`motions` 与可选 `presets`。

## 3. 内置事件大类（`MotionEventKind`）

| 值 | 对应设置页面 | 说明 |
| --- | --- | --- |
| `move` | 移动动画 | 移动过程中的拖拽、弯折、倾侧、转向等 |
| `switch` | 移动动画（切换过渡） | 光标形状切换时的变形/缩放过渡（全局支持 `morph_by_center` 先中心变形再归位热点） |
| `click` | 事件动画 → 左/中/右键点击 | 按键按下/回弹动效 |
| `scroll` | 事件动画 → 滚轮动画 | 滚轮滚动驱动的旋转或摆动 |
| `finder` | 事件动画 → 寻针动画 | 晃动鼠标触发的放大聚焦等动效（触发灵敏度由 `sensitivity` 控制） |

## 4. 参数类型（`ParamSchema`）与 `enabled_when` 依赖

| `type` | 必填字段 | 说明 |
| --- | --- | --- |
| `float` | `key`, `label`, `default`, `min`, `max` | 可选 `step`、`unit`；运行时自动钳制到 `[min, max]` |
| `bool` | `key`, `label`, `default` | 布尔开关 |
| `enum` | `key`, `label`, `default`, `options` | `options` 为 `{ value, label }[]`，`default` 必须位于选项内 |
| `curve` | `key`, `label`, `default` | 复用引擎 `MotionCurve` 枚举与曲线选择器 |

每个参数均可声明可选的 **`enabled_when: string[]`** 字段用于控制可用状态：
- 列表内多项为 **AND**（全部满足才启用）语义。
- 以 `"!"` 开头的项表示逻辑**取反**（例如 `"!unlimited"` 表示 `unlimited == false` 时启用）。
- 校验规则：条件名不能为空、不能引用自身、且必须指向同一条 `MotionDef.params` 中已声明的 `bool` 参数。
- 示例（内置 `scroll-spinner`）：`max_deg` 使用 `["!unlimited"]`，`unwind_turns` 使用 `["unlimited", "auto_return"]`。

## 5. 通道列表（`MotionChannel`）

- `scale_along` / `scale_across`：沿主轴 / 垂直主轴缩放
- `translate_along` / `translate_across`：沿主轴 / 垂直主轴位移
- `rotate_deg`：绕热点旋转（角度）
- `bend_tail`：尾部阻尼弯折系数
- `opacity`：不透明度乘数

每条轨道支持可选 `amount`（引用 `float` 参数控制幅度）和 `when`（引用 `bool` 参数控制启用条件）。

## 6. 最小示例

```json
{
  "format_version": 1,
  "name": "示例动效包",
  "version": "1.0.0",
  "motions": [
    {
      "id": "jelly-squash",
      "name": "果冻压扁",
      "applies_to": ["click", "switch"],
      "params": [
        { "key": "amplitude", "type": "float", "label": "压扁幅度", "default": 1.0, "min": 0.2, "max": 2.0, "step": 0.05, "unit": "×" },
        { "key": "preserve_area", "type": "bool", "label": "保持面积", "default": true },
        { "key": "extra_bounce", "type": "float", "label": "弹性增益", "default": 0.3, "min": 0.0, "max": 1.0, "step": 0.05, "enabled_when": ["preserve_area"] },
        { "key": "curve", "type": "curve", "label": "响应曲线", "default": "spring-snappy" }
      ],
      "channels": {
        "scale_along":  { "keys": [[0.0, 1.0], [0.35, 0.78], [0.72, 1.08], [1.0, 1.0]], "amount": "amplitude" },
        "scale_across": { "keys": [[0.0, 1.0], [0.35, 1.16], [0.72, 0.95], [1.0, 1.0]], "amount": "amplitude", "when": "preserve_area" }
      }
    }
  ],
  "presets": {
    "click_left": {
      "motion": "jelly-squash",
      "duration_ms": 160,
      "params": { "amplitude": 1.25 }
    }
  }
}
```

## 7. 内置 `Fluctus Motion` 预设一览

| 槽位 | 预设 ID | 说明 |
| --- | --- | --- |
| `move` | `anchored-drag` | 锚定拖拽（热点固定、尾部阻尼滞后） |
| `switch` | `path-morph` | 轮廓变形（均匀弧长重采样插值） |
| `click_left` | `primary-press` | 主键轴向按压 |
| `click_middle` | `squeeze` | 中键中心收缩 |
| `click_right` | `secondary-wing` | 右键侧翼内收 |
| `scroll` | `scroll-spinner` | 滚轮旋转（支持 `enabled_when` 控制 `max_deg` / `unwind_turns`） |
| `finder` | `magnify-focus` | 放大聚焦（`max_scale`: `2.0×–7.0×`，`sensitivity`: `0.5×–2.0×`） |
