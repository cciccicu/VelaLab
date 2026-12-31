# 模拟传感器和供电

在运行中的实例上执行 `velalab device <实例名> hardware`，查看这台设备可以改变的输入、当前值和采样次数。写入后，QEMU 把新值保持到下次设置或实例重启。固件负责开关传感器、选择量程和采样率、转换坐标、滤波，再把读数发给应用。无需在被调试的应用里加代码。

音频另见[编解码器和麦克风](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#数字音频)以及[REDMI 原厂媒体服务与扬声器](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#原厂媒体服务与扬声器)。采样输入与捕获目前只有 QEMU 侧入口。

## 快速示例

以下以小米 Watch S5 46mm 的实例 `s5` 为例。[Motion Lab](../emulator/examples/xring_motion_app/) 通过 `@system.sensor` 订阅加速度。先构建、安装并启动示例，或打开已有传感器页面。

```powershell
velalab device s5 hardware
velalab device s5 hardware acceleration 500 -725 810
velalab device s5 hardware
velalab device s5 widget-tree
velalab device s5 hardware acceleration 0 0 1000
```

设置成功说明模拟硬件接受了输入。再读 `hardware` 可以检查输入和采样次数。某些传感器需要应用先订阅，计数才会增加。等一批新数据到达后，用控件树或截图核对应用是否收到它。

## 机型

使用[项目固定的 QEMU](../scripts/qemu-source.sh)。新版本在创建实例时从完整 OTA 提取定位和音频所需的程序。若旧实例缺少 `bes-gnss.bin`，请用相同型号和固件创建新实例。受影响机型见[构建说明](BUILD.md#程序与数据目录)。

| 机型 | 可以设置的输入 |
|---|---|
| BES 设备 | 电量 `battery-level`、外接电源 `power` |
| 小米手环 9、9 NFC、9 Pro（含国际版）、10、10 NFC、10 Pro、11、11 NFC | 在电源与电量之外，支持 `acceleration` 和 `gyroscope`，见[手环实测](#手环运动传感器) |
| 小米 Watch S3 `n62`、`n62w`、`n62lte`、`n62car`、`n62cg` | 加速度、角速度、磁场、单通道环境光、气压温度和[定位信号](#watch-s3s4-定位)。见[S3 与 S4 实测](#watch-s3-与-s4-的传感器) |
| 小米 Watch S4 `o62`、`o62gl`、`o62lte`、Sport `n62s`、41mm `o63` | 与 S3 相同，41mm 的光照为双通道 |
| 小米 Watch S5 46mm `p62` / `p62lte` | 除电源与电量外，支持加速度、角速度、磁场、双通道光照和气压温度 |
| 小米 Watch S5 41mm `q63` | 加速度、角速度、磁场、双通道光照、气压温度和定位（新建实例）。见 [41mm 实测](#watch-s5-41mm) |
| 小米 Watch S4 15 周年版 `o62m` | 加速度、角速度、磁场、双通道光照、气压温度、定位信号、芯片温度、电池电压与负载、外接电源 |
| 手环 10 Pro `p67` | 另支持[定位信号](#小米手环-10-pro) |
| 手环 9 Pro `n67`、`n67gl` | 另支持双通道光照 |
| REDMI Watch 5 `o65`、Watch 6 `p65`、`p65gl` | 加速度、角速度、磁场、光照和[定位](#bes-定位)。见[各层实测](#redmi-watch-与手环-9-pro) |
| REDMI Watch 5 eSIM `o65m` | 玄戒机型，支持加速度、角速度、磁场、双通道光照、定位信号、芯片温度、电池电压与负载、外接电源，无气压计 |

上表描述硬件模型提供的输入。机型缺少某种输入或参数越界时，命令直接报错。当前未提供心率、血氧、计步数等直接赋值功能。

## 参数

以下是 `velalab device <实例名> hardware` 后的子命令。所有参数按整数传入，三轴按传感器芯片自身的 X、Y、Z 排序。

| 子命令示例 | 含义 |
|---|---|
| `acceleration 0 0 1000` | 每轴 ±16000 mg。1000 mg 等于 1 g |
| `gyroscope 0 -45000 12500` | 每轴 ±2000000 毫度/秒 |
| `magnetic 0 30000 -36000` | 每轴 ±4912000 nT。超出传感器合量范围时芯片可报告溢出 |
| `motion 0 0 1000 0 0 0 0 30000 -36000` | 在一次操作中按前三行的顺序更新九轴。任一参数无效时九轴都不改 |
| `barometer 99500 2520` | 气压 30000–110000 Pa，温度 -4000–8500，单位为百分之一摄氏度。示例对应 995 hPa 和 25.20 °C |
| `light 7500 500` | 两个 ADC 输入，各 0–65535。单通道芯片只用第一项。固件把原始计数换算为照度 |
| `power on`、`power off` | 接入、拔出供电。是否充电由固件和充电控制器决定 |
| `battery-level 35` | BES 电量输入 0–100。模型更新电量计或相应引脚电压，系统显示值还受固件算法、缓存和采样周期影响 |
| `battery 4050 8` | 玄戒电池端电压 3200–4450 mV、负载 0–600 mA |
| `temperature 258` | 玄戒片上温度监测 ADC 原始码 0–1023。与气压计温度相互独立 |
| `gnss 12345670 -141234560 567 200 600` | WGS84 纬度、经度（微度），高度（分米），速度（厘米/秒），航向（十分之一度）。经纬度范围分别为 ±90°、±180°，高度 -10000–100000 分米，速度 0–10000 厘米/秒，航向 0–3599 |
| `gnss-off` | 模拟定位信号丢失。宿主不读取电脑的位置 |

## Rust 与模拟器 MCP

```rust
use velalab_emulator::{HardwareInput, hardware::HardwareValue};

let session = device.session()?;
session.set_hardware(HardwareInput::Acceleration([500, -725, 810])).await?;
for reading in session.hardware().await? {
    if let HardwareValue::Acceleration([x, y, z]) = reading.value {
        println!("加速度 [{x}, {y}, {z}] mg");
    }
}
```

连续设置和读取传感器时复用同一个 `Session`。实例停机或重启后，旧会话的操作会报错。要操作新启动的实例，请重新调用 `device.session()?`。

CLI 子命令使用短横线，如 `battery-level`。MCP 的 `type` 使用下划线，如 `battery_level`。

用 `device.model().hardware()` 查看可写项，停机时也可查。运行时 `session.hardware().await?` 返回每项的 `input`、当前 `value` 和 `samples`。Rust 用 [InputSpec](../emulator/src/hardware.rs) 表示写入格式，`HardwareValue` 表示读写值。写入 GNSS 使用 `HardwareInput::Gnss(Some(fix))` 或 `HardwareInput::Gnss(None)`，读回的 `HardwareValue::Gnss` 只提供布尔值 `signal`。

BES 和玄戒均用 `imu_samples` 记录加速度采样次数，用 `gyro_samples` 记录陀螺仪采样次数。两路各自更新，`samples` 只表示芯片采样。需要芯片级数据时用 `session.raw_hardware().await?`。[RawHardware](../emulator/src/sensors.rs) 区分 BES 与玄戒。两种平台的 `gnss` 都返回信号状态和采样计数，BES 未接入接收器时为 `None`。BES 的 `readings` 单独记录运动和环境传感器，`magnetic_nt`、`light_adc`、`baro_pa` 为空分别表示未接入磁场、光照或气压，相关计数也为空。`imu_fifo_bytes` 和 `mag_consumed` 分别记录固件从运动传感器 FIFO 读取的字节数和取走的磁场样本数。

模拟器 MCP 使用 `device_hardware`。查询时传 `{"instance":"s5","action":"get"}`。返回的 `hardware` 数组中，每一项都给出可写格式。例如加速度和气压计的读数如下。

```json
[
  {"type":"acceleration","input":{"kind":"integer","min":-16000,"max":16000,"unit":"mg","count":3},"value":[500,-725,810],"samples":25},
  {"type":"barometer","input":{"kind":"object","nullable":false,"fields":[
    {"name":"pa","min":30000,"max":110000,"unit":"Pa","count":1},
    {"name":"centi_c","min":-4000,"max":8500,"unit":"0.01 °C","count":1}
  ]},"value":{"pa":99500,"centi_c":2520},"samples":12}
]
```

`kind` 为 `boolean` 时写入 `true` 或 `false`。整数的上下限都包含在内，`count` 为 1 时写单个整数，大于 1 时写固定长度的数组。对象按 `fields` 中的名字提供全部字段，`nullable` 为真时也可给整个值传 `null`。例如 GNSS 读回 `{"signal":true}`，要撤去信号须显式写入 `{"type":"gnss","value":null}`。

设置时提交下列任一对象。参数 `type` 与 CLI 子命令同名。

```json
{"instance":"s5","action":"set","type":"acceleration","value":[500,-725,810]}
```

```json
{"instance":"s5","action":"set","type":"motion","value":{"mg":[0,0,1000],"mdps":[0,0,0],"nt":[0,30000,-36000]}}
```

```json
{"instance":"s5","action":"set","type":"barometer","value":{"pa":99500,"centi_c":2520}}
```

## 手环运动传感器

以下 9 个手环预设均在 Windows 上用原厂固件验证了惯性传感器。启动时，固件经 SPI0（`0x40007000`）识别芯片、写入 8192 字节配置，再通过 GPIO 中断和 FIFO 读取样本。模拟器保留各机型的安装方向、量程和计算方式。表中的 GPIO 顺序为片选和中断，BMI220 使用与 BMI270 共通的运动和 FIFO 寄存器，芯片识别码分别为 `0x26` 和 `0x24`。

同一份 [Motion Lab](../emulator/examples/xring_motion_app/) 通过系统 API 订阅加速度。向芯片输入 `[500, -725, 810]` mg 后，应用读数如下。点击机型可查看原始截图。

| 实例与固件 | 模拟芯片 | GPIO | 应用 X、Y、Z（m/s²） |
|---|---|---|---|
| [手环 9](screens/n66-motion.png) `n66@3.1.32` | BMI270 | 53、71 | 4.90、7.11、-7.94 |
| [手环 9 NFC](screens/n66nfc-motion.png) `n66nfc@3.1.35` | BMI270 | 53、71 | 4.90、7.11、-7.94 |
| [手环 9 Pro](screens/n67-motion.png) `n67@3.1.190` | BMI220 | 13、10 | 4.90、7.11、-7.94 |
| 手环 9 Pro 国际版 `n67gl@2.1.59` | BMI220 | 13、10 | [快应用启动受限](DEVICE-STABILITY.md)，固件已读取 FIFO |
| [手环 10](screens/o66-motion.png) `o66@3.1.33` | BMI270 | 53、71 | 7.11、-4.90、-7.94 |
| [手环 10 NFC](screens/o66nfc-motion.png) `o66nfc@3.1.33` | BMI270 | 53、71 | 7.11、-4.90、-7.94 |
| [手环 10 Pro](screens/p67-motion.png) `p67@3.101.043` | BMI220 | 13、29 | -4.00、-7.00、-7.00 |
| [手环 11](screens/q66-motion.png) `q66@4.100.179` | BMI220 | 53、71 | 4.00、7.00、-7.00 |
| [手环 11 NFC](screens/q66nfc-motion.png) `q66nfc@4.100.211` | BMI220 | 53、71 | 4.00、7.00、-7.00 |

改为 `[0, 1000, 0]` mg 后，手环 9 Pro 返回 `[0, -9.81, 0]`，手环 10 返回 `[-9.81, 0, 0]`，手环 11 返回 `[0, -9, 0]`。不同固件对坐标和小数精度的处理不同。手环 10 与手环 10 NFC 测试实例都使用本地 `o66cn` 的 3.1.33 全量包，按各自预设创建。手环 9 Pro 记录了缺少出厂校准参数，随后正常启用传感器并返回数据。本轮应用验证针对加速度，角速度仅验证硬件输入。

## Watch S3 运动传感器与电量

Watch S3 通过传感器核的 SPI 访问 BMI270。模拟器连接了 DMA、片选和 GPIO 12 中断，固件按自己的采样周期取走 FIFO 数据。主界面出现时传感器核仍可能在初始化，本机冷启动后曾等到约一分钟才出现首批读数。

- 国行 `n62@4.8.0` 用 [Motion Lab](../emulator/examples/xring_motion_app/) 订阅加速度。输入 `[0, 1000, 0]` mg，应用返回 `[-9.81, 0, 0]` m/s²。改为 `[500, -725, 810]` mg，应用随即变为 [7.11、−4.90、−7.94](screens/n62-motion.png) m/s²。MCP 写入的角速度可读回，应用未订阅陀螺仪。
- 国际版 `n62w@2.6.0` 没有快应用服务。模拟器 MCP 读到 `imu_fifo_bytes` 从 341 增至 425，说明固件在取样。启动时设置 33% 电量，[控制中心显示 33%](screens/n62w-battery.png)。此前仅接通电量计时，系统界面显示 0%。

## Windows 原厂固件实测 · 2026-12-28

在独立实例上安装同一份 [Motion Lab](../emulator/examples/xring_motion_app/) 和 [Pressure Lab](../emulator/examples/xring_relay_app/) 快应用。画面和控件树由模拟器读取。

| | Watch S5 46mm `p62@4.103.055` | Watch S4 15 周年版 `o62m@3.1.115` |
|---|---|---|
| 输入 `[500, -725, 810]` mg | ![S5 加速度](screens/p62-motion.png) | ![S4 加速度](screens/o62m-motion.png) |
| 输入 99500 Pa 或 94100 Pa | ![S5 气压](screens/p62-pressure.png) | ![S4 气压](screens/o62m-pressure.png) |

- 两台设备在 `[0, 1000, 0]` mg 时都返回 `[-9.81, 0, 0]` m/s²，换成上表的输入后都返回 `[7.11, -4.90, -7.94]` m/s²。S5 的 BMI270 补齐 FIFO 配置帧后，应用才从全零变为实际读数。
- S5 从 99500 改为 94100 Pa，应用先返回 968.00，之后稳定在 941.00 hPa。S4 在 94100 Pa 下返回 941.00 hPa。
- 两台设备订阅指南针时，陀螺仪和磁场采样次数增加，改变角速度和磁场后回调数值发生变化。未校验航向精度。
- S5 通过 [Light Lab](../emulator/examples/light_app/) 验证自动亮度。光感事件由 11.87 变为 130.81 lux，快应用读取的屏幕亮度从 10 升到 86。该版固件将单条 16 字节光感事件按 32 字节计算条数，得到零条，`subscribeLight` 未收到回调。
- S4 通过 [Fix Lab](../emulator/examples/xring_gnss_app/) 验证了单次定位和连续订阅。撤去信号后回调停止，恢复信号后继续。固件会融合气压计算海拔，并忽略速度为 0 的位置。
- 模拟器 MCP 分别给两台设备写入加速度和气压温度，再读取当前输入。提交含越界磁场的九轴输入时，两台都报错并保留原值。
- 手环 9 Pro `n67@3.1.190` 输入电量 35 后接通供电，出现[绿色充电提示](screens/n67-charging.png)，当时系统仍显示 88%。
- Watch S3 国际版的 CW2215 电量计在输入 80% 和 33% 时，固件分别从寄存器 `0x04` 读到 `0x50` 和 `0x21`。当时未观察到充电提示。后续 Linux 联调已看到充电图标和百分比，见[插拔供电](#插拔供电)。

## Watch S5 41mm

以下 Linux 固件记录来自[调试增强分支](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/DELIVERY.md)。补丁编号、Python 实验和截图对应当时的实测版本，当前使用方式见本页的 CLI 与 Rust 示例。

Linux x64，原厂 `q63@4.101.020`，配套 [QEMU 补丁](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md)。冷启动进入「新简雅月相」，控件树 66 个节点。以下为同一实例中分别启动各个快应用的结果。用本页开头的命令替换实例名即可复测。原来的固定版 QEMU 尚无本机型的传感器属性。

| 模拟输入 | 固件读取 | 应用或系统结果 |
|---|---|---|
| `acceleration 500 -725 810`，再设 `0 1000 0` | BTH SPI1，GPIO 85 片选、80 中断。ICM-42607-P 身份寄存器 `0x75` 返回 `0x60`，固件按水位读取 `0x3f` FIFO，在快应用订阅时也会直接读 `0x0b` | [Motion Lab](../emulator/examples/xring_motion_app/) 从 `[4, -7, 7]` 变到 `[0, 9, 0]` m/s²，当前固件回调只见整数精度 |
| `barometer 99500 2520`，再设 `94100 2420` | BTH I²C1 地址 `0x77`，SPL16 驱动读取与 DPS310 共用的校准、温度和气压寄存器 | [Pressure Lab](../emulator/examples/xring_relay_app/) 从 995.00 变到 941.00 hPa。未单独确认应用温度 |
| `light 400 20`，再设 `7500 500` | AP I²C0 地址 `0x2b`，HX322x FIFO 的通道 1 和 2 均有读取 | [Light Lab](../emulator/examples/light_app/) 在自动模式下读到亮度从 68 升到 335。照度订阅仍显示 Waiting，未确认 lux 回调 |
| 固定重力，Z 轴角速度由 0 改为 90000、−90000 mdps，磁场依次设为 `[0,30000,-36000]`、`[35000,0,-36000]`、`[-35000,0,-36000]` nT | BTH I²C1 地址 `0x0e` 识别 AK09919C。指南针订阅期间 `gyro_samples` 从 1577 增至 1687，`mag_consumed` 从 1482 增至 1584 | 用 `@system.sensor.subscribeCompass` 观察到 direction 变化，回调计数从 1132 到 1233。未校验航向精度 |

Python 的 `session.hardware.set_motion(mg=..., mdps=..., nt=...)` 一次提交九轴。把其中一个磁场分量设为 −5000000 nT，返回 `invalid_argument`，回读三组轴值均保持原值。芯片量程、驱动转换和应用层精度分开处理。

定位需要本次建机流程和补丁 0042。使用同一版全量 OTA，新建实例时从 eMMC 的 `/vendor/gps/gnss_CM4.bin` 给接收器装入 1,574,371 字节的程序，逐字节核对一致。从该程序中提取唯一的版本并写入出厂区。启动后固件读到的 `persist.gnss_firmware` 为 `AG3335M_V3.1.0.AG3335_c17sp_dev5_1_20260702191819`。固件自行与配置比较。旧实例没有这条出厂记录，实测会尝试串口下载，当前外设尚不支持该更新流程。启动不会修改已有实例的出厂属性。硬件列表中的 `gnss` 只说明板级接线和可输入的值。

首次配对后停机、重启，使用 Python 的 `session.hardware.set_gnss`，连续订阅 [Fix Lab](../emulator/examples/xring_gnss_app/)。BTH 通过 UART2 和 DMA 收取数据。应用先显示 31.23040、121.47370、15.0 m、2.3 m/s，撤去信号后七次检查一直停在第 3 个样本，恢复后收到 −33.86882、151.20930、11.0 m、6.8 m/s。订阅结束时接收器计数 7，协议错误数 0，电源关闭。

## Watch S3 与 S4 的传感器

固件记录对应 [QEMU 0001–0013](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md)。运行时可用 `device.model().hardware()` 查询预设，再用 `session.hardware().await` 对照读数和计数。

S3 和 S4 都用 SENS SPI0 上的 BMI270。磁场由 AK09919C 提供，S3 和 S4 Sport 接在 SENS I²C4，其他 S4 接在 I²C1。实测用 [Motion Lab](../emulator/examples/xring_motion_app/) 观察 `[500, -725, 810]` mg 在应用内的三个分量，单位为 m/s²。另一个测试通过 `@system.sensor.subscribeCompass` 订阅指南针，同时改变磁场和 Z 轴角速度。下表的方向为原始 `direction` 值，未校验航向精度。表中“读取”指固件从磁力计取走过数据，应用订阅期间未必持续读取。

**S4 Sport 首次启动**。在 `n62s@3.111.032` 空白实例，原 Linux TCG 每条指令计 16 ns，虚拟时间约 12 秒时，SENS→AP 环的 8 个缓冲区全部是约 100 Hz 的磁场样本，AP→SENS 也积压了 8 条订阅、撤销与控制消息。任务 `sensor_middle_service` 等待发送，`rptun` 和 `miwear` 均等待前者持有的互斥锁。约 34 秒触发 NMI。禁用气压计仍可复现。该机型现在在 Linux 每条指令计 8 ns，给三个核每个设备秒合计约 1.25 亿条指令。保持全部硬件和原厂请求的采样频率，首次绑定及冷启动重连均通过。宿主耗时会增加。没有改设备时钟、宿主计时、Windows 调度或其他机型的指令预算。

| 机型与固件 | 加速度 | 磁力计与应用 |
|---|---|---|
| S3 `n62@4.8.0` | 7.11、−4.90、−7.94 | 读取 120 组，指南针等待读数 |
| S3 eSIM `n62lte@4.7.0` | 7.11、−4.90、−7.94 | 读取 119 组，指南针等待读数 |
| S3 国际版 `n62w@2.6.0` | FIFO 取走 7175 字节，无快应用服务 | 读取 122 组 |
| S3 SU7 `n62car@5.3.0` | 7.11、−4.90、−7.94 | 读取 120 组，指南针等待读数 |
| S3 SU7 限定版 `n62cg@5.4.0` | 7.11、−4.90、−7.94。先设置输入再启动应用，设备时间约 26 秒时出现首批读数 | 读取 121 组，指南针等待读数 |
| S4 Sport `n62s@3.111.032` | 7.11、−4.90、−7.94 | 读取超过 340 组，指南针等待读数 |
| S4 `o62@3.201.79` | 7.11、−4.90、−7.94 | 指南针方向 2.83 → 1.60 → 1.55 |
| S4 国际版 `o62gl@5.4.2` | 7.11、−4.90、−7.94 | 读取 120 组，指南针等待读数 |
| S4 eSIM `o62lte@3.202.79` | 7.11、−4.90、−7.94 | 指南针方向 2.48 → 1.33 → 1.29 |
| S4 41mm `o63@3.100.032` | 4.90、7.11、−7.94 | 指南针方向 −3.09 → 2.32 → 2.01 |

`gyro_samples` 只表示芯片采样。`o62lte` 指南针三次回调时该计数为 73、158、255，`mag_consumed` 为 217、300、395。直接在快应用中调用 `subscribeGyroscope` 时，`n62lte`、`o62`、`o63` 抛出 `TypeError: not a function`。可用 `session.read_log(errors_only=True)` 检查原始异常和 `entry.stack`。

### 气压与温度

- S3 在 SENS I²C1 的 `0x63` 使用 ICP-10125。`n62lte` 读取四个 OTP 校准字后，向芯片发送 `0x5059`，每次读取九字节。[Pressure Lab](../emulator/examples/xring_relay_app/) 收到 963.25、978.50 hPa。
- S4 在同一条总线的 `0x64` 使用 MSPC 系列。`o63` 读取 MSPC120 的 18 字节校准表后，先读温度，再分三次读取压力。先后输入 96325、97850 Pa，应用显示 963.25 和过渡值 970.88 hPa。
- `n62s` 使用 MSPC500 校准表。稳定在 1031.00 hPa 后改为 93750 Pa，八次采样后应用稳定到 937.50 hPa。
- 全新实例的 [SDK 压力往返测试](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/sdk/python/tests/test_live.py) 对 `n62lte`、`o62`、`o63` 均写入 96917 Pa、22.34 °C，通过 Interconnect 读回带请求编号的压力，核对应用界面 969.17 hPa。温度已验证硬件回读，未验证独立温度回调。
- 追加的短时测试将压力从 96000 调到 103100 Pa。最后一次观测，`n62cg`、`o62gl` 显示 1031.00 hPa，`n62`、`n62car`、`o62lte` 仍显示 960.00 hPa。需要连续核对采样数和页面，不能把最后一次显示的值直接归给最近的输入。

### 环境光

- `o63` 的 HX322W 使用 AP I²C1、地址 `0x2b`、芯片 ID `0x73`。输入 `[300,110]`、`[13000,200]`，固件的 `sensor_light` 消息中先后观察到 0.70 和 4382.21。支持该命令的固件可运行 `session.shell("uorb_listener -n 2 sensor_light")`，再从系统日志中查找对应任务。部分固件将报告写到日志，命令返回的字节串为空。把选项放到主题名前，以免进入持续监听。
- 其他九款的 LTR-308ALS 在 AP I²C1 的 `0x53` 提供一路环境光。第二个 ADC 值可回读，芯片没有独立红外输出。`o62` 驱动从寄存器 `0x0d` 收到小端的 425、17200、140。`n62lte` 收到 1000、15400。`o62` 的 Light Lab 在调用 `subscribeLight` 时抛出 `TypeError`，未取得 JS 照度回调。

## REDMI Watch 与手环 9 Pro

以下为 Linux 无界面环境下的全量 OTA 实测。需配套 [QEMU 补丁 1–30](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md)。BES 版 REDMI Watch 在独立的 SENS 核上跑原厂传感器固件。启动器对这些多核机型采用单线程 TCG，让各核在轮询邮箱时交替执行。Watch 6 国行版经四轮熄屏与唤醒后仍可取得 Guest Tools 回显和新的传感器数据。

### 运动输入与应用回调

BMI220 接在 SENS SPI1，Watch 5 用控制器片选和 IRQ 27，Watch 6 用 GPIO 21 片选和 IRQ 71。AK09919C 在 SENS I²C 地址 `0x0e`，Watch 5 用总线 3，Watch 6 用总线 1。三个固件都读到了芯片 ID。

用 [Motion Lab](../emulator/examples/xring_motion_app/) 订阅加速度，依次写入 `(330, -610, 745)` 与 `(-465, 775, 430)` mg。在控件树读取 x、y、z，保留固件的坐标变换。

| 机型与固件 | 第一组 m/s² | 第二组 m/s² | 单独订阅指南针的结果 |
|---|---|---|---|
| `o65@3.100.105` | -3.23、-5.98、-7.30 | 4.56、7.60、-4.22 | 等待中，陀螺仪和磁场采样均未启动 |
| `p65@3.100.043` | 3.23、-5.98、7.30 | -4.56、7.60、4.22 | direction 约 2.6616 → 0.8639 |
| `p65gl@3.200.085` | 3.23、-5.98、7.30 | -4.56、7.60、4.22 | direction 约 -2.9517 → 1.5772 |

指南针测量期间将重力设为 `(0, 0, 1000)` mg，Z 轴角速度由 90000 改为 -90000 mdps，磁场由 `(30000, 0, -40000)` 改为 `(0, 35000, -40000)` nT。Watch 6 两个固件的陀螺仪采样和磁场读取计数都增长。表中是应用收到的原始 direction，受固件融合与采样时刻影响。单独订阅陀螺仪的测试页在三台设备上均显示 Waiting。

### W1150 光感

Watch 5 用 I²C2，Watch 6 和手环 9 Pro 用 I²C5，地址均为 `0x48`。用 `session.hardware.set_light(clear, ir)` 设置两路原始计数。Watch 6 的固件采用快速 FIFO 模式，只读取第一路。寄存器 `0x64` 提供计数，`0x66` 批量返回带增益码的采样字。

| 输入 | Watch 5 和手环 9 Pro 读取的四字节 | Watch 6 FIFO 单个采样字 |
|---|---|---|
| 200、20 | `00 c8 00 14` | `f0 c8` |
| 3400、70 | `0d 48 00 46` | `fd 48` |
| 16000、500 | `3e 80 01 f4` | `df a0` |
| 54000、1600 | `d2 f0 06 40` | `bd 2f` |

以上三款手表及 `n67@3.1.190`、`n67gl@2.1.59` 的光感计数均增长。通过终端运行 `uorb_listener -n 2 sensor_light`，系统日志报告 sensor_light0 收到两条消息。该命令未打印 lux 数值。Watch 6 和手环 9 Pro 国行版的 Light Lab 仍未收到环境光回调。国际版手环有[快应用启动限制](DEVICE-STABILITY.md)，只验证到固件层。


## BES 定位

[联调版 QEMU](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md) 从补丁 0036 起支持 REDMI Watch 5 `o65@3.100.105` 和 Watch 6 `p65@3.100.043`、`p65gl@3.200.085`。Watch 6 在创建实例时从 NAND 资源区提取 `vendor/gps/gnss_demo.bin`，在本机单独保存为 `bes-gnss.bin`。接收器使用它来回答版本查询。无需单独下载或填写版本号。

在 [Fix Lab](../emulator/examples/xring_gnss_app/) 等应用订阅位置后，分步执行下面的命令，每次观察设备状态后再操作。

```powershell
velalab device watch hardware gnss 31230400 121473700 150 230 840
velalab device watch hardware
velalab device watch hardware gnss-off
```

原厂固件实测采用人工分隔的三次输入，每次等到固件处理后再进行下一次。三台设备都在控件树中显示 31.23040、121.47370、15.0 m 和 2.3 m/s。撤去信号后接收器继续发送无效报文，计数暂停，页面保留最后一组读数。恢复信号并输入 `(-33868820, 151209300, 110, 680, 2816)` 后，均显示 -33.86882、151.20930 和 6.8 m/s。首批回调的高度仍为 15.0 m，后续应以应用结果为准。停止订阅后接收器断电。

`hardware()` 提供布尔信号和样本计数。底层原始结构 `RawHardware::Bes` 维持原有字段。仅写入坐标不会替固件开启定位或产生回调。

### 小米手环 10 Pro

`p67@3.101.043` 从[补丁 0066](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#手环-10-pro-的串口)起支持定位。**需要从全量 OTA 新建实例**。同一份 AP 有 CC0257B 和 AG3335M 两个驱动。原有实例缺少 `ro.factory.gnss.chip`，实测会报 `get gnss chip err` 和 `gnss process ops is null`。新建时按模拟板的接收器填入 `AG3335M`，不改现有实例，也不直接写固件的版本比较结果。

原厂资源卷标为 `rom 6a71ab02`，创建实例时按预设读取 `gps/ag3335m_firmware/gnss_demo.bin`，跨 NAND 页跳过备用区。与独立读取的 1,361,122 字节逐字节比对一致。固件完成开机查询后记录 `read chip version:AG3335M_V3.1.0.c17sp_6_20260511`、`gnss version same, dont hdl`。未模拟另一种芯片、接收器 CPU 或软件升级。

用仓库外安装的 Linux wheel 启动 Fix Lab 并订阅。输入上海测试点后应用显示 `31.23040`、`121.47370`、`15.0 m`、`2.3 m/s`。撤销信号，接收器继续输出无效报文，7 次页面检查均停在 `Sample 3`。再写入 `GnssFix(-33868820, 151209300, 110, 680, 2816)` 后，应用从第 4 个样本起显示 `-33.86882`、`151.20930`、`11.0 m`、`6.8 m/s`。按 Stop 后屏幕为 `Stopped`，原厂关闭电源，计数停在 7。记录到一次未实现的接收器命令，未回复成功。另用全新设备跑通[独立回归测试](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/sdk/python/API.md#全量-ota-定位回归)，验证输入、计数和应用结果。

### Watch S3、S4 定位

使用上方 [S3、S4 十个预设](#watch-s3-与-s4-的传感器)所列原厂固件，Linux x64 和 [QEMU 补丁 0001–0041](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md)。当前在创建实例并写入 eMMC 时直接定位 vendor 卷，取出 `gps/gnss_CM4.bin` 作为此实例的独立只读接收器镜像。启动时只挂载该镜像。SENS 控制 PMU 供电、SPI 读取和 IRQ 应答。部分版本还通过 `PAIR021` 查询程序标识。QEMU 不执行接收器程序，辅助定位和部分配置命令没有实现。九台快应用测试结束时单次启动中收到的未支持命令有 3 或 8 条，总线错误均为 0。

| 应用或系统 | 实测 |
| --- | --- |
| `n62`、`n62lte`、`n62car`、`n62cg`、`n62s`、`o62`、`o62gl`、`o62lte`、`o63` | SDK 设置首个定位点，Fix Lab 收到 31.23040、121.47370、2.3 m/s。撤去信号，连续七次读取应用样本序号和接收器有效点数均不变。恢复后应用收到 −33.86882、151.20930、6.8 m/s。停止订阅后接收器均断电 |
| `n62w@2.6.0` | 没有快应用服务。原厂 Workout → Outdoor running 准备页先在无信号时显示灰色 GO，输入第二个定位点后五格 GNSS 全绿、GO 变黄。运动服务记录 `_handle_read_uorb_data: gps data accuracy 5`，有效点 8 → 13。离开后接收器断电。未验证坐标值或运动轨迹 |

首次启动应用时，若固件询问定位权限，按原厂流程允许本地测试应用使用模拟位置。`o62lte` 在弹窗导致应用隐藏时会停止订阅，需要重新点 Start。自动化最好等待指定的坐标。某些版本在有效位置之前会先回调零值。`n62w` 已定位后直接撤去信号，经过约 19 秒设备时间准备页仍保留绿色状态。上表的无信号对照是退出后再进准备页测得。

**气压与海拔**　同次订阅中把第二点的海拔改成 11 m，九台应用均保持初始 15 m。另测 `n62` 和 `o63` 从 −20 m 改到 340 m，应用仍显示 −20 m。`n62` 总线可见两条 GGA 已分别给出 −20.0 和 340.0。保持首个定位点不变，在 `n62` 和 `o62lte` 依次设置 98600、96100、101300 Pa，均观察到应用海拔 244.2、459.0、17.1 m。测试海拔变化需要考虑固件使用的气压输入。

## Watch S3、S4 光学前端

[补丁 0043、0058 和 0059](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#光学传感器) 在十个 BEST1600 板型上接入了 SENS 实际访问的 SPI 器件。S3 的 SENS 含 `GH3020` 标识。其余机型按总线帧、寄存器和 IRQ 兼容性记录，未确定实物料号。驱动通过 SPILCD、GPIO21 片选及 GPIO14 上升沿访问。`n62@4.8.0` 的 SENS 在 `0x650d5a` 核对 `0xaa55` 和可写寄存器，在 `0x654208` 处理水位中断。

**使用边界**　Rust 客户端通过 [`session.optical()`](RUST.md#硬件调试) 查询光学前端状态并注入样本。试验使用 QEMU 提交光学输入。没有给算法、健康记录或佩戴状态直接赋值。

- `raw-samples` 用于带时隙和接收器标记的原始字。基于 `status.channels` 中的顺序和分频生成测试批次。首批达到水位后，固件往往会更换配置，下一批需要重新检查。`signal` 按给定频率循环 24 位 ADC 值，由芯片自动选择实际转换时刻及标签。使用这两种方式分别验证了离腕。
- `status.submitted × 4 = read_bytes + queued_bytes + discarded_bytes`。未能入队的转换字另计 `overruns`。清除中断和取走字节是两个动作。初版 0043 的大批量测试只验证了 SPI 读写，不能据其固定的高字节模式判断通道。下表是修正分频、时隙和水位后重测的结果。

### 佩戴判定

Linux x64，固件版本同[S3、S4 传感器表](#watch-s3-与-s4-的传感器)。所有表中的 `DeviceUsageStatus` 都出现 `ON_BODY → OFF_BODY → ON_BODY → OFF_BODY`，复位代次均为 0。启动时固件可能直接给出 `ON_BODY`。验证重新佩戴时，必须先观察到离腕。测量期间没有发送按键、触摸或唤醒。

| 板号 | 初始时隙 → 后续时隙 | 5 Hz 通道数 | FIFO 水位（字） | 手动按通道注入至离腕的实读字节 | 循环输入完整往返的实读字节 |
|---|---|---|---|---:|---:|
| `n62` | 5 → 4、5 | 1 → 2 | 3 → 6 | 540 | 2616，含负对照 |
| `n62lte` | 5 → 4、5 | 1 → 2 | 3 → 6 | 540 | 1656 |
| `n62car`、`n62cg` | 5 → 4、5 | 1 → 2 | 3 → 6 | 各 540 | 各 1680 |
| `n62w` | 5 → 4、5 | 1 → 2 | 3 → 6 | 564 | 1728 |
| `o62` | 5 → 4、5 | 3 → 4 | 15 → 20 | 1100 | 3400 |
| `o62gl` | 5 → 4、5 | 3 → 4 | 15 → 20 | 1180 | 3480 |
| `o62lte` | 5 → 4、5 | 3 → 4 | 15 → 20 | 1180 | 3400 |
| `n62s` | 6 → 5、6 | 4 → 5 | 12 → 15 | 1248 | 4116 |
| `o63` | 6 → 5、6 | 4 → 5 | 12 → 15 | 1308 | 4116 |

复测时以设备时间对齐采样和日志。等待操作仍按宿主时间计时。以下时长是观察窗口，每台完成判定所需时间不同。

1. 写 `signal` 为 `{"rate":1,"samples":[8388608]}`（零点 `0x800000`），保持静止。观察约 21 个设备秒，检查 `uv_topic_off_body_cb` 的 `new wrist wear status:OFF_BODY`。转换通常会自行关闭。
2. 改为 `{"rate":1,"samples":[10485760]}`（`0xa00000`）。按约 240 设备毫秒的间隔调用 `session.hardware.set_acceleration(x,y,z)`。本轮依次为 `(0,0,1000)`、`(-90,130,1340)`、`(-600,430,825)`、`(-730,610,140)`、`(-630,600,-520)`、`(-535,715,-573)`、`(-460,560,-480)`、`(420,750,-240)`、`(280,930,120)`、`(100,970,200)`、`(60,960,190)`，单位 mg。观察 14 个设备秒，确认重新开启采样和 `ON_BODY`。
3. 恢复零点和 `(0,0,1000)`，再次确认离腕，最后写 `{"clear":true}`。十台结束时 `queued_bytes`、`discarded_bytes` 和 `overruns` 均为零。在 `n62` 上另做了同样抬起动作但保持光学零点的对照，SENS 恢复采样，未判为佩戴。

### 心率和血氧

原厂应用使用独立测量流程。以下仅验证合成输入能否经过原厂驱动和算法到达界面。数值与人体无关，不能用于校准、医疗判断或健康评估。

- 输入为 100 Hz 源、1000 个计数循环，第 `i` 个计数为 `0xa00000 + round(62000 * sin(2π f i / 100))`。设置好佩戴输入后打开原厂心率应用。S3 `n62@4.8.0` 启用 3 个 25 Hz 接收器和 2 个 5 Hz 接收器，水位 34。`f = 1.2 Hz` 时显示 [72 次/分](screens/n62-heart-12.png)。换为 `1.5 Hz`，页面依次出现 73、80、85、88、90、[91 次/分](screens/n62-heart-15.png)。
- S4 `o62@3.201.79` 的心率测量启用 3 个 25 Hz 和 4 个 5 Hz 接收器，水位 38。输入 `1.2 Hz` 时界面从 65 上升到 72，随后多次显示 73 次/分。
- 在 S4 上保持同一波形，测量前固定加速度为 `(0,0,1000)`。血氧应用启用 9 个 25 Hz 和 4 个 5 Hz 接收器，水位 98。传感器日志分别报告红光和红外原始值，算法报告 `res=0,bo=91,conf=3`，应用显示[血氧 91%](screens/o62-spo2.png)。不能从这个结果推断可控目标血氧或真实光学响应。
- S3 的血氧应用打开 5 个 25 Hz 和 2 个 5 Hz 接收器，水位 54。以 `(0,0,1000)` mg 固定姿态，相同波形返回 `res_status:1, spo2:0`，页面提示测量失败。把振幅降到 8500 也未获得有效读数。保留这台设备的离腕判断和测量条件，改用 `(0,0,-1000)` mg，稳定后用原先的 62000 振幅再测。固件返回 `res_status:0, spo2:98, spo2_confidence:99`，界面显示[血氧 98%](screens/n62-spo2.png)。同一实例再以相同波形按 +1000、−1000 mg 依次复测，前者约 11.5 设备秒后失败，后者约 23.4 设备秒后再次显示 98%。失败回执中的 0 不能当作实测值。

## Watch S5 光学前端

[0060](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#watch-s5-传感器子系统) 让 BTH 使用同一个光学模型。下列测试使用上一节的 `signal`、运动序列和原厂算法。零点静止时，三款表都报告离腕。量测期间，S5 即使离腕也会继续请求原始值。输入停止后，原厂驱动可能记录 `GH3X2X try recovery`，等待样本。要表示静止离腕，应提供对应的低信号。

| 固件 | 观察到的 5 Hz 通道 | 本轮实读字节 | 设备侧的证据 |
|---|---|---:|---|
| `q63@4.101.020` | 时隙 4、5 各 4 个 | 9408 | `OFF_BODY → ON_BODY → OFF_BODY`。再次测量时虽然 FIFO 继续出数，但 30 设备秒内没有再观察到佩戴回调。 |
| `p62@4.103.055` | 时隙 6、7 各 4 个 | 9408 | 日志明确记录 `OFF_BODY → ON_BODY` 和 `ON_BODY → OFF_BODY` 两次变化。 |
| `p62lte@4.113.071` | 时隙 6、7 各 4 个 | 15360 | 在低信号下额外抬起一次，未观察到佩戴回调。再以高信号抬起，日志先报佩戴，恢复低信号后报离腕。 |

三台均未溢出。第一、二行结束时分别还排队 32、64 字节。eSIM 版切换配置时丢弃了 32 字节。以系统服务实际报告的佩戴结果为准。S3 和 S4 复测时，`n62w` 和 `o62lte` 也曾在原 14 秒窗口内缺少结果。分别将抬起后和放回后的观察窗口延长至 30、35 设备秒，两台均采集到完整往返。

- 原厂心率应用开启测量时，两款非 eSIM 机型的 FIFO 水位均切换至 96。使用上一节的正弦输入，`p62` 在 1.2 Hz 下显示 74、73 次/分，改成 1.5 Hz 后出现 83、85、87、86 次/分。`q63` 在 1.2 Hz 下显示 74、72 次/分。改变频率后日志出现 `daily_measure 88`，页面显示「未佩戴」，88 只在「刚刚」一栏。不能将历史数值当作当前测量成功。
- 全新 `p62lte` 首次打开心率应用显示「协议与政策」，仅验证到系统佩戴回调。该应用的功能授权与[开发初始化](DEVELOPMENT_SETUP.md)相互独立。
- 两款 46mm 机型还接入了 [BTH 的 AW86225 振动输出](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#watch-s5-46mm)。点击 Motion Lab 的状态区域两次，均观测到两次约 36 ms 的短振。

## 插拔供电

Linux x64，[联调补丁 0044–0047](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md)。先在启动后、原厂电量服务首次采样前用 Python 的 `session.hardware.set_battery_level(67)` 设置电量计，再等蓝牙校时完成。`set_power(True)` 插入一次，`set_power(False)` 拔出一次，两个阶段都留出至少 5 秒设备时间。用[虚拟伴侣](COMPANION_DEBUG.md)的系统服务查询 1 核对原厂返回值。2 表示未充电，1 表示充电。下表用上文同一批原厂版本，测试期间连接正常，未发生复位。

| 原厂固件 | 伴侣回报与界面 |
| --- | --- |
| `n62`、`n62lte`、`n62car`、`n62cg`、`n62s`、`o62`、`o62gl`、`o62lte` | 均为 67% 且状态 2 → 1 → 2。另一次 `n62` 和 `o62` 在启动后才改电量，充电页有闪电图标，仍显示 80% |
| `n62w@2.6.0` | 67% 实验的初次查询未及时收到回报，插入后两次为 67% / 1，充电页有闪电图标和 67%，拔出后两次为 67% / 2。独立插拔回归在 80% 收到完整 2 → 1 → 2 |
| `p62@4.103.055`、全新 `p62lte@4.113.071` | 67%，2 → 1 → 2。查询 78 的 charging 同步变化，两次边沿都收到主动事件 79 |
| `q63@4.101.020` | 69%，2 → 1 → 2，两次收到 79。查询 78 未收到对应回报 |
| `o63@3.100.032`，增加 0048 | 70%，2 → 1 → 2。另一次以 80% 启动时读到 84%。SENS 从地址 `0x68` 寄存器 `0x42` 读到 `0xe7`，在接入和移除供电时将充电使能寄存器 `0x16` 从 `0x0e` 改为 `0x0f` 再改回 `0x0e` |

电量输入是电量计读数，系统有自己的校准、平滑和刷新时机。请分别检查 `hardware.raw()`、原厂回报和需要核对的界面。不会按充电时间自动增加输入电量。`p62` 有一次并发启动 Guest Tools 超时，单独启动后通过。早期模型在 `n62car` 拔线时停在 USB 清理路径，补充控制器行为后同样的测试通过。

已连接并校时的 BES 测试实例可以执行下面的内部回归，初始要求未插电且输入在 10%–90%。它只轮询原厂回报，各改变一次电源输入，最后核对启动代次。实测 `n66@3.1.32`、`n62`、`n62w`、`p62`、`q63`。

```bash
VELALAB_TEST_DEVICE=watch cargo test -p velalab-emulator --lib phone_charge_edges -- --ignored --nocapture
```

### 玄戒充电器回归

0048 同时回归了两个原厂版本。使用 `session.hardware.set_battery(3890, 16)` 输入 3890 mV、16 mA 负载。插拔前、插入后、拔出后分别读取 `session.status().probe.xring` 和伴侣。电流是电量计模型按充电寄存器计算的净值，负数表示流入电池，不模拟电池化学过程。

| 版本 | 电量 / 充电状态 | 净电流 mA | 插拔后芯片读写次数 |
| --- | --- | --- | --- |
| 新建 `o62m@3.1.115`，DA9168 | 48%，2 → 1 → 2 | 16 → −64 → 16 | 204 / 37 |
| `o65m@3.110.078`，SY6103X | 47%，2 → 1 → 2 | 16 → −80 → 16 | 插入后至少 48 / 25，拔出后至少 53 / 26 |

两者 `vbus_edges` 均为 0 → 1 → 2，`charger_active` 均为关 → 开 → 关。

## 旋转表冠

按压和旋转是两个独立输入。每次可旋转 1 至 64 格，负号为向上。可用控件变化或屏幕帧判断是否实际滚动。

```powershell
velalab device watch crown 20
velalab device watch crown -20
```

Linux x64，原厂全量 OTA，安装 Python wheel 后使用既有 `button("down")`、`crown`、`inspect` 和截图，记录滚动前后可见元素。除已支持的 `p62` 外，下表需要[联调补丁](https://github.com/cciccicu/VelaLab/blob/77828daf2863753179ab0c7c147168bb1a81b2c1/handoff/qemu/README.md#表冠)。尚未证明每个页面都支持旋转。步数不能换算为固定行数。

| 机型 | 实测结果 |
| --- | --- |
| `o63@3.100.032` | 控制中心正转 20 格后出现“编辑”，反转 20 格后控件树版本回到起点。另一次逐格核对各 8 次总线读数为 +16、−16 |
| `q63@4.101.020` | 运动列表正转 28 格，从“户外跑步”起始页滚动到可见“健走、自由活动、徒步”。反转 28 格后“户外跑步”回到可见区域，未完全回顶。独立测试在 `sensor_ots0` 读到连续的 −16、−32、−48 |
| `p65@3.100.043`、`p65gl@3.200.085` | 控制中心正转 25 格后出现“编辑”或“Edit”，反转 25 格后两版均回到起始控件树版本 |
| `p62@4.103.055` | 20 格试验未见列表移动。单独启动后正转 42 格，运动列表出现“健走、自由活动”，反转 42 格回到起点。芯片方向各读出 42 次。早先并发带大量总线追踪时有一次启动 Guest Info 超时 |
| `n62s@3.111.032` | 正转 32 格控制中心从顶部滚动到底部，出现“编辑”，反转后回到起始控件树版本。PAT9126 两个方向各 32 次读取 |
| `o65@3.100.105` | 使用 `button("home")` 打开桌面，正转 48 格后底行显示手电筒、找手机、闹钟和指南针，反转后回到起始控件树版本。MOT5859 两个方向各收到 48 次位移 |
