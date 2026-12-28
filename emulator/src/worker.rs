//! One local supervisor per running band. Bluetooth and touch stay independent
//! of the QMP quit socket and direct host process control.
use crate::{
    BootState, Device, Probe, WorkerCode, WorkerError,
    inspection::Inspector,
    lifecycle::{Endpoints, Exit, Run, process_time},
    protocol::{Channel, Health, IO_TIMEOUT, LOCAL, Motion, Request, Startup, receive, send},
    qmp, stamp, write_json,
};
use anyhow::{Context, Result, ensure};
use companion::{Operation, Outcome, Radio, State};
use std::{fs::File, path::Path, process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::BufReader,
    net::TcpListener,
    process::Command,
    sync::{Mutex, watch},
    time::{Instant, timeout, timeout_at},
};

pub(super) struct Service {
    model: &'static crate::Model,
    session: String,
    radio: Radio,
    startup: watch::Sender<Startup>,
    probe: Mutex<qmp::Endpoint>,
    input: Mutex<qmp::Endpoint>,
    inspector: Inspector,
}

impl Service {
    pub(super) fn connected(&self) -> bool {
        self.radio.state() == State::Connected
    }

    pub(super) async fn inspect(&self) -> Result<Vec<crate::WidgetNode>> {
        self.inspector.inspect(self.connected()).await
    }

    async fn reset_error(&self, generation: u64) -> anyhow::Error {
        let mut rx = self.startup.subscribe();
        let _ = rx.wait_for(|s| s.generation != generation).await;
        WorkerError::changed().into()
    }

    async fn radio(&self, op: Operation, generation: u64) -> Result<Outcome> {
        self.radio
            .run_after(
                op,
                async {
                    if self.model.is_xring() {
                        crate::xring::controller_ready(&self.probe).await?;
                    }
                    Ok(())
                },
                self.reset_error(generation),
            )
            .await
    }

    fn reset(&self) {
        self.inspector.on_reset();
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
            let error = WorkerError::new(e, WorkerCode::BootFailed);
            eprintln!("固件启动检查失败，{error}");
            self.update(generation, |s| s.boot = BootState::Failed { error });
            return;
        }
        // The screen must already be available to confirm first pairing.
        if !self.update(generation, |s| s.boot = BootState::Ready) {
            return;
        }
        eprintln!("正在连接设备，若出现配对请求请在设备上确认");
        let result = self
            .radio(Operation::SyncTime(None), generation)
            .await
            .and_then(|outcome| {
                let Outcome::Time { time_sent } = outcome else {
                    anyhow::bail!("校时响应无效");
                };
                Ok(time_sent)
            })
            .map_err(|e| WorkerError::new(e, WorkerCode::DeviceOperationFailed));
        match &result {
            Ok(time) => eprintln!("已发送开机校时 {time}"),
            Err(error) => eprintln!("开机校时失败，{error}"),
        }
        self.update(generation, |s| s.clock = Some(result));
    }

    async fn wait_ready(&self, radio: bool) -> Result<u64> {
        let mut rx = self.startup.subscribe();
        let before = rx.borrow().clone();
        let ready = rx
            .wait_for(|s| {
                s.generation != before.generation
                    || match s.boot {
                        BootState::Starting => false,
                        BootState::Failed { .. } => true,
                        BootState::Ready => !radio || s.clock.is_some(),
                    }
            })
            .await?;
        ensure!(
            ready.generation == before.generation,
            WorkerError::changed()
        );
        if let BootState::Failed { error } = &ready.boot {
            return Err(error.clone().into());
        }
        // A request already waiting for initial connection shares its failure.
        // A later explicit operation can open a fresh connection.
        if radio
            && before.clock.is_none()
            && !self.connected()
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
            WorkerError::changed()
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
                    send(stream, Ok::<(), WorkerError>(())).await?;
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
        ensure!(session == self.session, WorkerError::changed());
        let generation = self.startup.borrow().generation;
        match req {
            Request::WaitBoot => {
                self.wait_ready(false).await?;
                send(io, Ok::<_, WorkerError>(())).await
            }
            Request::Inspect => {
                let nodes = self.inspect().await?;
                send(io, Ok::<_, WorkerError>(nodes)).await
            }
            Request::Status { timeout_secs } => {
                let probe = self
                    .probe(timeout_secs)
                    .await
                    .map_err(|e| WorkerError::new(e, WorkerCode::DeviceOperationFailed));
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
                send(io, Ok::<_, WorkerError>(health)).await
            }
            Request::Radio(op) => {
                let generation = self.wait_ready(true).await?;
                let result = self.radio(op, generation).await?;
                if let Outcome::Time { time_sent } = &result {
                    ensure!(
                        self.update(generation, |s| s.clock = Some(Ok(time_sent.clone()))),
                        WorkerError::changed()
                    );
                    eprintln!("已发送手动校时 {time_sent}");
                }
                send(io, Ok::<_, WorkerError>(result)).await
            }
            Request::Button(key, ms) => {
                self.button(generation, key, ms).await?;
                send(io, Ok::<_, WorkerError>(())).await
            }
            Request::Crown(steps) => {
                self.until_reset(generation, self.crown(steps)).await?;
                send(io, Ok::<_, WorkerError>(())).await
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
                send(io, Ok::<_, WorkerError>(result)).await
            }
            Request::Down(pos) => {
                self.touch(generation, io, pos).await?;
                send(io, Ok::<_, WorkerError>(())).await
            }
        }
    }
}

async fn reserve() -> Result<TcpListener> {
    Ok(TcpListener::bind((LOCAL, 0)).await?)
}

pub(super) async fn run(d: Device, session: &str, debug: bool) -> Result<()> {
    let starting = d.startup_lock()?;
    let logs = d.path.join("runs").join(session);
    let api = reserve().await?;
    let service = api.local_addr()?.port();
    let ports = [
        reserve().await?,
        reserve().await?,
        reserve().await?,
        reserve().await?,
        reserve().await?,
    ];
    let [control, probe, input, bt, inspect] =
        ports.each_ref().map(|s| s.local_addr().unwrap().port());
    let radio = Radio::new(d.config.mac.clone(), d.path.join("companion"), bt)?;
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
            "vela_ap.bin",
            "-display",
            "none",
            "-monitor",
            "none",
            "-vnc",
            "127.0.0.1:10100,to=10199,share=force-shared",
            "-qmp",
            "stdio",
        ]);
    if d.model.is_xring() {
        cmd.args(crate::xring::QEMU_ARGS);
    }
    cmd.args([
        "-global",
        &format!("driver=bes.btss,property=bdaddr,value={}", d.config.mac),
        "-chardev",
        // Like the companion end, send the controller's short HCI
        // replies promptly, without waiting for a previous TCP ACK.
        &format!("socket,id=bt,host=127.0.0.1,port={bt},server=on,wait=off,nodelay=on"),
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
    // Under Linux TCG contention the default 1 ms HCI_Reset reply can
    // overtake the sender taking TX-done (bes_serial_hci2 assertion).
    // Give best1503 the reset time used by the other two BES machines.
    #[cfg(target_os = "linux")]
    if d.model.chip == "best1503" {
        cmd.args([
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
    for port in [control, probe, input, inspect] {
        cmd.args([
            "-qmp",
            &format!("tcp:127.0.0.1:{port},server=on,wait=off,nodelay=on"),
        ]);
    }
    let debug_sockets = if debug {
        Some([reserve().await?, reserve().await?])
    } else {
        None
    };
    let debug = debug_sockets.as_ref().map(|pair| {
        let [gdb, uart] = pair.each_ref().map(|s| s.local_addr().unwrap().port());
        cmd.args(["-gdb", &format!("tcp:127.0.0.1:{gdb}")]);
        crate::DebugPorts { gdb, uart }
    });
    for i in 0..3 {
        let file = format!("runs/{session}/uart{i}.log");
        if let Some(ports) = debug.filter(|_| i == d.model.uart) {
            cmd.args(["-chardev", &format!(
                "socket,id=console,host=127.0.0.1,port={},server=on,wait=off,nodelay=on,logfile={file}", ports.uart
            ), "-serial", "chardev:console"]);
        } else {
            cmd.args(["-serial", &format!("file:{file}")]);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    drop(ports);
    drop(debug_sockets);
    let mut child = cmd.spawn().context("启动 QEMU 失败")?;
    let pid = child.id().context("QEMU 已退出")?;
    let created = process_time(pid)?.context("QEMU 启动后立即退出")? as f64;
    let (monitor, vnc) = timeout(Duration::from_secs(10), async {
        let mut monitor =
            qmp::Monitor::init(child.stdout.take().unwrap(), child.stdin.take().unwrap()).await?;
        let vnc = monitor.execute("query-vnc", serde_json::json!({})).await?;
        let port = vnc["service"]
            .as_str()
            .context("QEMU 没有开启 VNC")?
            .parse::<u16>()?;
        Ok::<_, anyhow::Error>((monitor, port))
    })
    .await
    .context("QEMU 初始化超时")??;
    let state = Arc::new(Service {
        model: d.model,
        session: session.to_string(),
        radio,
        startup: watch::channel(Startup::new(0)).0,
        probe: Mutex::new(qmp::Endpoint::new(probe)),
        input: Mutex::new(qmp::Endpoint::new(input)),
        inspector: Inspector::new(&d, inspect, vnc),
    });
    let watch = Arc::clone(&state);
    let events = tokio::spawn(monitor.events(move || watch.reset()));
    let run = Run {
        instance_id: d.config.instance_id,
        session: session.to_owned(),
        pid,
        created,
        endpoints: Endpoints {
            debug,
            control,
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
                        let _=send(&mut io,Err::<(),_>(WorkerError::new(e, WorkerCode::DeviceOperationFailed))).await;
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
