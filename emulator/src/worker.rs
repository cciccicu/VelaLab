//! One local supervisor per running band. Bluetooth and touch stay independent
//! of the QMP quit socket and direct host process control.
use crate::{
    BootState, Device, ErrorCode, OperationError, Probe,
    inspection::Inspector,
    lifecycle::{Endpoints, Exit, Run, process_time},
    protocol::{Channel, Health, IO_TIMEOUT, LOCAL, Motion, Request, Startup, receive, send},
    qmp, stamp, write_json,
};
use anyhow::{Context, Result, ensure};
use companion::{Operation, Outcome, Radio, State};
use std::{fs::File, path::Path, process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::TcpListener,
    process::Command,
    sync::{Mutex, watch},
    time::{Instant, timeout, timeout_at},
};

pub(super) struct Service {
    model: &'static crate::Model,
    session: String,
    radio: Radio,
    setup: Option<String>,
    startup: watch::Sender<Startup>,
    probe: Mutex<qmp::Endpoint>,
    input: Mutex<qmp::Endpoint>,
    inspector: Inspector,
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

    async fn reset_error(&self, generation: u64) -> anyhow::Error {
        let mut rx = self.startup.subscribe();
        let _ = rx.wait_for(|s| s.generation != generation).await;
        OperationError::changed().into()
    }

    async fn radio(&self, op: Operation, generation: u64) -> Result<Outcome> {
        let transfer = matches!(op, Operation::Connect | Operation::OpenAstroBox);
        self.radio
            .run_after(
                op,
                async {
                    if self.model.is_xring() {
                        crate::xring::controller_ready(&self.probe).await?;
                    } else if transfer {
                        // A new peer can displace the existing one. Only hand back a free port.
                        let mut endpoint = self.probe.lock().await;
                        let mut q = endpoint.take().await?;
                        let devices = q.execute("query-chardev", serde_json::json!({})).await?;
                        endpoint.release(q);
                        socket_port(&devices, "bt")
                            .context("虚拟蓝牙仍被占用，请先在 AstroBox 中断开")?;
                    }
                    Ok(())
                },
                self.reset_error(generation),
            )
            .await
    }

    fn reset(&self) {
        self.startup
            .send_modify(|s| *s = Startup::new(s.generation + 1));
    }

    // A reset belongs to the same QEMU process but starts a new firmware boot.
    // Cancel old work and never let its result overwrite the new generation.
    async fn observe_boots(&self, device: &Device, logs: &Path) {
        loop {
            let generation = self.startup.borrow().generation;
            let reset = self.reset_error(generation);
            tokio::pin!(reset);
            tokio::select! {
                biased;
                _ = &mut reset => continue,
                _ = self.initialize(device, logs, generation) => {}
            }
            reset.await;
        }
    }

    fn update(&self, generation: u64, change: impl FnOnce(&mut Startup)) -> bool {
        self.startup.send_if_modified(|s| {
            if s.generation != generation {
                return false;
            }
            change(s);
            true
        })
    }

    async fn initialize(&self, device: &Device, logs: &Path, generation: u64) {
        if generation != 0 {
            self.radio.reset().await;
        }
        if let Err(e) = device.wait_for_firmware(self, logs, generation != 0).await {
            let error = OperationError::new(e, ErrorCode::BootFailed);
            eprintln!("固件启动检查失败，{error}");
            self.update(generation, |s| s.boot = BootState::Failed { error });
            return;
        }
        // The screen must already be available to confirm first pairing.
        if !self.update(generation, |s| s.boot = BootState::Ready) {
            return;
        }
        let sync = self.radio(Operation::BootSync(self.setup.clone()), generation);
        tokio::pin!(sync);
        let result = if self.setup.is_some() {
            tokio::select! {
                outcome = &mut sync => outcome,
                consent = crate::guest::setup::confirm_pairing(device.bind_session(self.session.clone()), &self.radio) => {
                    if let Err(e)=consent {
                        eprintln!("未能提交开发配对确认，可在设备上确认，{e:#}");
                    }
                    sync.await
                }
            }
        } else {
            eprintln!("正在连接设备，若出现配对请求请在设备上确认");
            sync.await
        }
        .and_then(|outcome| {
            let Outcome::Time { time_sent } = outcome else {
                anyhow::bail!("校时响应无效");
            };
            Ok(time_sent)
        })
        .map_err(|e| OperationError::new(e, ErrorCode::DeviceOperationFailed));
        match &result {
            Ok(time) => eprintln!("开机校时已入队 {time}"),
            Err(error) => eprintln!("开机校时失败，{error}"),
        }
        self.update(generation, |s| {
            s.clock = Some(result.map(|time| s.time_sent = Some(time)));
        });
    }

    async fn wait_ready(&self, io: &mut Channel, request: &Request) -> Result<u64> {
        let starting = matches!(request, Request::WaitBoot);
        let wait_clock = !starting || self.setup.is_some();
        let mut rx = self.startup.subscribe();
        let before = rx.borrow().clone();
        // The client owns the wait. Never run a queued device action after
        // its client has timed out and closed this one-request connection.
        let ready = tokio::select! {
            biased;
            _ = io.fill_buf() => anyhow::bail!("等待启动的客户端已断开"),
            result = rx.wait_for(|s| {
                s.generation != before.generation
                    || match s.boot {
                        BootState::Starting => false,
                        BootState::Failed { .. } => true,
                        BootState::Ready => !wait_clock || s.clock.is_some(),
                    }
            }) => result?,
        };
        ensure!(
            ready.generation == before.generation,
            OperationError::changed()
        );
        if let BootState::Failed { error } = &ready.boot {
            return Err(error.clone().into());
        }
        // A request already waiting for initial connection shares its failure.
        // A later explicit operation can open a fresh connection.
        if wait_clock
            && (starting || (before.clock.is_none() && !self.connected()))
            && let Some(Err(error)) = &ready.clock
        {
            return Err(error.clone().into());
        }
        Ok(ready.generation)
    }

    pub(super) async fn probe(&self, timeout_secs: u8) -> Result<Probe> {
        timeout(Duration::from_secs(timeout_secs.into()), async {
            let mut endpoint = self.probe.lock().await;
            let mut monitor = endpoint.take().await?;
            let result = monitor.probe(self.model).await?;
            endpoint.release(monitor);
            Ok(result)
        })
        .await
        .with_context(|| format!("QMP 状态查询超时 ({timeout_secs}s)"))?
    }

    async fn until_reset<T>(
        &self,
        generation: u64,
        action: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        tokio::select! {
            biased;
            error = self.reset_error(generation) => Err(error),
            result = action => result,
        }
    }

    // Always release outside the cancellable part, even if the reset came
    // while waiting for a press acknowledgement or the client's next move.
    fn finish_input(&self, generation: u64, action: Result<()>, release: Result<()>) -> Result<()> {
        match (action, release) {
            (Err(cause), Err(up)) => {
                return Err(cause.context(format!("输入失败且无法松开（{up:#}）")));
            }
            (result, up) => result.and(up)?,
        }
        ensure!(
            self.startup.borrow().generation == generation,
            OperationError::changed()
        );
        Ok(())
    }

    async fn crown(&self, steps: i16) -> Result<()> {
        let duration = crate::input::crown_duration(steps)?;
        let mut endpoint = self.input.try_lock().context("设备正在处理其他输入")?;
        let mut sent = 0;
        timeout(IO_TIMEOUT + duration, async {
            let mut monitor = endpoint.take().await.context("连接 QMP 表冠端口")?;
            for i in 0..steps.unsigned_abs() {
                if i != 0 {
                    tokio::time::sleep(crate::input::CROWN_INTERVAL).await;
                }
                let step = if self.model.is_xring() {
                    crate::sensors::Physical::Crown(steps.signum() * 32)
                        .submit(self.model, &mut monitor)
                        .await
                        .map(|_| ())
                } else {
                    monitor.wheel(steps > 0).await
                };
                step.with_context(|| format!("表冠旋转中断，已发送 {sent} 步"))?;
                sent += 1;
            }
            endpoint.release(monitor);
            Ok(())
        })
        .await
        .with_context(|| format!("表冠旋转超时，已发送 {sent} 步"))?
    }

    async fn button(&self, generation: u64, key: crate::Button, ms: u32) -> Result<()> {
        ensure!((1..=10000).contains(&ms), "按键时长超出范围");
        let mut endpoint = self.input.try_lock().context("设备正在处理其他输入")?;
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut q = timeout_at(deadline, endpoint.take())
            .await
            .context("连接 QMP 按键端口超时")??;
        // send-key queues key-up on QEMU's virtual clock. When TCG
        // wakes from WFI that clock may advance past the deadline before
        // the firmware services key-down. Match the host touch clock and
        // hold the input lock until both changes have been acknowledged.
        let press = self
            .until_reset(generation, async {
                timeout_at(deadline, q.key(key, true))
                    .await
                    .context("QMP 按键按下超时")??;
                tokio::time::sleep(Duration::from_millis(ms.into())).await;
                Ok(())
            })
            .await;
        let release = timeout(IO_TIMEOUT, q.key(key, false))
            .await
            .context("QMP 按键松开超时")
            .and_then(|r| r);
        self.finish_input(generation, press, release)?;
        endpoint.release(q);
        Ok(())
    }

    async fn touch(&self, generation: u64, stream: &mut Channel, start: [u16; 2]) -> Result<()> {
        let mut endpoint = self.input.try_lock().context("设备正在处理另一个触摸")?;
        let screen = self.model.screen;
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut monitor = timeout_at(deadline, endpoint.take())
            .await
            .context("连接 QMP 触摸端口超时")??;
        // A dropped client or a missing acknowledgement still needs an up.
        let drag = self
            .until_reset(generation, async {
                timeout_at(deadline, monitor.input(screen, Some(start), Some(true)))
                    .await
                    .context("QMP 按下超时")??;
                loop {
                    send(stream, Ok::<(), OperationError>(())).await?;
                    match receive(stream).await? {
                        Motion::Move(pos) => {
                            timeout(IO_TIMEOUT, monitor.input(screen, Some(pos), None))
                                .await
                                .context("QMP 移动超时")??
                        }
                        Motion::Up => return Ok(()),
                    }
                }
            })
            .await;
        let release = timeout(IO_TIMEOUT, monitor.input(screen, None, Some(false)))
            .await
            .context("QMP 抬起超时")
            .and_then(|r| r);
        self.finish_input(generation, drag, release)?;
        endpoint.release(monitor);
        Ok(())
    }

    async fn handle(&self, io: &mut Channel) -> Result<()> {
        let (session, req): (String, Request) = timeout(IO_TIMEOUT, receive(io))
            .await
            .context("等待管理请求超时")??;
        ensure!(session == self.session, OperationError::changed());
        let generation = match &req {
            Request::Radio(op) if op.is_query() => self.startup.borrow().generation,
            Request::WaitBoot | Request::Radio(_) => self.wait_ready(io, &req).await?,
            _ => self.startup.borrow().generation,
        };
        match &req {
            Request::Button(_, _, Some(expected))
            | Request::Crown(_, Some(expected))
            | Request::Down(_, Some(expected)) => {
                ensure!(*expected == generation, OperationError::changed());
            }
            _ => {}
        }
        match req {
            Request::InputGeneration => send(io, Ok::<_, OperationError>(generation)).await,
            Request::WaitBoot => send(io, Ok::<_, OperationError>(())).await,
            Request::Interconnect {
                package,
                after,
                follow,
            } => {
                crate::interconnect::serve(
                    io,
                    &self.radio,
                    &self.session,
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
                    let mut endpoint = self.probe.lock().await;
                    let mut monitor = endpoint.take().await?;
                    let cpu = monitor.cpu().await?;
                    endpoint.release(monitor);
                    Ok::<_, anyhow::Error>(cpu)
                })
                .await
                .context("QMP 寄存器查询超时")??;
                send(io, Ok::<_, OperationError>(sample)).await
            }
            Request::Status { timeout_secs } => {
                let probe = self
                    .probe(timeout_secs)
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
            Request::Radio(op) => {
                let result = self.radio(op, generation).await?;
                if let Outcome::Time { time_sent } = &result {
                    ensure!(
                        self.update(generation, |s| s.time_sent = Some(time_sent.clone())),
                        OperationError::changed()
                    );
                    eprintln!("手动校时已入队 {time_sent}");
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
            Request::Physical(event) => {
                let mut endpoint = self.input.try_lock().context("设备正在处理其他输入")?;
                let result = timeout(
                    IO_TIMEOUT,
                    self.until_reset(generation, async {
                        let mut q = endpoint.take().await?;
                        let result = event.submit(self.model, &mut q).await?;
                        endpoint.release(q);
                        Ok::<_, anyhow::Error>(result)
                    }),
                )
                .await
                .context("设备传感器请求超时")??;
                drop(endpoint);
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

fn socket_port(chardevs: &serde_json::Value, label: &str) -> Result<u16> {
    chardevs
        .as_array()
        .and_then(|list| list.iter().find(|dev| dev["label"] == label))
        .and_then(|dev| dev["filename"].as_str())
        .and_then(|file| file.strip_prefix("disconnected:tcp:127.0.0.1:"))
        .and_then(|port| port.strip_suffix(",server=on"))
        .and_then(|port| port.parse().ok())
        .filter(|&port| port != 0)
        .with_context(|| format!("QEMU 没有提供 {label} 的本地监听端口"))
}

pub(super) async fn run(d: Device, session: &str, debug: bool) -> Result<()> {
    let starting = d.startup_lock()?;
    let (kernel, settings) = d.guest_boot(debug)?;
    let logs = d.path.join("runs").join(session);
    let api = TcpListener::bind((LOCAL, 0)).await?;
    let service = api.local_addr()?.port();
    let mut cmd = Command::new(&d.host.qemu);
    cmd.current_dir(&d.path)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(File::create(logs.join("qemu.log"))?)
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
    }
    cmd.args([
        "-global",
        &format!("driver=bes.btss,property=bdaddr,value={}", d.config.mac),
        "-chardev",
        // Like the companion end, send the controller's short HCI
        // replies promptly, without waiting for a previous TCP ACK.
        &socket("bt"),
        "-global",
        "driver=bes.btss,property=chardev,value=bt",
    ]);
    if d.model.single_thread_tcg {
        cmd.args(["-accel", "tcg,thread=single"]);
        // Host scheduling must not advance guest timers during boot.
        if d.model.is_xring() || cfg!(target_os = "linux") {
            cmd.args(["-icount", "shift=4"]);
        }
    }
    // Match bes_btss.c's two timing constraints on Linux TCG. AppBringUp
    // closes the temporary RX mailbox immediately after taking TX-done:
    // a late vendor response asserts in hal_intersys_rx_irq_handler.
    // HCI_Reset, conversely, must leave time to consume TX-done.
    #[cfg(target_os = "linux")]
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
    let created = process_time(pid)?.context("QEMU 启动后立即退出")? as f64;
    let (monitor, vnc, sockets) = timeout(Duration::from_secs(10), async {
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
        Ok::<_, anyhow::Error>((monitor, port, sockets))
    })
    .await
    .context("QEMU 初始化超时")??;
    let port = |name: &str| socket_port(&sockets, name);
    let radio = Radio::new(d.config.mac.clone(), d.path.join("companion"), port("bt")?)?;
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
        model: d.model,
        session: session.to_string(),
        radio,
        setup: settings.and_then(|s| s.setup),
        startup: watch::channel(Startup::new(0)).0,
        probe: Mutex::new(qmp::Endpoint::new(port("probe")?)),
        input: Mutex::new(qmp::Endpoint::new(port("input")?)),
        inspector: Inspector::new(&d, port("inspect")?, vnc),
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
            eprintln!("无法记录 QMP 复位事件 {reset:?}，{error:#}");
        }
    }));
    let run = Run {
        instance_id: d.config.instance_id,
        session: session.to_owned(),
        pid,
        created,
        endpoints: Endpoints {
            guest,
            debug,
            control: port("control")?,
            service,
            vnc,
        },
    };
    write_json(&d.path.join("current.json"), &run)?;
    drop(starting);
    File::create(logs.join("ready"))?;
    let startup = state.clone();
    let startup_logs = logs.clone();
    tokio::spawn(async move { startup.observe_boots(&d, &startup_logs).await });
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
        reason,
        at: Some(stamp()),
        requested: None,
    };
    write_json(&logs.join("exit.json"), &exit)?;
    Ok(())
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
        assert_eq!(socket_port(&devices, "control")?, 50420);
        assert_eq!(socket_port(&devices, "tools")?, 50502);
        for name in ["external", "pending", "missing", "compat_monitor0"] {
            assert!(socket_port(&devices, name).is_err());
        }
        Ok(())
    }
}
