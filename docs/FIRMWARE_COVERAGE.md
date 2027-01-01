# 原厂固件版本覆盖

选择机型请先看[设备预设](DEVICES.md)。本页列出在 Linux x86_64 原厂固件模拟器上启动过的 155 个板型与固件组合。全部 55 个板型均可在普通构建中选择，按 14 款设备归组。

- 点击版本可查看对应的完整 OTA。同名表示归档中的产品名和版本与预设匹配，共包表示多个板型使用相同的原厂文件。来源和本地缓存见[固件说明](FIRMWARE_CACHE.md)。
- “通过”表示在模拟器上完成过快应用的安装、启动、交互、重启、停止和卸载。能启动原厂系统的 155 个组合中，145 个通过，10 个有下列限制。

## 已启动的受限组合

- `n62w@2.6.0`、`o65w@2.2.111` 和 `p67gl`、`p67gln`、`p67glt` 的 3.201.016 与 3.201.026 共 8 组没有可用的原厂快应用服务。
- `n67gl@2.1.59` 可以查询、安装和卸载。启动快应用会导致固件重启，因此 VelaLab 拒绝发送启动请求。
- `q63gl@4.201.050` 能安装第三方应用，重启后仍在安装清单中。原厂界面只登记指定应用，无法从界面打开测试包，卸载结果未确认。

## 小米手环 9

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [n66@3.1.17][ota-7] | 同名 | 通过 |
| [n66@3.1.32][ota-8] | 同名 | 通过 |
| [n66@3.1.35][ota-9] | 同名 | 通过 |
| [n66nfc@3.1.17][ota-7] | 同名 | 通过 |
| [n66nfc@3.1.32][ota-8] | 同名 | 通过 |
| [n66nfc@3.1.35][ota-9] | 同名 | 通过 |
| [n66gl@2.3.98][ota-74] | 同名 | 通过 |
| [n66gln@2.3.98][ota-74] | 同名 | 通过 |
| [n66tc@3.1.17][ota-7] | 同名 | 通过 |
| [n66tc@3.1.32][ota-8] | 同名 | 通过 |
| [n66tc@3.1.35][ota-9] | 同名 | 通过 |

## 小米手环 9 Pro

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [n67@3.1.171][ota-10] | 同名 | 通过 |
| [n67@3.1.175][ota-11] | 同名 | 通过 |
| [n67@3.1.187][ota-12] | 同名 | 通过 |
| [n67@3.1.190][ota-13] | 同名 | 通过 |
| [n67gl@2.1.59][ota-14] | 同名 | [受限](#已启动的受限组合) |

## 小米手环 10

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [o66@3.1.16][ota-30] | 同名 | 通过 |
| [o66@3.1.23][ota-31] | 同名 | 通过 |
| [o66@3.1.26][ota-32] | 同名 | 通过 |
| [o66@3.1.28][ota-33] | 同名 | 通过 |
| [o66@3.1.33][ota-34] | 同名 | 通过 |
| [o66nfc@3.1.16][ota-30] | 同名 | 通过 |
| [o66nfc@3.1.23][ota-31] | 同名 | 通过 |
| [o66nfc@3.1.26][ota-32] | 同名 | 通过 |
| [o66nfc@3.1.28][ota-33] | 同名 | 通过 |
| [o66nfc@3.1.33][ota-35] | 同名 | 通过 |
| [o6610@3.1.16][ota-30] | 共包 | 通过 |
| [o6610@3.1.23][ota-31] | 共包 | 通过 |
| [o6610@3.1.26][ota-32] | 共包 | 通过 |
| [o6610@3.1.28][ota-33] | 共包 | 通过 |
| [o6610@3.1.33][ota-35] | 共包 | 通过 |
| [o66gl@3.2.7][ota-77] | 同名 | 通过 |
| [o66gln@3.2.7][ota-77] | 同名 | 通过 |
| [o66glp@3.2.7][ota-77] | 同名 | 通过 |
| [o66glt@3.2.7][ota-77] | 同名 | 通过 |
| [o66lj@3.1.16][ota-30] | 同名 | 通过 |
| [o66lj@3.1.23][ota-31] | 同名 | 通过 |
| [o66lj@3.1.26][ota-32] | 同名 | 通过 |
| [o66lj@3.1.28][ota-33] | 同名 | 通过 |
| [o66lj@3.1.33][ota-35] | 同名 | 通过 |
| [o66tc@3.1.16][ota-30] | 同名 | 通过 |
| [o66tc@3.1.23][ota-31] | 同名 | 通过 |
| [o66tc@3.1.26][ota-32] | 同名 | 通过 |
| [o66tc@3.1.28][ota-33] | 同名 | 通过 |
| [o66tc@3.1.33][ota-35] | 同名 | 通过 |

## 小米手环 10 Pro

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [p67@3.101.021][ota-57] | 同名 | 通过 |
| [p67@3.101.028][ota-58] | 同名 | 通过 |
| [p67@3.101.036][ota-59] | 同名 | 通过 |
| [p67@3.101.043][ota-60] | 同名 | 通过 |
| [p67@4.103.053][ota-61] | 同名 | 通过 |
| [p67@4.103.060][ota-62] | 同名 | 通过 |
| [p67gl@3.201.016][ota-79] | 共包 | [受限](#已启动的受限组合) |
| [p67gl@3.201.026][ota-80] | 同名 | [受限](#已启动的受限组合) |
| [p67gln@3.201.016][ota-79] | 同名 | [受限](#已启动的受限组合) |
| [p67gln@3.201.026][ota-80] | 同名 | [受限](#已启动的受限组合) |
| [p67glt@3.201.016][ota-79] | 共包 | [受限](#已启动的受限组合) |
| [p67glt@3.201.026][ota-80] | 同名 | [受限](#已启动的受限组合) |
| [p67tc@3.101.021][ota-57] | 同名 | 通过 |
| [p67tc@3.101.028][ota-81] | 同名 | 通过 |
| [p67tc@3.101.036][ota-59] | 同名 | 通过 |
| [p67tc@3.101.043][ota-60] | 同名 | 通过 |
| [p67tc@4.103.053][ota-61] | 同名 | 通过 |
| [p67tc@4.103.060][ota-62] | 同名 | 通过 |

## 小米手环 11

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [q66@4.100.139][ota-66] | 同名 | 通过 |
| [q66@4.100.155][ota-67] | 共包 | 通过 |
| [q66@4.100.177][ota-68] | 共包 | 通过 |
| [q66@4.100.179][ota-69] | 同名 | 通过 |
| [q66@4.100.188][ota-70] | 共包 | 通过 |
| [q66@4.100.211][ota-71] | 同名 | 通过 |
| [q66@4.100.215][ota-72] | 同名 | 通过 |
| [q66@4.100.230][ota-73] | 共包 | 通过 |
| [q66nfc@4.100.139][ota-66] | 同名 | 通过 |
| [q66nfc@4.100.155][ota-67] | 共包 | 通过 |
| [q66nfc@4.100.177][ota-68] | 同名 | 通过 |
| [q66nfc@4.100.179][ota-69] | 同名 | 通过 |
| [q66nfc@4.100.188][ota-70] | 共包 | 通过 |
| [q66nfc@4.100.211][ota-71] | 同名 | 通过 |
| [q66nfc@4.100.215][ota-72] | 同名 | 通过 |
| [q66nfc@4.100.230][ota-73] | 共包 | 通过 |
| [q66gl@4.200.086][ota-85] | 同名 | 通过 |
| [q66gln@4.200.086][ota-85] | 同名 | 通过 |
| [q66glt@4.200.086][ota-85] | 同名 | 通过 |
| [q66glu@4.200.086][ota-85] | 同名 | 通过 |
| [q66tc@4.100.139][ota-66] | 同名 | 通过 |
| [q66tc@4.100.155][ota-67] | 同名 | 通过 |
| [q66tc@4.100.177][ota-68] | 共包 | 通过 |
| [q66tc@4.100.179][ota-69] | 同名 | 通过 |
| [q66tc@4.100.188][ota-70] | 同名 | 通过 |
| [q66tc@4.100.211][ota-71] | 同名 | 通过 |
| [q66tc@4.100.215][ota-72] | 同名 | 通过 |
| [q66tc@4.100.230][ota-73] | 共包 | 通过 |
| [q66u@4.100.139][ota-66] | 同名 | 通过 |
| [q66u@4.100.155][ota-67] | 共包 | 通过 |
| [q66u@4.100.177][ota-68] | 共包 | 通过 |
| [q66u@4.100.179][ota-69] | 同名 | 通过 |
| [q66u@4.100.188][ota-70] | 共包 | 通过 |
| [q66u@4.100.211][ota-71] | 同名 | 通过 |
| [q66u@4.100.215][ota-72] | 共包 | 通过 |
| [q66u@4.100.230][ota-73] | 共包 | 通过 |
| [q66ys@4.100.230][ota-73] | 同名 | 通过 |

## 小米 Watch S3

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [n62@4.8.0][ota-1] | 同名 | 通过 |
| [n62car@5.3.0][ota-2] | 同名 | 通过 |
| [n62cg@5.4.0][ota-3] | 同名 | 通过 |
| [n62lte@4.7.0][ota-4] | 同名 | 通过 |
| [n62w@2.6.0][ota-6] | 同名 | [受限](#已启动的受限组合) |

## 小米 Watch S4

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [o62@3.101.47][ota-15] | 同名 | 通过 |
| [o62@3.201.79][ota-16] | 同名 | 通过 |
| [o62gl@5.4.2][ota-17] | 同名 | 通过 |
| [o62lte@3.102.47][ota-18] | 同名 | 通过 |
| [o62lte@3.202.79][ota-19] | 同名 | 通过 |
| [o62m@3.1.115][ota-20] | 同名 | 通过 |

## 小米 Watch S4 41mm

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [o63@3.100.006][ota-21] | 同名 | 通过 |
| [o63@3.100.032][ota-22] | 同名 | 通过 |
| [o63w@3.2.76][ota-75] | 同名 | 通过 |

## 小米 Watch S4 Sport

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [n62s@3.111.032][ota-5] | 同名 | 通过 |

## 小米 Watch S5 46mm

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [p62@3.101.038][ota-36] | 同名 | 通过 |
| [p62@3.101.044][ota-37] | 同名 | 通过 |
| [p62@3.102.035][ota-38] | 同名 | 通过 |
| [p62@3.102.036][ota-39] | 同名 | 通过 |
| [p62@4.103.055][ota-40] | 同名 | 通过 |
| [p62@4.103.084][ota-41] | 同名 | 通过 |
| [p62lte@3.111.038][ota-42] | 同名 | 通过 |
| [p62lte@3.111.044][ota-43] | 同名 | 通过 |
| [p62lte@3.112.035][ota-44] | 同名 | 通过 |
| [p62lte@3.112.036][ota-45] | 同名 | 通过 |
| [p62lte@4.113.071][ota-46] | 同名 | 通过 |
| [p62lte@4.113.084][ota-47] | 同名 | 通过 |
| [p62g@3.222.007][ota-78] | 同名 | 通过 |

## 小米 Watch S5 41mm

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [q63@4.101.020][ota-63] | 同名 | 通过 |
| [q63@4.101.026][ota-64] | 同名 | 通过 |
| [q63@4.101.038][ota-65] | 同名 | 通过 |
| [q63gl@4.201.050][ota-82] | 同名 | [受限](#已启动的受限组合) |

## REDMI Watch 5

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [o65@3.100.038][ota-23] | 同名 | 通过 |
| [o65@3.100.096][ota-24] | 同名 | 通过 |
| [o65@3.100.102][ota-25] | 同名 | 通过 |
| [o65@3.100.105][ota-26] | 同名 | 通过 |
| [o65m@3.110.029][ota-27] | 同名 | 通过 |
| [o65m@3.110.075][ota-28] | 同名 | 通过 |
| [o65m@3.110.078][ota-29] | 同名 | 通过 |
| [o65w@2.2.111][ota-76] | 同名 | [受限](#已启动的受限组合) |

## REDMI Watch 6

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [p65@3.1.209][ota-48] | 同名 | 通过 |
| [p65@3.1.221][ota-49] | 同名 | 通过 |
| [p65@3.1.225][ota-50] | 同名 | 通过 |
| [p65@3.100.023][ota-51] | 同名 | 通过 |
| [p65@3.100.031][ota-52] | 同名 | 通过 |
| [p65@3.100.039][ota-53] | 同名 | 通过 |
| [p65@3.100.043][ota-54] | 同名 | 通过 |
| [p65gl@3.200.085][ota-55] | 同名 | 通过 |
| [p65gl@3.200.087][ota-56] | 同名 | 通过 |
| [p65gln@3.200.085][ota-55] | 共包 | 通过 |
| [p65gln@3.200.087][ota-56] | 同名 | 通过 |

## REDMI Watch 7

| 预设与固件 | 固件来源 | 快应用 |
| --- | --- | --- |
| [q65@4.100.121][ota-83] | 同名 | 通过 |
| [q65@4.100.133][ota-84] | 同名 | 通过 |
| [q65gl@4.100.121][ota-83] | 共包 | 通过 |
| [q65gl@4.100.133][ota-84] | 共包 | 通过 |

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
