# GMF 表盘的编译与运行

Windows x64 下用 VelaLab 的 [Rust 编译器](../compilers/watchface/README.md)构建，再通过模拟器的虚拟蓝牙安装到原厂固件。以下记录对应 2026 年 12 月 28 日。输入格式见 [GMF 工程说明](../compilers/watchface/AUTHORING.md#gmf-wfdefjson)。

以下大小和截图对应当时的编译器。新版会重新编号和复用共享资源。分组、参数跳转和 [Relay](../examples/watchface/relay/wfDef.json) 的实测见[表盘验证记录](WATCHFACE-VALIDATION.md)。

## 复现 RouletteS3

下载 [xiaomi-watch-s3-diy 的对应版本](https://github.com/thecoolboyhan/xiaomi-watch-s3-diy/tree/15084b0ccfb6e657768835c3d28cd01c553bbbb8)，保留 `project/ws3` 内的工程与图片目录。以下命令在上游仓库根目录运行，假定 `velalab` 已加入 PATH，`s3` 是一台已开机且配对完成的 Watch S3，测试 ID 尚未占用。

```powershell
velalab build project/ws3/wfDef.json --target xmws3 --id 921335671 --output out
velalab device s3 watchface install out/wfDef.face
velalab device s3 watchface list
velalab device s3 wake
velalab device s3 screenshot out/roulette.png
velalab device s3 tap 358 125
velalab device s3 widget-tree
```

点击前确认当前表盘为 RouletteS3_v74，首次启动的系统引导已完成。若未选中目标表盘，可执行 `velalab device s3 watchface set 921335671`。页面转场结束后再取控件树。

## 运行结果

| 原厂固件 | 工程与表盘 ID | 观察到的结果 |
|---|---|---|
| Watch S3，`n62` 4.8.0 | RouletteS3_v74，`921335671` | 395,529 字节。设备列为当前表盘，内外圈、日期和时分秒可见，时间与刻度变化。四处点击分别打开系统页面。 |
| 小米手环 11，`q66` 4.100.179 | [长续航表盘](https://github.com/xaiojie/band11-lab/tree/6a19718615223102ab5dfc0645c992d9a2369bd6/watchface/template)，`921335670` | 18,902 字节。时、分和冒号在同一组，步数显示为 0。切回后重启仍为当前表盘，校时前后分别看到 08:05 和 14:29。 |
| 小米手环 11，`q66` 4.100.179 | [深蓝额度](https://github.com/xaiojie/band11-lab/tree/6a19718615223102ab5dfc0645c992d9a2369bd6/watchface/keyface/build)，`921335671` | 502,412 字节。安装后自动选中。校时后时钟由 17:50 更新至 08:05。画面包含额度图案，本次未验证联网更新。 |

三份表盘的设备读回版本码均为 65536。ID 按实例分配。两份小米手环 11 工程均以 `--target xmb11` 编译。

Watch S3 上每次从表盘点击，转场后读取控件树，再按上键返回表盘。坐标使用 466 × 466 的原始屏幕像素。

| 点击坐标 | 系统页面 |
|---|---|
| 358, 125 | 天气，提示需开启天气同步 |
| 108, 111 | 活力指标 |
| 111, 345 | 元气值 |
| 236, 190 | 全天睡眠 |

## 编译与解包范围

同一版 Watch S3 源码中的 `minimal`、`daynight`、`daynight_v5`、`elder` 也通过编译和结构检查。这四份未安装。RouletteS3 解包后的秒针和分针刷新间隔各为 16 和 60000 毫秒，气温图集前四个阈值为 −20、−14、−8、−2。

另有一份 `reference/全功能数据_wfDef.json` 只有控件定义。单独复制为 `wfDef.json` 并配测试图片后，33 个顶层控件通过编译和解包，其中指针起始角为 −90°，扫角为 217°。此项只验证结构，未计入七份带完整素材的工程。上述记录均未验证息屏效果。
