# Pressure Lab

一只本地虚拟手表和一个 Rust 进程验证原厂应用的双向通信。仅在已配对的 S4 周年版开发实例上使用。本例只使用手表的 [传感器](https://iot.mi.com/vela/quickapp/zh/features/system/sensor.html)、[设备通信](https://iot.mi.com/vela/quickapp/zh/features/network/interconnect.html) 和 [屏幕常亮](https://iot.mi.com/vela/quickapp/zh/features/system/brightness.html) 公开接口。没有网络地址、手机应用或实物蓝牙设备。

## 构建与安装

从VelaLab 工作区根目录 开始。令 `VL` 为 VelaLab CLI 的绝对路径，设置本机的 `VELALAB_QEMU`、`VELALAB_INSTANCES`、`CARGO_TARGET_DIR`。实测环境使用 Node 24.22.3、npm 11.19.1、aiot-toolkit 2.0.5、@aiot-toolkit/jsc 1.0.7 及 Inkscape。复制源码到临时目录可避免把依赖或生成的图标写回工程。

```bash
D=$(mktemp -d)
cp -R emulator/examples/xring_relay_app "$D/relay"
mkdir -p "$D/relay/src/common"
(
  cd "$D/relay"
  inkscape icon.svg --export-type=png --export-filename=src/common/logo.png
  npm install --ignore-scripts --no-audit --no-fund
)
"$VL" build "$D/relay" --output "$D/out"
cargo build --locked -p velalab-emulator --example xring_relay
```

下例使用名为 `devs` 的开发实例。创建并启动实例，首次配对时在设备上确认，蓝牙连接完成后执行。核对安装后的列表中有 `org.velalab.relay`，版本 3。若已经安装相同版本，可以直接验证。独占示例使用相同的设备目录，独占连接时由模拟器自动释放内置伴侣，保持虚拟手表运行。

```bash
"$VL" device devs quickapp list
"$VL" device devs quickapp install "$D"/out/*.rpk
"$VL" device devs quickapp list
"$CARGO_TARGET_DIR/debug/examples/xring_relay" devs "$D/roundtrip"
"$VL" device devs status
```

## 逐项核对

1. 示例向本地虚拟伴侣请求启动应用。页面订阅气压，并在公开连接状态就绪后发出一次 `ready`。页面仅在前台限时保持亮屏，最多 20 秒，断开连接或离开页面会提前释放。
2. Rust 通过 XRING 的设备输入依次改变 MSPC120 模型的虚拟气压，每次等 SP 读完至少 10 组数据。这个等待覆盖固件里的八点平均、可能在途的样本和发布延迟。采样停滞时会报告超时。
3. 开发伴侣每轮只发一个 `{"kind":"read","ticket":"<八位十六进制编号>"}`。编号由本次进程生成，消息中没有气压。应用等**下一条** `subscribePressure` 回调，按 hPa 返回读数、编号和递增的计数。界面上的数字取自同一个回调。
4. 核对输出目录里的三份 JSON 和对应原厂屏幕 PNG。Rust 检查了会话、设备地址、包名、回复类型、编号、回调序号、1 Pa 容差、气压读取与双向 ACL 计数。ACL 计数包含同期通信，不代表协议包和消息一一对应。界面绘制也可能比回调晚。
5. 正常结束时断开示例的伴侣连接，并在同一会话还原之前的气压、温度输入。之后的设备操作会按需重新连接。输出目录必须是新路径以免覆盖证据。示例不会重新连接、重发或替代未收到的读数。

冷启动实测的三组读数为 1013.25、955.00 和 1013.25 hPa。
