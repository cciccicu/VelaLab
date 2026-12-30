# 离线产物检查

本目录由 VelaLab 维护。解析器只接收文件内容和可选的目标标识，构建时只依赖 Cargo 软件包。这里没有引入 AstroBox 源文件，也不需要蓝牙、模拟器进程或设备连接。模拟器的[虚拟伴侣](../../emulator/companion/)负责向设备查询真实目标、安装和读回结果。

格式规则对照 AstroBox Core 的固定版本 `2e47df1f3f553c08c37d440d99748e13ade24d82`。

| VelaLab 实现 | 核对依据 |
|---|---|
| [表盘和 MWZ](../watchface-format/src/lib.rs) | [表盘字段布局](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/blob/2e47df1f3f553c08c37d440d99748e13ade24d82/src/device/xiaomi/config.rs)及 [ID、版本与 MWZ 主文件选择](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/blob/2e47df1f3f553c08c37d440d99748e13ade24d82/src/device/xiaomi/resutils.rs) |
| [Canopus 包与 CMI2 收据](src/native/archive.rs) | [模块标识与 ABI](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/blob/2e47df1f3f553c08c37d440d99748e13ade24d82/src/device/canopus.rs)及 [TAR、收据与资源覆盖规则](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/blob/2e47df1f3f553c08c37d440d99748e13ade24d82/src/device/canopus/package.rs) |

MWZ 检查会比对声明的 ID 和实际二进制头。安装请求使用同一主文件的 ID 和版本，只向固件发送解出的运行文件。按内容核对时同样比较该文件。Canopus 检查会核对全包摘要与收据，再对所选目标检查 ELF 和最终生效的资源。未指定目标时检查全部目标。这些结果只说明文件本身的情况，设备是否接受安装以实际回执为准。
