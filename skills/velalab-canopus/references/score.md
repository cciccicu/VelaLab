# 计分器 · C 与 Rust 对照

从所选 SDK 的 UI 模板做一个计分器，点击加分，打开双倍开关后每次加两分，最高 99。示例使用 Canopus 0.2.1 模板，复用生成的入口和渲染逻辑。每种语言在独立空目录进行。目标替换为真实固件。

## C

```sh
velalab init canopus --template c-ui --id lab_taps --target xiaomi-band-10-3.1.33
```

在生成的 `src/lab_taps.c` 中替换整个 `on_event`。保留原有的 `EV_ADD`、`EV_TOGGLE`、`s_state` 和 `render`。关联方式是 `action_row` 设置事件编号，`on_event` 读同一编号，`render` 再由状态计算文字和开关。

```c
static int32_t on_event(const struct canopus_context_v1 *ctx,
                        struct canopus_ui_context_v1 *ui,
                        const struct canopus_ui_event_v1 *event,
                        void *user_data)
{
    (void)user_data;
    if (!event) return CANOPUS_UI_ERR_ARGUMENT;
    if (event->type != CANOPUS_UI_EVENT_ACTIVATE &&
        event->type != CANOPUS_UI_EVENT_VALUE_CHANGED) return CANOPUS_UI_OK;
    switch (event->event_id) {
    case EV_ADD: {
        uint32_t next = s_state.clicks + (s_state.checked ? 2u : 1u);
        s_state.clicks = next > 99u ? 99u : next;
        break;
    }
    case EV_TOGGLE:
        s_state.checked = !s_state.checked;
        break;
    default:
        return CANOPUS_UI_ERR_ARGUMENT;
    }
    return render(ctx, ui);
}
```

## Rust

```sh
velalab init canopus --template rust-ui --id lab_score --target xiaomi-band-10-3.1.33
```

在生成的 `src/lib.rs` 中只替换 `on_event` 里的 `match event.event_id`。保留空指针检查、事件类型检查和末尾的 `unsafe { render(ctx, ui) }`。模板由 UI 回调更新这两个原子量。

```rust
match event.event_id {
    EV_ADD => {
        let step = if CHECKED.load(Ordering::Relaxed) == 0 { 1 } else { 2 };
        let score = CLICKS.load(Ordering::Relaxed);
        CLICKS.store((score + step).min(99), Ordering::Relaxed);
    }
    EV_TOGGLE => {
        CHECKED.fetch_xor(1, Ordering::Relaxed);
    }
    _ => return UI_ERR_ARGUMENT,
}
```

## 两个模板共用的文案与验证方法

在 `i18n/zh-CN.toml` 修改现有键。若提供其他语言，同步修改相应语言的值。UI 标题另查模板的页面标题和入口标签。

```toml
TAP_COUNT = "得分"
ADD_ONE = "加分"
ADD_HINT = "最高 99 分"
SWITCH = "双倍"
```

运行 `velalab build`，使用 `velalab inspect 实际路径.canopus --target xiaomi-band-10-3.1.33` 核对目标和模块。安装并激活后，在 Manager 打开模块。初始值为 0 时，先加一次读到 1，再切换双倍、加一次读到 3。若开关点击一次翻转两次，检查固件交付的事件类型，分别处理按钮的 ACTIVATE 和开关的 VALUE_CHANGED。示例只保留模块本次加载期间的内存状态。
