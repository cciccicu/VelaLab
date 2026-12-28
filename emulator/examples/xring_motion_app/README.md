# Motion Lab

这个独立的小应用用于实测从 BES 或 XRING 惯性传感器到原厂 JS 运行时的整条链路。代码不读取 QMP，也不接收来自宿主的串口或网络消息。界面只显示 [小米 Vela 的 `@system.sensor` 公开 API](https://iot.mi.com/vela/quickapp/zh/features/system/sensor.html) 返回的三个数以及回调计数。等待首条数据时保留 `--`。按底部的状态按钮暂停或重新订阅，离开页面时退订。

## 构建

准备好 VelaLab、Node.js 和 npm。示例使用 Node 24.22.3、npm 11.19.1、aiot-toolkit 2.0.5、@aiot-toolkit/jsc 1.0.7。`VL` 设为本机已编译的 VelaLab CLI 的绝对路径。从VelaLab 工作区根目录 开始，把应用源码拷贝到独立目录再编译。图标为示例本身的矢量源文件，可用 Inkscape 导出 96 × 96 PNG。

```bash
D=$(mktemp -d)
cp -R emulator/examples/xring_motion_app "$D/motion"
mkdir -p "$D/motion/src/common"
(
  cd "$D/motion"
  inkscape icon.svg --export-type=png --export-filename=src/common/logo.png
  npm install --ignore-scripts --no-audit --no-fund
)
"$VL" build "$D/motion" --output "$D/out"
```

## 在隔离的开发实例上验证

先按[开发设备说明](../../../docs/BUILD.md#新建开发设备)创建、启动并连接 S4 实例 `t1s`，通过 `quickapp list` 核对后台首次安装已结束。不要在应用被原厂后台登记时强制下发。固件可能回报 `InstallFailed`，实测原因为 `installation is running, please wait`。要在列表稳定后再单独执行安装。之前已安装本应用时，可先卸载测试包，保留其他应用。

```bash
"$VL" device t1s quickapp list
"$VL" device t1s install "$D"/out/*.rpk
"$VL" device t1s quickapp list
"$VL" device t1s wake
"$VL" device t1s quickapp launch org.velalab.motion
"$VL" device t1s sensor
"$VL" device t1s sensor acceleration 0 0 1000
"$VL" device t1s widget-tree
"$VL" device t1s screenshot flat.png
"$VL" device t1s sensor acceleration 600 -800 250
"$VL" device t1s widget-tree
"$VL" device t1s screenshot tilted.png
"$VL" device t1s sensor acceleration 0 0 1000
```

逐组操作。每次输入后需等待固件经过采样、批处理及回调，再观察读数。用 `device t1s sensor` 查看采样计数，用 `widget-tree` 核对页面读数。息屏后用 `wake` 唤醒。应用所在板型和传感器安装方向会影响轴顺序和正负号。Windows 的原厂固件实测见[传感器输入](../../../docs/SENSORS.md)。


### 交互式振动控制器测试

当前示例为 1.1，内部版本 2。在 1.0 的暂停按钮上增加一次 [公开 `@system.vibrator` 短振](https://iot.mi.com/vela/quickapp/en/features/system/vibrator.html)。先用 `widget-tree` 取得 `Live` 文本的当前边界，在玄戒设备上通过 Rust 的 `XringDiagnostics` 查看振动计数。点一次下方按钮后检查页面进入 `Paused`，再取一次振动计数。成功投递触摸、应用暂停、控制器收到启动命令和其播放定时结束是四个不同的观察点。按住时长可用 200 ms。不要在开机振动正在播放时取基线。

实测 S4 上传并读回了 2678 字节波形 RAM。一次短振触发第 2 号序列，`haptic_effects` 和 `haptic_completed` 都由 1 变成 2，`haptic_duration_us` 为 25500。这个值来自虚拟设备按序列范围、循环次数和采样率计算的时长。没有实体马达或力反馈。
