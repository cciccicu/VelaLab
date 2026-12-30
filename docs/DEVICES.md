# 机型与固件

`velalab emulator presets` 列出 27 个预设，共 33 种机型与固件组合。每个预设以小米代号 `board` 标识。固件列的第一项是创建时的默认版本。用 `velalab emulator list` 查看已创建的实例。

- 创建默认版手环 11 实例用 `velalab emulator create q66 dev`。指定版本用 `velalab emulator create q66@4.100.211 dev211`。实例名由你决定，后续启动用 `velalab device dev211 start`。固件缓存、本地 OTA 及首次配对见[构建与创建实例](BUILD.md#新建开发设备)。
- 表盘编译目标采用 AstroBox 资源 ID。小米手环 8 Pro（`xmb8p`）和 REDMI Watch 4（`xmrw4`）仅提供表盘编译，尚无模拟器预设。格式与验证范围见[表盘编译目标](../compilers/watchface/PROFILES.md)。Canopus 模块需通过 `velalab device <实例名> canopus status` 另行核对 Supervisor 返回的完整固件目标。

已登记的原生服务、虚拟配对确认、快应用和日志源按不同能力验证，见[Guest Tools 实测表](GUEST_RESULTS.md)。

[机型定义](../emulator/src/model/)维护硬件参数和可选版本的顺序。[固件清单](../emulator/src/firmware/catalog.rs)按版本指定下载地址、快应用限制和[固件布局](../emulator/src/firmware/layout.rs)。多个机型可以使用同一版本的固件，仍各自指定默认版本。

## CLI 预设别名

仅 CLI 的 `emulator create` 预设参数接受 16 个 AstroBox ID 作为小米设备代号的别名。一个 ID 对应多款设备时按下表选定标准款，其余 ID 直接对应各自的唯一预设。指定版本仍在选定预设内查找。例如 `xmb9@3.1.35` 选中 `n66`，要创建 NFC 版请用 `n66nfc`。

[模拟器 MCP](EMULATOR-MCP.md) 的 `emulator_instances` 创建时用 `model` 传入小米代号，Rust 的 `Host::create` 用 `board` 传入同一代号。两者都用 `version` 单独指定固件。`emulator_models` 和 `emulator_instances` 还会返回 `watchface_target`，用于选择表盘编译目标。

| AstroBox ID | xmb9 | xmb9p | xmws3 | xmws4 | xmws5 | xmrw6 |
|---|---|---|---|---|---|---|
| 默认预设 | `n66` | `n67` | `n62` | `o62` | `p62` | `p65` |

## 屏幕形状与遮罩

本机小米 SDK 的 `skins` 版本为 **0.0.12**。在 `%USERPROFILE%\.vela\sdk\skins\builtin\` 下，逐个读取 `layout` 的 `parts.device.display` 和 `props.shape`，再核对 `foreground.png` 及虚拟设备的 `skin.name`。尺寸是设备像素，R 为逻辑圆角半径。带表带的外壳尺寸不能用作画布宽高。

| 预设 | 画布 | 形状 | R | SDK 对照皮肤 |
|---|---|---|---:|---|
| `n66`、`n66nfc` | 192×490 | 胶囊 | 96 | `xiaomi_band` |
| `o66`、`o66nfc`、`q66`、`q66nfc` | 212×520 | 胶囊 | 104 | `xiaomi_band_10` |
| `n67`、`n67gl`、`p67` | 336×480 | 圆角矩形 | 40 | `xiaomi_band_pro` |
| `o65`、`o65m`、`p65`、`p65gl` | 432×514 | 圆角矩形 | 80 | `redmi_watch` |
| `n62`、`n62w`、`n62lte`、`n62s`、`n62cg`、`n62car`、`o62`、`o62gl`、`o62lte`、`o62m`、`o63`、`q63` | 466×466 | 圆形 | 233 | `xiaomi_watch`、`xiaomi_s4`、`xiaomi_s4_41` |
| `p62`、`p62lte` | 480×480 | 圆形 | 240 | 无专用皮肤。按 QEMU 可见面板和圆形屏幕计算 |

SDK 只提供上述七套穿戴设备皮肤。表中列出相应屏幕规格的对照，手环 11、10 Pro、REDMI Watch 6 和 Watch S5 等没有独立同名皮肤。对这些型号，轮廓是模拟器采用的几何参数，不能据此确定实物玻璃的精确开口。手环 10 的 R104 来自布局声明，直接按宽度折半会多出 2 像素。

### 前景图实测

从每行中心向左右取连续的 Alpha < 128 区间，排除中心已被遮挡的行，再求整个开口的外接矩形。原点在左上，坐标均包含端点。前景图包含边框、阴影和反光，测得的开口随阈值变化，只用于核查皮肤美术。

| 皮肤 | 前景图像素 | 开口左上至右下 | 开口外接矩形 |
|---|---|---|---|
| `xiaomi_band` | 192×490 | (3,2)–(188,488) | 186×487 |
| `xiaomi_band_10` | 212×520 | (0,9)–(211,509) | 212×501 |
| `xiaomi_band_pro` | 336×480 | (2,2)–(334,477) | 333×476 |
| `redmi_watch` | 432×514 | (2,2)–(429,511) | 428×510 |
| `xiaomi_watch` | 466×466 | (0,1)–(463,465) | 464×465 |
| `xiaomi_s4` | 466×466 | (2,2)–(464,464) | 463×463 |
| `xiaomi_s4_41` | 466×466 | (0,0)–(465,465) | 466×466 |

用 `velalab emulator presets` 或模拟器 MCP 的 `emulator_models` 查看各机型的宽高、形状和半径。Rust 的 `model.visible_span(y)` 按像素中心返回该行可见的横坐标范围，右端不含。截图默认将这个范围以外的像素设为透明，触点也必须在该范围内。需要完整画布时可使用 [CLI 的 `--raw`](CLI.md#截图与触控范围) 或模拟器 MCP 的 `raw: true`。控件树和表盘构建仍使用原来的矩形画布坐标。无需安装 SDK，也未随程序分发皮肤图片。

## 设备预设

下表的版本链接指向原厂全量 OTA。设备端记录仅对应默认版本，“快应用”表示已在模拟器上打开第三方应用。分平台的验证结果见[实测记录](RESULTS.md)。同一份固件可以用于多个硬件型号，选择设备时以预设为准。

### 小米手环

| 设备 | 预设 | 硬件型号 | AstroBox ID | 默认固件 | 其他固件 | 屏幕 | 默认版验证 |
|---|---|---|---|---|---|---|---|
| 小米手环 9 | `n66` | `M2345B1` | `xmb9` | [3.1.32](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin) | [3.1.35](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin) | 192×490 | 快应用 |
| 小米手环 9 NFC | `n66nfc` | `M2346B1` | `xmb9` | [3.1.35](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin) | [3.1.32](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin) | 192×490 | 快应用 |
| 小米手环 9 Pro | `n67` | `M2401B1` | `xmb9p` | [3.1.190](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n67cn-v3.1.190-5a75fc0d/miwear.watch.n67cn_v3.1.190_full_77174e6a.bin) | — | 336×480 | 快应用 |
| 小米手环 9 Pro 国际版 | `n67gl` | `M2402B1` | `xmb9p` | [2.1.59](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n67gl-2.1.59/fea38d1b7eea32415cfb34f35dedf84f_upd_miwear.watch.n67gl.bin) | — | 336×480 | [表盘](screens/n67gl-face.png)、控件树、配对、安装、卸载。[已阻止会引起重启的快应用启动操作](DEVICE-STABILITY.md) |
| 小米手环 10 | `o66` | `M2457B1` | `xmb10` | [3.1.33](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66cn-v3.1.33-838d70cc/miwear.watch.o66cn_v3.1.33_full_1426746f.bin) | — | 212×520 | 快应用 |
| 小米手环 10 NFC | `o66nfc` | `M2456B1` | `xmb10nfc` | [3.1.33](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66nfc-v3.1.33-492e2be8/miwear.watch.o66nfc_v3.1.33_full_1426746f.bin) | — | 212×520 | 快应用 |
| 小米手环 10 Pro | `p67` | `M2551B1` | `xmb10p` | [3.101.043](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p67cn-v3.101.043-c07896c1/miwear.watch.p67cn_v3.101.043_full_a4ce8564.bin) | — | 336×480 | 快应用 |
| 小米手环 11 | `q66` | `M2616B1` | `xmb11` | [4.100.179](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin) | [4.100.211](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin) | 212×520 | 快应用 |
| 小米手环 11 NFC | `q66nfc` | `M2617B1` | `xmb11nfc` | [4.100.211](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin) | [4.100.179](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin) | 212×520 | 快应用 |

### 小米 Watch

| 设备 | 预设 | 硬件型号 | AstroBox ID | 默认固件 | 其他固件 | 屏幕 | 默认版验证 |
|---|---|---|---|---|---|---|---|
| 小米 Watch S3 | `n62` | `M2313W1` | `xmws3` | [4.8.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62-v4.8.0-e2b6a430/mijia.watch.n62_v4.8.0_full_26b986cf.bin) | — | 466×466 | [快应用](screens/n62-keytrial.png) |
| 小米 Watch S3 eSIM | `n62lte` | `M2311W1` | `xmws3` | [4.7.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62lte-v4.7.0-9d394a83/mijia.watch.n62lte_v4.7.0_full_87c451e6.bin) | — | 466×466 | 快应用 |
| 小米 Watch S3 国际版 | `n62w` | `M2323W1` | `xmws3` | [2.6.0](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S3_Global_2.6.0/xiaomi-watch-s3_global_2.6.0.zip) | — | 466×466 | 配对、切换[表盘](screens/n62w-face.png)，[无可用的快应用服务](DEVICE-STABILITY.md) |
| 小米 Watch S3 SU7 限定版 (N62CAR) | `n62car` | `M2311W1` | `xmws3` | [5.3.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62car-v5.3.0-65c2f47a/mijia.watch.n62car_v5.3.0_full_a0cd41f4.bin) | — | 466×466 | 快应用 |
| 小米 Watch S3 SU7 限定版 (N62CG) | `n62cg` | `M2311W1` | `xmws3` | [5.4.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62cg-v5.4.0-5db870f7/mijia.watch.n62cg_v5.4.0_full_49a84696.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 | `o62` | `M2425W1` | `xmws4` | [3.201.79](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62-v3.201.79-88e9c536/mijia.watch.o62_v3.201.79_full_f86aa1eb.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 eSIM | `o62lte` | `M2424W1` | `xmws4` | [3.202.79](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62lte-v3.202.79-48baa0eb/mijia.watch.o62lte_v3.202.79_full_45a9a987.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 国际版 | `o62gl` | `M2425W1` | `xmws4` | [5.4.2](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S4_Global_5.4.2/xiaomi_watch_s4_global_5.4.2.zip) | — | 466×466 | 快应用 |
| 小米 Watch S4 Sport | `n62s` | `M2312W1` | `xmws4` | [3.111.032](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62s-v3.111.032-76c1801b/mijia.watch.n62s_v3.111.032_full_a9933b68.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 41mm | `o63` | `M2502W1` | `xmws441` | [3.100.032](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o63-v3.100.032-6e387e1f/miwear.watch.o63_v3.100.032_full_0d9cb699.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 15 周年版 | `o62m` | `M2426W1` | `xmws4xring` | [3.1.115](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62m-v3.1.115-8b1b0682/mijia.watch.o62m_v3.1.115_full_02222e2c.bin) | — | 466×466 | 快应用 |
| 小米 Watch S5 46mm | `p62` | `M2530W1` | `xmws5` | [4.103.055](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62-v4.103.055-34d58218/miwear.watch.p62_v4.103.055_full_477156f2.bin) | — | 480×480 | 快应用 |
| 小米 Watch S5 46mm eSIM | `p62lte` | `M2517W1` | `xmws5` | [4.113.071](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62lte-v4.113.071-106618ee/miwear.watch.p62lte_v4.113.071_full_dc75597c.bin) | — | 480×480 | 快应用 |
| 小米 Watch S5 41mm | `q63` | `M2606W1` | `xmws541` | [4.101.020](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q63-v4.101.020-8b0f3f08/miwear.watch.q63_v4.101.020_full_4eabac72.bin) | — | 466×466 | 快应用 |

### REDMI Watch

| 设备 | 预设 | 硬件型号 | AstroBox ID | 默认固件 | 其他固件 | 屏幕 | 默认版验证 |
|---|---|---|---|---|---|---|---|
| REDMI Watch 5 | `o65` | `M2427W1` | `xmrw5` | [3.100.105](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65-v3.100.105-03b57329/miwear.watch.o65_v3.100.105_full_987d7afe.bin) | — | 432×514 | 快应用 |
| REDMI Watch 5 eSIM | `o65m` | `M2428W1` | `xmrw5xring` | [3.110.078](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.078-7f9ec178/miwear.watch.o65m_v3.110.078_full_5ad78156.bin) | [3.110.075](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.075-b157c90e/miwear.watch.o65m_v3.110.075_full_e71295c4.bin)、[3.110.029](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.029-9bcad5ff/miwear.watch.o65m_v3.110.029_full_d8cd831c.bin) | 432×514 | [快应用](screens/o65m-keytrial.png)、[自研表盘](screens/o65m-meridian.png) |
| REDMI Watch 6 | `p65` | `M2523W1` | `xmrw6` | [3.100.043](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p65-v3.100.043-5f6695f4/miwear.watch.p65_v3.100.043_full_662aa7db.bin) | — | 432×514 | 快应用 |
| REDMI Watch 6 国际版 | `p65gl` | `M2523W1` | `xmrw6` | [3.200.085](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/REDMI_Watch_6_Global_3.200.085/redmi_watch_6_global_3.200.085.zip) | — | 432×514 | 快应用 |

`o62m` 和 `o65m` 使用玄戒 T1，支持仍处于实验阶段。`o65m` 的 3.110.075 和 3.110.029 也有快应用运行记录。[新实例](BUILD.md#新实例的快应用)不预装快应用。模拟器不提供运营商网络或真实 eSIM 服务。

## 早期空白实例的首次设置画面

[手环 9](screens/n66-setup.png) · [手环 9 Pro](screens/n67-connect.png) · [手环 10](screens/o66-setup.png) · [手环 10 Pro](screens/p67-setup.png) · [手环 11](screens/q66-setup.png) · [REDMI Watch 6](screens/p65-setup.png) · [Watch S5 41mm](screens/q63-setup.png)

## 开发实例的原厂表盘

以下截图来自 Windows 上的实测。表头标注的是创建实例时使用的小米设备代号。

| 手环 9 · `n66` | 手环 10 · `o66` | 手环 11 · `q66` |
|---|---|---|
| ![手环 9](screens/n66-face.png) | ![手环 10](screens/o66-face.png) | ![手环 11](screens/q66-face.png) |

| 手环 9 Pro · `n67` | 手环 10 Pro · `p67` |
|---|---|
| ![手环 9 Pro](screens/n67-face.png) | ![手环 10 Pro](screens/p67-face.png) |

| REDMI Watch 6 · `p65` | Watch S5 41mm · `q63` |
|---|---|
| ![REDMI Watch 6](screens/p65-face.png) | ![Watch S5 41mm](screens/q63-face.png) |
| [下键打开快捷设置](screens/p65-down.png) | [下键打开运动列表](screens/q63-down.png) |

## 加入另一款设备

原厂流程可独立运行后，再按[原生服务适配步骤](../emulator/guest/README.md#加入预设或新版本)确认该版本的 AP、ABI 和配对画面。没有对应条目时普通实例仍可用。

1. 先确认小米设备代号、硬件型号与平台。核对 [AstroBox 表盘资源目标](../compilers/watchface/src/catalog.rs)的对应关系，然后按[项目使用的提交](../scripts/qemu-source.sh)查看 [BES](https://github.com/cciccicu/qemu-miwear/blob/velalab/hw/arm/bes_board.c) 或 [玄戒 T1](https://github.com/cciccicu/qemu-miwear/blob/velalab/hw/arm/xring/t1.c) 的板级定义，核对板名、芯片、屏幕可见区域、触摸控制器和按键。缺少硬件模型时先补 QEMU。
2. 在 [`emulator/src/model/`](../emulator/src/model/) 下创建 `<board>.rs`，独立定义该机型的 `PRESET`，并在 [`model.rs`](../emulator/src/model.rs) 的 `boards!` 列表注册。写明产品标识、资源 ID、芯片、屏幕、串口、存储、按键和启动参数，固件列表首项为默认版本。不要继承另一款设备、引用分组模板或按屏幕尺寸套用参数。即使两款设备可以使用同一份 OTA，也要各自列出可用版本。QEMU 的 `profile` 参数直接采用 `board`。表盘的画布、编码和能力需在[编译器](../compilers/watchface/PROFILES.md)单独验证。
3. 分区名称、容量和外设固件路径写入各自的机型文件。共用 NAND、NOR 和 eMMC 的读写实现。只有分区或包格式不同才扩展[固件解析器](../emulator/src/provision.rs)。三种存储实现见 [NAND](../emulator/src/provision/nand.rs)、[NOR](../emulator/src/provision/nor.rs) 和 [eMMC](../emulator/src/provision/emmc.rs)。板级实现直接提交到 [QEMU Fork](https://github.com/cciccicu/qemu-miwear/tree/velalab)，完成[联合验证](BUILD.md#本地联调-qemu)后更新两端共用的[固定版本](../scripts/qemu-source.sh)。
4. 按预设和版本新建独立实例。记录首次进入的界面、真实像素尺寸、输入响应和重启后的蓝牙读回。检查 `inspect` 的控件层级与屏幕位置，按固件确认 [LVGL 布局](../emulator/src/inspection/display.rs)。可参考 [实测记录](RESULTS.md) 与 [创建实例](BUILD.md#新建开发设备)。
