# 模块运行方式

## ABI 与生命周期

从同版本 SDK 的 `templates/c`、`templates/c-ui`、`templates/rust` 或 `templates/rust-ui` 出发。重点看 `sdk/c/canopus_module_entry.h`、`canopus_abi.h`、`canopus_services.h`、`canopus_ui.h`。生成模板负责声明和链接入口，保留版本对应的结构体顺序和导出方式。

| 回调 | 适合做什么 |
|---|---|
| prepare | 检查必需服务、结构可用长度和接口版本，缺失时返回具体错误 |
| activate | 初始化业务与可释放的资源。UI 模块在此注册入口 |
| deactivate | 撤销入口、监听和本次激活的工作 |
| stop | 结束尚未清理的资源，避免重复释放 |
| query | 向提供的状态写入器报告状态，保持查询无业务副作用 |

C 用 `CANOPUS_MODULE_ENTRY(descriptor)`，描述符依次核对大小、ABI、ID、版本、构建标记、目标与回调。目标工程保留 `CANOPUS_TARGET_ID`。portable 工程按生成的模板填写标记。公共 Canopus ABI、目标包的 module ABI、SDK 目标包 revision 和 Supervisor revision 含义不同。

Rust 项目用 `#![no_std]`，导出 `canopus_module_descriptor` 和模板要求的 `extern "C"` 函数。保留 panic handler，按当前 edition 使用相应导出标记。业务逻辑放普通模块，FFI 只负责边界转换。指针先检查可用性，访问可选尾部字段前核对 `struct_size`，使用完毕不保留本次上下文或临时字符串指针。

## 服务调用和私有数据

例如 C 里先用 `canopus_services_has(ctx, CANOPUS_SVC_FS, 1)` 检查服务。按实际 SDK 提供的对象表调用。下面的函数假定调用者已经验证 `ctx->fs` 存在。读写按返回字节数判断，所有已打开句柄都要关闭。

```c
static int32_t save_score(const struct canopus_context_v1 *ctx, uint8_t score)
{
    int32_t fd = ctx->fs->open(ctx, "score", CANOPUS_FS_WRITE);
    if (fd < 0) return fd;
    int32_t n = ctx->fs->write(ctx, fd, &score, 1);
    int32_t closed = ctx->fs->close(ctx, fd);
    if (n < 0) return n;
    if (n != 1) return CANOPUS_SVC_ERR_IO;
    return closed;
}
```

读取用 `CANOPUS_FS_READ`。仅明确的 `CANOPUS_SVC_ERR_NOTFOUND` 表示首次尚未保存。其他错误应保留。单字节分数要求读满一字节且范围有效。若界面表示已保存，写入并关闭成功后再更新对应状态。模块的静态变量只覆盖当前加载期。

## UI 事件链

1. `activate` 调用 `ctx->ui->set_entry(ctx, &entry)`，入口声明 `on_open`、`on_event`。不注册 UI 的模块无需这一步。入口已注册仍需从管理器打开。
2. `on_open` 在 UI 任务中构建并提交首棵树。`tree_begin` 成功后，调用 `navigation_page`，添加 `status_row`、`action_row` 或 `switch_row`，`end` 关闭容器，最后 `tree_commit`。提交前任一步失败对已创建的树调用 `tree_abort` 并返回原错。提交结果直接返回。
3. 每个属性结构包含自身大小。文本长度为 UTF-8 字节数，不算末尾 NUL。临时缓冲区至少活到提交。节点 ID 在树内稳定且唯一。事件 ID 用独立的枚举，按钮的 `event_id` 要与回调分支对应。
4. 在 `on_event` 先判事件类型，再看编号。更新状态后重新构造并提交页面。动作、开关及返回手势按具体控件和 SDK 的事件定义处理。需要子页时将当前视图作为状态，借 `on_back` 消费内部返回。
5. 结束服务前调用 `ctx->ui->set_entry(ctx, 0)` 注销。Rust 对应操作传空指针。界面打不开先查激活状态和入口，再看首帧返回值，最后检查资源加载。
