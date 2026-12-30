//! Operations on one disposable instance, with the same CLI as a normal user.
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use velalab_emulator::{
    BluetoothState, Device, DeviceInfo, ErrorCode, Host, OperationError, WidgetTree,
    XringDiagnostics,
};

pub(super) struct Lab {
    cli: PathBuf,
    host: Host,
    pub(super) rt: tokio::runtime::Runtime,
    pub(super) temp: tempfile::TempDir,
}

pub(super) struct Sample {
    pub session: String,
    pub device: DeviceInfo,
    pub panel_visible: bool,
    pub xring: XringDiagnostics,
}

impl Lab {
    pub(super) fn new() -> Result<Self> {
        let cli =
            PathBuf::from(env::var_os("VELALAB_XRING_CLI").context("需要 VELALAB_XRING_CLI")?)
                .canonicalize()?;
        let qemu = env::var_os("VELALAB_QEMU").context("需要 VELALAB_QEMU")?;
        let temp = tempfile::tempdir()?;
        let root = cli
            .parent()
            .and_then(|bin| bin.parent())
            .context("请指定 bin 下的 velalab")?;
        let worker = root
            .join("libexec")
            .join(format!("velalab-emulator{}", env::consts::EXE_SUFFIX));
        Ok(Self {
            host: Host::new(worker, qemu, temp.path().join("instances")),
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
            cli,
            temp,
        })
    }

    pub(super) fn invoke(&self, args: &[&str]) -> Result<()> {
        let output = Command::new(&self.cli)
            .env("VELALAB_HOME", self.temp.path())
            .args(args)
            .output()
            .with_context(|| format!("执行 {}", args[0]))?;
        ensure!(
            output.status.success(),
            "{} 失败，{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    pub(super) fn command(&self, args: &[&str]) -> Result<()> {
        self.invoke(&[&["device", "xrtest"][..], args].concat())
    }

    pub(super) fn device(&self) -> Result<Device> {
        self.host.device("xrtest")
    }

    pub(super) fn sample(&self, session: &str) -> Result<Sample> {
        let s = self.rt.block_on(self.device()?.status())?;
        ensure!(s.session.as_deref() == Some(session), "运行会话已改变");
        let p = s
            .probe
            .with_context(|| format!("读取状态失败，{:?}，退出信息 {:?}", s.qmp_error, s.exit))?;
        ensure!(p.qmp == "running", "QEMU 状态为 {}", p.qmp);
        Ok(Sample {
            session: session.to_owned(),
            device: s.device,
            panel_visible: p.panel_visible,
            xring: p.xring.context("缺少 XRING 诊断信息")?,
        })
    }

    // Only the temporary empty disk is eligible for first-pair confirmation.
    // The worker starts pairing after reporting a usable screen.
    pub(super) fn start(&self) -> Result<Sample> {
        self.command(&["start"])?;
        self.wait_connected(true)
    }

    pub(super) fn restart(&self) -> Result<Sample> {
        self.command(&["restart"])?;
        self.wait_connected(false)
    }

    fn wait_connected(&self, first_pair: bool) -> Result<Sample> {
        let device = self.device()?;
        let mut status = self.rt.block_on(device.status())?;
        let session = status.session.clone().context("设备未启动")?;
        let until = Instant::now() + Duration::from_secs(135);
        let mut confirmed = false;
        while status.time_sent.is_none() || status.bluetooth != Some(BluetoothState::Connected) {
            if let Some(reason) = status.clock_error {
                anyhow::bail!("开机校时失败，{reason}");
            }
            ensure!(Instant::now() < until, "等待开机校时超时");
            if first_pair && !confirmed && status.bluetooth == Some(BluetoothState::Connecting) {
                let tree = self.drawn_page(until)?;
                let mut labels: Vec<_> = tree
                    .nodes
                    .iter()
                    .filter_map(|n| n.text.as_deref())
                    .collect();
                // The S4 system layer paints its title after the peer name.
                labels.sort_unstable();
                if labels == ["AstroBox", "配对请求"] {
                    let buttons: Vec<_> = tree
                        .nodes
                        .iter()
                        .filter(|n| matches!(n.kind.as_str(), "btn" | "zoombtn"))
                        .collect();
                    ensure!(
                        tree.session == session && buttons.len() == 2,
                        "配对会话或控件异常"
                    );
                    let left = buttons[0].bounds;
                    let right = buttons[1].bounds;
                    let [x1, y1, x2, y2] = right;
                    let known = match (status.device.model.as_str(), status.device.version.as_str())
                    {
                        ("o65m", "3.110.078") => {
                            tree.screen == [432, 514]
                                && left == [32, 410, 211, 505]
                                && right == [220, 410, 399, 505]
                        }
                        ("o62m", "3.1.115") => {
                            tree.screen == [466, 466]
                                && left == [85, 334, 228, 429]
                                && right == [237, 334, 380, 429]
                        }
                        _ => false,
                    };
                    ensure!(known, "配对页与测试布局不符，未确认");
                    self.command(&[
                        "tap",
                        &((x1 + x2 + 1) / 2).to_string(),
                        &((y1 + y2 + 1) / 2).to_string(),
                    ])?;
                    confirmed = true;
                }
            }
            thread::sleep(Duration::from_millis(350));
            status = self.rt.block_on(device.status())?;
            ensure!(
                status.session.as_deref() == Some(&session),
                "配对期间会话改变"
            );
        }
        self.sample(&session)
    }

    pub(super) fn drawn_page(&self, until: Instant) -> Result<WidgetTree> {
        let session = self.device()?.session()?;
        loop {
            match self.rt.block_on(session.inspect()) {
                Err(e)
                    if Instant::now() < until
                        && e.downcast_ref::<OperationError>()
                            .is_some_and(|w| w.code == ErrorCode::WidgetPending) =>
                {
                    thread::sleep(Duration::from_millis(300));
                }
                result => return result,
            }
        }
    }

    pub(super) fn capture(&self, name: &str, screen: [u32; 2]) -> Result<Vec<u8>> {
        let path = self.temp.path().join(name);
        self.command(&["screenshot", path.to_str().context("截图路径编码")?])?;
        let png = fs::read(&path)?;
        ensure!(
            png.len() >= 24 && png.starts_with(b"\x89PNG\r\n\x1a\n"),
            "未收到 PNG"
        );
        for (p, expected) in png[16..24].chunks_exact(4).zip(screen) {
            ensure!(
                u32::from_be_bytes(p.try_into()?) == expected,
                "截图分辨率错误"
            );
        }
        Ok(png)
    }
}

// A reset alone can generate two rising edges. Require the subsequent
// stack traffic and a drained queue without depending on exact timings.
pub(super) fn nci_exchange(d: &XringDiagnostics, board: &str) -> bool {
    let (nfc, touch) = match board {
        "o65m" => (0xd11a06, 0x01010004),
        "o62m" => (0x010144, 0x01030000),
        _ => return false,
    };
    d.nfc_version == nfc && d.touch_version == touch && !d.nfc_ready && d.nfc_ready_edges >= 40
}
