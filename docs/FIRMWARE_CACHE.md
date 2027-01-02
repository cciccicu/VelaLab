# 原厂 OTA 缓存

创建设备只下载选中的固件。相同的包可以重复使用，已有全量 OTA 时也可以[从本地文件创建](#离线存档)。[设备清单](DEVICES.md)中的 58 个板型共 172 种预设组合，对应 89 份不同内容的原包，多个板型可以共用一份；其中 85 份可从内置归档获取，小米手环 12 的 4 份固件仅支持本地导入，不下载也不进入缓存。

| 想做什么 | 命令 |
| --- | --- |
| 看已经下载的包 | `velalab emulator cache` |
| 对照全部可用版本 | `velalab emulator cache --details` |
| 清理手环 10 的 3.1.33 自动下载包 | `velalab emulator cache --remove o66@3.1.33` |

清理固件缓存会保留已创建的设备和存档。以后要从原包重建设备时，需要重新下载或提供本地文件。

## 缓存状态

`Host::firmware_cache()` 和 `velalab emulator cache --details` 按 `VELALAB_HOME/cache/firmware` 中的下载文件名分组。返回该文件对应的全部设备和版本、目录标注的下载长度、已缓存的逻辑字节数，以及整份目录中已知固件的逻辑字节数。仅支持本地导入的固件不进入清单，也不能通过缓存清理命令删除。普通版和 NFC 使用同一个文件名时只计一次。两条路径即使内容相同仍占两个目录项。不计入实例、临时下载、目录元数据和未登记的文件。

| 状态 | 依据 |
|---|---|
| `Missing` | 缓存文件或所在目录不存在 |
| `Present` | 普通文件且长度匹配，尚未校验内容 |
| `WrongSize` | 长度不符，保留实际字节数 |
| `NotRegular` | 目录、链接、重解析点等，既不跟随也不累计 |

查询不启动下载，也不会为了查看而创建目录。权限及其他 I/O 故障向上返回。可用下方测试复核自己的缓存，不会改动文件。

```bash
cargo test --locked -p velalab-emulator --lib inspect_firmware_cache -- --ignored --nocapture
```

[固件归档检查](../scripts/firmware/README.md)可独立比较上游记录和本地内容。这个开发工具与用户创建实例时的下载器分开。

## 离线存档

有本地全量 OTA 时，把 `--ota` 指向该文件即可。以手环 10 的 3.1.33 固件为例，假设文件已放入当前目录下的 `archive` 文件夹。

```sh
velalab emulator create o66@3.1.33 lab10 --ota ./archive/miwear.watch.o66cn_v3.1.33_full_1426746f.bin
```

小米手环 12（`r66`、`r66nfc`、`r66tc`）的 5.100.002、5.100.005、5.100.007 和 5.100.013 仅支持本地导入，不提供下载地址，也不会下载、复用或写入 `cache/firmware/`。创建时必须用 `--ota` 指向原厂全量 OTA，例如：

```sh
velalab emulator create r66@5.100.013 lab12 --ota ./archive/df96460aa56bc957df15141dafd29376_upd_miwear.watch.r66tc.bin
```

在[固件目录](https://github.com/cciccicu/VelaLab-Firmware/blob/main/CATALOG.md)中按板型和版本查找原包。[Releases](https://github.com/cciccicu/VelaLab-Firmware/releases) 列出已发布的归档。也可以在固件仓库中运行 `python firmware.py fetch o66@3.1.33` 从社区源下载上例文件。

创建实例时，VelaLab 默认从 [VelaLab 固件存档](https://github.com/cciccicu/VelaLab-Firmware/releases/tag/ota-2027-01-01)下载选中的原厂全量 OTA。已有缓存可直接复用。网络中断时，可用浏览器从[目录](https://github.com/cciccicu/VelaLab-Firmware/blob/main/CATALOG.md)下载对应版本，再用 `--ota` 指向本地文件。仅本地固件机型不适用在线下载或缓存复用，必须提供 `--ota`。

固件目录为每个版本保留了社区来源，感谢 [MiWearFirmwareArchives](https://github.com/AstralSightStudios/MiWearFirmwareArchives)、[firmware-archives-public](https://github.com/hrk666666/firmware-archives-public)、[wearables_firmware](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware) 和 [MiWatchesFirmwareArchive](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive)。

## 由 VelaLab 管理的下载

`Entry.managed` 表示文件由 VelaLab 管理。标记为受管文件需要本机的下载回执，且文件身份、大小、最后修改时间与登记相符，硬链接数为 1。只有从内置目录下载、通过 OTA 导入、长度和完整 SHA-256 校验且未覆盖已有文件的结果才会建立回执。手工拷入、以前版本留下的包、未知文件和没有可靠文件标识的缓存仍可按原方式使用，不主动接管。创建时通过本地 OTA 路径显式选中本机受管包会撤销该文件的受管标记。

`firmware::cache::managed::remove(directory, firmware)` 只接收目录和已选固件，调用方应先显示同一文件关联的全部预设。结果可为 `Missing`、`Protected`、`Removed` 或错误。清理前重新获取排他锁并复核文件身份、回执、长度和 SHA-256。使用中的包返回错误，不排队、不重试。若已移除 OTA 而回执删除失败，返回实际字节数和单独的 `marker_error`。上述锁协调使用该实现的进程。请勿同时用外部程序修改缓存目录、回执或链接。

清理不会修改实例登记的源文件名，也不会删除用户单独保存的副本。

## 实测

使用全新的空目录运行以下隔离测试。测试会按内置地址下载手环 9 的 3.1.32 并创建两个测试实例，保留实例及显式副本供检查。

```bash
export VELALAB_HOME="$(mktemp -d)"
cargo test --locked -p velalab-emulator --lib cold_cache_and_local_source -- --ignored --nocapture
./bin/velalab device cache-auto start
./bin/velalab device cache-auto widget-tree
./bin/velalab device cache-auto stop
```

Linux x86_64 实测仅移除 44,018,868 B 的自动下载。两个实例身份均能读回，手动指定的副本仍在。清理后启动原实例至配对确认，控件树 10 节点，正常退出。另测同名文件抢先落盘、改写后恢复时间戳、同内容替换、损坏回执、硬链接、软链接与并发占用。Windows GNU x64 仅针对缓存模块做交叉类型检查，未实机验证文件锁和卷标识。

恢复出厂导入也使用同一文件锁。按实例的登记来源重建时不改变下载归属。若显式选中缓存内的同一文件，清理操作将其视作用户来源，返回 `Protected`。以下测试在独立目录下载 3.1.32，分别按登记来源和显式路径重建，确认 MAC 未变、包仍完整保留。

```bash
VELALAB_HOME="$(mktemp -d)" cargo test --locked -p velalab-emulator --lib explicit_reset_source_is_protected_from_cleanup -- --ignored --nocapture
```
