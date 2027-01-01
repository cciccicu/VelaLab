# 机型与固件

[小米手环](#小米手环) · [小米 Watch](#小米-watch) · [REDMI Watch](#redmi-watch) · [屏幕尺寸和形状](#屏幕形状与遮罩) · [原厂表盘图册](#开发实例的原厂表盘)

选设备时，先按产品名称找到下面的表格。开发快应用时还要注意[国际版固件的限制](DEVICE-STABILITY.md)。如果没找到自己的型号，可以查[完整 OTA 覆盖与实测](FIRMWARE_COVERAGE.md)，了解是否缺少可用固件或硬件支持。

`velalab emulator presets` 列出 27 个预设，共 88 种机型与固件组合。每个预设以小米代号 `board` 标识。固件列的第一项是创建时的默认版本。用 `velalab emulator list` 查看已创建的实例。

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
| 小米手环 9 | `n66` | `M2345B1` | `xmb9` | [3.1.32](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin) | [3.1.35](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin)、3.1.17 | 192×490 | 快应用 |
| 小米手环 9 NFC | `n66nfc` | `M2346B1` | `xmb9` | [3.1.35](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin) | [3.1.32](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin)、3.1.17 | 192×490 | 快应用 |
| 小米手环 9 Pro | `n67` | `M2401B1` | `xmb9p` | [3.1.190](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n67cn-v3.1.190-5a75fc0d/miwear.watch.n67cn_v3.1.190_full_77174e6a.bin) | 3.1.187、3.1.175、3.1.171 | 336×480 | 快应用 |
| 小米手环 9 Pro 国际版 | `n67gl` | `M2402B1` | `xmb9p` | [2.1.59](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n67gl-2.1.59/fea38d1b7eea32415cfb34f35dedf84f_upd_miwear.watch.n67gl.bin) | — | 336×480 | [表盘](screens/n67gl-face.png)、控件树、配对、安装、卸载。[已阻止会引起重启的快应用启动操作](DEVICE-STABILITY.md) |
| 小米手环 10 | `o66` | `M2457B1` | `xmb10` | [3.1.33](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66cn-v3.1.33-838d70cc/miwear.watch.o66cn_v3.1.33_full_1426746f.bin) | 3.1.28、3.1.26、3.1.23、3.1.16 | 212×520 | 快应用 |
| 小米手环 10 NFC | `o66nfc` | `M2456B1` | `xmb10nfc` | [3.1.33](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66nfc-v3.1.33-492e2be8/miwear.watch.o66nfc_v3.1.33_full_1426746f.bin) | 3.1.28、3.1.26、3.1.23、3.1.16 | 212×520 | 快应用 |
| 小米手环 10 Pro | `p67` | `M2551B1` | `xmb10p` | [3.101.043](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p67cn-v3.101.043-c07896c1/miwear.watch.p67cn_v3.101.043_full_a4ce8564.bin) | 4.103.060、4.103.053、3.101.036、3.101.028、3.101.021 | 336×480 | 快应用 |
| 小米手环 11 | `q66` | `M2616B1` | `xmb11` | [4.100.179](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin) | [4.100.211](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin)、4.100.230、4.100.215、4.100.188、4.100.177、4.100.155、4.100.139 | 212×520 | 快应用 |
| 小米手环 11 NFC | `q66nfc` | `M2617B1` | `xmb11nfc` | [4.100.211](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin) | [4.100.179](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin)、4.100.230、4.100.215、4.100.188、4.100.177、4.100.155、4.100.139 | 212×520 | 快应用 |

### 小米 Watch

| 设备 | 预设 | 硬件型号 | AstroBox ID | 默认固件 | 其他固件 | 屏幕 | 默认版验证 |
|---|---|---|---|---|---|---|---|
| 小米 Watch S3 | `n62` | `M2313W1` | `xmws3` | [4.8.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62-v4.8.0-e2b6a430/mijia.watch.n62_v4.8.0_full_26b986cf.bin) | — | 466×466 | [快应用](screens/n62-keytrial.png) |
| 小米 Watch S3 eSIM | `n62lte` | `M2311W1` | `xmws3` | [4.7.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62lte-v4.7.0-9d394a83/mijia.watch.n62lte_v4.7.0_full_87c451e6.bin) | — | 466×466 | 快应用 |
| 小米 Watch S3 国际版 | `n62w` | `M2323W1` | `xmws3` | [2.6.0](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S3_Global_2.6.0/xiaomi-watch-s3_global_2.6.0.zip) | — | 466×466 | 配对、切换[表盘](screens/n62w-face.png)，[无可用的快应用服务](DEVICE-STABILITY.md) |
| 小米 Watch S3 SU7 限定版 (N62CAR) | `n62car` | `M2311W1` | `xmws3` | [5.3.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62car-v5.3.0-65c2f47a/mijia.watch.n62car_v5.3.0_full_a0cd41f4.bin) | — | 466×466 | 快应用 |
| 小米 Watch S3 SU7 限定版 (N62CG) | `n62cg` | `M2311W1` | `xmws3` | [5.4.0](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62cg-v5.4.0-5db870f7/mijia.watch.n62cg_v5.4.0_full_49a84696.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 | `o62` | `M2425W1` | `xmws4` | [3.201.79](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62-v3.201.79-88e9c536/mijia.watch.o62_v3.201.79_full_f86aa1eb.bin) | 3.101.47 | 466×466 | 快应用 |
| 小米 Watch S4 eSIM | `o62lte` | `M2424W1` | `xmws4` | [3.202.79](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62lte-v3.202.79-48baa0eb/mijia.watch.o62lte_v3.202.79_full_45a9a987.bin) | 3.102.47 | 466×466 | 快应用 |
| 小米 Watch S4 国际版 | `o62gl` | `M2425W1` | `xmws4` | [5.4.2](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S4_Global_5.4.2/xiaomi_watch_s4_global_5.4.2.zip) | — | 466×466 | 快应用 |
| 小米 Watch S4 Sport | `n62s` | `M2312W1` | `xmws4` | [3.111.032](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62s-v3.111.032-76c1801b/mijia.watch.n62s_v3.111.032_full_a9933b68.bin) | — | 466×466 | 快应用 |
| 小米 Watch S4 41mm | `o63` | `M2502W1` | `xmws441` | [3.100.032](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o63-v3.100.032-6e387e1f/miwear.watch.o63_v3.100.032_full_0d9cb699.bin) | 3.100.006 | 466×466 | 快应用 |
| 小米 Watch S4 15 周年版 | `o62m` | `M2426W1` | `xmws4xring` | [3.1.115](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62m-v3.1.115-8b1b0682/mijia.watch.o62m_v3.1.115_full_02222e2c.bin) | — | 466×466 | 快应用 |
| 小米 Watch S5 46mm | `p62` | `M2530W1` | `xmws5` | [4.103.055](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62-v4.103.055-34d58218/miwear.watch.p62_v4.103.055_full_477156f2.bin) | 4.103.084、3.101.044、3.101.038、3.102.036、3.102.035 | 480×480 | 快应用 |
| 小米 Watch S5 46mm eSIM | `p62lte` | `M2517W1` | `xmws5` | [4.113.071](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62lte-v4.113.071-106618ee/miwear.watch.p62lte_v4.113.071_full_dc75597c.bin) | 4.113.084、3.111.044、3.111.038、3.112.036、3.112.035 | 480×480 | 快应用 |
| 小米 Watch S5 41mm | `q63` | `M2606W1` | `xmws541` | [4.101.020](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q63-v4.101.020-8b0f3f08/miwear.watch.q63_v4.101.020_full_4eabac72.bin) | 4.101.038、4.101.026 | 466×466 | 快应用 |

### REDMI Watch

| 设备 | 预设 | 硬件型号 | AstroBox ID | 默认固件 | 其他固件 | 屏幕 | 默认版验证 |
|---|---|---|---|---|---|---|---|
| REDMI Watch 5 | `o65` | `M2427W1` | `xmrw5` | [3.100.105](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65-v3.100.105-03b57329/miwear.watch.o65_v3.100.105_full_987d7afe.bin) | 3.100.102、3.100.096、3.100.038 | 432×514 | 快应用 |
| REDMI Watch 5 eSIM | `o65m` | `M2428W1` | `xmrw5xring` | [3.110.078](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.078-7f9ec178/miwear.watch.o65m_v3.110.078_full_5ad78156.bin) | [3.110.075](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.075-b157c90e/miwear.watch.o65m_v3.110.075_full_e71295c4.bin)、[3.110.029](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.029-9bcad5ff/miwear.watch.o65m_v3.110.029_full_d8cd831c.bin) | 432×514 | [快应用](screens/o65m-keytrial.png)、[自研表盘](screens/o65m-meridian.png) |
| REDMI Watch 6 | `p65` | `M2523W1` | `xmrw6` | [3.100.043](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p65-v3.100.043-5f6695f4/miwear.watch.p65_v3.100.043_full_662aa7db.bin) | 3.100.039、3.100.031、3.100.023、3.1.225、3.1.221、3.1.209 | 432×514 | 快应用 |
| REDMI Watch 6 国际版 | `p65gl` | `M2523W1` | `xmrw6` | [3.200.085](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/REDMI_Watch_6_Global_3.200.085/redmi_watch_6_global_3.200.085.zip) | 3.200.087 | 432×514 | 快应用 |

`o62m` 和 `o65m` 使用玄戒 T1，支持仍处于实验阶段。`o65m` 的 3.110.075 和 3.110.029 也有快应用运行记录。[新实例](BUILD.md#新实例的快应用)不预装快应用。模拟器不提供运营商网络或真实 eSIM 服务。

## 仅供实验构建的设备

在[实验构建](BUILD.md#未公开的实验板型)中显式指定板型与版本。下表不计入普通构建的预设数。表盘工具仍需对应的 AstroBox 资源 ID。硬件证据和接线见 [QEMU 板型说明](../third_party/qemu/README.md)。

| 产品 | 板型 | 型号 | 固件 | 验证范围 |
|---|---|---|---|---|
| 小米 Watch S4 41mm 国际版 | `o63w` | `M2502W1` | [3.2.76](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o63w-3.2.76/18943ca1b0850e641cdbb410352ec2b9_upd_miwear.watch.o63w.bin) | 原厂表盘、伴侣、表盘切换、PulsePad 计数和 Stats 页。首轮重启应用后停止回执超时，第二轮重启、停止与卸载通过 |
| 小米 Watch S5 41mm 国际版 | `q63gl` | `M2606W1` | [4.201.050](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q63gl-4.201.050/0b50ad53c2d389608acd407c1e521848_upd_miwear.watch.q63gl.bin) | 原厂表盘、伴侣、表盘切换和应用安装。两次启动 PulsePad 时 Reports 超时。实例重启后固件仍未找到启动与卸载目标 |
| 小米 Watch S5 46mm 国际版 | `p62g` | `M2530W1` | [3.222.007](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p62g-3.222.007/7f4cdb2bcc3462af203a2dee2e2381f5_upd_miwear.watch.p62g.bin) | 原厂表盘、伴侣、表盘切换、PulsePad 两页交互、重启、停止和卸载均通过 |
| 小米手环 11 国际版 | `q66gl` | `M2616B1` | [4.200.086](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q66gl-4.200.086/6bc06240f5dea0b04c7c2815d7954e7f_upd_miwear.watch.q66gl.bin) | 62 节点表盘、6 表盘、伴侣、NSH、文件和快应用交互、重启及停卸 |
| 小米手环 11 国际版 NFC 产品 | `q66gln`、`q66glt`、`q66glu` | `M2617B1` | 同一份 4.200.086 | 板号 4、8、10 各自新建。三组均通过原厂配对、6 表盘、文件、按键和 Stats、重启、停止及卸载 |
| REDMI Watch 5 国际版 | `o65w` | `M2462W1` | [2.2.111](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o65w-2.2.111/bf83e3c8b4ee4519c7e3889e1bb59d0a_upd_miwear.watch.o65w.bin) | 两次就绪，37 节点表盘、表盘切换和文件往返。两次列应用超时，见[本版限制](DEVICE-STABILITY.md#redmi-watch-5-国际版) |
| 小米手环 9 国际版 | `n66gl` | `M2345B1` | [2.3.98](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n66gl-v2.3.98-c294afb6/miwear.watch.n66gl_v2.3.98_full_08dc7929.bin) | 74 节点表盘、10 表盘、伴侣、NSH、文件、日志、快应用交互和停卸 |
| 小米手环 10 国际版 | `o66gl` | `M2459B1` | [3.2.7](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o66gl-3.2.7/9ad0c977acd5c3e057846d82ac599126_upd_miwear.watch.o66gl.bin) | 68 节点表盘、8 表盘、伴侣、NSH、文件、日志、快应用交互和停卸 |
| 小米手环 9 国际版 GLN | `n66gln` | `M2346B1` | 同一份 2.3.98 | 独立板号 4。101.54 秒到「活力多功能」，74 节点。伴侣、10 表盘切换恢复、Guest、PulsePad 统计、重启和卸载通过 |
| 小米手环 10 国际版 GLN | `o66gln` | `M2458B1` | 同一份 3.2.7 | 独立板号 4。159.37 秒到「镜像数据」，68 节点。伴侣、8 表盘切换恢复、Guest、PulsePad 统计、重启和卸载通过 |
| 小米手环 10 GLT 与 GLP | `o66glt`、`o66glp` | `M2459B1` | 同一份 3.2.7 | [GL 板号和工厂细分码](../third_party/qemu/README.md#手环-10-国际版的工厂细分码)。两个原厂产品号分别为 24969、26876，均到 68 节点，表盘、PulsePad 二级页、重启和卸载通过 |
| 小米手环 9 TC | `n66tc` | `M2346B1` | 3.1.35、3.1.32、3.1.17 | 板号 5。三版均到「白瓷」36 节点，11 表盘、NSH、文件、日志、PulsePad 统计、重启、停止和卸载通过 |
| 小米手环 10 Pro TC | `p67tc` | `M2553B1` | 4.103.060、4.103.053、3.101.043、3.101.036、[3.101.028](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67tc-v3.101.028-23bacffb/miwear.watch.p67tc_v3.101.028_full_a1d6e3e0.bin)、3.101.021 | 板号 23。六版分别验证 10 或 11 表盘、Guest、PulsePad 点击与统计、按包重启、停止、卸载。3.101.028 独立 OTA 共用 AP，.060 首轮确认失败 |
| 小米手环 10 Pro 国际版 | `p67gl`、`p67gln`、`p67glt` | `M2552B1`、`M2558B1`、`M2559B1` | [3.201.026](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p67gl-3.201.026/e34148c0806208d86071600eb725887b_upd_miwear.watch.p67gl.bin)、[3.201.016](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67gln-v3.201.016-24c14545/miwear.watch.p67gln_v3.201.016_full_a5a99272.bin) | 板号 21、22、24。三款共用两版全量，默认 .026。[6 个组合](DEVICE-STABILITY.md#小米手环-10-pro-国际版)均到 32 节点表盘、Guest、8 份表盘可切换。未见快应用服务 |
| 小米手环 10 TC | `o66tc` | `M2456B1` | 3.1.33、3.1.28、3.1.26、3.1.23、3.1.16 | 板号 5。五版均为 71 节点、8 表盘，配对、文件、NSH、PulsePad 统计、重启、停止和卸载通过 |
| 小米手环 11 YS | `q66ys` | `M2617B1` | 4.100.230 | 板号 7。87.108 秒到 62 节点，7 份表盘、Guest、文件、NSH、PulsePad 统计和重启停卸通过。没有已确认的独立 AstroBox 目标 |
| 小米手环 11 TC | `q66tc` | `M2617B1` | 4.100.211、.179、.230、.215、.188、.177、.155、.139 | 板号 5。八版均到 62 节点表盘，.230 有 7 份表盘，其余 6 份。表盘切换、文件、NSH、PulsePad 统计、重启停卸通过。.155 一次点击 3 后等标签超时，另建实例通过 |
| 小米手环 11 U | `q66u` | `M2617B1` | 4.100.211、.179、.230、.215、.188、.177、.155、.139 | 板号 9。八版均到 62 节点表盘，.230 有 7 份表盘，其余 6 份。表盘切换、文件、NSH、PulsePad 统计、重启停卸通过 |
| REDMI Watch 7 | `q65` | `M2611W1` | [4.100.121](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.121-f9a7de67/miwear.watch.q65_v4.100.121_full_bb1b593b.bin)、[4.100.133](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.133-c040cb4a/miwear.watch.q65_v4.100.133_full_d3e0a75a.bin) | 432×514。两版均在同一次开机通过配对、设置、文件、表盘切换与快应用交互。见[计时与负载限制](DEVICE-STABILITY.md#watch-7-绘图计时与整轮复核) |
| REDMI Watch 7 国际产品 | `q65gl` | `M2612W1` | 同 `q65` 的 4.100.121、4.100.133 | [低电平接线](../third_party/qemu/README.md#redmi-watch-7-国际产品)。两版原厂选型、35 节点、9 份表盘、PulsePad 按键与重启停卸均通过。见[计时与负载限制](DEVICE-STABILITY.md#watch-7-绘图计时与整轮复核) |
| REDMI Watch 6 GLN | `p65gln` | `M2560W1` | 3.200.087、3.200.085（与 GL 共包） | [共用外设与识别脚](../third_party/qemu/README.md#redmi-watch-6-gln)。分别 129.216 秒和 38.352 秒。10 表盘、文件、NSH、PulsePad 统计、重启停卸通过。首次配对提示可能滞留 |
| 小米手环 10 LJ | `o66lj` | `M2456B1` | 3.1.33、3.1.28、3.1.26、3.1.23、3.1.16 | 板号 7。五版均 71 节点、8 表盘，伴侣、Guest、文件、NSH、PulsePad 统计、重启停卸通过 |
| 小米手环 10 O6610 | `o6610` | `M2507B1` | 共用 3.1.33、3.1.28、3.1.26、3.1.23、3.1.16 | [板号 6](../third_party/qemu/README.md#手环-10-的-o6610-产品)。五版的系统属性均返回工厂细分码 10、`miwear.watch.o6610` 和产品号 23037，均有 71 节点、8 表盘，伴侣、Guest、文件、NSH、PulsePad 统计、重启停卸通过。未找到以该产品名单独发布的完整包 |

### 手环 11 大陆版本共包

本轮两次读取公开归档时，标签列表相同，附件不同。第二次从 [TC 4.100.215 的同名全量](<https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66tc-v4.100.215-dc79cb0d/miwear.watch.q66tc_v4.100.215_full_6c340dca.bin>) 实际下载 66,959,990 字节，SHA-256 为 `6c340dca35b3b09ba12a4f1825684c07450189f64bbe41b03334fa19f4cf9269`，与已实测的普通版、NFC 全量完全相同。目录沿用同一份缓存和服务定义。

[TC](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66tc-v4.100.215-dc79cb0d/miwear.watch.q66tc_v4.100.215_from_v4.100.139_incremental_f6b8e335.bin) 与[普通版](https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.215-382e2833/miwear.watch.q66cn_v4.100.215_from_v4.100.139_incremental_f6b8e335.bin) 从 .139 升至 .215 的增量文件逐字节相同，均为 10717410 字节。TC 的 .215 直接使用普通版的完整包（SHA-256 前缀 `6c340dca35b3`），没有应用增量。八个大陆版全量的原厂产品表均记录了 TC 和 U 的板号、产品名和 M2617B1。只给实际核对过的组合共用[版本清单](../emulator/src/model/q66nfc.rs)。不继承其他产品的 AstroBox 或 Canopus 资源。

在另外两台仅启用 Guest Tools 的空白实例上，NSH 的 `getprop product.model` 和 `getprop product.pid` 分别返回 `miwear.watch.q66tc`、34836（.215）和 `miwear.watch.q66u`、34838（.230）。两次 `factory.board.id` 均为空，表中板号来自出厂记录和原厂产品表。

## 已有硬件定义但缺少完整固件

在包含本分支 0018 及之前补丁的 Linux 构建上执行 `libexec/qemu/qemu-system-arm -M miwear,profile=help -display none`。55 个 BES 硬件项中有 53 项能在实验构建中选到完整包。另有两项仅核实到 QEMU 登记，当前[公开来源核对](../scripts/firmware/README.md)没有得到对应的完整 OTA。两款使用 `xring-t1` 的设备不在这份 BES 输出中。

| 设备 | 本机核实 | 上游证据 | 本轮缺口 |
|---|---|---|---|
| 小米 Watch S6 46mm | `r62`，best1700，`miwear.watch.r62` | [5.100.007 开机向导、触摸与按键记录](https://github.com/cciccicu/qemu-miwear/blob/e4a57c776e3ef609550ff341fc7d6186a07af611/emu/PROGRESS.md#L202-L207) | 缺完整包，没有实测向导、应用和 Guest Tools |
| Xiaomi Watch Q64 国际版 | `q64gl`，best1700，`miwear.watch.q64gl` | [4.200.084 和 4.200.026 的硬件、固件导入与本地启动条件](https://github.com/AstralSightStudios/Mirage/blob/48671685ebdbceef696cbdeac1e4f00d00369f93/Q64GL.md) | 上游要求自备 OTA，两版均未在本机启动。不能用 `q63gl` 的存储布局或 AP 代替 |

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
