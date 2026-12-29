# 第三方源码边界

这里保存 VelaLab 对上游源码的补丁。固定提交、上游链接和许可见[构建说明](../docs/BUILD.md#源码与改动)。

| 位置 | 维护范围 |
|---|---|
| `.local/AstroBox-NG/src-tauri/modules/` | AstroBox 构建工作树。Git 检出的 HEAD 固定在上游提交，构建脚本将补丁应用到工作树 |
| `.local/qemu-miwear/`、Linux 的 `linux-qemu-*` 构建目录 | QEMU 构建工作树。Linux 也允许从固定归档解包 |
| [astrobox/](astrobox/)、[qemu/](qemu/) | 项目维护的上游改动。改动需要写入对应补丁，不能只留在本机工作树里 |
| [emulator/companion/](../emulator/companion/) | VelaLab 虚拟伴侣的连接管理、设备操作与回执。上游模块提供蓝牙传输和小米设备协议 |
| [crates/artifacts/](../crates/artifacts/) | VelaLab 的离线产物解析，不依赖上游蓝牙或设备运行时 |

## AstroBox

Windows 和 Linux 共用 [revisions.txt](astrobox/revisions.txt)。每行依次列出模块仓库后缀、固定提交和按应用顺序排列的补丁文件名。Core 使用 [headless](astrobox/headless.patch) 和 [canopus](astrobox/canopus.patch)，Pb 使用 [time](astrobox/time.patch)。

Bluetooth 仅使用上游的 `src/emu/codec.rs` 和 `src/emu/session.rs`。[伴侣构建脚本](../emulator/companion/build.rs)将它们原样复制到 Cargo 的 `OUT_DIR` 中编译，让宿主源码格式化与上游检出相互独立。蓝牙桌面界面、系统蓝牙适配器和 Tauri 依赖均不参加构建。

## QEMU

两端构建脚本按 [qemu-source.sh](../scripts/qemu-source.sh) 的固定提交和顺序整组应用补丁。设备实现按文件划分。`guest-tools` 在 `hw/arm/meson.build` 末尾另加独立的源文件登记，与 `machine-build` 修改的开头分开。这样已有的 Windows 工作树可追加最后一个补丁。

| 补丁 | 作用 |
|---|---|
| [tcg-subpage](qemu/tcg-subpage.patch) | TCG 单条指令子页翻译缓存。由板级 CPU 显式启用，每次取指仍需探测映射 |
| [guest-tools](qemu/guest-tools.patch) | 可选的实例专用 ROM、独立 RAM、MMIO 和本机字符设备。原生任务和协议见[设备程序](../emulator/guest/README.md) |
| [qmp-ram](qemu/qmp-ram.patch) | 为控件树观测提供分段内存读取命令 |
| [machine-build](qemu/machine-build.patch) | ARM 机器注册和构建文件 |
| [storage-input](qemu/storage-input.patch) | SDHCI、eMMC、触摸和 NFC |
| [bes-boards](qemu/bes-boards.patch) | BES 板型、镜像解析、M55 配置及其 TCG 启用条件 |
| [bes-peripherals](qemu/bes-peripherals.patch) | BES 时钟、显示、串口、蓝牙和其他片上外设 |
| [bes-sensors](qemu/bes-sensors.patch) | BES 传感器、SPI 和触摸输入 |
| [xring-t1](qemu/xring-t1.patch) | 玄戒 T1 机器、Merak 和音频处理器 |
| [xring-peripherals](qemu/xring-peripherals.patch) | 玄戒 T1 显示、输入、传感器和总线外设 |
