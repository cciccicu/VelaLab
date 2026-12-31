# Python SDK 和手机端联调

## 选择解释器

用实际执行脚本的 Python。DSH 提供项目运行时时，用它给出的解释器绝对路径，PowerShell 调用带空格的路径用 `& $python -c "..."`。不要遍历磁盘找 SDK。

```powershell
python -c "import sys, velalab as v; print(sys.executable, v.__version__); print(v.Host().devices())"
```

- 已能导入就直接写脚本。若提示 `ModuleNotFoundError`，用 `velalab --version` 确定核心版本。在同一解释器中 `python -m pip install .\velalab-0.3.2-cp310-abi3-win_amd64.whl`，换成[对应版本](https://github.com/cciccicu/VelaLab/releases)的实际路径。Windows 使用带 GIL 的 x64 CPython 3.10+。发行包名和导入名都为 `velalab`。核心安装程序不安装 Python 包。
- `Host()` 定位本机核心。若只知道手动安装位置，传 `Host(r"C:\Tools\VelaLab")`，其中应有 `bin` 和 `libexec`。实例数据目录另由 `VELALAB_HOME` 控制。权限或目录问题查[访问说明](devices.md)。
- 输入使用实例标识，如 `lab10`。用 `velalab emulator list` 查看实例标识。设备已运行就取 `device.session()`，关机且需要启动时先 `device.start(debug=True)`。重启后重新取会话和消息游标。

## 用 Python 模拟手机

快应用侧声明 `system.interconnect`，注册 `onmessage`。模拟器使用内置伴侣。以下手机端脚本处理快应用发来的 JSON `{"type":"ping","seq":1}`。替换包名和实例标识，先运行脚本再从手表触发请求。

```python
import json
from velalab import Host

package = "org.example.demo"
device = Host().device("lab10")
session = device.session()
link = session.interconnect
cursor = link.history(package).cursor
with link.subscribe(package, cursor=cursor) as stream:
    link.set_peer(package, "connected")
    for batch in stream:
        if batch.missed:
            raise RuntimeError(f"消息历史缺失 {batch.missed} 条")
        for msg in batch.messages:
            if msg.direction != "from_device":
                continue
            request = json.loads(msg.data)
            if request["type"] == "ping":
                reply = {"type": "pong", "seq": request["seq"]}
                link.send(package, json.dumps(reply).encode("utf-8"))
```

`subscribe` 首批可以为空，默认等待后续消息。一次性自动化可用 `stream.recv(timeout=5)`，超时单位为宿主秒。`send` 发送原始字节，返回本地入队序号。匹配业务序号并检查快应用响应，避免把 `to_device` 当回包。`set_peer` 仅通知应用手机侧状态。若任务只需读取历史，直接调用 `link.history(package)`，无需设置对端。

## 常用操作

带调试服务的原厂固件默认常亮。`session.screen_off()` 请求灭屏，`session.wake()` 亮屏。要测自动熄屏，调用 `session.keep_awake(False)`，本次开机内可用 `True` 重新开启。

| 目的 | 调用 |
|---|---|
| 状态和日志 | `device.status()`、`session.read_log("quickapp", lines=40)` |
| 安装并启动 | `session.install("demo.rpk", kind="quick_app")` 后 `session.apps.launch(package)` |
| 定位和操作 | 息屏时 `session.wake()`，然后 `session.wait_for_widgets("开始", timeout=5)`，从节点边界计算坐标后 `session.tap(x, y)` |
| 读取截图 | `session.screenshot("screen.png")` |
| 查看接口签名 | `help(session.interconnect.subscribe)` 或查[API 参考](python-api.md) |

异步脚本使用 `await session.interconnect.aio.history(package)` 等对应的 `.aio` 方法。SDK 直接调用 Rust，脚本运行时无需打开图形界面或额外启动 MCP。
