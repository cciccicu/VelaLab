//! Explicitly ignored end-to-end tests. Never select a user's instance.
//! Failed runs keep their private directory and logs for diagnosis.
use crate::{
    BluetoothState, ConfigUpdate, DebugService, DevelopmentSetup, Device, Host, Session,
    SetupChange, StartOptions,
};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};
use tempfile::TempDir;

pub(super) struct Lab {
    pub root: TempDir,
    pub device: Device,
}

impl Lab {
    pub async fn create(board: &str, version: &str) -> Result<Self> {
        Self::configure(
            board,
            version,
            SetupChange::Set(DevelopmentSetup {
                language: "zh_CN".into(),
            }),
        )
        .await
    }

    // A filesystem round trip needs Guest Tools, independently of SPP.
    pub async fn guest_only(board: &str, version: &str) -> Result<Self> {
        Self::configure(board, version, SetupChange::Keep).await
    }

    async fn configure(board: &str, version: &str, development_setup: SetupChange) -> Result<Self> {
        let home = velalab_paths::home()?;
        fs::create_dir_all(&home)?;
        let mut root = tempfile::Builder::new()
            .prefix(".storage-test-")
            .tempdir_in(home)?;
        root.disable_cleanup(true);
        eprintln!("storage test {board}@{version}: {}", root.path().display());
        let mut host = Host::at_root(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
        host.instances = root.path().join("instances");
        let config = ConfigUpdate {
            display_name: Some("原实例".into()),
            debug_service: Some(DebugService::Enabled),
            development_setup,
        };
        host.create(board, Some(version), "source", None, config)
            .await?;
        Ok(Self {
            root,
            device: host.device("source")?,
        })
    }

    pub fn finish(self) -> Result<()> {
        for device in self.device.host.devices()? {
            ensure!(
                matches!(device, Ok(d) if d.pid.is_none()),
                "测试实例未正常停止"
            );
        }
        self.root.close()?;
        Ok(())
    }
}

pub(super) async fn online<T>(
    device: &Device,
    action: impl AsyncFnOnce(Session) -> Result<T>,
) -> Result<T> {
    with_session(device, false, action).await
}

pub(super) async fn with_session<T>(
    device: &Device,
    debug: bool,
    action: impl AsyncFnOnce(Session) -> Result<T>,
) -> Result<T> {
    let result = async {
        let started = device
            .start(StartOptions {
                debug,
                wait: true,
                wait_timeout: None,
            })
            .await?;
        if device.config()?.development_setup.is_some() {
            let prefs = started.guest_preferences.context("未完成开发初始化")?;
            ensure!(
                prefs.locale.as_deref() == Some("zh_CN"),
                "语言未读回 {prefs:?}"
            );
        }
        ensure!(
            started.status.boot == Some(crate::BootState::Ready),
            "原厂系统尚未就绪，状态为 {:?}",
            started.status
        );
        let s = device.session()?;
        let nonce = getrandom::u32()?;
        ensure!(s.guest_info(nonce).await?.echo == nonce);
        eprintln!(
            "{} session {}: boot={:?} bluetooth={:?} Guest Tools OK",
            device.name,
            s.id(),
            started.status.boot,
            started.status.bluetooth
        );
        action(s).await
    }
    .await;
    if device.running()?.is_some() {
        if result.is_err() {
            // Explicit, read-only diagnosis. Never retry the failed operation.
            eprintln!("storage trial failed, status={:?}", device.status().await);
            eprintln!("faults={:?}", device.faults().await);
            if let Ok(session) = device.session() {
                let image = async {
                    let path = device.logs_dir(session.id()).join("storage-failure.png");
                    fs::write(&path, session.frame().await?.png()?)?;
                    Ok::<_, anyhow::Error>(path)
                }
                .await;
                eprintln!("screen={image:?}");
                eprintln!(
                    "separate Guest Tools diagnostic={:?}",
                    session.guest_info(0x5a11).await
                );
            }
        }
        device.stop(false).await?;
    }
    result
}

pub(super) async fn companion(s: &crate::Session) -> Result<()> {
    let mut statuses = s.subscribe_status().await?;
    let connected = tokio::time::timeout(
        companion::CONNECT_TIMEOUT,
        statuses.wait_for(|sample| match sample {
            Ok(s) => matches!(
                s.bluetooth,
                Some(BluetoothState::Connected | BluetoothState::Lost)
            ),
            Err(_) => true,
        }),
    )
    .await??;
    ensure!(
        connected
            .as_ref()
            .is_ok_and(|s| s.bluetooth == Some(BluetoothState::Connected))
    );
    drop(connected);
    let faces = s.watchfaces().await?;
    ensure!(!faces.is_empty());
    eprintln!(
        "{} session {}: connected, {} watchfaces",
        s.device.name,
        s.id(),
        faces.len()
    );
    Ok(())
}

pub(super) async fn put(s: &Session, path: &str, bytes: &[u8], replace: bool) -> Result<()> {
    let input = tempfile::NamedTempFile::new_in(&s.device.host.instances)?;
    fs::write(input.path(), bytes)?;
    ensure!(s.files().put(input.path(), path, replace).await? == bytes.len() as u64);
    Ok(())
}

pub(super) async fn check(s: &Session, path: &str, bytes: &[u8]) -> Result<()> {
    let folder = tempfile::tempdir_in(&s.device.host.instances)?;
    let out = folder.path().join("readback");
    ensure!(s.files().get(path, &out).await? == bytes.len() as u64);
    ensure!(fs::read(out)? == bytes, "文件内容不一致 {path}");
    Ok(())
}

/// Return through with_session's diagnostic and shutdown path even when
/// the marker is unexpectedly still present.
pub(super) async fn absent(s: &Session, path: &str) -> Result<()> {
    match s.files().stat(path).await {
        Ok(_) => anyhow::bail!("测试文件仍然存在 {path}"),
        Err(e) if crate::OperationError::classify(&e).code == crate::ErrorCode::PathNotFound => {
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("核对测试文件是否已移除 {path}")),
    }
}

#[tokio::test]
#[ignore = "needs n66@3.1.32, a built worker, QEMU and Guest Tools"]
async fn exclusive_access_starts_only_after_quit() -> Result<()> {
    let lab = Lab::create("n66", "3.1.32").await?;
    online(&lab.device, async |s| {
        let blocked = s.device.offline().err().context("运行时误授予离线锁")?;
        ensure!(
            crate::OperationError::classify(&blocked).code == crate::ErrorCode::InstanceRunning
        );
        companion(&s).await?;
        let path = "/data/offline-guard";
        put(&s, path, b"online", false).await?;
        check(&s, path, b"online").await
    })
    .await?;
    drop(lab.device.offline()?);
    lab.finish()
}

pub(super) async fn file_round_trip(board: &str, version: &str) -> Result<()> {
    use super::volume::Edit;
    use crate::Storage;
    let lab = Lab::guest_only(board, version).await?;
    let (partition, lookup, original, changed) = match lab.device.model.storage {
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::Resource { .. } => {
            use crate::provision::nand::CHUNK;
            (
                "data",
                "/offline/test",
                vec![b'A'; CHUNK * 3 + 1],
                vec![b'B'; CHUNK + 7],
            )
        }
        _ => {
            let name = if lab.device.model.is_xring() {
                "user_data"
            } else {
                "data"
            };
            (
                name,
                "/OFFLINE/test",
                vec![0x53; 100_003],
                vec![0x42; 35_000],
            )
        }
    };
    {
        let mut gate = lab.device.offline()?;
        gate.edit_files(
            partition,
            &[
                Edit::Mkdir("/offline"),
                Edit::Put {
                    path: "/offline/test",
                    data: &original,
                    replace: false,
                },
            ],
        )?;
        ensure!(gate.files(partition)?.read(lookup, original.len())? == original);
        ensure!(
            gate.edit_files(
                partition,
                &[Edit::Remove("/offline/test"), Edit::Remove("/missing")]
            )
            .is_err()
        );
        ensure!(gate.files(partition)?.list("/offline")?.len() == 1);
    }
    online(&lab.device, async |s| {
        check(&s, "/data/offline/test", &original).await?;
        put(&s, "/data/offline/test", &changed, true).await?;
        put(&s, "/data/offline/second", b"from guest", false).await
    })
    .await?;
    {
        let mut gate = lab.device.offline()?;
        {
            let mut view = gate.files(partition)?;
            ensure!(view.read("/offline/test", original.len())? == changed);
            ensure!(view.read("/offline/second", 100)? == b"from guest");
        }
        gate.edit_files(
            partition,
            &[
                Edit::Remove("/offline/second"),
                Edit::Put {
                    path: "/offline/test",
                    data: b"last",
                    replace: true,
                },
                Edit::Rename {
                    from: "/offline/test",
                    to: "/offline/renamed",
                },
                Edit::Rename {
                    from: "/offline",
                    to: "/offline-ok",
                },
            ],
        )?;
        ensure!(gate.files(partition)?.list("/offline-ok")?.len() == 1);
    }
    online(&lab.device, async |s| {
        check(&s, "/data/offline-ok/renamed", b"last").await
    })
    .await?;
    lab.finish()
}
