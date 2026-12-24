# 架构说明

## 核心原则

1. **单向依赖**：`cursor-app` → `cursor-render` / `cursor-platform-win` / `cursor-pack` → `cursor-core`。
2. **`unsafe` 隔离**：`cursor-core` 与 `cursor-pack` 强制 `#![forbid(unsafe_code)]`，所有 Win32/COM 调用集中于 `cursor-platform-win`。
3. **真实指针唯一来源**：Windows 始终掌管光标坐标与命中测试；覆盖层仅做视觉呈现，不拦截点击、不抢占焦点、不注入目标进程。
4. **崩溃安全优先**：任何替换系统光标的操作必须先落盘备份，并由独立 `cursor-guard` 进程兜底还原。

## 线程与数据流

```text
Input Sampler (tracker)
  -> immutable CursorSnapshot (atomics / triple buffer)
  -> Frame Pipeline (spring + inertia + finder + pacer + policy)
  -> Renderer (transform -> D2D / DComp overlay window)
```

- 文件 I/O、配置热重载、日志落盘绝不进入输入采样与渲染循环。
- 指针与所有动画收敛超过 `idle_sleep_after_ms`（默认 `120ms`）后释放高精度计时器并降频轮询（零重绘）。
