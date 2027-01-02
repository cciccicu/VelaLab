//! One local supervisor per running band. Bluetooth and touch stay independent
//! of the QMP quit socket and direct host process control.
use crate::{
    BootState, Device, ErrorCode, OperationError, Probe,
    inspection::Inspector,
    lifecycle::{Endpoints, Exit, Run, process_time},
    protocol::{Channel, Health, IO_TIMEOUT, LOCAL, Request, Startup, receive, send},
    qmp, stamp, write_json,
};
use anyhow::{Context, Result, ensure};
use companion::{Operation, Outcome, Radio, State};
use std::{fs::File, process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::TcpListener,
    process::Command,
    sync::{Mutex, watch},
    time::timeout,
};

mod clock;
pub(crate) mod execution;
mod input;
mod logging;
mod startup;

pub(super) struct Service {
    session: crate::Session,
    radio: Radio,
    guest: Option<crate::guest::Mailbox>,
    app_writers: Mutex<std::collections::HashSet<String>>,
    kmsg_reader: Mutex<()>,
    shell_owner: Mutex<Option<String>>,
    setup: Option<String>,
    signals: Option<crate::lifecycle::SystemSignals>,
    startup: watch::Sender<Startup>,
    probe: Mutex<qmp::Endpoint>,
    input: Mutex<qmp::Endpoint>,
    inspector: Inspector,
    peripherals: tokio::sync::OnceCell<crate::hardware::Peripherals>,
}

impl Service {
    pub(super) fn connected(&self) -> bool {
        self.radio.state() == State::Connected
    }

    pub(super) async fn inspect(&self) -> Result<crate::inspection::Page> {
        let generation = self.startup.borrow().generation;
        self.until_reset(
            generation,
            self.inspector.inspect(self.connected(), generation),
        )
        .await
    }

    async fn radio(&self, mut op: Operation, generation: u64) -> Result<Outcome> {
        // Preserve the watch's clock style when the caller only supplied
        // an instant. Read it in this boot generation after readiness. The
        // radio still owns the error for a disconnected manual request.
        let format = match &mut op {
            Operation::BootSync { twelve_hour, .. } => Some(twelve_hour),
            Operation::SetTime { twelve_hour, .. } if self.connected() => Some(twelve_hour),
            _ => None,
        };
        if let Some(flag) = format
            && flag.is_none()
        {
            *flag = self
                .until_reset(generation, self.session.clock_format())
                .await?;
        }

        let transfer = matches!(op, Operation::Connect | Operation::OpenAstroBox);
        self.radio
            .run_after(
                op,
                async {
                    if self.session.model().is_xring() {
                        crate::xring::controller_ready(&self.probe).await?;
                    } else if transfer {
                        // A new peer can displace the existing one. Only hand back a free port.
                        let devices = self
                            .probe
                            .lock()
                            .await
                            .exchange(async |q| {
                                q.execute("query-chardev", serde_json::json!({})).await
                            })
                            .await?;
                        qmp::socket_port(&devices, "bt")
                            .context("虚拟蓝牙仍被占用，请先在 AstroBox 中断开")?;
                    }
                    Ok(())
                },
                self.reset_error(generation),
            )
            .await
    }

    pub(super) async fn guest_ready(&self) -> Result<bool> {
        Ok(self.guest.is_none() || self.session.system_ready().await?)
    }

    // The boot observer and host status share a channel, not a sample.
    pub(super) async fn read_probe<T>(
        &self,
        timeout_secs: u8,
        read: impl AsyncFnOnce(&mut qmp::Socket, Option<crate::lifecycle::SystemSignals>) -> Result<T>,
    ) -> Result<T> {
        timeout(Duration::from_secs(timeout_secs.into()), async {
            self.probe
                .lock()
                .await
                .exchange(async |monitor| read(monitor, self.signals).await)
                .await
        })
        .await
        .with_context(|| format!("QMP 状态查询超时 ({timeout_secs}s)"))?
    }

    // One writer per package, independent of the Guest Tools queue. The
    // client holds its connection across the whole operation, including radio I/O.
    async fn lock_app(&self, io: &mut Channel, package: String) -> Result<()> {
        ensure!(
            self.app_writers.lock().await.insert(package.clone()),
            ErrorCode::Busy.with_message(format!("快应用 {package} 正在执行另一项操作"))
        );
        let result = async {
            send(io, Ok::<_, OperationError>(())).await?;
            io.fill_buf().await?;
            Ok(())
        }
        .await;
        self.app_writers.lock().await.remove(&package);
        result
    }

    // Serialize /dev/kmsg snapshots across clients so share_slot() can yield
    // the mailbox to non-log Guest Tools calls without clobbering the guest fd.
    async fn lock_kmsg(&self, io: &mut Channel) -> Result<()> {
        let _guard = tokio::select! {
            biased;
            _ = io.fill_buf() => anyhow::bail!("等待固件日志的客户端已断开"),
            guard = self.kmsg_reader.lock() => guard,
        };
        send(io, Ok::<_, OperationError>(())).await?;
        io.fill_buf().await?;
        Ok(())
    }

    // Track the single active NSH session owner so competing callers get an
    // actionable message identifying who holds the shell.
    async fn claim_shell(&self, io: &mut Channel, owner: String) -> Result<()> {
        {
            let mut active = self.shell_owner.lock().await;
            if let Some(holder) = active.as_deref() {
                anyhow::bail!(ErrorCode::Busy.with_message(format!(
                    "NSH 终端正被{holder}占用，请先断开或等待结束后重试 (EBUSY)"
                )));
            }
            *active = Some(owner);
        }
        let result = async {
            send(io, Ok::<_, OperationError>(())).await?;
            io.fill_buf().await?;
            Ok(())
        }
        .await;
        *self.shell_owner.lock().await = None;
        result
    }

    async fn handle(&self, io: &mut Channel) -> Result<()> {
        let (session, req): (String, Request) = timeout(IO_TIMEOUT, receive(io))
            .await
            .context("等待管理请求超时")??;
        ensure!(session == self.session.id(), OperationError::changed());
        let generation = self.request_generation(io, &req).await?;
        match req {
            Request::BootGeneration => send(io, Ok::<_, OperationError>(generation)).await,
            Request::Execution { target, .. } => {
                let receipt = tokio::select! {
                    biased;
                    _ = io.fill_buf() => anyhow::bail!("等待执行状态切换的客户端已断开"),
                    result = self.execution(generation, target) => result?,
                };
                send(io, Ok::<_, OperationError>(receipt)).await
            }
            Request::Guest(_) => {
                let mailbox = self
                    .guest
                    .as_ref()
                    .context(crate::guest::LinkError::Disabled)?;
                self.until_reset(generation, mailbox.serve(io)).await
            }
            Request::LockApp(package) => self.lock_app(io, package).await,
            Request::LockKmsg => self.lock_kmsg(io).await,
            Request::ClaimShell(owner) => self.claim_shell(io, owner).await,
            Request::WaitBoot => send(io, Ok::<_, OperationError>(())).await,
            Request::Interconnect {
                package,
                after,
                follow,
            } => {
                crate::interconnect::serve(
                    io,
                    &self.radio,
                    self.session.id(),
                    package.as_deref(),
                    after,
                    follow,
                )
                .await
            }
            Request::Inspect => {
                let nodes = self.inspect().await?;
                send(io, Ok::<_, OperationError>(nodes)).await
            }
            Request::Cpu => {
                let sample = timeout(IO_TIMEOUT, async {
                    self.probe.lock().await.exchange(qmp::Socket::cpu).await
                })
                .await
                .context("QMP 寄存器查询超时")??;
                send(io, Ok::<_, OperationError>(sample)).await
            }
            Request::Status { timeout_secs } => {
                let d = self.session.device();
                let probe = self
                    .read_probe(timeout_secs, async |monitor, signals| {
                        Probe::observe(monitor, d.model, d.firmware.layout, signals).await
                    })
                    .await
                    .map_err(|e| OperationError::new(e, ErrorCode::DeviceOperationFailed));
                let startup = self.startup.borrow().clone();
                let bluetooth = if startup.boot == BootState::Ready {
                    self.radio.state()
                } else {
                    State::Disconnected
                };
                let health = Health {
                    probe,
                    bluetooth,
                    startup,
                };
                send(io, Ok::<_, OperationError>(health)).await
            }
            Request::Transfer(op, _) => {
                use crate::protocol::TransferFrame;
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let action = companion::TRANSFER.scope(
                    Arc::new(move |n| {
                        let _ = tx.send(n);
                    }),
                    self.radio(op, generation),
                );
                tokio::pin!(action);
                loop {
                    let frame = tokio::select! {
                        biased;
                        Some(n) = rx.recv() => TransferFrame::Percent(n),
                        result = &mut action => TransferFrame::Done(Box::new(result?)),
                    };
                    send(io, Ok::<_, OperationError>(&frame)).await?;
                    if matches!(frame, TransferFrame::Done(_)) {
                        return Ok(());
                    }
                }
            }
            Request::Radio(op, _) => {
                let result = self.radio(op, generation).await?;
                if let Outcome::Time { time_sent } = &result {
                    ensure!(
                        self.update(generation, |s| s.time_sent = Some(time_sent.clone())),
                        OperationError::changed()
                    );
                    log::info!("手动校时已入队 {time_sent}");
                }
                send(io, Ok::<_, OperationError>(result)).await
            }
            Request::Button(key, ms, _) => {
                self.button(generation, key, ms).await?;
                send(io, Ok::<_, OperationError>(())).await
            }
            Request::Crown(steps, _) => {
                self.until_reset(generation, self.crown(steps)).await?;
                send(io, Ok::<_, OperationError>(())).await
            }
            Request::Peripheral(op) => {
                let data = self.peripheral(generation, op).await?;
                send(io, Ok::<_, OperationError>((generation, data))).await
            }
            Request::Physical(event) => {
                let result = self.physical(generation, event).await?;
                send(io, Ok::<_, OperationError>(result)).await
            }
            Request::Down(pos, _) => {
                self.touch(generation, io, pos).await?;
                send(io, Ok::<_, OperationError>(())).await
            }
        }
    }
}

// Let QEMU bind ephemeral ports itself. Closing a reservation before
// QEMU can bind it races other instances (including their tool sockets).
fn socket(id: &str) -> String {
    format!("socket,id={id},host=127.0.0.1,port=0,server=on,wait=off,nodelay=on")
}

pub(super) async fn start(
    d: Device,
    debug: bool,
    restart: Option<bool>,
) -> Result<(Run, impl Future<Output = Result<()>>)> {
    let lifecycle = d.lifecycle_lock()?;
    d.check_start_files()?;
    let previous = d.active_run()?;
    if let (None, Some(run)) = (restart, &previous) {
        return Err(crate::InstanceError::Running(run.pid)).context(d.name.clone());
    }

    // Open the new run's files before taking a running device down.
    let session = chrono::Local::now().format("%Y%m%d-%H%M%S-%6f").to_string();
    let runs = d.path.join("runs");
    let logs = d.logs_dir(&session);
    crate::writing(&runs, "创建运行目录", std::fs::create_dir_all(&runs))?;
    crate::writing(&logs, "创建本次运行目录", std::fs::create_dir(&logs))?;
    logging::init(&logs.join("companion.log"))?;
    let qemu_path = logs.join("qemu.log");
    let qemu_log = crate::writing(&qemu_path, "创建 QEMU 日志", File::create(&qemu_path))?;
    if let (Some(force), Some(run)) = (restart, previous) {
        d.stop_run(run, force).await?;
    }
    // Keep ownership of the images even if current.json is lost.
    let ownership = d.startup_lock()?;
    let (kernel, settings) = d.guest_boot(debug)?;
    let signals = d.system_signals(settings.is_some())?;
    let api = TcpListener::bind((LOCAL, 0)).await?;
    let service = api.local_addr()?.port();
    let mut cmd = Command::new(&d.host.qemu);
    cmd.current_dir(&d.path)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(qemu_log)
        .arg("-L")
        .arg(d.host.qemu.parent().context("QEMU 路径无效")?)
        .args([
            "-name",
            &format!("VelaLab-{}", d.name),
            "-M",
            &d.model.machine(),
            "-kernel",
            kernel,
            "-display",
            "none",
            "-monitor",
            "none",
            "-vnc",
            "127.0.0.1:10100,to=10199,share=force-shared",
            "-qmp",
            "stdio",
        ]);
    if settings.is_some() {
        cmd.args([
            "-chardev",
            &socket("tools"),
            "-device",
            &format!("velalab-tools,rom={},chardev=tools", crate::guest::ROM),
        ]);
    }
    if d.model.is_xring() {
        cmd.args(crate::xring::QEMU_ARGS);
    } else if d.model.needs_gnss_image() {
        cmd.arg("-drive").arg(format!(
            "if=none,id=bes-gnss,format=raw,readonly=on,file={}",
            crate::peripheral::GNSS_IMAGE
        ));
    }
    cmd.args([
        "-global",
        &format!("driver=bes.btss,property=bdaddr,value={}", d.identity().mac),
        "-chardev",
        // Like the companion end, send the controller's short HCI
        // replies promptly, without waiting for a previous TCP ACK.
        &socket("bt"),
        "-global",
        "driver=bes.btss,property=chardev,value=bt",
    ]);
    clock::configure(&mut cmd, d.model.tcg, d.model.is_xring());
    // Match bes_btss.c's two timing constraints on Unix TCG. AppBringUp
    // closes the temporary RX mailbox immediately after taking TX-done:
    // a late vendor response asserts in hal_intersys_rx_irq_handler.
    // HCI_Reset, conversely, must leave time to consume TX-done.
    #[cfg(unix)]
    if d.model.chip == "best1503" {
        cmd.args([
            "-global",
            "driver=bes.btss,property=latency-us,value=0",
            "-global",
            "driver=bes.btss,property=reset-latency-us,value=100000",
        ]);
    }
    if matches!(
        d.model.storage,
        crate::Storage::Emmc { .. }
            | crate::Storage::DualNorEmmc { .. }
            | crate::Storage::XringEmmc { .. }
    ) {
        cmd.args(["-drive", "if=sd,index=0,format=raw,file=emmc.img"]);
    }
    for name in ["control", "probe", "input", "inspect"] {
        cmd.args([
            "-chardev",
            &socket(name),
            "-qmp",
            &format!("chardev:{name}"),
        ]);
    }
    if debug {
        cmd.args(["-chardev", &socket("debug"), "-gdb", "chardev:debug"]);
    }
    for i in 0..3 {
        let file = format!("runs/{session}/uart{i}.log");
        if debug && i == d.model.uart {
            cmd.args([
                "-chardev",
                &format!("{},logfile={file}", socket("console")),
                "-serial",
                "chardev:console",
            ]);
        } else {
            cmd.args(["-serial", &format!("file:{file}")]);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd.spawn().context("启动 QEMU 失败")?;
    let pid = child.id().context("QEMU 已退出")?;
    let (created, monitor, vnc, sockets) = timeout(d.boot_wait_limit(false), async {
        let created = process_time(pid)?.context("QEMU 启动后立即退出")? as f64;
        let mut monitor =
            qmp::Monitor::init(child.stdout.take().unwrap(), child.stdin.take().unwrap()).await?;
        let vnc = monitor.execute("query-vnc", serde_json::json!({})).await?;
        let port = vnc["service"]
            .as_str()
            .context("QEMU 没有开启 VNC")?
            .parse::<u16>()?;
        let sockets = monitor
            .execute("query-chardev", serde_json::json!({}))
            .await?;
        Ok::<_, anyhow::Error>((created, monitor, port, sockets))
    })
    .await
    .context("QEMU 初始化超时")?
    .with_context(|| match crate::lifecycle::tail(&qemu_path, 12) {
        Ok(detail) if !detail.is_empty() => format!("QEMU 启动失败\n{detail}"),
        _ => format!("QEMU 启动失败，日志 {}", qemu_path.display()),
    })?;
    let port = |name: &str| qmp::socket_port(&sockets, name);
    let radio = Radio::new(
        d.identity().mac.clone(),
        d.path.join("companion"),
        port("bt")?,
    )?;
    let guest = settings.as_ref().map(|_| port("tools")).transpose()?;
    let debug = if debug {
        Some(crate::DebugPorts {
            gdb: port("debug")?,
            uart: port("console")?,
        })
    } else {
        None
    };
    let state = Arc::new(Service {
        session: d.bind_session(session.clone()),
        radio,
        guest: guest.map(crate::guest::Mailbox::new),
        app_writers: Mutex::default(),
        kmsg_reader: Mutex::default(),
        shell_owner: Mutex::default(),
        setup: settings.and_then(|s| s.setup),
        signals,
        startup: watch::channel(Startup::new(0)).0,
        probe: Mutex::new(qmp::Endpoint::new(port("probe")?)),
        input: Mutex::new(qmp::Endpoint::new(port("input")?)),
        peripherals: tokio::sync::OnceCell::new(),
        inspector: Inspector::new(&d, port("inspect")?, signals),
    });
    let watch = Arc::clone(&state);
    let reset_path = logs.join("last-reset.json");
    let events = tokio::spawn(monitor.events(move |reason| {
        watch.reset();
        let reset = crate::faults::Reset {
            generation: watch.startup.borrow().generation,
            at: stamp(),
            reason: reason.into(),
        };
        if let Err(error) = write_json(&reset_path, &reset) {
            log::error!("无法记录 QMP 复位事件 {reset:?}，{error:#}");
        }
    }));
    let run = Run {
        instance_id: d.config.instance_id,
        version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        session,
        pid,
        created,
        endpoints: Endpoints {
            guest_tools: guest.is_some(),
            debug,
            control: port("control")?,
            service,
            vnc,
        },
    };
    // A session-specific lock lets read-only clients distinguish this worker
    // from startup, offline maintenance, or a later boot of the same instance.
    let marker = logs.join("ready");
    let live = crate::writing(&marker, "创建运行标记", File::create(&marker))?;
    live.lock()?;
    write_json(&d.path.join("current.json"), &run)?;
    drop(lifecycle);

    let serve = async move {
        let startup = state.clone();
        let startup_logs = logs.clone();
        tokio::spawn(async move { startup.observe_boots(&startup_logs).await });
        let result = loop {
            tokio::select! {
                result=child.wait()=>break result?,
                client=api.accept()=>{
                    let (stream,_)=client?;
                    stream.set_nodelay(true)?;
                    let shared=state.clone();
                    tokio::spawn(async move {
                        let mut io=BufReader::new(stream);
                        if let Err(e)=shared.handle(&mut io).await {
                            let _=send(&mut io,Err::<(),_>(OperationError::new(e, ErrorCode::DeviceOperationFailed))).await;
                        }
                    });
                }
            }
        };
        drop(ownership); // QEMU has released the images. Final logging is per-run.
        drop(live);
        let reason = events.await?;
        // QEMU can abort before sending SHUTDOWN. ExitStatus::code is
        // absent for a signal, so keep the kernel's cause in that case.
        #[cfg(unix)]
        let reason = {
            use std::os::unix::process::ExitStatusExt;
            reason.or_else(|| result.signal().map(|n| format!("signal-{n}")))
        };
        let exit = Exit {
            code: result.code(),
            requested: (reason.as_deref() == Some("host-qmp-quit")).then(|| "quit".to_owned()),
            reason,
            at: Some(stamp()),
        };
        write_json(&logs.join("exit.json"), &exit)
    };
    Ok((run, serve))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_publish_qemu_owned_loopback_listeners() -> Result<()> {
        let devices = json!([
            {"label":"compat_monitor0","filename":"stdio"},
            {"label":"control","filename":"disconnected:tcp:127.0.0.1:50420,server=on"},
            {"label":"tools","filename":"disconnected:tcp:127.0.0.1:50502,server=on"},
            {"label":"external","filename":"disconnected:tcp:0.0.0.0:50000,server=on"},
            {"label":"pending","filename":"disconnected:tcp:127.0.0.1:0,server=on"}
        ]);
        assert_eq!(qmp::socket_port(&devices, "control")?, 50420);
        assert_eq!(qmp::socket_port(&devices, "tools")?, 50502);
        for name in ["external", "pending", "missing", "compat_monitor0"] {
            assert!(qmp::socket_port(&devices, name).is_err());
        }
        Ok(())
    }
}
