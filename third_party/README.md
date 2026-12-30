# 第三方源码边界

AstroBox 改动以补丁保存在此目录。QEMU 硬件模拟在独立仓库维护。固定提交、上游链接和许可见[构建说明](../docs/BUILD.md#源码与改动)。

| 位置 | 维护范围 |
|---|---|
| `.local/AstroBox-NG/src-tauri/modules/` | AstroBox 构建工作树。Git 检出的 HEAD 固定在上游提交，构建脚本将补丁应用到工作树 |
| [astrobox/](astrobox/) | 项目维护的 AstroBox 版本和补丁 |
| [qemu-miwear](https://github.com/cciccicu/qemu-miwear/tree/velalab) | QEMU 设备、板级支持和通用模拟器改动 |
| [emulator/companion/](../emulator/companion/) | VelaLab 虚拟伴侣的连接管理、设备操作与回执。上游模块提供蓝牙传输和小米设备协议 |
| [crates/artifacts/](../crates/artifacts/) | VelaLab 的离线产物解析，不依赖上游蓝牙或设备运行时 |

## AstroBox

Windows 和 Linux 共用 [revisions.txt](astrobox/revisions.txt)。每行依次列出模块仓库后缀、固定提交和按应用顺序排列的补丁文件名。Core 使用 [network](astrobox/network.patch)（固定小米蓝牙联网所用的 ipstack 版本） 和 [canopus](astrobox/canopus.patch)。[sync](astrobox/sync.patch) 允许省略小时制，向调用方传递校时和语言请求的入队错误。[interconnect](astrobox/interconnect.patch) 按包名维护手机侧状态。[watchface](astrobox/watchface.patch) 将 VelaLab 已解析的表盘 ID 和版本传给安装请求，发送表盘运行文件。MWZ 先由 VelaLab 取出主文件。Pb 使用 [time](astrobox/time.patch)。

Bluetooth 仅使用上游的 `src/emu/codec.rs` 和 `src/emu/session.rs`。[伴侣构建脚本](../emulator/companion/build.rs)将它们原样复制到 Cargo 的 `OUT_DIR` 中编译，让宿主源码格式化与上游检出相互独立。蓝牙桌面界面、系统蓝牙适配器和 Tauri 依赖均不参加构建。

## QEMU

[公开 Fork](https://github.com/cciccicu/qemu-miwear) 的 `velalab` 分支基于 [AstralSightStudios/qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)。硬件改动在 Fork 按功能提交。按需从上游合入更新，便于向上游单独贡献通用改动。

- BES 和玄戒 T1 的机器及外设见 [hw/arm](https://github.com/cciccicu/qemu-miwear/tree/velalab/hw/arm) 和 [hw/arm/xring](https://github.com/cciccicu/qemu-miwear/tree/velalab/hw/arm/xring)。
- [Guest Tools 虚拟设备](https://github.com/cciccicu/qemu-miwear/blob/velalab/hw/arm/velalab-tools.c) 提供 ROM、RAM、MMIO 与字符设备。设备任务和协议由 [VelaLab](../emulator/guest/README.md) 维护。
- TCG 子页取指与 [QMP 分段内存读取](https://github.com/cciccicu/qemu-miwear/blob/velalab/qapi/machine.json) 在 Fork 内实现，宿主通过 QMP 观测设备。

Windows 和 Linux 默认构建 [qemu-source.sh](../scripts/qemu-source.sh) 指定的提交。开发时可[显式指定本地工作树](../docs/BUILD.md#本地联调-qemu)。
