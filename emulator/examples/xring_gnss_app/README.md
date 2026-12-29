# Fix Lab · 本地定位链路诊断

Fix Lab 通过小米公开的 [system.geolocation](https://iot.mi.com/vela/quickapp/zh/features/system/geolocation.html) 接口显示位置和回调次数，用 [system.brightness](https://iot.mi.com/vela/quickapp/zh/features/system/brightness.html) 保持亮屏。应用只读取虚拟手表的定位结果，不使用网络和宿主位置。

## 准备

从 VelaLab 工作区根目录开始。先创建、启动并配对实例 `devs`。实测机型为 Watch S4 15 周年版 `o62m@3.1.115`。

Windows 实测用共享 AIoT Toolkit 2.0.5 和 CLI 默认工程的图标，直接构建 JS 版本。

```powershell
$project = New-Item -ItemType Directory -Path ".local/fix-lab"
Push-Location $project.FullName
velalab init quickapp --id org.velalab.gnss
Pop-Location
Copy-Item -LiteralPath emulator/examples/xring_gnss_app/src -Destination $project.FullName -Recurse -Force
velalab build $project.FullName
velalab device devs quickapp install (Get-ChildItem "$project/dist/*.rpk").FullName
velalab device devs quickapp launch org.velalab.gnss
```

也可用示例自带的 `package.json` 和 SVG 图标构建 JSC 版本。以下 Bash 命令使用 Inkscape、npm、AIoT Toolkit 2.0.5 和 @aiot-toolkit/jsc 1.0.7。`VL` 指向 CLI 的绝对路径。

```bash
D=$(mktemp -d)
cp -R emulator/examples/xring_gnss_app "$D/fix"
mkdir -p "$D/fix/src/common"
(
  cd "$D/fix"
  inkscape icon.svg --export-type=png --export-filename=src/common/logo.png
  npm install --ignore-scripts --no-audit --no-fund
)
"$VL" build "$D/fix" --output "$D/out"
"$VL" device devs quickapp list
"$VL" device devs quickapp install "$D"/out/*.rpk
"$VL" device devs quickapp list
"$VL" device devs wake
"$VL" device devs quickapp launch org.velalab.gnss
```

核对应用列表中版本码为 2。首次点 `Start` 或 `Once` 会请求定位权限。选择允许后若页面显示 `Stopped`，再点一次即可。拒绝权限后应停止测试。

`Start` 请求订阅，`Stop` 取消订阅。`Once` 调用单次定位并设 12 秒超时。离开页面或达到显示时限时，应用解除常亮，停止订阅并忽略迟到回调。显示时限分别为 45 秒和 16 秒。

## 对照步骤

点击 `Start`，确认 `Waiting` 后在 45 秒内执行下列命令。等待用的是宿主时间。若主机运行缓慢，可用 `hardware` 查看定位采样计数。

```bash
"$VL" device devs hardware gnss 12345670 -141234560 567 200 600
sleep 4
"$VL" device devs hardware
"$VL" device devs hardware gnss -23456780 130987650 -365 347 2150
sleep 4
"$VL" device devs hardware
"$VL" device devs hardware gnss-off
sleep 4
"$VL" device devs hardware
```

点击 `Stop`，稍候可通过 Rust 的 `XringDiagnostics::gnss_powered` 检查接收器是否关机。测试单次定位时，在单独一次开机后提交第二组输入，点 `Once`，看完结果后执行 `hardware gnss-off`。输入会在本次 QEMU 会话内保持，直到再次更改。它不强制接收器开机。各项单位见[传感器参数](../../../docs/SENSORS.md#参数)。

## Windows 实测 · 2026-12-28

在两次独立开机中分别验证了订阅和单次定位。用 `device devs logs --source quickapp` 可以查看原厂运行时打印的回调内容。`hardware` 的定位采样次数只表示接收器生成的有效样本数。

| 首组输入，连续订阅 | 第二组输入，单次定位 |
|---|---|
| ![订阅回调](../../../docs/screens/o62m-gnss-subscribe.png) | ![单次定位](../../../docs/screens/o62m-gnss-once.png) |
| 纬度 12.34567，经度 −141.23456，高 56.7 m，速度 2.00 m/s | 纬度 −23.45678，经度 130.98766，高 −36.5 m，速度 3.47 m/s |

该版本有三项实测行为。

- 撤去信号后停止收到有效位置，页面保留最后一次回调。再次送入有效信号，仍在订阅的应用继续收到位置。
- 固件会融合气压。以 −36.5 m 开机定位后，只换 GNSS 高度时应用仍显示 −36.5 m。把气压从 101325 改为 100640 Pa，应用返回约 20.64 m，恢复气压后又回到 −36.5 m。
- 速度为 0 时，该版固件打印 `gps member is not normal`，应用收不到新位置。保持航向为 0，仅把速度改为 1 cm/s 即恢复回调。界面仅显示一位小数，日志中可见 0.00977 m/s。模拟器如实传入零速。

## 接收器分组

原厂传感器核按 CRLF 分隔接收器记录，独立的 GST 精度语句未被转发，曾导致订阅停在 `Waiting`、单次定位超时。模拟接收器把同一时刻的最后一条 GSV 和 GST 用 LF 分隔，整组以 CRLF 收尾。两条语句各有校验和。这样在 RMC 发出定位结果前，固件能够解析水平和垂直精度。可对照 [open-vela GNSS 驱动](https://github.com/open-vela/nuttx/blob/dev/drivers/sensors/gnss_uorb.c) 对分隔符和 GST 的处理。未修改原厂固件或向应用注入回调。
