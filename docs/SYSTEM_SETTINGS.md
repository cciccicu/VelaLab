# 不依赖界面操作的系统设置

[按板号查设置、取值和权限](SETTINGS_CATALOG.md) · [原生服务](GUEST_TOOLS.md) · [Rust 接口](RUST.md#设备系统设置) · [首启与配对](DEVELOPMENT_SETUP.md)

开发实例应能按固件原本的方式修改偏好，之后继续在设备上修改。这里的操作不发送触摸或按键，不保持唤醒。除明确的伴侣校时外不更改系统时钟，也不在调试结束时恢复旧值。验证息屏效果时单独调用 `wake`，让固件自然计时。

## 唤醒屏幕

`wake` 是一次亮屏操作。Guest Tools 在原厂界面线程调用 `screen_turn_on(tag, reason)`，使用原厂 `uv_brightness` 的软件亮屏原因码 25。适配新固件时，按这个调用点核对[地址表](../emulator/src/guest/controls/catalog.rs)中的入口。部分版本把实际点亮面板的代码拆到了内部函数，保留关机检查和屏幕状态判断的外层入口才是要绑定的函数。

已亮屏时跳过请求。黑屏或处于息屏显示时，调用后等待屏幕进入可交互状态。此操作需要 Guest Tools，无需开启 GDB。它不会更改亮屏时长、双击、上滑或息屏表盘设置，也不会注入触摸或按键。

本次对公开预设中的 73 个固件包和实验配置中的 12 个包逐版核对了调用点。Windows 上用临时实例从黑屏唤醒手环 10（3.1.33）、REDMI Watch 5 eSIM（3.110.078）和小米 Watch S5 46mm（4.103.055），均恢复了可交互页面。REDMI Watch 5 eSIM 还验证了从息屏表盘唤醒，XRING 按键边沿计数保持为 0。其余版本仅做静态核对。后文早期实验中的按键和手势记录描述当时的测试方式。

## 当前入口

Rust 客户端通过 `device.settings_catalog()?` 离线查询实例所选固件支持的设置，通过 [`session.settings()`](RUST.md#设备系统设置) 读取、写入、等待发布和提交设置。[CLI](CLI.md#设备设置和时制) 的 `settings set` 和 [MCP](EMULATOR-MCP.md#设备设置和外设) 的 `device_settings` 写入动作会等待属性发布，支持时主动提交。`velalab device lab9 status --details` 可查看现有的语言、时区和引导状态。调试终端可以用 `getprop persist.screen.dimmer_timeout` 观察已发布的属性。属性为空时固件可能仍在使用默认值。

[宿主适配](../emulator/src/guest/controls.rs)在原厂 AP 完整 SHA-256 校验后组装导入表。仅在启用 Guest Tools 并以 `--debug` 启动时安装已核对的设置项。机型有同名字符串也不自动获得写权限。每次请求只携带[键编号和可选值](../emulator/guest/preferences.rs)，不接受任意属性名、回调、指针、指令或系统命令。

[原生任务](../emulator/guest/controls.rs)通过 NuttX 命名队列 `ui_data_msg` 发送服务自己的数据事件。屏幕服务和 UI 分发循环都就绪并一致时才执行。执行端使用与固件设置页相同的函数，按固件规则处理计时、开关和通知。消息只引用服务自有的常驻工作区。排队超时后取消尚未执行的请求，在旧事件被处理前拒绝新请求。已经开始执行的请求超时后结果未知，不重发。

## 一次写入的四种证据

1. **运行值**由原厂 getter 读回，或在编译器内联 getter 时读取已核对的只读字段。策略可以限制结果。
2. **属性发布**由固件属性客户端读回。异步写入时可能仍是旧值。等待阶段只重新观察。已采用的出厂默认值可能从未写入，对相同值的设置也可能没有操作。
3. **持久化**由固件属性服务负责。若要紧接着停机，先核对目标属性已发布，再单独请求原厂属性服务提交。该请求会提交**全库**待写项，不能只刷新一项，也不提供跨键原子性。已验证的固件保留了 KVDB 的提交事务，客户端包装函数可能已被链接优化删除。[上游客户端](https://github.com/open-vela/frameworks_system_utils/blob/dev/kvdb/client.c)和[服务](https://github.com/open-vela/frameworks_system_utils/blob/dev/kvdb/server.c)可对照 `property_commit`。数据库返回成功后仍可用冷启动独立复核。
4. **实际效果**要看计时器、驱动、面板或其他消费者。应用持有的常亮请求、低电量、佩戴、睡眠、时段等都可能改变结果。运行值与屏幕是否点亮分别报告。

## 12 和 24 小时制

设备的 `persist.system_time_format` 使用 `true` 表示 12 小时，`false` 表示 24 小时。Guest Tools 从固件属性客户端读取，缺值时保留“未知”。写入经过虚拟伴侣的原厂时钟同步，明确传入 `is_12_hour_format`。这项操作也会设置时间和宿主时区，不能当作独立于时钟的纯属性写入。没有直接改写属性库。

## 从实况区分息屏显示和完全关屏

`session.status().await?.probe` 中的 `screen_state()` 在面板不可见时返回 `Off`。对完整原厂 AP 摘要吻合的固件，管理进程按屏幕服务布局只读采样 RAM。早期服务一次获取亮屏占用数、模式和该版本需要的显示使能位。按原厂 getter，存在正数亮屏占用时，即使模式字节为 1 也仍然是活动页面。无占用、允许显示且模式为 1 才是 `AlwaysOn`。不使用设置值、彩色像素数或两帧的差异作判据。缺少已验证的服务布局时，BES 只能报告面板可见性，XRING 沿用硬件空闲位。

另一类服务单独保存最终生效的模式。原厂 AP 中，手环 10 Pro 4.103.053、4.103.060 和 REDMI Watch 7 4.100.121 的 MiwearScreen 状态写入、读取和日志字符串表均对应屏幕服务基址加 `0x549` 的一个字节，依次为 OFF、AOD、ON、UNCONTROLLED。此类布局只取这一个字节，面板可见且读到 1 时报告息屏显示。

用 `device_status` 查看当前状态。测试息屏显示前，先选用带息屏内容的表盘并在系统设置里启用该功能，再用 `device_interact` 发送 `screen_off`。检查屏幕状态和截图后，用 `wake` 重新点亮。
