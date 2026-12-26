# 动效包（`.ffmpack`）格式规范草案

`format_version: 1` 将**动效定义**与**事件绑定 / 时长 / 用户参数覆盖**解耦，并与 `.ffcpack`（静态光标形状包）正交：所有形变均基于 `CursorRig` 局部坐标系（`hotspot` / `center` / `axis` / `perp_axis`），因此同一套动效包可适用于任意光标包。

## 三层模型

1. **`MotionDef`（动效资产）**
   - 仅描述归一化时间 `u ∈ [0.0, 1.0]` 下的形变逻辑，不强绑定具体按键或固定时长。
   - 通过 `applies_to` 声明适用的事件大类（`move`、`switch`、`click`、`scroll`），GUI 下拉菜单按该字段自动过滤候选列表。
   - 通过 `params` 声明可调参数（`float`、`bool`、`enum`、`curve`），GUI 直接按元信息自动渲染滑条、开关、下拉框与曲线选择器。
2. **`EventBinding`（事件绑定）**
   - 由用户配置或动效包 `presets` 决定哪个事件槽位使用哪条 `motion`、播放时长 `duration_ms` 以及参数覆盖映射 `params`。
   - 缺失的 `key` 自动回退到 `ParamSchema.default`，未知或过期 `key` 自动忽略。
3. **`MotionPack`（顶层文档）**
   - 包含 `format_version`、`name`、可选 `author`、`motions` 与可选 `presets`。

## 参数类型（`ParamSchema`）

| `type` | 必填字段 | 说明 |
| --- | --- | --- |
| `float` | `key`, `label`, `default`, `min`, `max` | 可选 `step`、`unit`；运行时自动钳制到 `[min, max]` |
| `bool` | `key`, `label`, `default` | 布尔开关 |
| `enum` | `key`, `label`, `default`, `options` | `options` 为 `{ value, label }[]`，`default` 必须位于选项内 |
| `curve` | `key`, `label`, `default` | 复用引擎 `MotionCurve` 枚举与曲线选择器 |

## 通道列表（`MotionChannel`）

- `scale_along` / `scale_across`：沿主轴 / 垂直主轴缩放
- `translate_along` / `translate_across`：沿主轴 / 垂直主轴位移
- `rotate_deg`：绕热点旋转（角度）
- `bend_tail`：尾部阻尼弯折系数
- `opacity`：不透明度乘数

每条轨道支持可选 `amount`（引用 `float` 参数控制幅度）和 `when`（引用 `bool` 参数控制启用条件）。

## 最小示例

```json
{
  "format_version": 1,
  "name": "示例动效包",
  "motions": [
    {
      "id": "jelly-squash",
      "name": "果冻压扁",
      "applies_to": ["click", "switch"],
      "params": [
        { "key": "amplitude", "type": "float", "label": "压扁幅度", "default": 1.0, "min": 0.2, "max": 2.0, "step": 0.05, "unit": "×" },
        { "key": "preserve_area", "type": "bool", "label": "保持面积", "default": true },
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
