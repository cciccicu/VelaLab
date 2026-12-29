# 模拟传感器和供电

在运行中的实例上执行 `velalab device <实例名> hardware`，查看这台设备可以改变的输入、当前值和采样次数。写入后，QEMU 把新值保持到下次设置或实例重启。固件负责开关传感器、选择量程和采样率、转换坐标、滤波，再把读数发给应用。无需在被调试的应用里加代码。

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

| 机型 | 可以设置的输入 |
|---|---|
| BES 设备 | 电量 `battery-level`、外接电源 `power` |
| 小米手环 9、9 NFC、9 Pro（含国际版）、10、10 NFC、10 Pro、11、11 NFC | 在电源与电量之外，支持 `acceleration` 和 `gyroscope`，见[手环实测](#手环运动传感器) |
| 小米 Watch S3 `n62`、S3 国际版 `n62w` | 支持电量、供电、加速度和角速度。国际版仅验证到固件读取运动数据，见 [Watch S3 实测](#watch-s3-运动传感器与电量) |
| 小米 Watch S5 46mm `p62` / `p62lte` | 除电源与电量外，支持加速度、角速度、磁场、双通道光照和气压温度 |
| 小米 Watch S4 15 周年版 `o62m` | 加速度、角速度、磁场、双通道光照、气压温度、定位信号、芯片温度、电池电压与负载、外接电源 |
| REDMI Watch 5 eSIM `o65m` | 同为玄戒机型，支持加速度、角速度、磁场、双通道光照、定位信号、芯片温度、电池电压与负载、外接电源，无气压计 |

上表描述硬件模型提供的输入。`q63` 为 41mm 版，当前只接入电量和供电。机型缺少某种输入或参数越界时，命令直接报错。当前未提供心率、血氧、计步数等直接赋值功能。

## 参数

以下是 `velalab device <实例名> hardware` 后的子命令。所有参数按整数传入，三轴按传感器芯片自身的 X、Y、Z 排序。

| 子命令示例 | 含义 |
|---|---|
| `acceleration 0 0 1000` | 每轴 ±16000 mg。1000 mg 等于 1 g |
| `gyroscope 0 -45000 12500` | 每轴 ±2000000 毫度/秒 |
| `magnetic 0 30000 -36000` | 每轴 ±4912000 nT。超出传感器合量范围时芯片可报告溢出 |
| `motion 0 0 1000 0 0 0 0 30000 -36000` | 在一次操作中按前三行的顺序更新九轴。任一参数无效时九轴都不改 |
| `barometer 99500 2520` | 气压 30000–110000 Pa，温度 -4000–8500，单位为百分之一摄氏度。示例对应 995 hPa 和 25.20 °C |
| `light 7500 500` | 光感芯片两个 ADC 通道，各 0–65535。固件把原始计数换算为照度 |
| `power on`、`power off` | 接入、拔出供电。是否充电由固件和充电控制器决定 |
| `battery-level 35` | BES 电量输入 0–100。模型更新电量计或相应引脚电压，系统显示值还受固件算法、缓存和采样周期影响 |
| `battery 4050 8` | 玄戒电池端电压 3200–4450 mV、负载 0–600 mA |
| `temperature 258` | 玄戒片上温度监测 ADC 原始码 0–1023。与气压计温度相互独立 |
| `gnss 12345670 -141234560 567 200 600` | 玄戒 WGS84 纬度、经度（微度），高度（分米），速度（厘米/秒），航向（十分之一度）。经纬度范围分别为 ±90°、±180°，高度 -10000–100000 分米，速度 0–10000 厘米/秒，航向 0–3599 |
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

总 IMU 采样次数包含陀螺仪活动，所以加速度的 `samples` 为空。需要芯片级数据时用 `session.raw_hardware().await?`。[RawHardware](../emulator/src/sensors.rs) 区分 BES 与玄戒。BES 的 `readings` 为空时仅接入电量和电源，`magnetic_nt`、`light_adc`、`baro_pa` 为空分别表示未接入磁场、光照或气压，相关计数也为空。`imu_fifo_bytes` 和 `mag_consumed` 分别记录固件从运动传感器 FIFO 读取的字节数和取走的磁场样本数。

模拟器 MCP 使用 `device_hardware`。查询时传 `{"instance":"s5","action":"get"}`。返回的 `hardware` 数组中，每一项都给出可写格式。例如加速度和气压计的读数如下。

```json
[
  {"type":"acceleration","input":{"kind":"integer","min":-16000,"max":16000,"unit":"mg","count":3},"value":[500,-725,810],"samples":null},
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
- Watch S3 国际版的 CW2215 电量计在输入 80% 和 33% 时，固件分别从寄存器 `0x04` 读到 `0x50` 和 `0x21`。供电开关可写入，未观察到充电提示。
