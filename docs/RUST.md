# 接入 VelaLab Rust 库

按用途选择 [Cargo 工作区](../Cargo.toml) 中的包。开发工具可直接调用工程、编译器或模拟器接口。[CLI](../apps/cli/src/) 和 [模拟器 MCP](../apps/emulator-mcp/src/) 各自处理参数和响应，窗口程序可直接使用 Rust 类型。

## 从工程到产物

| Rust 包 | 接口 |
|---|---|
| [velalab-project](../crates/project/) | 用 `init::init` 在已有目录中创建工程，`detect_projects_in` 扫描工作区，`select_project` 选定入口。通过 `toolchain` 检查或显式安装工具，`build::build` 只构建产物 |
| [velalab-toolchain](../crates/toolchain/) | 宿主工具检查、AIoT Toolkit 环境、Cargo 工作区定位与进程执行。`aiot::managed` 管理跨工程共享的 Toolkit 版本 |
| [velalab-canopus](../compilers/canopus/) | `sdk::Request` 指定清单和 SDK，`sdk::targets` 查询固件目标，`sdk::check` 检查环境，`compile` 编译并打包 |
| [velalab-watchface](../compilers/watchface/README.md#在-rust-中调用) | `catalog::TARGETS` 列出表盘资源目标。使用 `compile_for_target` 构建，`inspect` 检查 |
| [velalab-artifacts](../crates/artifacts/) | `inspect_artifact` 离线读取 RPK、表盘或 Canopus 包 |
| [velalab-emulator](../emulator/src/lib.rs) | `Host` 和 `Device` 管理实例、画面和交互。用 `install::deploy` 把已有产物部署到指定实例 |

CLI 用 `init::init` 在已有目录中初始化三类工程。`build::BuildOptions::resolve` 读取工程配置，补齐表盘 ID、表盘或 Canopus 目标。`toolchain::manage` 和构建器使用相同的工程工具选择。`output_dir` 为 `None` 时保留快应用原始输出位置，其他工程默认输出到 `dist/`。

以下两个函数相互独立。只构建时无需创建 `Host`。部署已有文件时无需准备构建环境。异步服务中，大目录扫描与大文件检查可移入 `tokio::task::spawn_blocking`。

```rust,no_run
use std::path::Path;
use anyhow::Result;
use velalab_artifacts::{Inspection, inspect_artifact};
use velalab_emulator::{Host, install};
use velalab_project::build::{BuildOptions, build};

async fn build_app(entry: &Path, out: &Path) -> Result<Inspection> {
    let options = BuildOptions { output: Some(out.into()), ..Default::default() };
    let request = options.resolve(entry.into()).await?;
    let result = build(&request).await?;
    inspect_artifact(&result[0].path, None)
}

async fn distribute(host: &Host, path: &Path, names: &[String]) -> Result<install::Batch> {
    install::deploy(host, path, names, false).await
}
```

已有设备句柄时可用 `device.install(path, false).await`，成功返回 `install::Installation`。批量部署按请求顺序返回 `Batch.devices`，逐项检查 `outcome`。用 `observed.confirmed()` 判断是否从设备读回预期结果，`observed.reboot_required()` 返回可选的重启要求。最后一个参数为 `true` 时要求在线核对 RPK 或表盘。`verification` 报告文件数、字节数和 `skipped`。跳过时 `observed` 来自当前设备状态，没有重新发送安装。

批量部署中单台失败时查看 `install::Failure` 的 `receipt`。设备接受安装后若在读回期间复位，`FailureReceipt::Readback` 会保留已收到的回执。模块明确拒绝操作时为 `FailureReceipt::Rejected`。调用 `device.install` 出错时，可用 `install::Failure::from_error(error, "install_failed")` 取得相同结构。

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

## 实例管理

[Host、Device 和 Session](../emulator/src/lib.rs) 都能克隆。外部程序通过 `Host::at_root` 指定[安装根目录](BUILD.md#程序与数据目录)。需要分别指定模拟器管理程序、QEMU 可执行文件和实例目录时使用 `Host::new`。只有启动实例时才会创建管理进程。已有实例可以直接打开。

```rust
use std::path::Path;
use velalab_emulator::{Device, Host};

fn open_band(root: &Path) -> anyhow::Result<Device> {
    let host = Host::at_root(root)?;
    host.device("lab9")
}
```

`host.devices()?` 按名称排序，每项为 `Result<DeviceInfo, DeviceIssue>`。单个实例配置损坏时可显示 `DeviceIssue.instance` 和 `message`，其余实例仍可使用。

`DeviceInfo.instance_id` 与 `device.config().instance_id` 标识同一份存档。删除后用原名新建的实例有新的 ID。旧句柄操作该实例时会收到 `InstanceError::Replaced`，应重新选择并打开实例。

| 需求 | 调用 |
|---|---|
| 机型能力 | `velalab_emulator::MODELS` 每款设备一条。`Model::find(board)` 查找预设，`Model::from_config(config)` 核对代号、产品和固件版本。`device.model()` 返回预设，`device.config().version` 给出实例使用的版本 |
| 实例管理 | `host.devices()` 列出实例，`host.device(name)` 打开指定实例。`host.create(board, version, name, ota, None).await` 从原厂全量 OTA 创建实例 |
| 电源与诊断 | `device.start(options)`、`stop(force)`、`restart(force, options)`、`status()` 均为异步。启动和重启返回 `Started`，从 `started.status` 读取当次状态。普通启动传 `StartOptions { wait: true, wait_timeout: None, debug: false }`。调试启动可从 `Status.debug` 取得端口，用 `nsh(command).await` 读取 NSH 回显。停机后 `delete()` 删除实例及其存档 |
| 日志 | 同步调用 `logs(lines)` 读串口和宿主日志，`firmware_log(LogSource::Quickapp, lines, false)` 读快应用输出和 JS 调用栈，`LogSource::System` 读系统日志。第三个参数为 `true` 时先筛选错误，再取最近 `lines` 条 |
| 硬件输入 | `session.sensor_inputs().await` 读取当前输入，`session.set_sensor(input).await` 设置 `SensorInput`。支持范围见[传感器](SENSORS.md) |
| 实时画面 | `session.frame().await` 获取一帧，`session.subscribe_frames().await` 持续接收原始画面 |
| 截图 | `session.screenshot(None).await` 保存当前画面至实例目录的 `screenshot.png`。`session.screenshot(Some(path)).await` 只保存至指定路径。仅需内存中的 PNG 时使用 `session.frame().await?.png()?` |
| 触摸 | `session.touch_down([x, y])`、`Touch::move_to([x, y])` 和 `Touch::up()`，或直接使用 `tap`、`swipe`、`wake` |
| 手表按键 | `session.button(velalab_emulator::Button::Home, 100).await` 按压上键或表冠 100 毫秒，`Button::Down` 对应下键。可用按键见 `device.model().buttons`，支持旋转时可调用 `session.crown(steps).await` |
| 快应用 | 用 `apps` 列出应用，`launch` 启动，`uninstall` 卸载。安装用 `install::deploy`，它通过 `install_app_and_read_back` 读取设备上的应用信息并核对包名和版本码 |
| 设备时钟 | 每次开机自动校时一次。用 `set_time(time).await` 手动设定 `chrono::DateTime<FixedOffset>`，以宿主机时区显示并保留时区名称 |
| 表盘 | `watchfaces`、`install_watchface`、`set_watchface`、`uninstall_watchface`。`Watchface.version_code` 为 `Option<u64>`，缺失时无法确认同 ID 的更新已生效 |
| 原生模块 | `canopus_info` 查询实际目标，`canopus_modules` 读回状态。安装、启用、激活和移除分别请求 |

创建时用小米代号 `board` 指定[预设](DEVICES.md)。AstroBox 别名和 `@版本` 写法仅用于 CLI。Rust 的 `version: Option<&str>` 传 `None` 选择默认固件。`ota: Option<&Path>` 传 `None` 时使用本地缓存，缺少对应文件时下载。可用 `Some(path)` 显式指定本地全量包。新实例不预装快应用。玄戒输入有[传感器、表冠、显示等 Rust 示例](../emulator/examples/)。

```rust
use velalab_emulator::{Config, Host};

async fn create_lab(host: &Host) -> anyhow::Result<Config> {
    host.create("q66", Some("4.100.211"), "lab", None, None).await
}
```

由 `device.model()` 取 `screen`、`shape`、`corner_radius`、`wake` 和 `buttons`。`model.visible_span(y)` 返回该行落在[屏幕轮廓](DEVICES.md#屏幕形状与遮罩)内的横坐标区间，包含起点且不包含终点。坐标及 RGB 缓冲区仍使用完整矩形。RFB 的行对齐已由宿主处理，212 像素和 466 像素宽的画面无需二次裁切。

## 可选的 Guest Tools

[操作约束和实测范围](GUEST_TOOLS.md)适用于以下全部接口。`Host::create` 最后一个参数接受 `Option<guest::GuestSettings>`。例如 `Some(GuestSettings::development("zh_CN".into()))` 同时授权开发初始化。仅需设备服务时传 `Some(GuestSettings { enabled: true, setup: None })`。不要在 UI 线程同步准备实例镜像。

```rust
use velalab_emulator::{Device, LogSource, StartOptions, guest::GuestSettings};

async fn inspect_lab(d: &Device) -> anyhow::Result<()> {
    // 已创建、已停止的自有开发实例
    d.configure_guest(Some(GuestSettings::development("zh_CN".into())))?;
    d.start(StartOptions { wait: true, wait_timeout: None, debug: false }).await?;
    let info = d.guest_info(314159).await?;
    anyhow::ensure!(info.echo == 314159);
    let entries = d.guest_list("/data").await?;
    let batch = d.guest_log(LogSource::System, 40, true, None).await?;
    println!("{} entries, {} errors", entries.len(), batch.entries.len());
    Ok(())
}
```

| 需求 | `Device` 接口 |
|---|---|
| 本地设置 | 同步 `guest_settings()`、`configure_guest(Some(settings))`、`disable_guest()`、`configure_guest(None)`。后者移除 |
| 诊断 | `guest_info(challenge)`、`guest_diagnostics()`、`guest_tasks()`、`guest_storage(path)`。`faults()` 单独读当前 CPU、本次会话最后一次 QMP 复位 `last_reset` 和最近的 UART 异常，无需启用服务 |
| 在线文件 | `guest_list(path)`、`guest_stat(path)`、`guest_mkdir(path)`、`guest_rename(src, dest)`、`guest_remove(path)`、`guest_put(input, dest, replace)`、`guest_get(src, output)` |
| 应用 | `guest_apps()`、`guest_restart_app(package, page)`、`guest_stop_app(package)`。默认页面传空字符串。`guest_app_data(package)` 返回实际程序路径和数据目录 |
| 备份 | `guest_export_data(package, path)`、`guest_import_data(package, path)`、`guest_clear_data(package)`。`path` 为宿主上的 ZIP 路径 |
| 调试 | `guest_command(line)`、`guest_terminal()` 需要调试启动。同步 `guest_gdb()` 返回本次启动的 GDB 命令文本 |
| 框架状态 | `canopus_environment()` 用 Guest Tools 读取可选的安装资源和节点状态。`canopus_info()` 仍直连 Supervisor |

`GuestDiagnostics.service` 和 `GuestTask.usage` 给出任务 CPU 与栈读数。`stack_in_extension` 通过固件报告的可用栈范围核对，未给出栈地址时为 `None`。JSON 中任务的用量字段直接放在任务对象内。

除标明同步的接口外均异步。`LogSource::Navigation` 在离线 `firmware_log` 和在线 `guest_log` 中都可筛选系统页面管理器和快应用状态、路由事件。用 `guest_log(source, lines, errors_only, Some(&batch.cursor))` 续读同一日志源。`gap` 表示会话、日志轮转或覆盖造成的缺口，`truncated` 表示本批超过行数限制。首个批次的旧记录不能当作刚发生的事件。

交互终端通过 `GuestTerminal::step(&bytes).await` 处理输入与输出。仅移除 `written` 个输入字节，按终端字节流处理 `output`，无输入时仍须定期传空切片。收到 `closed` 停止，否则离开终端时调用 `close().await`。各次调用间不持有通信锁。服务会在约 30 秒虚拟时间无交互后关闭会话。子任务若在启动中，会保留 FIFO 直到确认取消，其间再次打开会收到 `EBUSY`。通信中断不重放命令。文件错误可通过 `downcast_ref::<guest::GuestError>()` 取得原始负 errno。

## 读取当前页面

对完整的 `WidgetTree` 调用 `tree.retain_at([x, y])?`，按前序保留覆盖像素的节点。该操作仅修改本地结果，输出仍使用完整页面的 `revision`。

页面的 `layer` 和 `revision`、节点的 `properties` 和 `unclipped_bounds` 可用于突出可交互区域、当前按下或选中状态以及裁剪情况。调用 `session.wait_for_widgets(text, Some(&tree.revision)).await` 等待满足可选文本条件且内容有变化的新页面。用 `tokio::time::timeout` 给等待设置上限。`inspect` 可能返回表示排版或控件关系变化的 `widget_pending`。只有显式等待会继续观察该状态。其他错误和会话变化直接返回。该接口采样 LVGL，只报告成功观测到的变化，不保证抓住两帧之间的每个事件。

`session.inspect().await?` 返回 `WidgetTree`，包含实例名、会话、屏幕尺寸和前序排列的 `nodes`。每个节点的 `id` 和 `parent` 只在本次结果中有效。`kind` 表示固件运行时对象类型，`text` 仅含可确认的文本。`bounds` 使用裁剪后的设备像素坐标 `[左, 上, 右, 下]`，包括右边和下边。`visible=None` 表示可见性未知，不能据此推断遮挡、圆屏掩模或是否可以点击。

观察不会唤醒屏幕或发送输入。熄屏、切换中的不稳定页面、会话变化等会返回错误。需要操作时先定位目标，再显式发送输入，最后读取新的控件树或画面确认结果。原始 UX 节点 ID、CSS 和事件处理器不包含在运行时树中。

## Desktop 接口约定

实例列表持有 `Device`，打开窗口时调用一次 `let session = device.session()?;`。窗口用同一个 `Session` 订阅画面和状态、检查控件、发送触摸和按键。克隆句柄保留原会话。不要在每次点击时重新取会话。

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
- 状态订阅只通知变化。仅 `device.subscribe_status()` 可以跨越停机和重启。用 `Status.device.pid` 判断进程是否在运行。停机后仍可查看上次的 `session` 和退出记录 `exit`。
- 实例重启会更换 `session`。同一会话内的 `boot_generation` 从 0 开始，每次固件复位加 1，同时清空旧校时结果，`boot` 回到 `BootState::Starting`。就绪后为 `Ready`，启动检查失败为 `Failed { error }`。
- `worker_error` 表示管理进程查询失败，`qmp_error` 表示管理进程未能取得 QMP 观测 `probe`。这两类错误随 `Status` 返回，订阅继续。
- 订阅返回终止错误时由调用方处理。宿主不自动重连、重启或用缓存图替代现场。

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

固件复位会中断正在进行的输入。丢弃旧的 `Touch`，待新画面出现后再按下。可用 `operation_error(&error, "device_operation_failed")` 取得错误码和消息，区分 `busy`、`timeout`、`session_changed` 和 `transport_failed`。

`StartOptions.wait` 决定 `start` 和 `restart` 是否等待固件就绪。等待时可通过 `wait_timeout` 指定正的 `Duration`，默认根据机型和初始化选项确定。无需等待时传 `None`。等待超时或取消时，管理进程继续观察固件启动。启用 Guest Tools 后还会核对原生应答。若同时授权了开发初始化，等待式启动将实际读到的固件偏好放入 `Started.guest_preferences`。后续在线偏好可从 `guest_diagnostics().await?.preferences` 另取。无论是否等待，管理进程都会在固件就绪后自动连接并校时一次。未授权开发初始化时，首次配对需要在设备屏幕上确认。查看 `Status.bluetooth` 判断连接状态，`Status.time_sent` 和 `Status.clock_error` 分别记录最近发送的时间和开机校时错误。`launch` 和 `set_time` 返回表示请求已发送，实际结果通过画面或设备回读确认。

若 QEMU 无响应，仍可从宿主读取日志或调用 `stop(true)`。
