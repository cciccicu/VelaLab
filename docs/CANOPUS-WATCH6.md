# REDMI Watch 6 的 Canopus 开发验证

适用于 VelaLab 原厂固件模拟器的大陆 `p65@3.100.031`。以下是 [Canopus 开源开发版](CANOPUS-DEVELOPMENT.md)的额外实测，单独统计。公开 Manager 2.1.1 的 11 个候选目标中没有这款手表。没有在实体手表或 Windows 上执行。

## 固件与来源

- 原厂 AP 与 [cc4eb43 目标包](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/targets/redmi-watch-6-3.100.031/target.toml)的 SHA-256 均为 `ad3701867dd2c6a74cfefd2f8506269471822a521479c92825c9d26558a13620`。目标为 `redmi-watch-6-3.100.031`，安装器目录名为 `redmi-watch`，表盘资源键为 `xmrw6`，三者用途不同。
- Debian LLVM 19.1.7 下，原版构建脚本默认 `-Os` 的常驻大小为 193172 字节。上游校验器因超出 192512 字节预算拒绝。仅对这一精确目标，在首次调用[原版脚本](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/scripts/build_canopus_supervisor.sh#L72)前选择其支持的 `CANOPUS_SUP_OPT=-Oz`。保留原脚本、预算和验证流程。实际常驻 187060 字节，模块 125536 字节，校验通过，Supervisor SHA-256 为 `952263e368c4f5c6862d5a2cfd2673caf518bbbc18f02cfdd58d80fbace1a081`。
- 另在同一份经核对的源码归档和上游工具下，使用 LLVM 23.1.0 与 `-Oz`，原脚本得到 121720 字节的模块，常驻大小为 183190 字节，上游校验通过。本次设备运行使用 LLVM 19 的表盘。
- 原型从固定源码构建和使用同一修订、相同工具链生成的独立资源目录，两条路径都得到 625092 字节的开发版表盘。ID 为 `000000000031`，版本码 65537，SHA-256 为 `bd264b9a487e4a6aedadbe8dbd4df404a76016a612d9ffc8bb5eff6e61ed2515`。只有原型自行核对归档的路径记录了源码修订。
- 未扩展到国际版或其他固件。上游脚本对 3.100.043 明确报告 `supervisor platform ABI is not production-complete`，保留该限制。公开版表盘查询仍按固定发布清单拒绝此资源键。

## 在临时模拟器中复核

准备已启用 Guest Tools、开发初始化的大陆 3.100.031 实例，以下称为 `watch6`。安装[构建依赖](CANOPUS-DEVELOPMENT.md#构建开源开发版-manager)。从仓库根目录使用同一 `VELALAB_HOME`。下面第一组命令可在实例关机时执行。若模块工具未安装，可在最后一条命令中显式加 `--prepare-tools`。

```sh
velalab device watch6 canopus dev resolve
PATH=/usr/lib/llvm-19/bin:$PATH CC=clang velalab device watch6 canopus dev prepare-developer
velalab device watch6 canopus dev prepare-project examples/canopus/meter
```

正常开机和配对后，用全新开发实例进行首次运行。先看设备屏幕与配对服务的实际状态。若仍有配对提示，请先确认并分别核对应用、表盘和 Guest Tools，再决定是否继续。不要因宿主报告蓝牙已连接就假设所有操作均已就绪。

```sh
velalab device watch6 canopus dev check-services
velalab device watch6 canopus dev develop examples/canopus/meter
velalab device watch6 canopus dev probe
```

若要构建 Hydration，使用 `examples/canopus/hydration` 的独立副本，在 `Canopus.toml` 的 `[targets].include` 中加入 `"redmi-watch-6-3.100.031",`。使用包含这一目标的 SDK，例如 `0.2.1+cc4eb43`。旧 SDK 不认识新固件，保留原始示例清单，避免已有工程改变支持范围。

## 两台原厂固件模拟器的结果

### 独立开发资源与 Hydration

1. 系统约 108.3 秒开机，首次服务查询正常。接着执行 `develop`，表盘传输约 48.0 秒后返回等待 MASS ACK 时 SAR 会话重置，序号 60。保留失败回执，未再次发送。屏幕显示 AstroBox 配对请求，应用和表盘查询失败，Guest Tools Info 超时。单独检查开发版 Manager 仍确认实际表盘及文件摘要。
2. 当时未记录控制器是否仍有待配对对象，不能由界面判断是否发生了新请求。手动确认一次后看到“安装 Canopus”页面。服务独立复核正常，表盘从十个变为十一个。单独请求 `resume developer`，42.6 秒后确认精确 CPC2 目标，额外唤醒两次。再次 `probe` 得到匹配的目标和空模块列表。
3. 在同一次开机中，显式构建上面的 Hydration 副本，约 3.5 秒生成 11776 字节单目标包。部署约 4.6 秒，表盘和模块回读、启用、激活均确认。
4. 打开模块时五次不同的点击均已发出，但切页观察达到 60 秒上限，返回超时。独立截图观察到“喝水记录”，未重复点击“打开界面”。在该页按一次“记录一杯”，控件树从 `0 / 8` 变为 `1 / 8`，私有文件 `cups` 的单字节为 1。再次查询确认 `lab_water` 已激活，应用、表盘及 Guest Tools 正常。

### 原型从固定源码构建并直接运行 Meter

1. 在另一台新建的 3.100.031 实例上，复用已经验证的源码归档及上游工具的 Cargo 输出，使用 Debian LLVM 19.1.7。关机时构建并缓存开发版表盘约 149.5 秒。Meter 预检约 3.8 秒，项目和实例目标一致，`supervisor_target` 仍为空，没有生成模块。
2. 共享宿主负载较高，开机约 205.9 秒。尚未安装 Manager，蓝牙已连接但屏幕仍显示 AstroBox 配对请求。此时只读查询 QMP 的 `/machine/btss` 下 `pending-just-works-peer`，四次采样均为空。单独确认一次后返回原厂表盘。触摸前后应用、表盘和 Guest Tools 查询都正常，没有观察到新的待配对对象。
3. `develop examples/canopus/meter` 未指定目标，约 88.9 秒完成表盘安装、文件核对、一次安装点击、两次额外唤醒、CPC2 确认、模块构建、部署、启用和激活。监督服务报告框架修订 1、`max_l2_payload=2048`，目标与实例一致。生成的 portable 包为 7680 字节，计数文件 `starts` 读到 1。
4. 在这台实例的同一次开机中，再次核对开发版表盘 SHA-256 和 CPC2 服务，部署第一台实例的 Hydration 产物，单独启用和激活。独立查询确认 `lab_meter` 与 `lab_water` 均为 `active`，`activation_error=0`。应用为零个，表盘十一个，Guest Tools Info 正常。

针对第一次开机的切页超时，另用按[切页进度计算观察时间](CANOPUS-DEVELOPMENT.md#从-manager-打开已激活模块)的原型，在第二台实例执行 `open lab_water`。约 38.0 秒后确认“喝水记录”。五个不同入口各点击一次，列表中两个模块均显示运行中。进入页面后单独按一次“记录一杯”，控件树从 `0 / 8` 到 `1 / 8`，文件 `cups` 也为 1。此次运行未达到原先的总时限。另用单元测试验证接近 60 秒时发出的动作仍有切页观察时间，并且不会越过总截止点。

两次运行的配对现场和宿主负载不同。第二次成功不能证明手动确认配对提示可以解决第一次的传输故障。原型不会根据这些观察自动点击配对页面、重传安装包或重启实例。
