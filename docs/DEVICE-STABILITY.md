# 国际版设备的快应用限制

2026-12-28 在 Windows x64 上用隔离实例、[原厂全量固件](DEVICES.md)和虚拟蓝牙实测。两项限制均按设备代号和固件版本生效，其他版本需要单独验证。快应用开发可选已实测打开 KeyTrial 的 [国行机型](RESULTS.md) `n67@3.1.190` 或 `n62@4.8.0`。

| 固件 | 开发时可用的操作 | 当前限制 |
|---|---|---|
| [手环 9 Pro 国际版](screens/n67gl-face.png) `n67gl@2.1.59` | 查询、安装和卸载快应用，操作设备，读取日志与控件树 | 启动快应用会导致固件重启，模拟器拒绝发送启动命令 |
| [Watch S3 国际版](screens/n62w-face.png) `n62w@2.6.0` | 操作设备、管理表盘，读取日志与控件树 | 快应用服务无响应，查询、安装、卸载和启动均直接报错 |

`velalab emulator presets` 标出受限的固件。模拟器 MCP 的 `emulator_models` 在有受限版本时返回 `quick_app_notes`，键为固件版本，值为对应的限制说明。调用受限操作会收到 `quickapp_unavailable`。模拟器不会替换固件或自动重启实例。通过手表界面执行的操作仍由原厂固件处理。

## 手环 9 Pro 国际版

调整前，分别安装并启动 `org.vela.keytrial`、`com.example.quickapp` 和 `org.velalab.consolelab`。三款应用都进入 `launching`，在创建快应用界面时就发生相同故障。串口记录了 `Crash happened` 和第二次开机。设备保存的 `/data/log/tmp.log` 中有更具体的错误，摘录如下。

```text
[AIOTJS] [run:344] Running (Async Mode)...
[WIDGETLOG] gui_set_screen_widget: end
[31] [ap] arm_usagefault: PANIC!!! Usage Fault:
[31] [ap] arm_usagefault: Invalid state
[31] [ap] up_dump_register: ... LR: 0c0bda39  PC: 00000000
```

检查了导入的 AP、282 个系统文件和 3 个触控文件，内容均与国际版 OTA 对应条目一致。系统文件包含 32 个国际化资源和 6 个字体文件。将测试伴侣上报的地区改成美国，设备确认收到 `US` 后仍复现。尚未确认哪项底层差异引发故障，也未找到能修复它的开发模式设置。

调整后，在同一会话尝试启动 KeyTrial 和 ConsoleLab，均得到明确错误。卸载、重新安装、查询 ConsoleLab 成功，蓝牙保持连接。

## Watch S3 国际版

调整前，在同一连接中先查表盘、再查快应用、最后再查表盘。两次都能读出表盘列表，中间的快应用查询等待约 12 秒后超时。全量包里有 `vela_quickapp.bin`。对比国行 `n62@4.8.0`，这份国际版 AP 存在挂载 `/quickapp` 的命令，但未找到对应的应用请求处理、安装和启动服务标记。仅凭分区名不能判断服务可用。[小米 Watch S3 FAQ](https://www.mi.com/global/support/faq/details/KA-92914/) 介绍的预装应用也没有说明这版固件支持外部 RPK 部署。

调整后，四类快应用操作均在发送前报错，表盘查询仍然成功。完成新手引导，关机重开后可以亮屏并看到原厂表盘。若在配对后中断引导，下次启动可能停留在 HyperOS 标志。此时可用 `device <实例名> widget-tree` 检查是否已有 “Start” 控件，按实际坐标点按并完成引导。
