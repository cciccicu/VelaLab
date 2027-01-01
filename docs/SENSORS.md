# 模拟传感器、供电和音频

在运行中的实例上执行 `velalab device <实例名> hardware`，查看这台设备可以改变的输入、当前值和采样次数。写入后，QEMU 把新值保持到下次设置或实例重启。固件负责开关传感器、选择量程和采样率、转换坐标、滤波，再把读数发给应用。无需在被调试的应用里加代码。

[支持的机型](#机型) · [传感器参数](#参数) · [麦克风和音频输出](#麦克风和音频输出) · [Rust 与 MCP](#rust-与模拟器-mcp)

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

使用[项目固定的 QEMU](../third_party/qemu/source.sh)。新版本在创建实例时从完整 OTA 提取定位和音频所需的程序。若旧实例缺少 `bes-gnss.bin`，请用相同型号和固件创建新实例。受影响机型见[构建说明](BUILD.md#程序与数据目录)。

| 机型 | 可以设置的输入 |
|---|---|
| BES 设备 | 电量 `battery-level`、外接电源 `power` |
| 小米手环 9、9 NFC、9 Pro（含国际版）、10、10 NFC、10 Pro、11、11 NFC | 在电源与电量之外，支持 `acceleration` 和 `gyroscope` |
| 小米 Watch S3 `n62`、`n62w`、`n62lte`、`n62car`、`n62cg` | 加速度、角速度、磁场、单通道环境光、气压温度和定位信号 |
| 小米 Watch S4 `o62`、`o62gl`、`o62lte`、Sport `n62s`、41mm `o63` | 与 S3 相同，41mm 的光照为双通道 |
| 小米 Watch S5 46mm `p62` / `p62lte` | 除电源与电量外，支持加速度、角速度、磁场、双通道光照和气压温度 |
| 小米 Watch S5 41mm `q63` | 加速度、角速度、磁场、双通道光照、气压温度和定位（新建实例） |
| 小米 Watch S4 15 周年版 `o62m` | 加速度、角速度、磁场、双通道光照、气压温度、定位信号、芯片温度、电池电压与负载、外接电源 |
| 手环 10 Pro `p67` | 另支持定位信号 |
| 手环 9 Pro `n67`、`n67gl` | 另支持双通道光照 |
| REDMI Watch 5 `o65`、Watch 6 `p65`、`p65gl` | 加速度、角速度、磁场、光照和定位 |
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

## 麦克风和音频输出

在 [VelaLab Emulator UI](DESKTOP.md#调试工具) 中打开「硬件模拟 → 音频」，可以用 WAV 文件模拟麦克风，也可以把设备播放的声音另存为 WAV。用命令行时，先把 `watch` 换成运行中的实例标识，执行 `velalab device watch audio status` 确认机型支持录放音，并查看可用的输出端口。

**测试录音**　准备一段整数 PCM 格式的 WAV，执行 `velalab device watch audio feed voice.wav`，再在应用里开始录音。重新查看 `audio status`，麦克风的「已读取」帧数增加才说明设备读到了输入。若提示格式不匹配，设备收到的是静音。用 `velalab device watch audio clear` 清空队列，换用采样率、声道数和位深都与录音格式一致的文件。

**检查播放效果**　在应用播放声音前开始捕获，播放结束后停止并导出。以下命令使用内置输出。如果声音走独立扬声器，且状态里列出了 `speaker-i2s`，请把三条命令中的 `internal-dac` 都换成 `speaker-i2s`。

```sh
velalab device watch audio capture internal-dac on
# 在设备上播放一段声音，等播放结束后再执行下面两条命令
velalab device watch audio capture internal-dac off
velalab device watch audio export internal-dac playback.wav
```

重新开始捕获会替换该端口上次的记录。导出时请指定新文件名。原始 PCM 参数见[命令行参考](CLI.md#外设和音频)，自动化操作见 [MCP 的 device_audio](EMULATOR-MCP.md#音频)。

硬件实现见 QEMU 的[编解码器和麦克风](https://github.com/cciccicu/qemu-miwear/commit/e7449752742a5e40c7dafab6d671776f91d98285)和 [REDMI 原厂媒体服务与扬声器](https://github.com/cciccicu/qemu-miwear/commit/06530d78b7af3e40f111245e6912dc37fafcaec2)。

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

## 在应用里核对读数

先用 `session.hardware()` 核对模拟的外设，再让应用订阅对应传感器并查看回调。外设收到了输入，应用何时获得新值还取决于原厂服务的采样周期、订阅状态和算法。

- 运动与光照可以用 [Motion Lab](../emulator/examples/xring_motion_app/) 和 [Light Lab](../emulator/examples/light_app/) 查看。输入加速度后，计步结果由固件计算。
- [Pressure Lab](../emulator/examples/xring_relay_app/) 通过 Interconnect 回传气压。注意应用显示的 hPa 与输入的 Pa 相差 100 倍。
- [Fix Lab](../emulator/examples/xring_gnss_app/) 可以检查定位和撤销信号。部分机型需要从完整 OTA 制备定位固件。
- 光学输入模拟传感器采样。佩戴状态、心率和血氧由原厂算法判定，静止或缺少有效采样时可能没有结果。
