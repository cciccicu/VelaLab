# 原厂完整 OTA 覆盖与实测

本轮在 Linux x86_64 上核对了 **91 个不同的完整包**。其中 84 个已制备并实际开机，另外 7 个属于缺少对应硬件模型的平台。55 个板型有 155 组可选版本，全部至少一次在同一次开机内通过 **10 项系统检查**。其中 **145 组**还在同一实例、同一次开机内通过快应用检查，合计 **18 项**。另 [10 组的快应用受限](#已启动的受限组合)。Windows x64 未在本轮运行。小米官方 SDK 镜像和 Canopus 模块激活情况分别见[官方联调](official/MATRIX.md)和[开发版实测](CANOPUS-DEVELOPMENT.md)。

## 来源和计数方法

- 2026-12-31 UTC 重新核对 [MiWearFirmwareArchives](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases)、[镜像索引](https://github.com/hrk666666/firmware-archives-public/blob/6078330b5fadc6778da68136108b09be69394557/docs/data.json)、[wearables_firmware](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases) 和 [MiWatchesFirmwareArchive](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases)。根据当前产品范围筛选到 173 条文件记录、138 个产品与版本标识。全部完整包均经本地 SHA-256 核对。覆盖限于实际能找到的公开全量，其他站点和已删除的发布仍可能有缺口。
- 另行枚举[镜像发布页](https://github.com/hrk666666/firmware-archives-public/releases)的 139 个标签。全站 135 个全量、177 个增量文件名与该站索引吻合。范围内 109 个全量都拿到完整摘要。此前只读取主归档附件和镜像索引时，还缺少 Watch S5 普通版 4.103.055 和 eSIM 版 4.113.071 的完整摘要。引入发布页后，四源 173 条文件记录在本地缓存为空时就能按完整摘要匹配。再核对缓存，所得清单与此前逐文件核验的结果一致。
- 用[本地完整历史核对方法](../scripts/firmware/README.md#查历史索引中的全量线索)回看包括合并分支在内的 224 份镜像快照，未发现已从当前索引消失的目标全量。另查 [baiyanscript](https://github.com/baiyanscript/firmware-archives-public/blob/1e812262a576d0a4a2187e0f18c7f16fb5b41594/docs/data.json) 和 [People-lazy](https://github.com/People-lazy/firmware-archives-public/blob/e6d74ed4f393767cee538711e17c2ea4cf531b76/docs/data.json) 的索引快照，两份索引各有 120 个全量文件名，都已在镜像中出现。
- 138 个标识中，131 个有同名登记，另外 7 个见[未登记清单](#有完整包但未登记的产品和版本)。再加 24 个原厂共包的板型组合，共 155 组。表内“同名”按原厂产品名和版本核对，“共包”指当前组合使用其他产品名发布的相同完整包。板号、地区和实测依据见[设备表](DEVICES.md)。同一 AP 含多款产品信息，不能据此把跨地区或跨分区布局的所有组合加入目录。
- 84 个可用完整包对应 83 个不同 AP。手环 10 Pro 的 3.101.028 大陆普通版与 TC 外包不同，AP 相同。表中以十六进制前 12 位展示 OTA 和 AP 的摘要，核对使用全部 64 位。公开和实验构建共享部分完整包，合计按完整摘要去重。实验板型须使用[实验构建](BUILD.md#未公开的实验板型)，不会出现在普通预设里。
- 复现可先[核对归档、缓存与产品表](../scripts/firmware/README.md)，按[逐版交互检查](GUEST_RESULTS.md#开发分支逐版交互检查)启动指定目标，使用同一批归档的 `report.py` 和 `table.py --gaps` 汇总。下表汇集本轮历次候选以及不同负载下的 249 条匹配记录。其中 219 条完成系统项，含 196 条完整交互。每份实例与运行会话的标识对只计一次。另有 130 条旧记录缺少匹配的 OTA 来源，未计入。计入[手环 10 Pro 国际版时钟调整](DEVICE-STABILITY.md#手环-10-pro-国际版的时钟对照)后提交配置的 6 条配对记录。另计入 [Linux Release 复核](GUEST_RESULTS.md#linux-release-复核)的 12 次独立运行。未配对重启与计时对照不进入分母。独立的诊断构建和上游记录不用于补齐通过项。
- 系统项包括开发初始化、Guest 应答、32785 字节文件往返、NSH、控件树、蓝牙连接、表盘清单、切换并恢复、结束前应答、关机。还核对设备截图、30 秒亮屏设置的运行值和发布值、表盘切换前后的 ID、同次开机的回显和故障诊断。设备错误或未知的伴侣错误均不能通过。独立的未配对、息屏和诊断测试不进入这组统计。
- 完整通过还要求应用清单、安装、启动、应用检查、PulsePad 输入与 Stats、重启并更换 PID、正常停止、卸载均通过，全程没有错误。另核对活动层控件树和截图、包名、原任务、计数与统计页文本。每行的耗时、控件数、表盘数和 PID 均取自同一条代表记录。通过次数只统计完整通过，分母包含其他匹配尝试。一次通过不能证明每次都稳定，耗时也不用于比较机型性能。

## 有版本线索，未找到完整包

- [上游记录与硬件定义](DEVICES.md#已有硬件定义但缺少完整固件)中有 `r62@5.100.007`、`q64gl@4.200.026`、`q64gl@4.200.084`。本机只核对 QEMU 板型，未取得可校验的完整 OTA，未制备或启动。另查 [Q64GL 专用模拟器的两版说明](https://github.com/yulimfish/mirage-q64gl/blob/d16b262755ebaa353845cf313703a31e15bc2e03/Q64GL.md#L3-L6)，作者明确要求自备完整 OTA。
- REDMI Watch 7 的 [4.100.087](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/windows-mirage.md#L179-L181) 有上游导入原 ZIP 并启动至操作引导的记录，文中没有发布完整包。[4.100.080](https://github.com/WenHuaYiYang/Chaos-Module/blob/b2dcd6b9315552d5becce52a2181cc322f8f9a51/docs/S541-LAUNCHER.md#L25) 只见社区资源目录名和 `8ba7ea907e46be7e1ff9a2ccb3192909_upd_miwear.watch.q65`，按已公开的两种小米下载路径核对时本环境均返回 403。无法据此确认文件可取、包类型或 AP 版本。
- 手环 10 Pro 大陆版 [3.101.048](https://github.com/xxvinciaxx/p67_firmware_mod/blob/e5c22eb0b010c01a6306e87df9a21d23a251d93f/README.md#L11) 有社区移植记录，作者说明没有该版完整 AP，旧记录引用的是 3.101.043 的 AP 摘要。不能按同一固件登记，也不能据此选择 Canopus 目标。
- [手环 9 Pro 国际版 2.1.52](https://github.com/felipeolimadev/mi-band-9-pro-pt-br-language-pack/blob/6f020f6503d3947f88dfbc1c15948ee4e4ba139a/README-PT.md#L37-L38) 只见截短地址。[REDMI Watch 5 资料](https://github.com/virelyx258/luming_cool/blob/5a28095c1dd5b2820bcab5828e88db4e76dc87ff/src/content/posts/2025/12/redmi-watch-5-os3.md)另有两条未标版号的下载线索，本环境访问返回 403，无法判定内容和版本。
- [手环 10 国际版 3.2.1 的公开清单](https://github.com/AmirulAndalib/miwear-o66gl-firmware-re/blob/fb72d74b260cda3d77290902aafafa94ca44d479/o66gl_repo_ready/metadata/ota.json#L4-L5)明确标为 `diff`。即使其中一些分区为整段替换，也缺少该系列 3.2.7 全量中的字体和快应用分区。未按全量登记。
- [Azki 的设备验证表](https://github.com/AzumaChiaki/Azki-Simulator/blob/f290b44152b818e8c6557af541fad00ed4f2554c/docs/gpu-device-validation.json)有下列 5 个 AP 摘要不在本次 83 个已核实的 AP 中。前四个给出产品名，最后一个只给出板型。该项目[说明仓库与构建不含 OTA](https://github.com/AzumaChiaki/Azki-Simulator/blob/f290b44152b818e8c6557af541fad00ed4f2554c/README.md#使用)。本轮都没找到对应全量，未导入、未启动。表内为第三方记录的 AP 摘要前缀，不能据此推算 OTA 摘要。

| 第三方标识 | AP 摘要前缀 | 其他证据 |
|---|---|---|
| `miwear.watch.o66tc@3.1.11` | `af5484d349e8` | 增量起点也有记录 |
| `miwear.watch.p67cn@3.101.042` | `ccd6e1cd55de` | 未见同名完整包 |
| `miwear.watch.q66glt@4.200.078` | `bf36cc889052` | 未见同名完整包 |
| `miwear.watch.q66u@4.100.108` | `9315ca353f62` | 增量起点也有记录 |
| `q66@4.100.071` | `0b78f4d6c221` | [引用本地 AP 和资源](https://github.com/AzumaChiaki/Azki-Simulator/blob/f290b44152b818e8c6557af541fad00ed4f2554c/engine/project/device_catalog.py#L169)。[社区注释](https://github.com/WenHuaYiYang/Chaos-Module/blob/b2dcd6b9315552d5becce52a2181cc322f8f9a51/supervisor/src/background_home.rs#L71)写作 `q66u`，不能据此确认产品名或共包 |

- 手环 11 的 [4.100.161 真机记录](https://github.com/Jasonatafricanow/miband11-personal-terminal/blob/d51d28945659d339ad9ab99c12969f446720da0c/README.md#L116)仅标明机型系列和版本。下表的普通、NFC、TC 均有这个增量起点，无法由该记录断定具体产品、共包关系或完整文件来源。
- [增量线索表](#增量中缺同名全量的版本)列出 26 个产品的 128 个增量起点，四个来源均未发现这些起点的同名全量。重新读取全部附件后，所有增量终点都有同名全量，包括[手环 11 TC 4.100.215](DEVICES.md#手环-11-大陆版本共包)。没有将差分包或社区修改版作为全量使用。

## 已取得全量但未启动的原因

[未登记清单](#有完整包但未登记的产品和版本)中的 7 个完整包已下载并核实摘要，均缺少对应硬件模型和导入布局。n65cin 1.2.61 为 SiFli 平台。q65acn 和 q65agl 使用 `q65a_power_dvb`，q65bgl 使用 `q65b_power_dvb`，这 6 个 AOTA 包与 REDMI Watch 7 的 q65 属于不同硬件。均未制备、未启动。

## 已启动的受限组合

- `n62w@2.6.0`、`o65w@2.2.111` 和 `p67gl`、`p67gln`、`p67glt` 的 3.201.016 与 3.201.026 共 8 组没有可用的原厂快应用服务。均有初始化、文件、NSH、控件树和表盘切换恢复的完整记录。表中 `optional.apps` 保留这项限制。
- `n67gl@2.1.59` 能查询、安装、卸载。保留项目原有的[界面初始化重启限制](GUEST_RESULTS.md)，未向原厂系统发送启动请求。
- `q63gl@4.201.050` 能安装 PulsePad，重启后仍在安装清单。[原厂界面只登记两款指定应用](DEVICE-STABILITY.md)，实测没有测试应用的导航目标，卸载未确认。未改写应用身份或放宽原厂限制。

## 有完整包但未登记的产品和版本

| 产品和版本 | 完整包 SHA-256 前缀 | 目录中使用该包的组合数 |
|---|---|---:|
| [miwear.watch.n65cin@1.2.61](<https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n65cin-1.2.61/6e1ffab2df15d3191cdfc891554fa404_upd_miwear.watch.n65cin.bin>) | 29151de31f36 | 0 |
| [miwear.watch.q65acn@3.100.023](<https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65acn-v3.100.023-e1d97e42/miwear.watch.q65acn_v3.100.023_full_892a50d0.bin>) | 892a50d07763 | 0 |
| [miwear.watch.q65acn@3.100.035](<https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65acn-v3.100.035-e3a28eeb/miwear.watch.q65acn_v3.100.035_full_7743db42.bin>) | 7743db4208ed | 0 |
| [miwear.watch.q65acn@3.100.037](<https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65acn-v3.100.037-63121519/miwear.watch.q65acn_v3.100.037_full_e1e9554b.bin>) | e1e9554bde2a | 0 |
| [miwear.watch.q65agl@3.230.201](<https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q65agl-3.230.201/087ce6fce1ab65c89e991938e4957e81_upd_miwear.watch.q65agl.bin>) | b2ac4708014a | 0 |
| [miwear.watch.q65bgl@3.240.213](<https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q65bgl-3.240.213/728bb183911fc21e23bad22953ef8e4a_upd_miwear.watch.q65bgl.bin>) | bc4a5bc18844 | 0 |
| [miwear.watch.q65bgl@3.240.216](<https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q65bgl-3.240.216/981184ea81c5eaf5ba0f9b676ec48394_upd_miwear.watch.q65bgl.bin>) | f1ea2bf0405a | 0 |

## 组合覆盖

| 范围 | 板型 | 不同完整包 | 组合 | 有记录 | 完整通过 | 仅系统项通过 | 系统项未全通过 | 未测 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 公开预设 | 27 | 72 | 88 | 88 | 86 | 2 | 0 | 0 |
| 实验板型 | 28 | 35 | 67 | 67 | 59 | 8 | 0 | 0 |
| 合计 | 55 | 84 | 155 | 155 | 145 | 10 | 0 | 0 |

## 公开预设

| 组合 | 发布 | OTA / AP | 完整通过 / 总次数 | 启动耗时（秒） | 节点 / 表盘 | PID / 重启后 | 代表记录 |
|---|---|---|---:|---:|---:|---:|---|
| [n62@4.8.0][ota-1] | 同名 | 26b986cfcd8c / 30ad2cbebc0b | 1 / 2 | 116.049 | 9 / 13 | 139 / 140 | 通过 |
| [n62car@5.3.0][ota-2] | 同名 | a0cd41f48616 / 4f92fd88a7b3 | 2 / 5 | 29.839 | 9 / 17 | 102 / 103 | 通过 |
| [n62cg@5.4.0][ota-3] | 同名 | 49a846968fcf / fb5d9798d685 | 1 / 1 | 158.566 | 9 / 17 | 102 / 103 | 通过 |
| [n62lte@4.7.0][ota-4] | 同名 | 87c451e61100 / ae71d608a3a5 | 1 / 1 | 151.151 | 9 / 13 | 152 / 153 | 通过 |
| [n62s@3.111.032][ota-5] | 同名 | a9933b6882bc / 86a8580db2f6 | 1 / 1 | 308.076 | 67 / 15 | 166 / 168 | 通过 |
| [n62w@2.6.0][ota-6] | 同名 | 6c364148207f / 0e946be97259 | 0 / 2 | 115.684 | 9 / 13 | — / — | 系统项通过，optional.apps |
| [n66@3.1.17][ota-7] | 同名 | 38d1681ec71b / 9c4129a2bb62 | 1 / 1 | 46.294 | 74 / 10 | 76 / 78 | 通过 |
| [n66@3.1.32][ota-8] | 同名 | 489f20502ae2 / 9c02dab4020b | 8 / 8 | 46.892 | 74 / 10 | 76 / 78 | 通过 |
| [n66@3.1.35][ota-9] | 同名 | 7e4e76d4b5b0 / 03e838857f68 | 1 / 1 | 109.424 | 74 / 10 | 76 / 79 | 通过 |
| [n66nfc@3.1.17][ota-7] | 同名 | 38d1681ec71b / 9c4129a2bb62 | 1 / 1 | 27.395 | 74 / 10 | 208 / 240 | 通过 |
| [n66nfc@3.1.32][ota-8] | 同名 | 489f20502ae2 / 9c02dab4020b | 1 / 1 | 72.478 | 74 / 10 | 179 / 243 | 通过 |
| [n66nfc@3.1.35][ota-9] | 同名 | 7e4e76d4b5b0 / 03e838857f68 | 1 / 1 | 63.628 | 74 / 10 | 243 / 244 | 通过 |
| [n67@3.1.171][ota-10] | 同名 | 01591845f76e / 7b04219dd18d | 1 / 1 | 130.077 | 39 / 10 | 82 / 84 | 通过 |
| [n67@3.1.175][ota-11] | 同名 | a8274e4cb29c / 4f43b325addd | 1 / 1 | 34.681 | 39 / 10 | 81 / 82 | 通过 |
| [n67@3.1.187][ota-12] | 同名 | 6d33afe20089 / acb9b0e86714 | 1 / 1 | 64.482 | 39 / 10 | 81 / 82 | 通过 |
| [n67@3.1.190][ota-13] | 同名 | 77174e6a3998 / 3e264bc26743 | 3 / 3 | 94.297 | 39 / 10 | 81 / 82 | 通过 |
| [n67gl@2.1.59][ota-14] | 同名 | 9017b45490b9 / 70e6ec721129 | 0 / 2 | 24.952 | 40 / 10 | — / — | 系统项通过，optional.application、app.launch |
| [o62@3.101.47][ota-15] | 同名 | b0ac4b75faa2 / 643a50e37a1f | 1 / 1 | 104.149 | 56 / 9 | 158 / 160 | 通过 |
| [o62@3.201.79][ota-16] | 同名 | f86aa1eb53c7 / cfcfe7de7c32 | 1 / 1 | 120.117 | 56 / 9 | 158 / 160 | 通过 |
| [o62gl@5.4.2][ota-17] | 同名 | e7f01d111f32 / 44eaac5831cb | 2 / 3 | 152.048 | 56 / 9 | 172 / 173 | 通过 |
| [o62lte@3.102.47][ota-18] | 同名 | 7d80f0da8bb1 / 3b11c7f252d0 | 1 / 1 | 126.856 | 56 / 9 | 178 / 179 | 通过 |
| [o62lte@3.202.79][ota-19] | 同名 | 45a9a987bc50 / 19c3b1964132 | 1 / 1 | 130.346 | 56 / 9 | 178 / 179 | 通过 |
| [o62m@3.1.115][ota-20] | 同名 | 02222e2c88d7 / c60ec97e12de | 1 / 1 | 234.339 | 60 / 12 | 266 / 267 | 通过 |
| [o63@3.100.006][ota-21] | 同名 | acc1e8b09605 / 2105f3b9509b | 1 / 1 | 93.806 | 44 / 13 | 174 / 175 | 通过 |
| [o63@3.100.032][ota-22] | 同名 | 0d9cb699f49f / a75f4f5b3a4e | 1 / 1 | 128.589 | 44 / 13 | 108 / 109 | 通过 |
| [o65@3.100.038][ota-23] | 同名 | b1ade3368a4f / ca189f0ec40c | 1 / 1 | 61.329 | 37 / 10 | 75 / 76 | 通过 |
| [o65@3.100.096][ota-24] | 同名 | 044714890453 / fe5ff826d46e | 1 / 1 | 88.722 | 37 / 10 | 75 / 76 | 通过 |
| [o65@3.100.102][ota-25] | 同名 | ba16af3e97db / a9f602106866 | 1 / 1 | 110.552 | 37 / 10 | 75 / 76 | 通过 |
| [o65@3.100.105][ota-26] | 同名 | 987d7afed0b5 / 1e510ba5d1cf | 2 / 3 | 50.986 | 37 / 10 | 75 / 76 | 通过 |
| [o65m@3.110.029][ota-27] | 同名 | d8cd831c63e5 / 5855970beb89 | 2 / 3 | 200.966 | 37 / 14 | 275 / 276 | 通过 |
| [o65m@3.110.075][ota-28] | 同名 | e71295c4a746 / 34483d179643 | 4 / 5 | 142.162 | 37 / 14 | 274 / 275 | 通过 |
| [o65m@3.110.078][ota-29] | 同名 | 5ad781562380 / 5854008a0df5 | 2 / 3 | 132.724 | 37 / 14 | 274 / 275 | 通过 |
| [o66@3.1.16][ota-30] | 同名 | 435fd32b5a23 / 8df4bebc9fb2 | 1 / 1 | 59.396 | 71 / 8 | 167 / 169 | 通过 |
| [o66@3.1.23][ota-31] | 同名 | 1a1bc068db45 / ea455686bd4d | 1 / 1 | 93.238 | 71 / 8 | 172 / 178 | 通过 |
| [o66@3.1.26][ota-32] | 同名 | d4e61778eee0 / 185fc5737fa2 | 1 / 1 | 116.545 | 71 / 8 | 167 / 171 | 通过 |
| [o66@3.1.28][ota-33] | 同名 | 03ac3e2b8325 / fb726472416e | 1 / 1 | 82.608 | 71 / 8 | 147 / 170 | 通过 |
| [o66@3.1.33][ota-34] | 同名 | 1426746fd271 / f8d5e314c629 | 2 / 2 | 118.944 | 71 / 8 | 167 / 169 | 通过 |
| [o66nfc@3.1.16][ota-30] | 同名 | 435fd32b5a23 / 8df4bebc9fb2 | 1 / 1 | 48.345 | 71 / 8 | 131 / 135 | 通过 |
| [o66nfc@3.1.23][ota-31] | 同名 | 1a1bc068db45 / ea455686bd4d | 2 / 2 | 47.802 | 71 / 8 | 120 / 121 | 通过 |
| [o66nfc@3.1.26][ota-32] | 同名 | d4e61778eee0 / 185fc5737fa2 | 2 / 3 | 71.648 | 71 / 8 | 120 / 121 | 通过 |
| [o66nfc@3.1.28][ota-33] | 同名 | 03ac3e2b8325 / fb726472416e | 1 / 1 | 107.453 | 71 / 8 | 136 / 139 | 通过 |
| [o66nfc@3.1.33][ota-35] | 同名 | 1426746fd271 / f8d5e314c629 | 2 / 3 | 36.284 | 71 / 8 | 120 / 121 | 通过 |
| [p62@3.101.038][ota-36] | 同名 | 3e1bc02090a9 / 79b47a5fdc5a | 1 / 1 | 163.425 | 82 / 15 | 141 / 142 | 通过 |
| [p62@3.101.044][ota-37] | 同名 | 1547eec7307f / e6fa318f3312 | 1 / 1 | 341.667 | 82 / 15 | 141 / 142 | 通过 |
| [p62@3.102.035][ota-38] | 同名 | 37669458e5b5 / aab5324beffb | 2 / 4 | 186.771 | 82 / 15 | 158 / 161 | 通过 |
| [p62@3.102.036][ota-39] | 同名 | 5e104c90f925 / 61c230ddab8f | 1 / 1 | 383.638 | 82 / 15 | 158 / 161 | 通过 |
| [p62@4.103.055][ota-40] | 同名 | 477156f29cd4 / bdcb435f793d | 1 / 1 | 152.375 | 90 / 15 | 127 / 137 | 通过 |
| [p62@4.103.084][ota-41] | 同名 | b0978f9b24a8 / c1cf43f06fde | 1 / 2 | 51.563 | 90 / 15 | 127 / 137 | 通过 |
| [p62lte@3.111.038][ota-42] | 同名 | fd052fd12346 / 7389d0fdcfe2 | 1 / 1 | 428.178 | 82 / 15 | 241 / 246 | 通过 |
| [p62lte@3.111.044][ota-43] | 同名 | 4bc5da4b966e / 8e71a73e94d3 | 1 / 1 | 236.071 | 82 / 15 | 241 / 246 | 通过 |
| [p62lte@3.112.035][ota-44] | 同名 | adbe74f0392a / f3b3b4b9fd67 | 1 / 1 | 279.333 | 82 / 15 | 240 / 241 | 通过 |
| [p62lte@3.112.036][ota-45] | 同名 | 598173e8470c / a16bfbe6afd5 | 1 / 1 | 377.792 | 82 / 15 | 254 / 260 | 通过 |
| [p62lte@4.113.071][ota-46] | 同名 | dc75597ccf6b / bfcd1a26547e | 1 / 1 | 298.849 | 90 / 15 | 216 / 217 | 通过 |
| [p62lte@4.113.084][ota-47] | 同名 | e6b2d0dd3d4d / ab02bd840af9 | 1 / 1 | 94.420 | 90 / 15 | 216 / 217 | 通过 |
| [p65@3.1.209][ota-48] | 同名 | a46d53d6f454 / 896c6ce75fab | 1 / 1 | 77.785 | 9 / 10 | 142 / 163 | 通过 |
| [p65@3.1.221][ota-49] | 同名 | b54044c3bc5d / ab8e833e3383 | 2 / 3 | 22.136 | 9 / 10 | 142 / 163 | 通过 |
| [p65@3.1.225][ota-50] | 同名 | cec69acae51b / e8a834cc4a41 | 1 / 1 | 55.405 | 9 / 10 | 142 / 163 | 通过 |
| [p65@3.100.023][ota-51] | 同名 | bcbffc95f743 / 88f4b3e21794 | 2 / 3 | 18.031 | 8 / 10 | 142 / 163 | 通过 |
| [p65@3.100.031][ota-52] | 同名 | 29136140c15c / ad3701867dd2 | 1 / 1 | 89.522 | 8 / 10 | 142 / 163 | 通过 |
| [p65@3.100.039][ota-53] | 同名 | 3036eae133d3 / 0bf712b6f4f6 | 1 / 1 | 105.207 | 8 / 10 | 142 / 163 | 通过 |
| [p65@3.100.043][ota-54] | 同名 | 662aa7db5dd7 / a19b60147756 | 2 / 2 | 71.324 | 8 / 10 | 142 / 163 | 通过 |
| [p65gl@3.200.085][ota-55] | 同名 | a764975d15c4 / 8efdd1867126 | 1 / 1 | 62.877 | 9 / 10 | 72 / 73 | 通过 |
| [p65gl@3.200.087][ota-56] | 同名 | 9300a33517a1 / 9e21c674f1b4 | 1 / 1 | 66.605 | 9 / 10 | 72 / 73 | 通过 |
| [p67@3.101.021][ota-57] | 同名 | 5b17ada0842d / e3a9b4320fcd | 1 / 1 | 19.876 | 32 / 11 | 101 / 102 | 通过 |
| [p67@3.101.028][ota-58] | 同名 | 6534235d895f / bd222f3da1aa | 1 / 1 | 48.150 | 32 / 11 | 140 / 141 | 通过 |
| [p67@3.101.036][ota-59] | 同名 | 17a1ea48d581 / 662d67f5e247 | 2 / 2 | 18.411 | 32 / 11 | 101 / 102 | 通过 |
| [p67@3.101.043][ota-60] | 同名 | a4ce85647786 / 519307675665 | 1 / 1 | 92.706 | 32 / 11 | 106 / 109 | 通过 |
| [p67@4.103.053][ota-61] | 同名 | 4df172ed28cd / 808c3c53f773 | 1 / 1 | 77.311 | 39 / 10 | 104 / 106 | 通过 |
| [p67@4.103.060][ota-62] | 同名 | 722993fbfdef / b9506f022a33 | 4 / 4 | 36.192 | 33 / 10 | 154 / 155 | 通过 |
| [q63@4.101.020][ota-63] | 同名 | 4eabac7217a2 / b85ea1f94d90 | 1 / 1 | 148.396 | 66 / 6 | 295 / 296 | 通过 |
| [q63@4.101.026][ota-64] | 同名 | 5cbe8fcf0053 / a31a4c08c4f7 | 1 / 1 | 150.499 | 66 / 6 | 295 / 296 | 通过 |
| [q63@4.101.038][ota-65] | 同名 | a63379481cac / e9a6c823999a | 1 / 1 | 205.769 | 66 / 6 | 269 / 270 | 通过 |
| [q66@4.100.139][ota-66] | 同名 | a02b7af5959e / 31ce82257f7c | 3 / 3 | 14.732 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.155][ota-67] | 共包 | f1c824fef81d / ea0bdf1920cb | 1 / 1 | 66.167 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.177][ota-68] | 共包 | 6fc21448c6a3 / ff74c6f46752 | 1 / 1 | 62.625 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.179][ota-69] | 同名 | a93678a9bfff / 307adabe0ff6 | 1 / 1 | 16.815 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.188][ota-70] | 共包 | a763dd721183 / d8c517e3e9a7 | 1 / 1 | 43.433 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.211][ota-71] | 同名 | ccb3eabf9de3 / 88b17bc5b6f7 | 2 / 2 | 56.634 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.215][ota-72] | 同名 | 6c340dca35b3 / 32de1cbed9dc | 5 / 5 | 58.506 | 62 / 6 | 115 / 127 | 通过 |
| [q66@4.100.230][ota-73] | 共包 | 8935222ef318 / 44388c5afac1 | 3 / 3 | 15.108 | 62 / 7 | 115 / 127 | 通过 |
| [q66nfc@4.100.139][ota-66] | 同名 | a02b7af5959e / 31ce82257f7c | 2 / 2 | 92.099 | 62 / 6 | 97 / 98 | 通过 |
| [q66nfc@4.100.155][ota-67] | 共包 | f1c824fef81d / ea0bdf1920cb | 1 / 1 | 57.041 | 62 / 6 | 97 / 98 | 通过 |
| [q66nfc@4.100.177][ota-68] | 同名 | 6fc21448c6a3 / ff74c6f46752 | 1 / 1 | 62.163 | 62 / 6 | 95 / 96 | 通过 |
| [q66nfc@4.100.179][ota-69] | 同名 | a93678a9bfff / 307adabe0ff6 | 1 / 1 | 68.850 | 62 / 6 | 95 / 96 | 通过 |
| [q66nfc@4.100.188][ota-70] | 共包 | a763dd721183 / d8c517e3e9a7 | 1 / 1 | 83.184 | 62 / 6 | 95 / 96 | 通过 |
| [q66nfc@4.100.211][ota-71] | 同名 | ccb3eabf9de3 / 88b17bc5b6f7 | 2 / 2 | 43.324 | 62 / 6 | 84 / 85 | 通过 |
| [q66nfc@4.100.215][ota-72] | 同名 | 6c340dca35b3 / 32de1cbed9dc | 2 / 2 | 37.520 | 62 / 6 | 84 / 85 | 通过 |
| [q66nfc@4.100.230][ota-73] | 共包 | 8935222ef318 / 44388c5afac1 | 1 / 1 | 73.459 | 62 / 7 | 84 / 85 | 通过 |

## 实验板型

| 组合 | 发布 | OTA / AP | 完整通过 / 总次数 | 启动耗时（秒） | 节点 / 表盘 | PID / 重启后 | 代表记录 |
|---|---|---|---:|---:|---:|---:|---|
| [n66gl@2.3.98][ota-74] | 同名 | 08dc79298923 / 7c0115d92f7a | 1 / 1 | 82.552 | 74 / 10 | 76 / 78 | 通过 |
| [n66gln@2.3.98][ota-74] | 同名 | 08dc79298923 / 7c0115d92f7a | 1 / 1 | 41.734 | 74 / 10 | 208 / 240 | 通过 |
| [n66tc@3.1.17][ota-7] | 同名 | 38d1681ec71b / 9c4129a2bb62 | 1 / 1 | 75.663 | 36 / 11 | 244 / 259 | 通过 |
| [n66tc@3.1.32][ota-8] | 同名 | 489f20502ae2 / 9c02dab4020b | 1 / 1 | 157.411 | 36 / 11 | 208 / 240 | 通过 |
| [n66tc@3.1.35][ota-9] | 同名 | 7e4e76d4b5b0 / 03e838857f68 | 1 / 1 | 136.669 | 36 / 11 | 207 / 242 | 通过 |
| [o63w@3.2.76][ota-75] | 同名 | 48c0c9ed4506 / 883bb23775b9 | 1 / 1 | 95.868 | 35 / 13 | 153 / 154 | 通过 |
| [o65w@2.2.111][ota-76] | 同名 | fea6a21d71c4 / dc14ca384d25 | 0 / 1 | 172.301 | 37 / 10 | — / — | 系统项通过，optional.apps |
| [o6610@3.1.16][ota-30] | 共包 | 435fd32b5a23 / 8df4bebc9fb2 | 1 / 1 | 78.557 | 71 / 8 | 120 / 121 | 通过 |
| [o6610@3.1.23][ota-31] | 共包 | 1a1bc068db45 / ea455686bd4d | 1 / 1 | 69.533 | 71 / 8 | 131 / 135 | 通过 |
| [o6610@3.1.26][ota-32] | 共包 | d4e61778eee0 / 185fc5737fa2 | 1 / 1 | 53.894 | 71 / 8 | 131 / 135 | 通过 |
| [o6610@3.1.28][ota-33] | 共包 | 03ac3e2b8325 / fb726472416e | 1 / 1 | 66.946 | 71 / 8 | 120 / 121 | 通过 |
| [o6610@3.1.33][ota-35] | 共包 | 1426746fd271 / f8d5e314c629 | 1 / 1 | 59.130 | 71 / 8 | 120 / 121 | 通过 |
| [o66gl@3.2.7][ota-77] | 同名 | 6c0e88e2e788 / e6bda6749acc | 1 / 1 | 60.243 | 68 / 8 | 150 / 169 | 通过 |
| [o66gln@3.2.7][ota-77] | 同名 | 6c0e88e2e788 / e6bda6749acc | 1 / 1 | 72.504 | 68 / 8 | 109 / 120 | 通过 |
| [o66glp@3.2.7][ota-77] | 同名 | 6c0e88e2e788 / e6bda6749acc | 1 / 1 | 80.840 | 68 / 8 | 145 / 150 | 通过 |
| [o66glt@3.2.7][ota-77] | 同名 | 6c0e88e2e788 / e6bda6749acc | 1 / 1 | 77.130 | 68 / 8 | 145 / 150 | 通过 |
| [o66lj@3.1.16][ota-30] | 同名 | 435fd32b5a23 / 8df4bebc9fb2 | 1 / 1 | 61.123 | 71 / 8 | 120 / 121 | 通过 |
| [o66lj@3.1.23][ota-31] | 同名 | 1a1bc068db45 / ea455686bd4d | 1 / 1 | 94.556 | 71 / 8 | 120 / 121 | 通过 |
| [o66lj@3.1.26][ota-32] | 同名 | d4e61778eee0 / 185fc5737fa2 | 1 / 1 | 78.738 | 71 / 8 | 120 / 121 | 通过 |
| [o66lj@3.1.28][ota-33] | 同名 | 03ac3e2b8325 / fb726472416e | 1 / 1 | 42.122 | 71 / 8 | 120 / 121 | 通过 |
| [o66lj@3.1.33][ota-35] | 同名 | 1426746fd271 / f8d5e314c629 | 1 / 1 | 75.366 | 71 / 8 | 120 / 121 | 通过 |
| [o66tc@3.1.16][ota-30] | 同名 | 435fd32b5a23 / 8df4bebc9fb2 | 1 / 1 | 163.231 | 71 / 8 | 139 / 140 | 通过 |
| [o66tc@3.1.23][ota-31] | 同名 | 1a1bc068db45 / ea455686bd4d | 1 / 1 | 62.894 | 71 / 8 | 120 / 121 | 通过 |
| [o66tc@3.1.26][ota-32] | 同名 | d4e61778eee0 / 185fc5737fa2 | 1 / 1 | 41.450 | 71 / 8 | 120 / 121 | 通过 |
| [o66tc@3.1.28][ota-33] | 同名 | 03ac3e2b8325 / fb726472416e | 1 / 1 | 134.665 | 71 / 8 | 120 / 121 | 通过 |
| [o66tc@3.1.33][ota-35] | 同名 | 1426746fd271 / f8d5e314c629 | 1 / 1 | 127.735 | 71 / 8 | 120 / 121 | 通过 |
| [p62g@3.222.007][ota-78] | 同名 | fb04bf9e6006 / a59f15df0215 | 1 / 1 | 135.933 | 82 / 15 | 141 / 142 | 通过 |
| [p65gln@3.200.085][ota-55] | 共包 | a764975d15c4 / 8efdd1867126 | 1 / 1 | 38.352 | 9 / 10 | 142 / 168 | 通过 |
| [p65gln@3.200.087][ota-56] | 同名 | 9300a33517a1 / 9e21c674f1b4 | 1 / 1 | 129.216 | 9 / 10 | 142 / 171 | 通过 |
| [p67gl@3.201.016][ota-79] | 共包 | a5a992722bf8 / a3b856338683 | 0 / 3 | 16.118 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67gl@3.201.026][ota-80] | 同名 | 0cced8fc4158 / 66701c11073a | 0 / 2 | 26.166 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67gln@3.201.016][ota-79] | 同名 | a5a992722bf8 / a3b856338683 | 0 / 2 | 23.201 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67gln@3.201.026][ota-80] | 同名 | 0cced8fc4158 / 66701c11073a | 0 / 3 | 25.178 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67glt@3.201.016][ota-79] | 共包 | a5a992722bf8 / a3b856338683 | 0 / 5 | 15.978 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67glt@3.201.026][ota-80] | 同名 | 0cced8fc4158 / 66701c11073a | 0 / 2 | 28.777 | 32 / 8 | — / — | 系统项通过，optional.apps |
| [p67tc@3.101.021][ota-57] | 同名 | 5b17ada0842d / e3a9b4320fcd | 1 / 1 | 47.916 | 32 / 11 | 140 / 141 | 通过 |
| [p67tc@3.101.028][ota-81] | 同名 | a1d6e3e08a1c / bd222f3da1aa | 1 / 1 | 25.194 | 32 / 11 | 101 / 102 | 通过 |
| [p67tc@3.101.036][ota-59] | 同名 | 17a1ea48d581 / 662d67f5e247 | 1 / 1 | 89.124 | 32 / 11 | 140 / 141 | 通过 |
| [p67tc@3.101.043][ota-60] | 同名 | a4ce85647786 / 519307675665 | 1 / 1 | 20.835 | 32 / 11 | 154 / 157 | 通过 |
| [p67tc@4.103.053][ota-61] | 同名 | 4df172ed28cd / 808c3c53f773 | 1 / 1 | 42.173 | 39 / 10 | 154 / 155 | 通过 |
| [p67tc@4.103.060][ota-62] | 同名 | 722993fbfdef / b9506f022a33 | 1 / 2 | 81.162 | 33 / 10 | 104 / 106 | 通过 |
| [q63gl@4.201.050][ota-82] | 同名 | 521f0c96b3fa / cbf2fb1e4252 | 0 / 1 | 87.023 | 66 / 6 | — / — | 系统项通过，optional.application、app.launch |
| [q65@4.100.121][ota-83] | 同名 | bb1b593bab89 / 68276069f633 | 4 / 8 | 110.566 | 35 / 9 | 124 / 126 | 通过 |
| [q65@4.100.133][ota-84] | 同名 | d3e0a75a0b93 / 15b390c64f29 | 4 / 7 | 228.314 | 35 / 9 | 124 / 126 | 通过 |
| [q65gl@4.100.121][ota-83] | 共包 | bb1b593bab89 / 68276069f633 | 3 / 5 | 158.101 | 35 / 9 | 124 / 126 | 通过 |
| [q65gl@4.100.133][ota-84] | 共包 | d3e0a75a0b93 / 15b390c64f29 | 3 / 6 | 227.479 | 35 / 9 | 124 / 126 | 通过 |
| [q66gl@4.200.086][ota-85] | 同名 | 9b9c9726961d / 1ba95430d93e | 1 / 1 | 51.187 | 62 / 6 | 115 / 127 | 通过 |
| [q66gln@4.200.086][ota-85] | 同名 | 9b9c9726961d / 1ba95430d93e | 1 / 1 | 37.548 | 62 / 6 | 84 / 85 | 通过 |
| [q66glt@4.200.086][ota-85] | 同名 | 9b9c9726961d / 1ba95430d93e | 1 / 1 | 73.208 | 62 / 6 | 95 / 96 | 通过 |
| [q66glu@4.200.086][ota-85] | 同名 | 9b9c9726961d / 1ba95430d93e | 1 / 1 | 57.355 | 62 / 6 | 95 / 96 | 通过 |
| [q66tc@4.100.139][ota-66] | 同名 | a02b7af5959e / 31ce82257f7c | 1 / 1 | 71.141 | 62 / 6 | 84 / 85 | 通过 |
| [q66tc@4.100.155][ota-67] | 同名 | f1c824fef81d / ea0bdf1920cb | 1 / 2 | 74.821 | 62 / 6 | 95 / 101 | 通过 |
| [q66tc@4.100.177][ota-68] | 共包 | 6fc21448c6a3 / ff74c6f46752 | 1 / 1 | 35.405 | 62 / 6 | 84 / 85 | 通过 |
| [q66tc@4.100.179][ota-69] | 同名 | a93678a9bfff / 307adabe0ff6 | 1 / 1 | 122.068 | 62 / 6 | 100 / 101 | 通过 |
| [q66tc@4.100.188][ota-70] | 同名 | a763dd721183 / d8c517e3e9a7 | 1 / 1 | 46.198 | 62 / 6 | 84 / 85 | 通过 |
| [q66tc@4.100.211][ota-71] | 同名 | ccb3eabf9de3 / 88b17bc5b6f7 | 1 / 1 | 44.334 | 62 / 6 | 84 / 85 | 通过 |
| [q66tc@4.100.215][ota-72] | 同名 | 6c340dca35b3 / 32de1cbed9dc | 1 / 1 | 32.303 | 62 / 6 | 84 / 85 | 通过 |
| [q66tc@4.100.230][ota-73] | 共包 | 8935222ef318 / 44388c5afac1 | 1 / 1 | 49.411 | 62 / 7 | 84 / 85 | 通过 |
| [q66u@4.100.139][ota-66] | 同名 | a02b7af5959e / 31ce82257f7c | 1 / 1 | 101.234 | 62 / 6 | 95 / 96 | 通过 |
| [q66u@4.100.155][ota-67] | 共包 | f1c824fef81d / ea0bdf1920cb | 1 / 1 | 52.911 | 62 / 6 | 93 / 95 | 通过 |
| [q66u@4.100.177][ota-68] | 共包 | 6fc21448c6a3 / ff74c6f46752 | 1 / 1 | 47.451 | 62 / 6 | 95 / 96 | 通过 |
| [q66u@4.100.179][ota-69] | 同名 | a93678a9bfff / 307adabe0ff6 | 1 / 1 | 63.050 | 62 / 6 | 84 / 85 | 通过 |
| [q66u@4.100.188][ota-70] | 共包 | a763dd721183 / d8c517e3e9a7 | 1 / 1 | 67.766 | 62 / 6 | 95 / 96 | 通过 |
| [q66u@4.100.211][ota-71] | 同名 | ccb3eabf9de3 / 88b17bc5b6f7 | 1 / 1 | 53.811 | 62 / 6 | 84 / 85 | 通过 |
| [q66u@4.100.215][ota-72] | 共包 | 6c340dca35b3 / 32de1cbed9dc | 1 / 1 | 57.046 | 62 / 6 | 95 / 96 | 通过 |
| [q66u@4.100.230][ota-73] | 共包 | 8935222ef318 / 44388c5afac1 | 1 / 1 | 41.503 | 62 / 7 | 96 / 97 | 通过 |
| [q66ys@4.100.230][ota-73] | 同名 | 8935222ef318 / 44388c5afac1 | 1 / 1 | 87.108 | 62 / 7 | 84 / 90 | 通过 |

## 增量中缺同名全量的版本

| 产品 | 增量端点 | 未登记版本 | 目录已登记版本 |
|---|---|---|---|
| `mijia.watch.n62s` | 起点 | 1.1.6、1.2.11、2.0.3、2.1.186、3.110.138 | — |
| `mijia.watch.o62` | 起点 | 3.6.12、3.12.1、3.14.12、3.16.35、3.101.27 | — |
| `mijia.watch.o62lte` | 起点 | 3.11.1、3.13.12、3.15.35、3.102.27 | — |
| `mijia.watch.o62m` | 起点 | 1.2.35、3.1.16、3.1.31 | — |
| `miwear.watch.n66cn` | 起点 | 1.1.162、1.1.169、1.1.171、1.1.178、1.2.183、1.2.187、1.2.190、1.2.193、1.3.206、1.3.210、3.1.16 | — |
| `miwear.watch.n66nfc` | 起点 | 1.0.131、1.1.167、1.1.169、1.1.171、1.1.178、1.2.183、1.2.187、1.2.190、1.2.193、1.3.206、1.3.210、3.1.16 | — |
| `miwear.watch.n66tc` | 起点 | 1.1.162、1.1.171、1.2.183、1.2.187、1.2.190、1.2.193、1.3.206、1.3.210、3.1.16 | — |
| `miwear.watch.n67cn` | 起点 | 1.0.70、1.1.100、1.1.103、1.1.120、1.2.133、1.2.137、1.3.153、3.1.162 | — |
| `miwear.watch.o63` | 起点 | 1.1.130、3.1.226 | — |
| `miwear.watch.o65` | 起点 | 1.1.182、1.1.186、1.1.188、1.1.189、1.2.205、1.2.220、1.2.225、1.2.226、3.100.009、3.100.027、3.100.031 | — |
| `miwear.watch.o65m` | 起点 | 1.1.157、1.1.163、1.2.174、1.2.190、1.2.195、1.2.196、3.110.012 | — |
| `miwear.watch.o66cn` | 起点 | 1.0.105、1.0.110、1.0.115、1.0.139、1.1.155、1.2.180、3.1.11、3.1.12 | — |
| `miwear.watch.o66lj` | 起点 | 1.1.159、1.2.180、3.1.11、3.1.12 | — |
| `miwear.watch.o66nfc` | 起点 | 1.0.105、1.0.110、1.0.115、1.0.139、1.1.155、1.2.180、3.1.11、3.1.12 | — |
| `miwear.watch.o66tc` | 起点 | 1.0.115、1.1.155、1.2.180、3.1.11、3.1.12 | — |
| `miwear.watch.p62` | 起点 | 3.100.162 | — |
| `miwear.watch.p62lte` | 起点 | 3.110.162、3.111.036、4.113.065 | — |
| `miwear.watch.p65` | 起点 | 3.1.182、3.1.191、3.1.205 | — |
| `miwear.watch.p67cn` | 起点 | 3.100.170、3.101.030 | — |
| `miwear.watch.p67tc` | 起点 | 3.100.170、3.101.030 | — |
| `miwear.watch.q63` | 起点 | 4.100.188 | — |
| `miwear.watch.q66cn` | 起点 | 4.100.105、4.100.108、4.100.156、4.100.161 | — |
| `miwear.watch.q66nfc` | 起点 | 4.100.105、4.100.108、4.100.156、4.100.161 | — |
| `miwear.watch.q66tc` | 起点 | 4.100.105、4.100.108、4.100.156、4.100.161 | — |
| `miwear.watch.q66u` | 起点 | 4.100.108 | — |
| `miwear.watch.q66ys` | 起点 | 4.100.229 | — |

[ota-1]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62-v4.8.0-e2b6a430/mijia.watch.n62_v4.8.0_full_26b986cf.bin>
[ota-2]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62car-v5.3.0-65c2f47a/mijia.watch.n62car_v5.3.0_full_a0cd41f4.bin>
[ota-3]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62cg-v5.4.0-5db870f7/mijia.watch.n62cg_v5.4.0_full_49a84696.bin>
[ota-4]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62lte-v4.7.0-9d394a83/mijia.watch.n62lte_v4.7.0_full_87c451e6.bin>
[ota-5]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62s-v3.111.032-76c1801b/mijia.watch.n62s_v3.111.032_full_a9933b68.bin>
[ota-6]: <https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S3_Global_2.6.0/xiaomi-watch-s3_global_2.6.0.zip>
[ota-7]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n66cn-v3.1.17-f83d72b8/miwear.watch.n66cn_v3.1.17_full_38d1681e.bin>
[ota-8]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin>
[ota-9]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin>
[ota-10]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.171-13f7a366/miwear.watch.n67cn_v3.1.171_full_01591845.bin>
[ota-11]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.175-de407e08/miwear.watch.n67cn_v3.1.175_full_a8274e4c.bin>
[ota-12]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.187-4e4231b0/miwear.watch.n67cn_v3.1.187_full_6d33afe2.bin>
[ota-13]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n67cn-v3.1.190-5a75fc0d/miwear.watch.n67cn_v3.1.190_full_77174e6a.bin>
[ota-14]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n67gl-2.1.59/fea38d1b7eea32415cfb34f35dedf84f_upd_miwear.watch.n67gl.bin>
[ota-15]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-mijia.watch.o62-v3.101.47-51697781/mijia.watch.o62_v3.101.47_full_b0ac4b75.bin>
[ota-16]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62-v3.201.79-88e9c536/mijia.watch.o62_v3.201.79_full_f86aa1eb.bin>
[ota-17]: <https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S4_Global_5.4.2/xiaomi_watch_s4_global_5.4.2.zip>
[ota-18]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-mijia.watch.o62lte-v3.102.47-a018ab1f/mijia.watch.o62lte_v3.102.47_full_7d80f0da.bin>
[ota-19]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62lte-v3.202.79-48baa0eb/mijia.watch.o62lte_v3.202.79_full_45a9a987.bin>
[ota-20]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62m-v3.1.115-8b1b0682/mijia.watch.o62m_v3.1.115_full_02222e2c.bin>
[ota-21]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o63-v3.100.006-28765c28/miwear.watch.o63_v3.100.006_full_acc1e8b0.bin>
[ota-22]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o63-v3.100.032-6e387e1f/miwear.watch.o63_v3.100.032_full_0d9cb699.bin>
[ota-23]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.038-325839d0/miwear.watch.o65_v3.100.038_full_b1ade336.bin>
[ota-24]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.096-27aa6a68/miwear.watch.o65_v3.100.096_full_04471489.bin>
[ota-25]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.102-80af66f2/miwear.watch.o65_v3.100.102_full_ba16af3e.bin>
[ota-26]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65-v3.100.105-03b57329/miwear.watch.o65_v3.100.105_full_987d7afe.bin>
[ota-27]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.029-9bcad5ff/miwear.watch.o65m_v3.110.029_full_d8cd831c.bin>
[ota-28]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.075-b157c90e/miwear.watch.o65m_v3.110.075_full_e71295c4.bin>
[ota-29]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.078-7f9ec178/miwear.watch.o65m_v3.110.078_full_5ad78156.bin>
[ota-30]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.16-4d3fd107/miwear.watch.o66cn_v3.1.16_full_435fd32b.bin>
[ota-31]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.23-45483b24/miwear.watch.o66cn_v3.1.23_full_1a1bc068.bin>
[ota-32]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.26-96e07763/miwear.watch.o66cn_v3.1.26_full_d4e61778.bin>
[ota-33]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.28-fd7e95cf/miwear.watch.o66cn_v3.1.28_full_03ac3e2b.bin>
[ota-34]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66cn-v3.1.33-838d70cc/miwear.watch.o66cn_v3.1.33_full_1426746f.bin>
[ota-35]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66nfc-v3.1.33-492e2be8/miwear.watch.o66nfc_v3.1.33_full_1426746f.bin>
[ota-36]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.101.038-61e5738f/miwear.watch.p62_v3.101.038_full_3e1bc020.bin>
[ota-37]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.101.044-47615f87/miwear.watch.p62_v3.101.044_full_1547eec7.bin>
[ota-38]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.102.035-87912b61/miwear.watch.p62_v3.102.035_full_37669458.bin>
[ota-39]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.102.036-731261bf/miwear.watch.p62_v3.102.036_full_5e104c90.bin>
[ota-40]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62-v4.103.055-34d58218/miwear.watch.p62_v4.103.055_full_477156f2.bin>
[ota-41]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v4.103.084-f274fa0d/miwear.watch.p62_v4.103.084_full_b0978f9b.bin>
[ota-42]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.111.038-e149e54a/miwear.watch.p62lte_v3.111.038_full_fd052fd1.bin>
[ota-43]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.111.044-40b0102e/miwear.watch.p62lte_v3.111.044_full_4bc5da4b.bin>
[ota-44]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.112.035-6c600cab/miwear.watch.p62lte_v3.112.035_full_adbe74f0.bin>
[ota-45]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.112.036-6db8c360/miwear.watch.p62lte_v3.112.036_full_598173e8.bin>
[ota-46]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62lte-v4.113.071-106618ee/miwear.watch.p62lte_v4.113.071_full_dc75597c.bin>
[ota-47]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v4.113.084-8c25c071/miwear.watch.p62lte_v4.113.084_full_e6b2d0dd.bin>
[ota-48]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.209-866785ba/miwear.watch.p65_v3.1.209_full_a46d53d6.bin>
[ota-49]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.221-355d89d3/miwear.watch.p65_v3.1.221_full_b54044c3.bin>
[ota-50]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.225-71c2f10e/miwear.watch.p65_v3.1.225_full_cec69aca.bin>
[ota-51]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.023-c44ca3c9/miwear.watch.p65_v3.100.023_full_bcbffc95.bin>
[ota-52]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.031-8b23c927/miwear.watch.p65_v3.100.031_full_29136140.bin>
[ota-53]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.039-6e40f1ad/miwear.watch.p65_v3.100.039_full_3036eae1.bin>
[ota-54]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p65-v3.100.043-5f6695f4/miwear.watch.p65_v3.100.043_full_662aa7db.bin>
[ota-55]: <https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/REDMI_Watch_6_Global_3.200.085/redmi_watch_6_global_3.200.085.zip>
[ota-56]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p65gl-3.200.087/8a0e4eb8916bf66db0fc496f98e178f9_upd_miwear.watch.p65gl.bin>
[ota-57]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.021-6082c05a/miwear.watch.p67cn_v3.101.021_full_5b17ada0.bin>
[ota-58]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.028-9c98875c/miwear.watch.p67cn_v3.101.028_full_6534235d.bin>
[ota-59]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.036-79e00a4f/miwear.watch.p67cn_v3.101.036_full_17a1ea48.bin>
[ota-60]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p67cn-v3.101.043-c07896c1/miwear.watch.p67cn_v3.101.043_full_a4ce8564.bin>
[ota-61]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v4.103.053-48749a58/miwear.watch.p67cn_v4.103.053_full_4df172ed.bin>
[ota-62]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v4.103.060-7d687efe/miwear.watch.p67cn_v4.103.060_full_722993fb.bin>
[ota-63]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q63-v4.101.020-8b0f3f08/miwear.watch.q63_v4.101.020_full_4eabac72.bin>
[ota-64]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q63-v4.101.026-b9792a93/miwear.watch.q63_v4.101.026_full_5cbe8fcf.bin>
[ota-65]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q63-v4.101.038-88f68fc2/miwear.watch.q63_v4.101.038_full_a6337948.bin>
[ota-66]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66cn-v4.100.139-f4d62585/miwear.watch.q66cn_v4.100.139_full_a02b7af5.bin>
[ota-67]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66tc-v4.100.155-a874a06d/miwear.watch.q66tc_v4.100.155_full_f1c824fe.bin>
[ota-68]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66nfc-v4.100.177-7ff2a170/miwear.watch.q66nfc_v4.100.177_full_6fc21448.bin>
[ota-69]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin>
[ota-70]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66tc-v4.100.188-09eb8437/miwear.watch.q66tc_v4.100.188_full_a763dd72.bin>
[ota-71]: <https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin>
[ota-72]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66cn-v4.100.215-382e2833/miwear.watch.q66cn_v4.100.215_full_6c340dca.bin>
[ota-73]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66ys-v4.100.230-2cf807df/miwear.watch.q66ys_v4.100.230_full_8935222e.bin>
[ota-74]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n66gl-v2.3.98-c294afb6/miwear.watch.n66gl_v2.3.98_full_08dc7929.bin>
[ota-75]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o63w-3.2.76/18943ca1b0850e641cdbb410352ec2b9_upd_miwear.watch.o63w.bin>
[ota-76]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o65w-2.2.111/bf83e3c8b4ee4519c7e3889e1bb59d0a_upd_miwear.watch.o65w.bin>
[ota-77]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o66gl-3.2.7/9ad0c977acd5c3e057846d82ac599126_upd_miwear.watch.o66gl.bin>
[ota-78]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p62g-3.222.007/7f4cdb2bcc3462af203a2dee2e2381f5_upd_miwear.watch.p62g.bin>
[ota-79]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67gln-v3.201.016-24c14545/miwear.watch.p67gln_v3.201.016_full_a5a99272.bin>
[ota-80]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p67gl-3.201.026/e34148c0806208d86071600eb725887b_upd_miwear.watch.p67gl.bin>
[ota-81]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67tc-v3.101.028-23bacffb/miwear.watch.p67tc_v3.101.028_full_a1d6e3e0.bin>
[ota-82]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q63gl-4.201.050/0b50ad53c2d389608acd407c1e521848_upd_miwear.watch.q63gl.bin>
[ota-83]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.121-f9a7de67/miwear.watch.q65_v4.100.121_full_bb1b593b.bin>
[ota-84]: <https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.133-c040cb4a/miwear.watch.q65_v4.100.133_full_d3e0a75a.bin>
[ota-85]: <https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q66gl-4.200.086/6bc06240f5dea0b04c7c2815d7954e7f_upd_miwear.watch.q66gl.bin>
