# 原厂 QEMU 暂停与继续

`Session::pause()` 和 `resume()` 只改变当前 QEMU 实例的虚拟 CPU 执行状态。CLI 使用 `velalab device 实例 pause` 或 `resume`，MCP 使用 `device_lifecycle` 的同名动作。重复设置同一状态时返回 `false`，未确认成功时报告错误。宿主等待期限继续计时，断开调试连接不会自动恢复运行。

## 如何判断结果

[`Session::set_execution`](../emulator/src/worker/execution.rs)接受绑定在特定运行上的 `Session`、从本次 `status()` 读到的 `boot_generation`，以及明确的 `ExecutionTarget::Paused` 或 `ExecutionTarget::Running`。不提供取反操作。查询仍通过现有状态的 `probe.qmp` 读取。应用是否前台、系统服务是否就绪以及屏幕是否可见分别判断。

| 结果 | 依据与后续处理 |
| --- | --- |
| 普通错误 | 虚拟 CPU 切换命令尚未发出。例如实例已停、会话或复位代次改变、输入占用、前置查询失败 |
| `Unchanged` | `query-status` 已是目标状态，没有发送切换命令 |
| `Confirmed` | QMP 正回执，读回的状态和 `running` 标志一致，且状态符合请求 |
| `Rejected` | QMP 返回同一请求序号的明确错误 |
| `Unknown` | 提交后丢失管理进程或 QMP 回执，或响应无效。应重新查看状态，不能断言命令没有执行 |
| `Accepted` | QMP 已接受，读回时状态不符、代次改变或查询失败。保留读到的实际状态或结构化错误 |

QEMU [stop 与 cont](https://github.com/cciccicu/qemu-miwear/blob/e4a57c776e3ef609550ff341fc7d6186a07af611/qapi/misc.json) 在某些其他状态下也可能返回成功，且可能影响迁移或挂起。因此只在观测到 `running` 时发送 `stop`，在 `paused` 时发送 `cont`。拒绝对调试中断、客户机崩溃、I/O 错误等状态擅自继续。与独立调试器并发时无法保证查询和写入原子化，切换后独立核对，失去确认不重发。

## 会话、并发与停机

- [管理进程](../emulator/src/worker.rs)在收到内部请求时检查会话和复位代次。前置查询后、实际发送前再次检查代次，收到正回执后以及读回状态后也检查。已经收到的正回执会保留。
- 按键、表冠、触摸中的输入与执行状态切换共用输入通道的短期互斥锁。占用时立即返回 `Busy`，避免在一次按下与松开之间暂停。暂停后不再持有该锁。请求不等待配对、Guest Tools 或固件启动就绪。
- 状态与 CPU 现场使用独立的诊断通道。暂停不占用实例生命周期锁或宿主停机通道。`Device::stop(false)` 仍直接发送 `quit`，`Device::stop(true)` 仍由宿主核对并结束 QEMU 进程。两者均无需先继续虚拟 CPU。
- 暂停期间宿主时间、伴侣和管理请求的截止时间照常推进。客户机服务、输入和等待操作可能失败或超时。继续只请求恢复执行，不补发操作、自动校时、连接伴侣或重启客户机。
