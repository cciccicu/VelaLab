# VelaLab Python SDK

用 Python 控制运行原厂穿戴设备固件的 VelaLab 实例。可以接手 CLI、MCP 或其他进程启动的设备。Python 通过 PyO3 直接调用 Rust 模拟器库，支持同步调用、asyncio、类型补全和订阅。

[API 参考](API.md) · [可运行示例](examples/) · [宿主构建](../../docs/BUILD.md) · [机型](../../docs/DEVICES.md) · [传感器实测](../../docs/SENSORS.md)

## 快速开始

先安装 [VelaLab 0.4.3 核心](https://velalab.ccicc.icu/#download)，再下载 [Windows x64](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-win_amd64.whl)、[Linux x86_64](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-manylinux_2_28_x86_64.whl) 或 [macOS Apple Silicon](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-macosx_15_0_arm64.whl) 的 wheel。请使用运行脚本的 Python 安装。安装核心和编辑器扩展不会改动 Python 环境。其他平台可尝试[从源码构建](#从源码构建与验证)。

```powershell
python -m pip install .\velalab-0.4.3-cp310-abi3-win_amd64.whl
python -c "import sys, velalab as v; print(sys.executable, v.__version__); print(v.Host().devices())"
```

```python
from velalab import Host

# 用 emulator list --json 返回的 instance 替换 lab10
device = Host().device("lab10")
session = device.session()  # 连接已有运行
batch = session.interconnect.history("org.example.demo")
print(batch.cursor, batch.missed)
for message in batch.messages:
    print(message.direction, message.data)
```

持续接收和回复见 [Interconnect 示例](examples/relay.py)。运行环境对用户目录做了重定向时，先对照 `velalab emulator list --json` 的 `directory`。按需设置 `VELALAB_HOME` 为绝对路径，指向 `instances` 的父目录。只读访问可列出实例，实时消息还需要本机回环连接权限。

## 运行和离线维护

`host.firmware_cache()` 查询下载缓存。`host.remove_cached_firmware(board, version)` 仅移除受管文件。运行中的 `session` 提供 `pause()`、`resume()`、`nsh_commands()`。`device.canopus_development("resolve")` 查询实例对应的目标。开发流程失败时捕获 `VelaError`，从 `error.report` 读取已经完成的步骤和设备回执。

关机后用 `device.clone_to("copy10", display_name="调试副本")` 创建副本。`device.partition("data").list("/")` 浏览用户数据卷，玄戒设备使用 `user_data`。各分区操作独立加锁。异步调用可写 `await device.partition("data").aio.read_bytes("/app/test")`。`device.factory_reset()` 会清除该实例数据，返回新身份和可选的清理错误。

## 安装

使用带 GIL 的 64 位 CPython 3.10 及以上版本。从当前工作区[构建并安装](#从源码构建与验证)，或在虚拟环境中安装同一版本的 wheel。文件名中的 `cp310-abi3` 表示从 CPython 3.10 开始的稳定 ABI。下面以 0.4.3 为例。

```powershell
# Windows x64
py -3 -m venv .venv
.\.venv\Scripts\python.exe -m pip install .\velalab-0.4.3-cp310-abi3-win_amd64.whl
```

```bash
# Linux x86_64，glibc 2.28 或更高
python3 -m venv .venv
.venv/bin/python -m pip install ./velalab-0.4.3-cp310-abi3-manylinux_2_28_x86_64.whl
```

以下示例中的 `python` 指已安装 SDK 的解释器。安装 wheel 无需 Rust 或额外 Python 依赖。可先用 `python -c "import velalab as v; print(v.__version__, len(v.models()))"` 检查本地机型表。Windows 终端输出中文遇到编码问题时可使用 `python -X utf8`。

操作设备需要单独安装配套的 VelaLab 宿主、QEMU 和对应固件。使用设备调试服务还需要宿主的 Guest Tools 程序。wheel 内只包含 Python 包和绑定库，模拟器本身不依赖 Python。开发时使用同一次检出的宿主、Guest Tools 和[仓库固定的 QEMU](../../docs/BUILD.md)。

## 官方模拟器

不建议使用官方模拟器进行日常调试。通用 SDK 镜像只支持快应用，系统接口和外设行为可能与目标机型不同。优先用 `Host().devices()` 选择真机固件实例。

`Host().official` 管理[小米 SDK 开发镜像](../../docs/OFFICIAL.md)，与运行原厂固件的 `Host().devices()` 分开。创建前先准备工具链。已有设备可用 `sdk.device("sdk-1").session()` 连接当前会话。

```python
from pathlib import Path
from velalab import Host

sdk = Host().official
print(sdk.presets())
device = sdk.create("lab50", "vela-watch-5.0@20261106",
                    screen={"shape": "rect", "width": 336, "height": 480, "density": 340})
session = device.start()
app = session.install("demo.rpk")
session.launch(app["target"])
Path("screen.png").write_bytes(session.screenshot())
```

`device.status()` 查启动状态，`device.stop()` 关机。会话可调用 `tap`、`swipe`、`press`、`pause`、`resume`、`logs`、`shell`、`stop_app`。调试包用 `inspect(包名)` 启动后再读 `tree()` 和 `heap()`，用 `detach()` 断开。异步调用使用 `await session.aio.logs()` 等。设备重启后应重新取得会话。

## 接手运行中的实例

```python
from velalab import Host

host = Host()  # 自动定位核心组件，或显式传 Host(r"D:\VelaLab")
print(host.devices())
device = host.device("band9")
print(device.identity, device.config())

session = device.session()
state = session.status()
print(session.id, state.boot_generation, state.screen_state, state.bluetooth)
frame = session.frame()
print(frame.width, frame.height, len(frame.rgb), len(frame.png()))
```

Windows 下 `Host()` 优先读取 VelaLab 安装程序登记的路径，再检查 PATH 和本地开发构建。Python SDK 随 Python 环境独立安装。`Host(root)` 的参数是含 `libexec/` 的**安装根目录**。实例存放在[用户数据目录](../../docs/BUILD.md#程序与数据目录)的 `instances/` 下。`VELALAB_HOME` 指定数据根目录，`VELALAB_QEMU` 指定外部 QEMU。打开实例时要与原进程使用同一存档根目录。也可以用 `Host.from_paths(worker=..., qemu=..., instances=...)` 分别指定三个路径。

`device.session()` 只连接当前运行。停机后调用会报错。重启后需重新调用它取得新的 Session。退出 Python、关闭订阅、释放按住的手指或关闭终端都不会停机。

## 第一次创建

以下步骤会创建并运行新的手环 9 实例，显式授权虚拟配对和开发初始化。已有实例请跳过本节。

```python
from velalab import Host, model

print(model("n66").firmware)
band = Host().create(
    "n66", "band9", version="3.1.32",
    ota="miwear.watch.n66cn_v3.1.32_full_489f2050.bin",
    display_name="手环 9 开发机", debug_service="enabled", setup="zh_CN",
)
started = band.start(debug=True)
print(started.status.ready, started.status.debug)
s = band.session()
print(s.guest_info(42).echo)
```

`band9` 是脚本使用的固定实例标识，`display_name` 是可更改的显示名。省略 `ota` 会按机型和版本使用缓存或下载原厂全量 OTA。省略 `setup` 保留手动确认流程。`debug_service` 控制存档中的 Guest Tools，`start(debug=True)` 为本次运行开启调试，提供 GDB、UART 和依赖调试模式的设备设置操作。结束时可用 `band.stop()` 停机并保留存档。

## 操作与观察

```python
from velalab import Delay, Host, Tap, VelaError, Wake

s = Host().device("band9").session()
try:
    s.wake()
    tree = s.wait_for_widgets(timeout=5)
    print(tree.layer, tree.revision, [n.text for n in tree.nodes if n.text])
    if len(matches := tree.find_all("设置")) == 1:
        print(s.interact([Wake(), Tap(*matches[0].center), Delay(200)]))
        print(s.wait_for_widgets(after=tree.revision, timeout=5).revision)
except VelaError as exc:
    print(exc.code.value, exc, exc.completed, exc.delivery)
    raise
```

只读取控件不会点亮屏幕。`inspect()` 读取当下的控件树，`wait_for_widgets()` 显式等待稳定布局。输入回执描述发送进度，页面变化需要另行观测。

## 设备调试

```python
from velalab import Host

s = Host().device("band9").session()
ports = s.peripherals()
if ports.display:
    panel = s.display_status()
    print(panel.visible, panel.brightness, panel.brightness_bits)
if ports.audio:
    print(s.audio.status().microphone)
```

[系统设置](API.md#设备系统设置)区分固件运行值、已发布的属性和数据库提交。[外设调试](API.md#外设调试)包括麦克风输入、双路音频捕获、光学采样、面板和振动观测。[虚拟伴侣](API.md#伴侣和消息)提供系统查询、通知、天气和独立的收包历史。各项能力取决于当前机型和固件。

## 同一会话上的异步调用

```python
import asyncio
from velalab import Host

async def main() -> None:
    device = await Host().aio.device("band9")
    s = await device.aio.session()
    async with await s.aio.subscribe_frames() as frames:
        frame = await frames.arecv(timeout=5)
        print(frame.captured, len(await frame.aio.png()))
    print(await s.aio.hardware.read())
    print(await s.apps.aio.list())

asyncio.run(main())
```

耗时方法用 `.aio` 切换到异步形式，参数和结果相同，复用原有句柄。可以用 `with` / `async with` 关闭订阅，也可以显式调用 `close()`。订阅支持 `for` / `async for`。状态与画面只保留最新样本，日志与消息使用各自的游标。操作可能已经送达设备，取消等待不会回滚或重发。

## 直接运行示例

在安装好 SDK 的环境中运行以下脚本。可把单个脚本复制到仓库外，通过 `--root` 指定安装目录。

| 命令 | 条件与效果 |
|---|---|
| `python examples/observe.py` | 列出实例，包括打不开的实例及原因 |
| `python examples/observe.py band9 --png frame.png` | 读宿主与设备状态，运行时保存一帧，拒绝覆盖文件 |
| `python examples/follow.py band9 --source quickapp --errors-only` | 需要 Guest Tools。保留异常栈和缺口标记，按 Ctrl-C 结束。加 `--once` 仅读首批 |
| `python examples/terminal.py band9` | 需要 Guest Tools。在同一个 NSH 任务中切换目录，按实际写入量推进 |
| `python examples/relay.py watch` | 需要内置伴侣、气压输入和已安装的 [Pressure Lab](../../emulator/examples/xring_relay_app/)。唤醒并启动应用，连接模拟手机端，发送请求，匹配设备回包后断开该手机端 |

## 从源码构建与验证

先按[构建说明](../../docs/BUILD.md)准备 Rust 工作区和固定版本的 `.local/upstream/astrobox`。Linux 完整入口为 `bash scripts/build-unix.sh --release --guest --fetch`，Windows 参考同一文档的 PowerShell 和 QEMU 步骤。安装绑定本身无需启动或构建 QEMU。进入 `sdk/python`，在虚拟环境内执行以下命令。

```bash
python -m pip install "maturin>=1.10,<2" pytest pytest-asyncio mypy ruff
maturin develop --locked
python -m pytest -q tests/test_client.py tests/test_resources.py
mypy velalab tests examples
ruff check velalab tests examples
cargo clippy -p velalab-python --locked --no-deps -- -D warnings
```

如已安装 Pyright，也可以在同一虚拟环境运行 `pyright --pythonversion 3.10 velalab tests examples` 和 `pyright --verifytypes velalab`。前者检查调用和示例，后者检查已安装包的类型完整度。

Windows x64 在仓库根目录使用 PowerShell 7.3+ 和装好 maturin 的 Python 环境，执行 `.\scripts\build-python.ps1`。脚本准备固定版本的伴侣依赖，仅构建 SDK。发布时可加 `-GitHubRelease v0.4.3` 将本次 wheel 附到已创建的同版本 Release，或加 `-PyPI` 上传 PyPI。两个目标独立选择，需要各自已配置发布凭据。版本发布到 PyPI 后可执行 `python -m pip install velalab==0.4.3`。

直接使用 maturin 时，在 `sdk/python` 运行 `maturin build --release --locked --out dist`。要在较新的 Linux 上生成上述 glibc 基线的包，可安装 `ziglang==0.14.1` 并运行 `maturin build --release --zig --compatibility manylinux_2_28 --target x86_64-unknown-linux-gnu --out dist`。Windows x64 可在 Windows 上用 MSVC Rust 和 64 位 CPython 原生构建。

Linux x86_64 包的本地依赖也要满足 glibc 2.28。交叉构建时，使用 `zig cc -target x86_64-linux-gnu.2.28` 编译静态 OpenSSL，本次使用 OpenSSL 3.5.10，配置 `linux-x86_64 -std=gnu11 no-shared no-tests no-zlib no-zstd no-brotli -fPIC`。将 `X86_64_UNKNOWN_LINUX_GNU_OPENSSL_DIR` 指向包含 `include/openssl` 和 `lib/{libssl,libcrypto}.a` 的目录，设置 `X86_64_UNKNOWN_LINUX_GNU_OPENSSL_STATIC=1`，再执行上面的 maturin 命令。直接链接较新发行版的静态库可能引入更高版本的 glibc 符号或缺失的 Zstd 符号。

在干净的 Linux 虚拟环境安装 wheel，把[程序根目录](../../docs/BUILD.md#程序与数据目录)下的 `bin` 加入 `PATH`，保留同级 `libexec/velalab-emulator`，可执行 `python -c "import velalab; print(velalab.Host().devices())"` 检查加载和程序定位。

默认测试仅运行离线部分。指定实际路径可加跑原厂固件集成测试，测试使用临时存档目录，结束时清理自己创建的实例。

```bash
python -m pytest -q --velalab-root /path/to/VelaLab \
  --n66-ota /path/to/n66-full.bin --light-rpk /path/to/light.rpk \
  --watch-board q63 --watch-ota /path/to/q63-full.bin --relay-rpk /path/to/relay.rpk
```

手环测试使用 n66 3.1.32，提供 [Light Lab](../../emulator/examples/light_app/) RPK 时增加安装和单包数据往返。手表测试使用 Pressure Lab 和[配套 QEMU](../../docs/BUILD.md)。可将 `--watch-board` 换成其他支持气压计、快应用及 Interconnect 的机型，同时指定该预设默认版本的全量 OTA。可分开提供两组参数。仅提供设备全量包也会执行[开发初始化和冷启动重连测试](../../docs/DEVELOPMENT_SETUP.md)，非默认版本可加 `--watch-version`。用 `help(velalab.Session)` 或 `python -m pydoc velalab.client` 查看已安装版本的方法签名。
