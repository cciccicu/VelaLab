# Python API 参考

本页按操作对象列出入口、参数和回执。完整 Python 签名与字段类型随 wheel 安装，见 `help(velalab.Session)`、各方法 docstring 和下方链接。先看[安装与完整例子](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/README.md)。

- [实例与运行](#实例与运行)
- [订阅](#订阅)
- [屏幕与输入](#屏幕与输入)
- [硬件与时间](#硬件与时间)
- [设备系统设置](#设备系统设置)
- [外设调试](#外设调试)
- [安装与三类资源](#安装与三类资源)
- [伴侣和消息](#伴侣和消息)
- [在线文件与终端](#在线文件与终端)
- [日志与故障](#日志与故障)
- [错误与部分结果](#错误与部分结果)

下文用 `h = Host()`、`d = h.device("band9")`、`s = d.session()` 表示三层句柄。耗时调用可用 `await d.aio.status()`、`await s.aio.apps.list()` 或 `await s.apps.aio.list()`。异步方法返回与同步方法相同的对象。读取已有样本、查找本地对象、切换视图等操作无需 await。

主机路径接受 `str` 和 `os.PathLike[str]`。二进制输入接受 `bytes`、`bytearray` 和 `memoryview`。异步操作在开始执行时取得输入快照。超时和日志轮询间隔使用正的宿主秒数。动作参数 `duration_ms` 使用毫秒。

## 实例与运行

[入口实现](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/client.py) · [机型字段](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/presets.py) · [状态和诊断字段](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/status.py)

| 调用 | 结果与边界 |
|---|---|
| `models()`、`models(details=True)` | 默认列出每款设备的标准版，传 `details=True` 展开全部板型。|
| `model("o66")`、`model("xmb10")` | 通过板型代号或 AstroBox 资源 ID 查找设备。共享 ID 选择标准版。`.variants` 列出同系列板型，`.primary` 是标准版代号。查看 `default_version`、`firmware` 中各版本的 `quick_app_note` 及[已知限制](https://github.com/cciccicu/VelaLab/blob/main/docs/FIRMWARE_COVERAGE.md)。创建时也可传这两种标识。|
| `Host(root=None)` | 使用指定的安装根目录。省略时沿 PATH 查找 `bin/velalab`，不会执行该程序。实例使用 [`VELALAB_HOME` 或默认用户目录](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/BUILD.md#程序与数据目录)下的 `instances/` |
| `Host.from_paths(worker=..., qemu=..., instances=...)` | 显式指定管理程序、QEMU 和实例根目录。使用 Guest Tools 时，设备端程序应与管理程序在同一目录 |
| `h.devices()` | 每项为 `DeviceInfo` 或含 `error` 的 `DeviceIssue`，单个异常实例不会丢掉其他结果 |
| `h.device(name)` | 按固定实例标识打开 `Device`。`identity` 是打开时的快照，当前显示名可从 `d.config().display_name` 读取 |
| `h.create(board, name, *, version=None, ota=None, display_name=None, debug_service=None, setup=None)` | `name` 是脚本使用的实例标识，`display_name` 可含中文和空格。由本地或下载的原厂全量 OTA 创建停机的实例。设置 `setup="zh_CN"` 授权开发初始化 |
| `d.config()`、`d.update_config(display_name=..., debug_service=..., setup=..., clear_setup=False)` | 读取或在停机时修改配置。`enabled` 启用，`disabled` 停用并保留初始化授权，`removed` 移除服务和授权。单独清除授权用 `clear_setup=True` |
| `d.start(wait=True, timeout=None, debug=False)` | 启动并按配置等待固件和 Guest Tools。`Started.status` 为状态，`guest_preferences` 为可用时的固件设置。等待超时后应先检查状态 |
| `d.session()`、`s.wait_ready(timeout=None)` | 连接当前运行，或显式等待已绑定运行的固件就绪。可用 `s.id`、`s.device`、`s.model`，Guest Tools 和蓝牙另查 |
| `d.status()`、`s.status()` | `Status`。检查进程 `device.running`、固件 `ready`、复位代次 `boot_generation`、蓝牙 `bluetooth`、屏幕 `screen_state`、端口 `debug` 和上次 `exit`。检查 `worker_error`、`qmp_error` 和 `clock_error` |
| `d.stop(force=False)` | 从宿主停止，返回 `Stopped`。强制结束可能丢失写入，设备无响应时仍可从宿主处置 |
| `d.restart(force=False, wait=True, timeout=None, debug=False)` | 显式停机再启动。旧会话保持失效，需重新 `d.session()` |
| `d.delete()` | 永久删除停机实例及其存档。打开同名新实例不会复用旧句柄 |

## 订阅

[迭代与关闭](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/streams.py) · [异步机制](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/_calls.py)

| 订阅 | 首次及后续行为 |
|---|---|
| `d.subscribe_status()` | 立即返回当前状态，跟随同一实例停机和再次启动 |
| `s.subscribe_status()` | 只跟随本次会话。状态事件可合并，连续变化的计数可用 `latest()` 采样 |
| `s.subscribe_frames()` | 首帧和后续变化，静止画面可能没有新事件 |
| `s.subscribe_logs(...)` | 按需用固件日志游标轮询，首批可空 |
| `s.interconnect.subscribe(...)` | 保留历史后接收实时批次。检查包过滤前的 `missed` |

`Subscription[T]` 支持 `recv(timeout=...)`、`await arecv(timeout=...)`、`next`、`anext`、同步和异步迭代。每个订阅只允许一个在途读取，另一个会报 `busy`。显式 `close()` 可中断其他线程的阻塞等待，退出上下文也会关闭。关闭后迭代结束，检查 `closed` 可知本地状态。单次等待超时保留订阅。若希望从持久化进度继续，处理成功后保存对应的消息或日志游标。

画面与状态的 `LatestSubscription[T]` 还支持不消费事件的 `latest()` 和 `wait_for(predicate, timeout=...)`。异步版本是 `await wait_for_async(predicate, timeout=...)`，条件函数仍同步执行。总时限覆盖所有样本。

若需跨停机观察，请把 `d.subscribe_status()` 留在外层。停机时，正在等待消息的旧会话可能因管理连接关闭而收到 `transport_failed`，该订阅随之关闭。可从 `d.status().exit` 核对退出原因和请求。再次启动后，先核对新的 `session`，再从 `d.session()` 取得句柄和新订阅。向旧句柄发送操作会报 `session_changed`。单次等待超时或取消后，仍可在原订阅上等待后续事件。

```python
with s.subscribe_status() as changes:
    state = changes.wait_for(lambda item: item.bluetooth == "connected", timeout=20)
    print(state.session, changes.latest().screen_state)
```

## 屏幕与输入

[帧和控件类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/display.py) · [动作、回执和触摸](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/inputs.py)

| 调用 | 结果与边界 |
|---|---|
| `s.frame()` | 内存里的 `Frame`，按行紧密排列的 RGB888 `rgb`、宽高、宿主 UTC 采集时间 `captured`。用 `frame.png()` 或 `await frame.aio.png()` 编码 |
| `s.screenshot(path=None)` | 保存 PNG，返回路径、时间和同一份 PNG 字节。默认写入当前工作目录的 `screenshot.png` |
| `s.with_raw_screen(raw=True)` | 返回同会话的新视图，PNG 保留完整矩形。常规 PNG 按屏幕形状裁切透明区。原句柄不受影响 |
| `s.inspect()`、`s.wait_for_widgets(text=None, after=None, timeout=None)` | 读取当前树或等待稳定页面、文本子串及不同于 `after` 的修订号。可只传其中一个条件。暗屏时请自行决定是否唤醒 |
| `tree.at(x, y)`、`tree.find_all(text, exact=True)`、`tree.find_one(...)` | 按几何位置或文本查找。唯一匹配要求失败时抛 `LookupError`。节点含 `parent`、`properties`、`bounds`、`unclipped_bounds`、`center`、`visible`。边界含端点，未知可见性为 `None`，命中矩形不能证明可点击 |
| `tree.children(node=None)`、`tree.ancestors(node)` | 返回直接子节点或从最近的父节点到根的路径。省略 `node` 时，`children()` 列出根。只接受同一次观察中的节点，传入旧页面的节点会报 `ValueError` |
| `s.model.screen_point(x, y, rotation=...)` | 从控件逻辑坐标映射到屏幕，显式指定顺时针 0、90、180 或 270 度。越过矩形边界会报 `ValueError`，圆形或圆角裁切还需用 `visible_span` 判断 |
| `s.keep_awake(True)`、`s.keep_awake(False)` | 启用调试服务时本次启动默认常亮，关闭后恢复系统超时。序列用 `KeepAwake(enabled)` |
| `s.screen_off()` | 请求固件灭屏，遵循息屏显示设置。序列用 `ScreenOff()` |
| `s.wake()` | 通过设备调试服务调用固件亮屏接口，确认屏幕已进入可交互状态。已亮屏时 `WakeResult.sent` 为假。唤醒不会模拟触摸或按键 |
| `s.tap(x, y, duration_ms=100)`、`s.swipe(x, y, to_x, to_y, duration_ms=300)` | 像素坐标。先用 `x in s.model.visible_span(y)` 判断屏幕轮廓。长按可设置更长的持续时间 |
| `s.touch_down(x, y)` | 同一触点用 `move_to(x, y)` 顺序移动，`up()` 释放。推荐上下文管理器，包括 `async with await s.aio.touch_down(x,y) as finger` |
| `s.button(name, duration_ms=100)` | 在 `s.model.buttons` 列出的实体键中选择 |
| `s.crown(steps)`、`s.raw_xring_crown(counts)` | 表冠正数向下、负数向上，绝对值 1 到 64 格。后者为玄戒光学传感器的原始计数 |
| `s.interact(actions)` | 顺序执行 `Wake()`、`ScreenOff()`、`KeepAwake(enabled)`、`Delay(ms)`、`Tap`、`Swipe`、`ButtonPress`、`Crown` 的组合。返回每步的 `InputStep`。宿主延时期间仍检查原运行。失败时查看 `completed` 和 `delivery` |

```python
w, h = s.model.screen
with s.touch_down(w // 2, h // 2) as finger:
    finger.move_to(w // 2, h // 3)
    finger.move_to(w // 2, h // 4)
```

`tree.at` 和 `node.center` 沿用控件树的逻辑坐标。输入和截图使用物理屏幕坐标。更改表冠方向可能使两者相差 180 度。以下以已确认翻转的 Watch S5 46mm 和正在运行的 Motion Lab 为例。原厂设置的持久化状态由调用者确认，SDK 不会根据机型自动旋转。

```python
tree = s.wait_for_widgets("Motion Lab", timeout=6)
toggle = tree.find_one("Paused")
print([item.kind for item in tree.ancestors(toggle)])
x, y = s.model.screen_point(*toggle.center, rotation=180)
if x in s.model.visible_span(y):
    s.tap(x, y)
    print(s.wait_for_widgets("Live", after=tree.revision, timeout=6).revision)
```

## 硬件与时间

[输入、单位和回读](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/hardware.py) · [机型验证](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/SENSORS.md)

`s.model.hardware` 提供每项输入的类型、单位和范围。用 `s.model.supports("acceleration")` 判断能否写入，`s.model.capability("acceleration")` 取得约束描述，未提供时返回 `None`。`hw = s.hardware` 后，`hw.read()` 返回按能力名索引的 `HardwareReading`，包含 `value`、`input` 和 `samples`。计数未知与读数为零分别表示为 `None` 和 `0`。`hw.raw()` 保留平台特有计数，转换次数、固件读取次数和应用回调需分开判断。

| 写入方法 | 单位和含义 |
|---|---|
| `hw.set(kind, value)` | 通用入口，按能力使用标量、向量、`Motion`、`Battery`、`Barometer` 或 `GnssFix` |
| `set_acceleration(x,y,z)`、`set_gyroscope(x,y,z)`、`set_magnetic(x,y,z)` | 芯片轴向的 mg、千分之一度每秒和 nT。固件可再旋转坐标并滤波 |
| `set_motion(mg=(...), mdps=(...), nt=(...))` | 一次校验并设置九轴输入 |
| `set_light(ambient, infrared)`、`set_barometer(pa, centi_c)` | 两个原始光照通道、帕和百分之一摄氏度 |
| `set_battery_level(percent)`、`set_power(connected)` | BES 电量计百分数、外接供电布尔值。系统可能平滑显示 |
| `set_battery(mv, load_ma)`、`set_temperature(adc)` | 玄戒电压与负载、芯片温度 ADC |
| `set_gnss(fix)` | 重复提供同一定位点，传 `None` 撤去信号。`GnssFix(latitude_udeg, longitude_udeg, altitude_dm, speed_cms, course_deci_deg)` 使用微度、分米、厘米每秒、十分之一度 |

`s.set_time(value, hour_cycle=None)` 接受带时区的 datetime 或 RFC 3339、本地日期时间、仅含时分或时分秒的本地时间。它返回提交到伴侣的时间。`hour_cycle` 可指定 `12` 或 `24`，省略时沿用能读到的设备偏好，否则由固件决定。`s.hour_cycle()` 通过 Guest Tools 读回时制，未发布时返回 `None`。校时不改变主机时钟，`Delay` 仍按宿主时间计量。离线解析可用 `offline.parse_time(text)`。

### 全量 OTA 定位回归

在[安装测试依赖](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/README.md#从源码构建与验证)后，从仓库根目录运行。使用[仓库固定的 QEMU](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/BUILD.md) 和从 [Fix Lab](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../emulator/examples/xring_gnss_app/) 构建的调试包。测试只使用 SDK，在临时目录建立实例并在结束时停机和清理。可替换为 `p65`、`o65` 或 `q63` 及对应的全量 OTA。

```bash
python -m pytest -q sdk/python/tests -k gnss_loss_and_recovery \
  --velalab-root "$PWD" --watch-board p67 --watch-ota /path/to/p67-full.bin \
  --gnss-rpk /path/to/org.velalab.gnss.debug.1.1.rpk
```

第一次启动只验证连接与安装。测试接着显式停机，第二次启动核对会话变更与重连，再通过应用订阅验证两组坐标、速度、信号中断和恢复。早先在 `p65` 首次配对后立即等待应用时遇到过超时，延长等待后屏幕自然熄灭。参见[各版首启现象](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/DEVELOPMENT_SETUP.md#linux-x64-原厂验证)。测试不会操作配对提示。

## 设备系统设置

`d.settings_catalog()` 按实例选用的固件列出支持的设置、`writable`、值域和 `can_commit`，关机时也可用。`s.settings` 用于在线读写，需要 Guest Tools 和调试启动。完整键名见 [SettingKey](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/settings.py)，各版本差异见[固件能力表](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/SETTINGS_CATALOG.md)。

```python
from velalab import PublicationError

prefs = s.settings
for item in d.settings_catalog().entries:
    if item.key == "screen_timeout" and item.writable and 20_000 in item.choices:
        receipt = prefs.write(item.key, 20_000)
        print(receipt.observed.live, receipt.observed.published)
        try:
            print(prefs.wait_published(receipt, timeout=2))
        except PublicationError as exc:
            print(exc.code, exc.last)
            raise
```

- `read(key)` 和 `receipt.observed` 分别给出运行值 `live` 和已发布的属性 `published`。各自可以是值、`None` 或 `OperationError`。
- `write(key, value)` 只写一次。开关用布尔值，模式和亮度用整数，`screen_timeout` 和 `return_home` 用毫秒。支持自动息屏时可传 `"automatic"`。时段用 `TimeWindow(start_minute, end_minute)`，按本地午夜起算，可跨日。
- `wait_published(receipt, timeout=...)` 只在原启动代次内等待两个值与请求一致。`commit()` 单独提交数据库中**全部**待写项，`"confirmed"` 表示收到成功确认，`"submitted"` 表示固件只接受提交而不返回确认。详见[系统设置](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/SYSTEM_SETTINGS.md)。

## 外设调试

用 `s.peripherals()` 查询当前运行中实际提供的 `display`、`haptic`、`optical`、`audio` 和 `speaker`。只在同一会话、同一 `boot_generation` 内比较计数。

| 调用 | 含义 |
|---|---|
| `s.display_status()` | 面板可见性、空闲模式、原始亮度值和位宽、合成帧数。`transfer` 为 `LcdcStatus` 或 `DpuStatus` |
| `s.haptic_status()` | 马达触发、完成、中止、拒绝计数和最近一次效果、错误。持续时间以设备微秒计 |
| `s.optical.status()` | 光学通道、时隙、队列、读取量与溢出 |
| `s.optical.enqueue_samples(words)` | 按当前时隙提交带标记的 32 位转换字 |
| `s.optical.set_signal(rate_hz, samples)`、`clear_signal()` | 循环输入 24 位 ADC 样本，和手动入队互斥。停止循环后保留 FIFO 中的数据 |
| `s.audio.status()` | 查询麦克风和输入队列、内置 DAC 与可选扬声器的格式和计数 |
| `s.audio.feed_microphone(format, pcm)`、`clear_microphone()` | 提交完整帧或清空未消费的输入。检查 `microphone.queue.mismatch` 判断设备选择的格式是否匹配 |

```python
from velalab import PcmFormat

audio = s.audio
audio.feed_microphone(PcmFormat(16_000, 1, 16), pcm)
audio.set_capture("internal_dac", True)
first = audio.playback_since("internal_dac")
# 在此期间让设备播放音频。
audio.set_capture("internal_dac", False)
rest = audio.playback_since("internal_dac", first.next)
print(rest.format, len(rest.pcm), rest.lost_frames)
```

`pcm` 是交错排列的有符号小端字节，16 位样本占 2 字节，24 和 32 位样本占 4 字节。捕获默认关闭，`"speaker_i2s"` 可单独控制。读取不会消费数据，`next` 指向下次读取位置。重新开启捕获、格式变化或设备复位后，从 `None` 开始读取。详见[音频类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/audio.py)和[外设类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/peripherals.py)。

## 安装与三类资源

[回执字段](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/receipts.py) · [批量结果](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/deploy.py) · [快应用](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/apps.py) · [表盘](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/watchfaces.py) · [Canopus](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/canopus.py)

`s.install(artifact, kind=..., if_changed=False)` 可按 `quick_app`、`watchface` 或 `canopus` 安装。单次安装接受主机文件路径或内存字节。`if_changed=True` 用于快应用和表盘的内容比较。需要读文件的比较或核验会用到 Guest Tools。用 `h.deploy(path, instances, kind=..., if_changed=False)` 从一个文件按顺序部署到多个已运行的实例。检查 `batch.artifact`、`batch.failed`、`batch.devices`，原始结构在 `batch.raw`。

```python
from velalab import Failure

batch = h.deploy("test.rpk", ["band9", "watch"], kind="quick_app", if_changed=True)
for device in batch.devices:
    result = device.outcome
    if isinstance(result, Failure):
        print(device.instance, result.cause.code, result.cause.message, result.receipt)
    else:
        print(device.instance, result.status, result.details, result.verification)
```

安装成功返回 `Installation`。`skipped` 表示已比较相同、未发送，`accepted` 表示设备接受，`confirmed` 表示完成相应核验。保留 `raw` 和可用的 `verification`。应用是否运行、表盘是否选中、模块是否激活仍可各自查询。

### 快应用

| 调用 | 结果与边界 |
|---|---|
| `s.apps.install(rpk, if_changed=False)`、`uninstall(package)` | 经内置伴侣安装或卸载。安装不会自动启动 |
| `s.apps.registered()` | 读取伴侣注册表。注册版本与设备上的程序版本可能不同 |
| `s.apps.list(package=None)` | 合并程序、注册、任务、页面和生命周期。检查 `issues`，用 `get(package)` 取单项。`running`、`page_shown` 等为 `None` 时没有足够观测 |
| `s.apps.launch(package, page=None)` | 提交启动请求，可指定页面。用控件或事件另行核对前台 |
| `s.apps.stop(package)`、`restart(package, page=None)` | 正常退出返回 `stopped` 或 `already_stopped`。重启等待新任务并返回 PID。无法确认目标在前台时不会盲发返回键 |
| `s.apps.data(package)` | 查询程序位置、任务和单包数据目录 |
| `s.apps.export_data(package, output=None)` | 省略路径时 `DataTransfer.archive` 为 ZIP 字节，写文件时为 `None`。统计字节数按解压内容计 |
| `s.apps.import_data(package, archive)`、`clear_data(package)` | 导入单包 ZIP 或显式清理。先确保应用已停止。导入不会自动清理现有内容，清理不可撤销 |

页面栈可能缺少更早的事件。需要观察应用的启动时，先调用 `s.enable_app_events()`，查看是否支持调整本次启动的日志级别，再建立 `navigation` 订阅。不要用“查不到页面”断定应用已停止。

### 表盘

`s.watchfaces.list()` 读取 ID、标题、版本和选中标记。`current()` 返回明确选中的条目或 `None`。调用 `install(face, if_changed=False)`、`select(face_id)` 或 `uninstall(face_id)` 后可重新读取。ID 始终使用字符串，保留前导零。

### Canopus

`s.canopus.status()`、`environment()`、`info()`、`modules()` 分别查询综合状态、设备环境、Supervisor 信息和模块列表。核对 `target_id`、安全模式和框架版本。详见 [Canopus 环境准备](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/../../docs/CANOPUS.md)。其他调试能力无需安装 Canopus。

`s.canopus.install(module)` 安装模块。按模块 ID 调用 `enable`、`disable`、`activate`、`switch_generation`、`cancel_pending`、`uninstall`。`has_alternate` 表示存在另一代，可能是已取消的新版本。检查 `Deployment.result`、`confirmed`、`reboot_required` 和 `observed`。排队时是否需要重启可能未知。若仍为 `update_pending`，应由调用方决定如何处理。SDK 不会为了完成切换自动重启设备或加载 Manager。

## 伴侣和消息

[Interconnect 类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/interconnect.py) · [Pressure Lab 收发示例](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/examples/relay.py)

- `s.status().bluetooth` 表示链路状态。内置伴侣已连接、手机端应用已连接、设备应用已响应是三个独立事实。
- `s.companion.open_astrobox()` 请求系统 URL 处理程序接管当前连接。成功只代表已请求打开，须在 AstroBox 核对真实连接。外部端断开后显式调用 `s.companion.connect()`。
- `s.companion.xring_hci_port()` 主动释放玄戒内置伴侣，等待控制器就绪并返回独占的本地 H4 端口。只在确实要交给外部开发端时调用。关闭外部端后也需显式恢复。

### 手机侧操作

`phone = s.companion`。内置连接由 `connect()` 和 `disconnect()` 显式切换。查询和推送都返回 `Queued`，含发送前的收包游标 `before` 和连接代次 `link`。

```python
from velalab.phone import Battery

phone = s.companion
queued = phone.request("battery")
batch = phone.events(after=queued.before)
for event in batch.events:
    if event.link == queued.link and isinstance(event.reply, Battery):
        print(event.time, event.reply.percent)
print(batch.cursor, batch.missed)
```

`events()` 读取保留的历史，后续传入 `batch.cursor`。即使本批为空也要保留游标。回包可能晚到，设备也会主动上报。结合 `missed`、连接代次、服务和[消息类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/phone.py)判断结果。断开后仍可读历史，跨运行的游标失效。

| 调用 | 含义 |
|---|---|
| `request(query)` | 支持 `battery`、`basic_status`、`wear`、`storage`、`preferences`、`quiet`、`app_layout`、`vibration`、`app_order`、`sports`、`dnd_sync`、`notifications` |
| `post_notice(Notice(...))`、`withdraw_notice(source, id)` | 按来源和编号推送、撤回通知。时间传入带时区的 `datetime` |
| `set_notifications(auto_screen=..., only_lockscreen=..., only_wear=None)` | 设置通知亮屏、仅锁屏和佩戴条件 |
| `set_dnd_sync(enabled)`、`set_phone_dnd(enabled)` | 分别设置勿扰同步和报告手机当下的勿扰状态 |
| `set_app_layout(layout)`、`reorder_apps(snapshot, indices)` | 布局可选 `list`、`grid`、`grid_with_text`。重排使用本次连接最新 `AppOrder` 事件的 `cursor` 和完整下标排列，操作后重新查询 |
| `send_weather(weather)` | 发送[当前天气或逐日、逐时预报](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/weather.py)。发布时间和日出日落时间都带时区 |
| `request_weather_locations()`、`add_weather_location(city)`、`remove_weather_location(city)` | 地点使用 `City(location_key, name)` |
| `request_weather_config()`、`set_weather_config(unit, alerts=...)` | 温标可选 `celsius`、`fahrenheit`，预警用布尔值 |

### 快应用通信

令 `link = s.interconnect`。以下操作绑定本次运行。

| 调用 | 含义 |
|---|---|
| `link.set_peer(package, state)` | 模拟手机侧包状态，取 `connected`、`disconnected` 或 `uninstalled`，仅在当前连接有效 |
| `link.send(package, data)` | 发送原始字节，返回本地入队的历史 ID。设备回复需自行匹配 |
| `link.history(package=None, cursor=None)` | 返回 `MessageBatch`，含 `messages`、`cursor` 和 `missed`。传包名会过滤消息 |
| `link.subscribe(package=None, cursor=None)` | 首批为保留历史，可空。随后等待新消息或缺口。单独取消一次异步等待可继续读取 |

每条消息含 `id`、宿主 UTC 时间 `at`、`package`、`direction` 和 `data: bytes`。方向为 `to_device` 或 `from_device`。应用自己决定如何编码和解读。最近 128 条记录由所有包共享，`MessageCursor(session, after)` 和被淘汰的 `missed` 均按包过滤前计算。即使过滤后为空也要保存返回的游标。跨会话游标报 `session_changed`。

## 在线文件与终端

[文件、终端和离线工具](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/guest.py) · [持续会话示例](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/examples/terminal.py)

设备路径用 NuttX 绝对路径。以下操作需要 Guest Tools。传输、安装和 ZIP 操作中，底层仅接受主机路径的接口会对内存输入或输出使用私有临时文件，生命周期由绑定管理。

| 调用 | 含义 |
|---|---|
| `s.files.stat(path)`、`list(path="/")` | 类型、大小、修改时间，或目录项名称与原始 d_type |
| `s.files.mkdir(path)`、`rename(path, dest)`、`remove(path)` | 创建目录、改名、删除单项 |
| `s.files.get(path, output)`、`put(input, dest, replace=False)` | 设备到宿主、宿主到设备，返回传输字节数 |
| `s.files.read_bytes(path)`、`write_bytes(dest, data, replace=False)` | 内存二进制读写。覆盖设备文件须显式传 `replace=True` |
| `s.shell(command)` | 调试启动上的单行 NSH，合并标准输出与错误为字节。输入上限 1024 字节，输出 1 MiB，时限 15 秒。无退出码 |
| `s.terminal()` | 调试启动上的交互 NSH。用 `with` 或 `async with` 保持同一 PID、工作目录和输入输出管道 |

`terminal.step(data=b"")` 只尝试一次交换。保留未写入的 `data[result.written:]`。即使 `result.closed` 为真也要处理末尾的 `result.output`。无输入时用 `step()` 取输出。空闲管道可能在 30 个设备秒后被回收。主动调用 `close()` 或退出上下文释放终端。

交互程序有自己的退出命令。先退出程序，读到 NSH 提示符后再关终端。例如在 `o62@3.201.79` 和 `p65@3.100.043` 上，给 `mediatool` 发送 `b"q\n"` 可返回 NSH。输入 `quit` 随即关管道，曾观察到该任务仍在运行，设备 CPU 占用达 95% 以上。可用任务诊断核对 PID、状态与负载。关闭管道无法保证子任务退出。

`s.serial_shell(command)` 直接使用本次调试启动的 UART，返回串口对话文本，依赖固件提供可用提示符。用 `s.status().debug` 和 `s.gdb_script()` 获取调试端口与 GDB 脚本文本。脚本不会自行连接调试器。

## 日志与故障

[日志批次](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/logs.py) · [诊断与状态类型](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/status.py) · [异步跟随示例](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/examples/follow.py)

- `d.logs(lines=100)` 取宿主、UART 和蓝牙日志，返回的 `session` 和 `running` 表示日志所属的运行及其是否仍在运行。`d.faults()` 读取可用故障记录。
- `d.read_log(source="quickapp", lines=100, errors_only=False, cursor=None)` 在调试服务可用时实时读，其他情况可读固件保存的快照。实时读取失败会报告错误。快照的 `live` 为假且无游标。
- `s.read_log(...)` 只读本次运行的在线日志。`s.subscribe_logs(..., interval=0.5)` 返回游标订阅。首批可空，此后有记录、缺口或截断才返回。只在有人等待时轮询。
- `source` 可选 `quickapp`、`navigation`、`system`，每批 1 到 500 条。`LogBatch.collected_at` 是宿主 UTC 时间。`LogEntry.time` 保留固件文本，可因校时后退。按记录顺序读取，不要按时间重排。`message` 保留可解析的多行调用栈。`is_error` 使用 Rust 的异常分类，包括以 INFO 上报的 JS 错误和生命周期异常。`entry.stack` 按固件顺序提供 `JsFrame`，保留原始行 `text`、函数名、来源 `source`、行号、列号和原生调用标记。固件没提供的字段为 `None`。
- 用会话读取时，`batch.session` 和 `entry.task` 可与同一次启动的页面事件对照。通过 Device 读取时不推断会话，`batch.session` 为 `None`。
- `gap` 提示复位、轮换或越出读取窗口等不连续，`truncated` 表示受窗口或条数限制。续读传完整 `LogCursor`，交给底层校验。游标可通过 `dataclasses.asdict` 和 `LogCursor(**saved)` 序列化和恢复。

```python
batch = s.read_log("quickapp", errors_only=True)
for entry in batch.entries:
    print(entry.time, entry.task, entry.message)
if batch.gap or batch.truncated:
    print("日志不完整")
more = s.read_log("quickapp", errors_only=True, cursor=batch.cursor)
```

`d.overview(tasks=True, registers=True, storage="/data", gdb_script=True)` 独立采集各项，失败保留在 `issues`。单项可用 `s.host_resources()` 读取宿主进程累计 CPU 时间和常驻内存，`s.guest_info(challenge)` 取回显和固件信息，`s.diagnostics()` 取设备负载、内存等，`s.tasks()` 取任务、栈使用和未能读取的 PID，`s.storage(path)` 取所在卷容量。进程和固件数据不可混算。

离线工具 `offline.uart_faults(text)` 提取已知串口故障和寄存器，`offline.firmware_bindings(board, version, ap)` 校验原厂 AP 字节并列出 Guest Tools 绑定。二者也有 `offline.aio` 形式。

## 错误与部分结果

[错误码与异常字段](https://github.com/cciccicu/VelaLab/blob/main/sdk/python/velalab/errors.py)

```python
from velalab import ErrorCode, VelaError

try:
    packet = s.files.read_bytes("/data/sample.bin")
except VelaError as exc:
    if exc.code != ErrorCode.PATH_NOT_FOUND:
        raise
    print(exc.code.value, exc.guest_errno, exc)
```

按 `exc.code` 判断宿主或设备错误，`str(exc)` 用于展示。`guest_errno` 是可用时的设备错误号。`completed` 保存已完成的交互或应用步骤。`delivery="not_sent"` 表示未发送，`"unknown"` 表示送达情况不明。安装失败仍可能带有 `receipt` 和 `raw_receipt`。不要因缺失回包自动重发。

Python 自身的使用错误仍可抛出 `TypeError`、`LookupError` 等。找不到 VelaLab 安装目录时显式传入 `Host(root)`。设备运行结束、同名实例被替换或调试服务被禁用时，请重新检查身份和配置，SDK 不隐式切换会话或升级权限。
