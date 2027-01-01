# 上游依赖与许可

VelaLab 的[项目许可](../LICENSE)适用于自有代码。第三方代码、字体、文档和设备素材各有来源，使用时请查看相应项目或文件的声明。

## Canopus 开发版 Manager

[预编译表盘](../emulator/canopus/)来自 [AstralSight Studios 的 Canopus 源码 cc4eb43](https://github.com/AstralSightStudios/Canopus/tree/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2)。Manager、Supervisor 和安装器使用上游的 [AGPL-3.0-only 许可](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/LICENSE)。[上游许可说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/README.md#license)另列出对独立模块的例外。

维护者按上游说明为每个固件目标独立生成资源，将各目标的 `main.lua` 和 `.bin` 文件分别放入 `<资源目录>/<完整目标名>/`。在 VelaLab 仓库执行 `python scripts/package-canopus-manager.py <velalab-watchface 路径> <资源目录>` 更新表盘。VelaLab 的构建和安装脚本只复制成品。

## 从源码构建 VelaLab

Windows、Linux 和 macOS 共用以下版本文件。构建脚本把源码检出到 `.local/upstream/`，不把上游仓库提交进 VelaLab。只开发 Rust 部分时，[先准备 AstroBox 模块](../CONTRIBUTING.md#从源码开始)即可。

| 组件 | 用途 | 版本和本地改动 |
| --- | --- | --- |
| AstroBox | [虚拟蓝牙伴侣](../emulator/companion/)的传输、设备协议和联网 | [模块清单](astrobox/revisions.txt)和[补丁](astrobox/) |
| qemu-miwear | 模拟 BES、玄戒 T1 芯片及外设 | [固定提交与归档校验值](qemu/source.sh)，硬件改动在 [VelaLab Fork](https://github.com/cciccicu/qemu-miwear/tree/velalab) 维护 |
| Rust 库 | 宿主、编译器、客户端和 Python 扩展 | [Cargo.lock](../Cargo.lock)，包括 Canopus 的清单、ELF 和打包库 |
| npm 包 | 图形界面、编辑器插件和官方模拟器调试 | [桌面端](../apps/desktop/package-lock.json) · [VS Code](../apps/vscode/package-lock.json) · [Inspector](../emulator/official/inspector/package-lock.json) |

## AstroBox

[伴侣实现](../emulator/companion/src/lib.rs)基于 AstralSight Studios / AstroBox 团队的 [Bluetooth 示例](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth/blob/8c9cc3c1ddb660da18a9e7206ae6f95500ed3597/examples/emulator.rs)。构建时只取 Core、Bluetooth 和 Pb。Core 和 Bluetooth 的上游说明还要求保留项目署名。

| 模块 | VelaLab 使用的部分 | 固定版本中的许可声明 |
| --- | --- | --- |
| [Core](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core) | 设备协议，启用小米蓝牙联网 | [AGPL v3 与署名条款](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/blob/2e47df1f3f553c08c37d440d99748e13ade24d82/README.md) |
| [Bluetooth](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth) | [构建脚本](../emulator/companion/build.rs)仅将 `src/emu/` 下的 `codec.rs` 和 `session.rs` 复制到 Cargo 输出目录编译 | [AGPL v3 与署名条款](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth/blob/8c9cc3c1ddb660da18a9e7206ae6f95500ed3597/README.md) |
| [Pb](https://github.com/AstralSightStudios/AstroBox-NG-Module-Pb) | 协议消息定义及生成代码 | AGPL v3 |

[清单](astrobox/revisions.txt)每行依次写仓库名后缀、提交和按顺序应用的补丁。修改上游代码时，把改动保存在对应补丁里。更新版本的步骤见[构建说明](../docs/BUILD.md#源码与改动)。

| 补丁 | 作用 |
| --- | --- |
| [xiaomi-only](astrobox/xiaomi-only.patch) | 只编译小米设备路径，去掉 Vivo-MsgPack 依赖和未使用的多品牌 RPC 入口。校时和快应用的分发逻辑分别由下方 sync 和 interconnect 补丁调整。 |
| [network](astrobox/network.patch) | 通过 HTTPS 获取 [ipstack-astrobox](https://github.com/searchstars/ipstack-astrobox)，固定到指定提交。联网仍需固件支持。 |
| [canopus](astrobox/canopus.patch) | 指定模块安装目标，保留 CPC2 原始回执。 |
| [sync](astrobox/sync.patch) | 校时可省略小时制，向调用方返回校时和语言请求的入队错误。 |
| [interconnect](astrobox/interconnect.patch) | 按连接和应用包名维护模拟的手机端状态。 |
| [watchface](astrobox/watchface.patch) | 使用 VelaLab 解析的表盘 ID、版本和运行文件。MWZ 由 VelaLab 先解包。 |
| [codegen](astrobox/codegen.patch) | Pb 在 Cargo 各自的构建目录生成协议代码，避免同时编译多个架构时互相覆盖。 |
| [time](astrobox/time.patch) | 修正 Pb 的时区偏移编码，使用以 15 分钟为单位的 `sint32`。对照 [Gadgetbridge 的 TimeZone 定义](https://codeberg.org/Freeyourgadget/Gadgetbridge/src/branch/master/GBProtobufGenerator/src/main/proto/xiaomi/wear_common.proto)，在两款设备上验证了东八区慢四小时的问题已修复。 |

## QEMU

[公开 Fork](https://github.com/cciccicu/qemu-miwear) 的 `velalab` 分支基于 [AstralSightStudios/qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)。硬件改动在 Fork 按功能提交。源码保留 [COPYING](https://github.com/cciccicu/qemu-miwear/blob/velalab/COPYING) 和各文件的许可。

- BES 和玄戒 T1 的机器及外设见 [hw/arm](https://github.com/cciccicu/qemu-miwear/tree/velalab/hw/arm) 和 [hw/arm/xring](https://github.com/cciccicu/qemu-miwear/tree/velalab/hw/arm/xring)。
- [Guest Tools 虚拟设备](https://github.com/cciccicu/qemu-miwear/blob/velalab/hw/arm/velalab-tools.c) 提供 ROM、RAM、MMIO 与字符设备。设备任务和协议由 [VelaLab](../emulator/guest/README.md) 维护。
- TCG 子页取指与 [QMP 分段内存读取](https://github.com/cciccicu/qemu-miwear/blob/velalab/qapi/machine.json) 在 Fork 内实现，宿主通过 QMP 观测设备。

默认构建使用[固定提交](qemu/source.sh)。开发时可[指定本地工作树](../docs/BUILD.md#本地联调-qemu)。机型接线和验证记录见 [QEMU 说明](qemu/README.md)。

## 开发工具和参考资料

- 快应用使用小米 AIoT Toolkit 和 JSC，版本由[工具链管理器](../compilers/quickapp/src/managed.rs)指定。原生模块使用 [Canopus SDK](https://github.com/AstralSightStudios/Canopus)，可用版本见 [SDK 配置](../compilers/canopus/src/sdk.rs)，设备端组件的许可见 [Canopus 开发说明](../docs/CANOPUS-DEVELOPMENT.md)。
- VelaLab 的 Rust 表盘编译器使用的图像库、格式资料和参考工具见[表盘编译器来源说明](../compilers/watchface/THIRD_PARTY.md)。[示例表盘](../examples/watchface/)附带的字体授权放在各自的 `fonts/LICENSE.txt` 中。
- 开发实例的配对数据存储参考了 AstralSight Studios 的 [MirageKit](https://github.com/AstralSightStudios/Mirage/tree/fda2da9dd40507590f12f9ffc62b072aca91c244/Packages/MirageKit)（AGPL v3）中的 BindInfo 和 BindSeed 约定。
- 快应用 Skill 收录小米 Vela JS 中文文档，Markdown 来自 CheongSzesuen/VelaDocs。原文、转换版本和整理范围见[文档索引](../skills/velalab-quickapp/references/manual.md)。
- [原厂 OTA 固件](../docs/FIRMWARE_CACHE.md)和[官方模拟器镜像](../docs/OFFICIAL.md)在本机单独准备。[桌面端](../docs/DESKTOP.md#操作屏幕)可读取本机小米 SDK 已安装的设备外观素材。
