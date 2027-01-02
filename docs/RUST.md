# 接入 VelaLab Rust 库

按用途选择 [Cargo 工作区](../Cargo.toml) 中的包。开发工具可直接调用工程、编译器或模拟器接口。[CLI](../apps/cli/src/) 和 [模拟器 MCP](../apps/emulator-mcp/src/) 各自处理参数和响应，窗口程序可直接使用 Rust 类型。

## 实例、运行和存档

- `Host::instances_dir()` 返回实际使用的实例目录。`Host::devices()` 对每条记录分别返回实例或读取错误。只读查询通过每次启动的 `ready` 文件锁识别管理进程。Guest Tools 通信和快应用操作互斥均通过管理进程完成，客户端无需向运行目录写入锁文件。无法查看宿主进程统计或连接回环端口时分别查看 `Overview.issues` 和 `Status.worker_error`。
- `Device::start` 和 `restart` 由管理进程写入运行文件。写入权限不足时，`OperationError::classify` 返回 `ErrorCode::PermissionDenied`，消息包含失败操作和路径。`Device::stop` 无需实例目录写权限。强制停止以 `Stopped.reason` 为准，`Exit.requested` 只记录可观察到的退出请求。
- `Host::firmware_cache` 返回按下载文件去重的清单，`remove_cached_firmware(board, version)` 返回清理结果。
- `Device::offline` 返回关机独占句柄。用 `data_partition()` 选择用户数据卷，`files` 读取，`edit_files` 批量写入。克隆和重置分别使用 `clone_to`、`factory_reset`。重置成功后仍需查看 `cleanup_error`。详见[关机存储](OFFLINE.md)。
- `Session` 负责 `pause`、`resume` 和 `nsh_commands`。需要绑定指定启动代次时使用 [`set_execution`](PAUSE.md)。`Probe::paused()` 和 `screen_state()` 分别表示虚拟 CPU 和屏幕状态。
- [`velalab_canopus_development::execute(&device, action)`](../crates/canopus-development/src/lib.rs) 负责跨版本准备与部署。失败时查看 `Result` 和分步报告的 `error`。基础设备库不依赖工程构建器。
- [官方模拟器](OFFICIAL.md) 使用独立 Node.js 模块。它的 SDK 镜像、设备、调试器和会话不会参与原厂实例选择。

## 从工程到产物

| Rust 包 | 接口 |
|---|---|
| [velalab-project](../crates/project/) | 用 `init::init` 在已有目录中创建工程，`detect_projects` 只列出一个工程根目录的入口，`select_project` 选定入口。通过 `toolchain` 检查或显式安装工具，`build::build` 只构建产物 |
| [velalab-toolchain](../crates/toolchain/) | 宿主工具检查、EasyFace 本地版本管理、Cargo 工作区定位与进程执行 |
| [velalab-paths](../crates/paths/) | `home`、`instances`、`firmware_cache` 和 `toolchains` 解析用户数据路径 |
| [velalab-quickapp](../compilers/quickapp/) | `build` 调用官方构建器并返回 `StagedRpk`。持有该对象期间可读取其 `path`，释放时清理临时目录。`managed` 管理跨工程共享的 Toolkit 和 JSC |
| [velalab-canopus](../compilers/canopus/) | `sdk::Request` 指定清单和 SDK，`sdk::targets` 查询固件目标，`sdk::check` 检查环境，`compile` 编译并打包 |
| [velalab-watchface](../compilers/watchface/README.md#在-rust-中调用) | `EntryFormat::detect` 按文件名识别四种入口，`validate_project` 返回工程根目录。`targets` 列出资源目标及能力，`project_targets` 按工程筛选。使用 `compile_for_target` 构建，`inspect` 检查 |
| [velalab-artifacts](../crates/artifacts/) | `inspect_artifact` 离线读取 RPK、表盘或 Canopus 包 |
| [velalab-emulator](../emulator/src/lib.rs) | `Host` 管理实例目录，`Device` 管理一台实例，`Session` 操作一次运行中的设备。用 `install::deploy_resource` 把已有产物部署到指定实例 |

`init::init(root, options)` 接受 `init::InitOptions::QuickApp`、`Watchface` 或 `Canopus`。快应用传 `package` 和 Toolkit 设置，表盘传 `id` 与 `target`，Canopus 另可指定模板和 SDK。`BuildOptions` 中的 `watchface_id` 和 `watchface_compiler` 仅用于表盘。`tool_version` 和 `tool_path` 指定构建工具，`output_dir` 指定产物目录。`build::BuildOptions::resolve` 优先使用传入的选项。VWF 的安装 ID 取自 `.vwf` 根元素，导入表盘的 ID 和默认构建目标取自工程配置。`toolchain::manage` 和构建器使用相同的工程工具选择。`ToolchainRequest.provider` 使用 `Provider::{Aiot, Rust, EasyFace, Canopus}`。`toolchain::check` 和 `install` 返回 `manage::Report`，从 `report.status` 读取就绪状态、版本、路径、缺项和来源（`Managed`、`External`、`Builtin` 或 `Custom`），从 `report.canopus` 读取 SDK 明细。`output_dir` 为 `None` 时默认发布到 `dist/`，快应用自定义命令保留自己的输出位置。

Windows 上，`toolchain::ToolchainRequest` 选择 `Provider::EasyFace` 时，`install` 的 `path` 是包含 `Compiler.exe` 的源目录。`check` 和构建阶段省略路径即可使用受管版本，指定路径时传入外部 `Compiler.exe` 文件。`version` 可指定完整文件版本。仅 FPRJ 支持该编译器，见 [EasyFace 工具链](CLI.md#easyface)。

`Project::default_target()` 返回表盘或 Canopus 工程在 `velalab.json` 中声明的目标。未声明目标或工程为快应用时返回 `None`。

需要实时显示外部编译器或工具安装日志时，用 `velalab_toolchain::process::with_output(report, operation).await` 包裹这次操作。回调 `report(stage, stream, text)` 接收阶段、`stdout` 或 `stderr` 和保留原始换行的文本片段，适合直接投递到消息队列。回调只在当前任务的操作期间生效，版本探测等内部查询不会推送。内置表盘编译器不启动外部程序，构建结果以返回的产物或错误为准。

以下两个函数相互独立。只构建时无需创建 `Host`。部署已有文件时无需准备构建环境。异步服务中，大目录扫描与大文件检查可移入 `tokio::task::spawn_blocking`。

```rust,no_run
use std::path::Path;
use anyhow::Result;
use velalab_artifacts::{Inspection, inspect_artifact};
use velalab_emulator::{Host, install};
use velalab_project::build::{BuildOptions, build};

async fn build_app(entry: &Path, out: &Path) -> Result<Inspection> {
    let options = BuildOptions { output_dir: Some(out.into()), ..Default::default() };
    let request = options.resolve(entry.into()).await?;
    let result = build(&request).await?;
    inspect_artifact(&result[0].path, None)
}

async fn distribute(host: &Host, path: &Path, names: &[String]) -> Result<install::Batch> {
    install::deploy_resource(host, install::ResourceKind::QuickApp, path, names, false).await
}
```

已有运行会话时可用 `session.install_resource(install::ResourceKind::QuickApp, path, false).await`，成功返回 `install::Installation`。`ResourceKind` 有 `QuickApp`、`Watchface`、`Canopus` 三种。安装器对同一份文件内容完成识别和类型核对，类型不匹配时不发送。批量部署按请求顺序返回 `Batch.devices`，逐项检查 `outcome`。`Installation.status` 为 `InstallStatus::Skipped`（内容相同，未发送）、`Accepted`（已接受，尚未确认目标状态）或 `Confirmed`（读回目标状态）。`details.reboot_required()` 返回可选的重启要求。最后一个参数为 `true` 时要求在线核对 RPK 或表盘。`verification` 报告文件数和字节数。快应用的 `details` 为 `InstallDetails::QuickApp { package, version, observed }`。前两项是 RPK 的目标，`observed` 为设备实际读到的登记，未列出时为 `None`。跳过时也会给出读到的登记。

批量部署中单台失败时查看 `install::Failure` 的 `receipt`。设备接受安装后若在读回期间复位，`FailureReceipt::Readback` 会保留已收到的回执。模块明确拒绝操作时为 `FailureReceipt::Rejected`。`install` 也导出 `ModuleAck` 和 `ModuleError`。单台安装、卸载、切换表盘和 Canopus 模块操作失败时直接返回 `install::Failure`。读取 `error.cause.code` 判断原因，`error.receipt` 取得已知回执。

## 读取设备画面

当程序位于安装根目录下的 `bin/` 或 `libexec/` 时，可用 `local_host()` 读取已运行设备的当前页面。

```rust
use velalab_emulator::local_host;

async fn page_text(name: &str) -> anyhow::Result<Vec<String>> {
    let device = local_host()?.device(name)?;
    let tree = device.session()?.inspect().await?;
    Ok(tree.nodes.into_iter().filter_map(|node| node.text).collect())
}
```

## 查询和长期配置

[库入口](../emulator/src/lib.rs) 导出 `Host`、`Device` 和 `Session`。`device.identity()` 给出实例 ID、机型和固件等创建时确定的资料。`device.config()?` 读取已保存、可修改的设置。`device.status().await?` 读取轻量运行状态，供窗口刷新和订阅。打开详情页时再做综合查询。`status.probe` 有值时用 `probe.screen_state()` 区分 `ScreenState::Off`、`AlwaysOn`（息屏表盘）和 `Awake`。`panel_visible` 仅表示面板有显示。实况查询携带原厂屏幕服务的只读采样，见[息屏实测](SYSTEM_SETTINGS.md#从实况区分息屏显示和完全关屏)。新增的内部采样使外部 Rust 调用者不能再用结构体字面量构造 `Probe`。从状态回执获取它。序列化仍保留原硬件字段，从 JSON 反序列化的 `Probe` 不包含这次采样，不能据此还原 BES 的息屏表盘状态。

```rust,no_run
use velalab_emulator::{Device, OverviewOptions};

async fn report(d: &Device) -> anyhow::Result<()> {
    let view = d.overview(OverviewOptions {
        storage: Some("/data".into()),
        ..Default::default()
    }).await?;
    if let Some(host) = view.resources {
        println!("QEMU {}  RSS {} B", host.pid, host.rss_bytes);
    }
    for (item, error) in view.issues {
        eprintln!("{item}  {error}");
    }
    Ok(())
}
```

`overview` 还可按需取 `tasks`、`registers` 和 `gdb_script`。`session.host_resources()` 不需要固件应答。`quickapps`、`canopus_status` 和 `overview` 都保留可得结果，`issues` 按项目记录 `OperationError { code, message }`。用 `code` 分支处理，用 `message` 展示原因。伴侣未连接时，快应用的 `registered` 为 `None`。程序、任务与最近页面事件可以独立读取。需要内置伴侣时，断开连接的查询和修改都报告 `ErrorCode::CompanionDisconnected`。只有启动同步和显式连接能建立连接。主动切回内置伴侣用 `session.companion().connect().await?`。

## 实例管理

[Host、Device 和 Session](../emulator/src/lib.rs) 都能克隆。外部程序通过 `Host::at_root` 指定[安装根目录](BUILD.md#程序与数据目录)，实例和固件缓存由 `VELALAB_HOME` 或系统用户目录决定。需要分别指定模拟器管理程序、QEMU 可执行文件和实例目录时使用 `Host::new`。只有启动实例时才会创建管理进程。已有实例可以直接打开。

```rust
use std::path::Path;
use velalab_emulator::{Device, Host};

fn open_band(root: &Path) -> anyhow::Result<Device> {
    let host = Host::at_root(root)?;
    host.device("lab9")
}
```

`host.devices()?` 按实例标识排序，每项为 `Result<DeviceInfo, DeviceIssue>`。单个实例配置损坏时可显示 `DeviceIssue.instance` 和 `message`，其余实例仍可使用。

`device.instance()` 和 `DeviceInfo.instance` 是用于命令与目录的 ASCII 实例标识。`DeviceInfo.display_name` 和 `device.config()?.display_name` 是显示名称。创建或停机更新时设置 `ConfigUpdate.display_name` 即可指定中文名称，改名不会改变标识。未指定名称时显示实例标识。`DeviceInfo.model` 是机型代号（如 `n66`），`model_name` 是设备型号名称。

存档身份由模拟器内部校验。删除后复用原标识新建实例，旧的 `Device` 句柄会收到 `InstanceError::Replaced`，应重新选择并打开实例。改显示名称不会改变存档身份。

| 需求 | 调用 |
|---|---|
| 机型能力 | `MODELS` 包含每个板型。`Model::presets(false)` 只列标准版，传 `true` 展开全部。`Model::resolve(id)` 接受板型代号或 AstroBox 资源 ID。`model.variant()` 返回标准板型、版本名称和是否放入高级选项，`model.variants()` 枚举同系列板型。`Model::find(board)` 只查确切板型，`Model::from_identity(identity)` 核对代号、产品和固件版本。`device.model()` 返回预设，`device.firmware()` 返回实例选定的版本、下载地址和该版本的 `quick_app_note` |
| 实例管理 | `host.devices()` 列出实例，`host.device(name)` 打开指定实例。`host.create(board, version, name, ota, Default::default()).await` 从原厂全量 OTA 创建实例 |
| 电源与诊断 | `device.start(options)`、`stop(force)`、`restart(force, options)`、`status()` 均为异步。启动和重启返回 `Started`，从 `started.status` 读取当次状态。普通启动传 `StartOptions { wait: true, wait_timeout: None, debug: false }`。调试启动可从 `Status.debug` 取得端口，用 `session.serial_shell(command).await` 读取 NSH 回显。停机后 `delete()` 删除实例及其存档 |
| 日志 | 同步调用 `logs(lines)` 读串口和宿主日志，`Logs.session` 和 `Logs.running` 标明日志所属的运行及其是否仍在运行。`read_log(LogSource::Quickapp, lines, false, None).await` 读快应用输出和 JS 调用栈，`LogSource::System` 读系统日志。第三个参数为 `true` 时先筛选错误，再取最近 `lines` 条 |
| 硬件输入 | `device.model().hardware()` 查询支持项与范围，`session.hardware().await` 读取当前输入和采样数，`session.set_hardware(input).await` 设置 `HardwareInput`。`hardware::InputSpec` 描述范围、单位和分量。`HardwareReading.value` 按 `HardwareValue` 枚举读取，GNSS 仅报告信号。详见[传感器](SENSORS.md) |
| 实时画面 | `session.frame().await` 获取一帧，`session.subscribe_frames().await` 持续接收原始画面 |
| 截图 | `session.screenshot(None).await` 保存当前画面至调用进程工作目录的 `screenshot.png`。`session.screenshot(Some(path)).await` 只保存至指定路径。仅需内存中的 PNG 时使用 `session.frame().await?.png()?` |
| 亮屏 | `session.wake().await?` 通过 Guest Tools 在固件界面线程调用 `screen_turn_on`，确认屏幕已进入可交互状态。已亮屏时 `Wake.sent` 为 `false`。从息屏表盘唤醒也走同一个入口。无需 GDB，调试服务未启用时无法请求亮屏 |
| 触摸 | `session.touch_down([x, y])`、`Touch::move_to([x, y])` 和 `Touch::up()`，或直接使用 `tap`、`swipe`。测试触摸唤醒手势时显式发送相应输入 |
| 手表按键 | `session.button(velalab_emulator::Button::Home, 100).await` 按压上键或表冠 100 毫秒，`Button::Down` 对应下键。可用按键见 `device.model().buttons`，支持旋转时可调用 `session.crown(steps).await`。仅在芯片调试时使用 `session.raw_xring_crown(counts)` 注入光学传感器计数 |
| 快应用 | `session.quickapps(None)` 查全部，`session.quickapps(Some(package))` 查单包。`session.registered_apps()` 只读伴侣登记。用 `launch_app`、`stop_app`、`restart_app`、`uninstall_app` 分别控制生命周期 |
| 设备时钟 | 每次开机自动校时一次。用 `session.set_time(time, None).await?` 发送 `chrono::DateTime<FixedOffset>` 和宿主时区。默认读取并沿用设备时制，服务未配置或属性缺失时交给固件决定。传 `Some(HourCycle::H12)` 或 `Some(HourCycle::H24)` 显式切换。返回已入队的时间字符串。用 `session.hour_cycle().await?` 读回时制，未发布返回 `None`，缺少 Guest Tools 会报错 |
| 表盘 | `session.watchfaces()`、`set_watchface`、`uninstall_watchface`。安装用 `install_resource`。`Watchface.version_code` 为 `Option<u64>`，缺失时无法确认同 ID 的更新已生效 |
| 原生模块 | `session.canopus_status()` 汇总设备文件、运行节点、Supervisor 应答和模块列表。安装、启用、激活和移除分别请求。`switch_module_generation(id)` 切换到另一代（可能是取消过的新版本），`cancel_pending_module(id)` 取消待生效切换 |

需要报告创建进度时，调用 `host.create_with_progress(board, version, name, ota, config, report).await`。`report` 接收 `CreateProgress`，可能在下载任务或镜像工作线程上被调用。`Download` 提供接收字节数、可选的总字节数和每秒字节数。`finished` 表示下载结束，此次速度为平均值。只有创建调用成功返回才表示设备已保存。

创建时用 `board` 指定板型代号或 [AstroBox 资源 ID](DEVICES.md#astrobox-资源-id)。共用 ID 选择标准版。Rust 的 `version: Option<&str>` 传 `None` 选择默认固件。`ota: Option<&Path>` 传 `None` 时使用本地缓存，缺少对应文件时下载。可用 `Some(path)` 显式指定本地全量包。新实例不预装快应用。玄戒输入有[传感器、表冠、显示等 Rust 示例](../emulator/examples/)。

```rust
use velalab_emulator::{InstanceIdentity, Host};

async fn create_lab(host: &Host) -> anyhow::Result<InstanceIdentity> {
    host.create("q66", Some("4.100.211"), "lab", None, Default::default()).await
}
```

由 `device.model()` 取 `screen`、`shape`、`corner_radius` 和 `buttons`。`model.visible_span(y)` 返回该行落在[屏幕轮廓](DEVICES.md#屏幕形状与遮罩)内的横坐标区间，包含起点且不包含终点。坐标及 RGB 缓冲区仍使用完整矩形。RFB 的行对齐已由宿主处理，212 像素和 466 像素宽的画面无需二次裁切。

## 设备系统设置

`device.config()` 管理宿主保存的实例选项。`device.settings_catalog()?` 按实例选定的固件列出设置、值域与写权限，关机或未安装 Guest Tools 时可用。实际读写通过 [`session.settings()`](../emulator/src/guest/controls/settings.rs) 访问，需要启用 Guest Tools 并以调试模式启动。分组句柄借用当前 `Session`，不持有调试通道。

```rust
use std::time::Duration;
use velalab_emulator::settings::{Setting, SettingKey, ScreenTimeout};

let catalog = device.settings_catalog()?;
let settings = session.settings();
let target = Setting::ScreenTimeout(ScreenTimeout::Milliseconds(20_000));
let before = settings.read(SettingKey::ScreenTimeout).await?;
if before.live? != Some(target) {
    let receipt = settings.write(target).await?;
    let observed = settings.wait_published(&receipt, Duration::from_secs(10)).await?;
    assert!(observed.matches(target));
}
```

- `list()` 按当前固件给出可读项、写权限、可选值及 `can_commit`。息屏可选 `Automatic` 或毫秒值，返回表盘用 `ReturnHomeMs`。本地时段用从午夜起算的分钟数，可以跨日。详见[分固件能力表](SETTINGS_CATALOG.md)。
- `read` 与写入回执的 `observed` 独立保留 `live` 和 `published`。每项区分有值、未设置和读取失败。默认值可能从未发布。写入只调用一次固件设置函数。
- `wait_published` 只观察本次启动，期限按宿主时间计算。失败时 `PublicationError` 带最后一次读数 `last` 和原因 `cause`。定时器运行、属性发布和屏幕实际变化可以发生在不同时间。
- CLI 与 MCP 使用 `write_and_save`。一次写入后沿用当前连接，等待属性发布后才请求全库提交。发布等待沿用设置请求的 16 秒宿主时间上限，失败返回最后读数。返回 `None` 表示固件自行保存。
- 使用独立写入接口并需要立即保存时，先核对目标属性，再显式调用 `settings.commit().await?`。它提交**全库**待写项。`Commit::Confirmed` 表示数据库报告成功，`Submitted` 表示请求已发送且固件不提供确认。详见[系统设置](SYSTEM_SETTINGS.md)。

## 硬件调试

`session.peripherals().await?` 查询运行中挂载的显示、振动、光学、PCM 和独立扬声器能力。只读查询不唤醒设备。设备不支持某项时返回 `Unsupported`。各状态的 `boot_generation` 代表固件启动代次，只在同一次运行、同一代次内比较计数。

| 入口 | 读写内容 |
|---|---|
| [`session.display_status().await?`](../emulator/src/hardware/output.rs) | 可见性、面板空闲模式、原始亮度码、合成帧数。控制器明细由 `PanelTransfer` 区分。空闲标记本身无法判断正在显示哪个表盘，合成帧数也不等于应用 FPS |
| `session.haptic_status().await?` | 触发、完成、提前停止和拒绝次数。最近播放的 `last` 与最近拒绝的 `last_error` 独立。时长按设备微秒计，无限循环没有标称结束时间 |
| [`session.optical()`](../emulator/src/hardware/optical.rs) | `status()` 查看接收通道、时隙、水位、读取量和溢出。`enqueue_samples(&words)` 整批提交带通道标记的 32 位转换字。`set_signal(rate_hz, &samples)` 循环输入 24 位 ADC 计数，`clear_signal()` 停止循环并保留 FIFO 中已有的数据。两种输入互斥 |
| [`session.audio()`](../emulator/src/hardware/audio.rs) | `status()` 查看麦克风、输入队列、内置 DAC 和可选扬声器。`feed_microphone(format, pcm)` 提交完整帧，`clear_microphone()` 清空未消费的输入。已经开始传输的一帧会继续传完 |

```rust
use velalab_emulator::hardware::audio::{PcmFormat, PlaybackPort};

let audio = session.audio();
let format = PcmFormat { sample_rate_hz: 16_000, channels: 1, bits: 16 };
audio.feed_microphone(format, pcm).await?;
let port = PlaybackPort::InternalDac;
audio.set_capture(port, true).await?;
let first = audio.playback_since(port, None).await?;
// 在此期间让设备播放音频。
audio.set_capture(port, false).await?;
let rest = audio.playback_since(port, Some(&first.next)).await?;
```

PCM 为小端、有符号、声道交错数据。16 位样本占 2 字节，24 和 32 位占 4 字节。录音启动前可预填，格式不匹配时查看 `microphone.queue.mismatch`。输出捕获默认关闭，`SpeakerI2s` 可单独控制。读取不消费数据，返回半开区间 `[first, next)` 和 `lost_frames`。关闭保留窗口，重新开启、采样格式切换或设备复位后用 `None` 重新读取。

## 虚拟伴侣

[`session.companion()`](../emulator/src/phone.rs) 模拟手机侧操作。内置连接通过 `connect()` 和 `disconnect()` 显式切换。发送和主动查询都返回 `phone::Queued`，其中 `before` 是发送前的收包游标，`link` 是连接代次。

```rust
use velalab_emulator::phone::Query;

let phone = session.companion();
let queued = phone.request(Query::Battery).await?;
let batch = phone.events(Some(&queued.before)).await?;
let next = phone.events(Some(&batch.cursor)).await?;
```

`events(None)` 读取保留的历史，断开后仍可读。收包可能延后，也可能来自其他请求，检查 `missed`、事件的 `link`、服务和回复内容。同一运行内重连会保留历史，跨运行游标失效。

- 通知用 `post_notice` 和 `withdraw_notice`。天气数据用 `send_weather`。地点用 `request_weather_locations`、`add_weather_location` 和 `remove_weather_location`。温标和预警用 `request_weather_config` 和 `set_weather_config`。
- 系统消息用 `request(phone::Query)` 和 `configure(phone::Setting)`。这条路径模拟手机发送的请求，固件内直接读写用 `session.settings()`。两者不会自动互相重试。
- `reorder_apps(&event.cursor, &indices)` 使用当前连接最新的 `AppOrder` 事件和完整排列。每次操作后重新查询。详见[虚拟伴侣联调](COMPANION_DEBUG.md)。

## Interconnect 与 AstroBox

`Session` 将操作绑定到当前运行。用 `session.send_interconnect(package, bytes).await?` 发送 `Vec<u8>`，返回本地入队序号。用 `session.interconnect_messages(Some(package), None).await?` 读取最近的双向消息，包名传 `None` 可读全部。续读时第二个参数传 `Some(&batch.cursor)`，游标包含本次运行的 `session` 和筛选前的序号 `after`。`batch.missed` 统计本地历史在筛选前淘汰、且游标还未读到的消息。上游蓝牙总线还承载其他类型的事件，溢出时只能在伴侣日志中报告，不能从丢失的事件数推算消息数。实例重启后传旧游标会返回 `SessionChanged`，序号超出当前记录则返回 `InvalidArgument`。

`session.set_interconnect_peer(package, state).await?` 只改变本次内置连接中该包的手机端状态，并把通知放入发送队列。`interconnect::PeerState` 可选 `Connected`（默认）、`Disconnected`、`Uninstalled`。后两种状态会拒绝向该包发送消息。发送复用当前连接中的应用信息，未命中时查询安装列表。设备端自行变更安装后可调用 `session.registered_apps().await?` 刷新。

```rust
let mut stream = session.subscribe_interconnect(Some(package), None).await?;
loop {
    let batch = stream.recv().await?;
    for message in batch.messages {
        println!("{} {:?} {:?}", message.id, message.direction, message.data);
    }
}
```

订阅先返回已有记录，丢弃流即可停止。可在 `tokio::select!` 中取消等待，下一次 `recv()` 会接着读取未完成的消息。`session.companion().open_astrobox().await?` 让出虚拟蓝牙并调用本机 Mirage Connect。状态 `AstroBox` 只表示已交接，外部连接结果由 AstroBox 显示。外部断开后调用 `session.companion().connect().await?`。

## 可选的 Guest Tools

[操作约束和实测范围](GUEST_TOOLS.md)适用于以下接口。创建实例与停机更新均使用 `ConfigUpdate`。省略字段保留原设置。`development_setup: SetupChange::Clear` 取消初始化授权。停用服务保留此设置，移除服务会一并清除。仅保存语言不会启用服务。镜像准备应在 UI 线程之外执行。

```rust
use velalab_emulator::{Device, LogSource, StartOptions, ConfigUpdate, DebugService, DevelopmentSetup, SetupChange};

async fn inspect_lab(d: &Device) -> anyhow::Result<()> {
    // 已创建、已停止的自有开发实例
    d.update_config(ConfigUpdate {
        debug_service: Some(DebugService::Enabled),
        development_setup: SetupChange::Set(DevelopmentSetup { language: "zh_CN".into() }),
        ..Default::default()
    })?;
    d.start(StartOptions { wait: true, wait_timeout: None, debug: false }).await?;
    let session = d.session()?;
    let info = session.guest_info(314159).await?;
    anyhow::ensure!(info.echo == 314159);
    let entries = session.files().list("/data").await?;
    let batch = session.read_log(LogSource::System, 40, true, None).await?;
    println!("{} entries, {} errors", entries.len(), batch.entries.len());
    Ok(())
}
```

| 需求 | `Session` 接口，标注 `device.` 的由实例提供 |
|---|---|
| 本地设置 | `device.config()` 和 `device.update_config(update)` 为同步接口。调试服务用 `DebugService::Enabled`、`Disabled`、`Removed` |
| 诊断 | `guest_info(challenge)`、`diagnostics()`、`tasks()`、`storage(path)`。`device.faults()` 单独读当前 CPU、本次会话最后一次 QMP 复位 `last_reset` 和机型指定的主日志串口最近 128 KiB 内的异常，无需启用服务 |
| 在线文件 | `files().list(path)`、`files().stat(path)`、`files().mkdir(path)`、`files().rename(src, dest)`、`files().remove(path)`、`files().put(input, dest, replace)`、`files().get(src, output)` |
| 应用 | `stop_app(package)` 和 `app_data(package)` 无需内置伴侣。`restart_app(package, page)` 需通过伴侣核对并启动，默认页传 `None`，指定页面传 `Some(page)` |
| 应用日志 | `enable_app_events()` 显式请求系统 INFO，每次开机首次请求生效。返回 `false` 表示当前固件没有配置日志级别控制。见 [Guest Tools](GUEST_TOOLS.md) |
| 备份 | `export_app_data(package, path)`、`import_app_data(package, path)`、`clear_app_data(package)`。`path` 为宿主上的 ZIP 路径 |
| 调试 | `shell(line)`、`terminal()`、`terminal_as(owner)` 需要调试启动；并发冲突时提示占用方。同步 `gdb_script()` 返回本次启动的 GDB 命令文本 |
| 进度与日志 | `install_resource_with_progress(...)` 在安装传输阶段回调百分比，结果仍以最终回执为准；`device.host_log_dir()` 返回当前或上次运行的会话标识与宿主日志目录 |
| 检查更新 | `update::check(force)` 只读查询官网 `version.json`（默认 24 小时缓存，`VELALAB_NO_UPDATE_CHECK=1` 可禁用自动检查） |
| 框架状态 | `canopus_environment()` 用 Guest Tools 读取可选的安装资源和节点状态。`canopus_info()` 仍直连 Supervisor |

`GuestDiagnostics.service` 和 `GuestTask.usage` 给出任务 CPU 与栈读数。`stack_in_extension` 通过固件报告的可用栈范围核对，未给出栈地址时为 `None`。JSON 中任务的用量字段直接放在任务对象内。

`QuickApp.program_version` 来自设备上的程序清单，`registered_version` 来自伴侣登记，两项分别允许缺失。指定包名查询时，即使伴侣登记和程序清单都无法提供记录，仍会返回同名任务的 PID。查询全部应用时只列出有登记或程序清单的包。`last_state` 和 `page_shown` 是最近事件。

在具备[按包名退出](APP_LIFECYCLE.md)能力的固件上，`stop_app` 不唤醒屏幕，不发送手势。仅使用前台返回的固件可能先唤醒屏幕、确认页面再发送返回。`restart_app` 在启动请求前仍会检查唤醒。`stop_app` 返回 `StopOutcome::Stopped` 或 `AlreadyStopped`，`restart_app` 返回新任务 PID。二者失败时直接返回 `AppActionError`，从 `error.completed` 读取已完成步骤，从 `error.cause.code` 读取原因。`AppStep::AlreadyStopped` 表示原本没有任务，`Back` 只记录实际发送的手势，`Stopped` 表示已观察到原任务退出，`LaunchQueued` 只表示启动请求已入队。

同一实例本次运行中，同包的安装、卸载、启动、退出、重启、数据导出、导入和清理互斥。冲突会返回 `busy`。该限制覆盖使用本库的进程，固件自身和外部伴侣不受此锁约束。

除标明同步的接口外均异步。`session.read_log` 只读取当前运行的实时日志。`device.read_log` 根据本次运行是否启用调试服务选择实时或保存记录，返回 `live`、`path` 和日志条目。实时读取失败直接报错。`LogSource::Navigation` 筛选系统页面管理器和应用路由事件。持续读取实时日志时在同一个 `Session` 上用 `session.read_log(source, lines, errors_only, batch.cursor.as_ref())` 续读。`gap` 表示无法确认旧位置。环形日志滚动后若重复内容导致续读位置不唯一，会标记断档并重新读取当前快照，可能包含已读条目。`truncated` 表示历史窗口或条数受限。跨批异常会补发更新后的完整记录。

交互终端通过 `GuestTerminal::step(&bytes).await` 处理输入与输出。仅移除 `written` 个输入字节，按终端字节流处理 `output`，无输入时仍须定期传空切片。收到 `closed` 停止，否则离开终端时调用 `close().await`。各次调用间不持有通信锁。服务会在约 30 秒虚拟时间无交互后关闭会话。子任务若在启动中，会保留 FIFO 直到确认取消，其间再次打开会收到 `EBUSY`。通信中断不重放命令。文件错误可通过 `downcast_ref::<guest::GuestError>()` 取得原始负 errno。

## 读取当前页面

对完整的 `WidgetTree` 调用 `tree.retain_at([x, y])?`，按前序保留覆盖像素的节点。该操作仅修改本地结果，输出仍使用完整页面的 `revision`。

页面的 `layer` 和 `revision`、节点的 `properties` 和 `unclipped_bounds` 可用于突出可交互区域、当前按下或选中状态以及裁剪情况。调用 `session.wait_for_widgets(text, Some(&tree.revision)).await` 等待满足可选文本条件且内容有变化的新页面。用 `tokio::time::timeout` 给等待设置上限。`inspect` 可能返回表示排版或控件关系变化的 `widget_pending`。只有显式等待会继续观察该状态。其他错误和会话变化直接返回。该接口采样 LVGL，只报告成功观测到的变化，不保证抓住两帧之间的每个事件。

`session.inspect().await?` 返回 `WidgetTree`，包含实例标识、会话、屏幕尺寸和前序排列的 `nodes`。每个节点的 `id` 和 `parent` 只在本次结果中有效。`kind` 表示固件运行时对象类型，`text` 仅含可确认的文本。`bounds` 使用裁剪后的设备像素坐标 `[左, 上, 右, 下]`，包括右边和下边。`visible=None` 表示可见性未知，不能据此推断遮挡、圆屏掩模或是否可以点击。

观察不会唤醒屏幕或发送输入。熄屏、切换中的不稳定页面、会话变化等会返回错误。需要操作时先定位目标，再显式发送输入，最后读取新的控件树或画面确认结果。原始 UX 节点 ID、CSS 和事件处理器不包含在运行时树中。

## 模拟器图形界面接口约定

实例列表持有 `Device`，打开窗口时调用一次 `let session = device.session()?;`。窗口用同一个 `Session` 订阅画面和状态、操作控件、读写设备文件、运行命令和安装应用。克隆句柄保留原会话。不要在每次点击时重新取会话。

- `session.id()` 标识本次运行。实例重启后旧会话结束，窗口停止转发输入。用户再次连接时获取新会话和订阅。固件内部复位由 `Status.boot_generation` 区分。
- `session.model()` 提供屏幕尺寸、轮廓和输入能力。窗口按设备像素处理 `Frame.rgb` 和触点。按下后持有 `Touch`，手势结束时释放。
- `session.status()` 和 `session.subscribe_status()` 只观察本次运行。实例列表用 `device.status()` 和 `device.subscribe_status()` 观察停机、退出记录和后续运行。关闭窗口时释放订阅和触摸句柄，关机单独调用 `device.stop(false)`。

底层调整通信、取帧或机型适配时，保持上述公开调用和行为稳定。窗口无需读取实例目录、连接 QEMU、解析 CLI 文本或识别机型代号。

## 订阅画面和状态

`Subscription<T>` 是 Tokio 的 `watch::Receiver<Result<T, Arc<anyhow::Error>>>`。订阅返回时已经有第一个值。先读当前值，再等待变化。慢消费者只接收最新值。克隆接收端可以共享一个流，最后一个接收端释放后，后台读取随之结束。

```rust
use std::sync::Arc;
use velalab_emulator::{Frame, Session};

async fn observe(session: &Session, draw: impl Fn(Frame)) -> Result<(), Arc<anyhow::Error>> {
    let mut frames = session.subscribe_frames().await?;
    loop {
        let frame = frames.borrow_and_update().clone()?;
        draw(frame);
        if frames.changed().await.is_err() {
            break;
        }
    }
    Ok(())
}
```

- `Frame.model.screen` 是 `[宽, 高]`，`Frame.rgb` 是按行紧密排列的 RGB888，共 `宽 × 高 × 3` 字节。`Frame::png()` 默认按机型轮廓输出透明背景，保持设备像素坐标不变。`Arc<[u8]>` 可以跨线程传递。`captured` 是宿主收到画面的时间，设备实际送帧时间在 `Status.probe.last_frame`。
- `subscribe_frames` 通过本机 RFB 连接接收增量更新。画面静止时允许长时间没有新帧。连接中断会发送错误并结束。实例重启后应在新会话上订阅画面。
- 同一 `Host` 下，同实例的列表和窗口共享状态采样。XRING 的活动计数和最近访问位置静默更新，可随时用 `borrow()` 读取。屏幕、电源、错误和丢帧等状态改变仍会通知。仅 `device.subscribe_status()` 可以跨越停机和重启。用 `Status.device.pid` 判断进程是否在运行。停机后仍可查看上次的 `session` 和退出记录 `exit`。
- 实例重启会更换 `session`。同一会话内的 `boot_generation` 从 0 开始，每次固件复位加 1，同时清空旧校时结果，`boot` 回到 `BootState::Starting`。就绪后为 `Ready`，启动检查失败为 `Failed { error }`。
- `worker_error` 表示管理进程查询失败，`qmp_error` 表示管理进程未能取得 QMP 观测 `probe`。这两类错误随 `Status` 返回，订阅继续。
- 订阅返回终止错误时由调用方处理。宿主不自动重连、重启或用缓存图替代现场。

## 连续交互

自动化可用一次 `session.interact` 发送有序动作。动作按宿主机单调时钟计时，序列绑定本次运行和固件复位代次。窗口直接处理按下、移动和松开时仍使用 `Touch`。

```rust
use velalab_emulator::{InputAction, InteractionError, Session};

async fn wake_and_tap(s: &Session) -> Result<(), InteractionError> {
    let steps = s.interact(&[
        InputAction::Wake {},
        InputAction::Delay { duration_ms: 300 },
        InputAction::Tap { x: 90, y: 160, duration_ms: 100 },
    ]).await?;
    println!("已发送 {} 次输入", steps.iter().filter(|s| s.sent()).count());
    Ok(())
}
```

失败时 `InteractionError.completed.len()` 是失败动作的下标。`cause.code` 标明失败原因。`delivery` 为 `InputDelivery::NotSent`（确认未发送）或 `InputDelivery::Unknown`（无法确认，如按下后未收到回执）。结果未知时先查看画面和设备状态，不能仅凭已完成的步数重发。

## 触摸和并发

坐标原点为设备屏幕左上角。桌面端先减去显示区域的留白，再按实际缩放比例转换为设备像素。按下时保留返回的 `Touch`，移动时复用，抬起时调用 `up`。`up` 消耗句柄。窗口中途关闭导致连接断开时，管理进程也会发送抬起事件。

默认情况下，`tap`、`swipe`、`touch_down`、`move_to` 均按 `Model::visible_span` 检查可视区域。直线滑动仅校验起点和终点，连续拖动则逐个校验调用方传入的目标点。要使用完整矩形画布，可单独创建一个句柄，实例和其他句柄不受影响。

```rust
let raw = session.clone().with_raw_screen(true);
let shot = raw.screenshot(None).await?;
raw.tap([0, 0], 100).await?;
```

`raw` 输出完整 RGB 图片，触点仍须落在画布内。

```rust
let mut finger = session.touch_down([168, 370]).await?;
finger.move_to([168, 245]).await?;
finger.move_to([168, 120]).await?;
finger.up().await?;
```

`tap`、`swipe`、`button` 和 `crown` 均返回 `Result<()>`。输入成功只表示发送完成，页面变化需另行观察。每台设备同时只处理一个输入和一个蓝牙操作。触摸与实体按键共用输入通道。同类并发请求会明确报告忙。两者彼此独立，首次连接时可以一边等蓝牙，一边看屏幕点击确认。

固件复位会中断正在进行的输入。丢弃旧的 `Touch`，待新画面出现后再按下。可用 `OperationError::classify(&error)` 取得错误码和消息，区分 `busy`、`timeout`、`session_changed` 和 `transport_failed`。

管理进程按机型的启动时限等待 QEMU 初始化并公布运行记录。客户端等待该记录或进程退出。随后 `StartOptions.wait` 决定 `start` 和 `restart` 是否等待固件就绪。等待时可通过 `wait_timeout` 指定正的 `Duration`，默认根据机型和初始化选项确定。无需等待时传 `None`。等待超时或取消时，管理进程继续观察固件启动。启用 Guest Tools 后还会核对原生应答。若同时授权了开发初始化，等待式启动将实际读到的固件偏好放入 `Started.guest_preferences`。该采样可能早于本次时区写入。后续在线偏好可从 `diagnostics().await?.preferences` 另取。无论是否等待，管理进程都会在固件就绪后自动连接并校时一次。未授权开发初始化时，首次配对需要在设备屏幕上确认。查看 `Status.bluetooth` 判断连接状态，`Status.time_sent` 和 `Status.clock_error` 分别记录最近入队的时间和开机校时错误。手动设时成功也保留开机错误。`launch_app` 和 `set_time` 成功表示请求已入队，实际结果通过画面或设备回读确认。

若 QEMU 无响应，仍可从宿主读取日志或调用 `stop(true)`。
