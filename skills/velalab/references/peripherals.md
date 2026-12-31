# 硬件、设置、伴侣与终端

下面各组是按任务挑选的独立示例。不要把无关写操作串成固定初始化。读本机实际能力后再设置，保留用户指定的设备状态。

## 传感器、供电和时间

```jsonl
{"name":"device_hardware","arguments":{"instance":"lab9","action":"get"}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"set","type":"acceleration","value":[0,0,1000]}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"peripherals"}}
{"name":"device_set_time","arguments":{"instance":"lab9","time":"2026-12-31 23:59:50","hour_cycle":24}}
```

- `get` 查看 `hardware[].type/input/value/samples`。`input` 定义单位、范围、数量及复合字段。示例向量单位 mg。`accepted:true` → 读回输入 → 采样发生 → 应用显示变化是四个阶段。自行编排多个采样点即可测试运动情形。
- 仅在设备提供 `battery_level` 时写百分比。另一类模型按 `battery` 的电压和负载字段写，外接供电看 `power`。系统电量还会受固件估算与历史影响。
- `gnss` 传入规定的坐标、速度、高度与方向字段。`value:null` 撤去信号，读回只表示是否有信号。确认具体位置看应用回调。
- `display/haptic/optical` 查面板、振动、光学通道。`optical_signal` 输入采样频率和 ADC 序列。`optical_enqueue` 发送带通道标记的字，二者互斥。`optical_clear` 停止循环，不丢弃已入队数据。
- `device_set_time` 的时间可用 `09:30`、日期时间或带偏移的 RFC 3339。`time_sent` 表示已入队，检查时钟 UI。下次开机会再次校时。`pause` 不暂停宿主计时。

## 设置和音频

```jsonl
{"name":"device_settings","arguments":{"instance":"lab9","action":"list"}}
{"name":"device_settings","arguments":{"instance":"lab9","action":"get","key":"screen_timeout"}}
{"name":"device_settings","arguments":{"instance":"lab9","action":"set","key":"screen_timeout","value":20000}}
{"name":"device_audio","arguments":{"instance":"lab9","action":"status"}}
{"name":"device_audio","arguments":{"instance":"lab9","action":"feed","local":"C:/work/speech.wav"}}
```

- `list` 可离线查该固件支持的键、可写性、单位与保存方式。`get/set` 需 Guest Tools 和本次 `debug:true`。写入会改变设备设置，`submit_all` 还会提交待保存的其他项。读 `live` 和 `published`，`save` 分 `confirmed/submitted/firmware_managed`。示例的 20000 毫秒仅在当前范围允许且需要改亮屏时使用。
- 查 `audio.microphone` 接收格式和队列，再送整数 PCM WAV，原始 PCM 另传 `format`。核对 `queued_bytes` 与 `queue.mismatch`。捕获播放时，按 `status` 选择 `internal_dac` 或 `speaker_i2s`。`capture` 先 `enabled:true`，触发应用播放，再传 false，最后 `export` 给同一 `port` 与新 `local` 路径。再次启用会替换旧捕获，续读用上次 `next` 作 `cursor` 并关注 `lost_frames`。

## Interconnect 与模拟手机

需要持续运行的手机端脚本时，用 [Python SDK](python.md) 的 `session.interconnect`。下面的 MCP 操作适用于单次收发与检查。

```jsonl
{"name":"device_interconnect","arguments":{"instance":"lab9","action":"messages","package":"org.example.demo"}}
{"name":"device_interconnect","arguments":{"instance":"lab9","action":"send","package":"org.example.demo","text":"ping-7"}}
{"name":"device_interconnect","arguments":{"instance":"lab9","action":"set_peer","package":"org.example.demo","state":"disconnected"}}
```

`messages` 先取游标，再触发目标交互，按包名和游标查询新消息。`to_device` 是发往设备，`from_device` 是设备回传，查 `data.text` 或 `data.base64`。`queued` 只表示入队序号。`send` 的 `text/base64` 二选一，按应用协议编码。`set_peer` 测手机端未安装、断开、已连接时分别传 `uninstalled/disconnected/connected`。它不负责建立系统网络连接。最后一行只用于测试断连。

```jsonl
{"name":"device_companion","arguments":{"instance":"lab9","action":"request","query":"battery"}}
{"name":"device_companion","arguments":{"instance":"lab9","action":"notify","source":"org.example.demo","id":7,"title":"提醒","text":"一轮结束"}}
```

通知、天气和系统状态走 `device_companion`。按 `queued.before` 作为 `events` 的初始 `cursor`，后续用新的游标。比对连接代次 `link`、`service`、`reply.type` 和 `missed`。撤回用 `withdraw` 和同一 source/id。天气用 `send_weather`，按当前 schema 构造 `weather.report`。真实外部联调需要明确切换连接时才用 `astrobox`，外部断开后用 `builtin` 恢复内置伴侣。

## 文件和 NSH

- `device_files` 的 `path` 是设备绝对路径，上传和下载的 `local` 是服务端绝对路径。`list` 通过 `offset/limit` 分页。`move` 传 `to`，上传覆盖要显式 `replace:true`。关机文件操作另外给 `offline_partition`，从分区根解析路径，`stat` 仅在线。
- `device_shell` 仅传实例时列可用 `commands` 和 `apps`。执行单条命令传 `command`，检查 `output`，没有通用 shell 退出码。原厂 NSH 同时只容纳一个交互会话，出现占用时看 Desktop 终端连接。长交互用 CLI `velalab device lab9 shell`。固件调试脚本由 CLI `velalab device lab9 gdb` 提供。
