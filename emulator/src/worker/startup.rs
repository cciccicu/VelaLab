//! Firmware boot generations, initial companion sync and reset cancellation.
use super::Service;
use crate::{
    BootState, ErrorCode, OperationError,
    protocol::{Channel, Request, Startup},
};
use anyhow::{Context, Result, ensure};
use companion::{Operation, Outcome};
use std::path::Path;
use tokio::io::AsyncBufReadExt;

impl Service {
    pub(super) async fn reset_error(&self, generation: u64) -> anyhow::Error {
        let mut rx = self.startup.subscribe();
        let _ = rx.wait_for(|s| s.generation != generation).await;
        OperationError::changed().into()
    }

    pub(super) async fn until_reset<T>(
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

    pub(super) fn reset(&self) {
        self.startup
            .send_modify(|s| *s = Startup::new(s.generation + 1));
    }

    // A reset belongs to the same QEMU process but starts a new firmware boot.
    // Cancel old work and never let its result overwrite the new generation.
    pub(super) async fn observe_boots(&self, logs: &Path) {
        loop {
            let generation = self.startup.borrow().generation;
            let reset = self.reset_error(generation);
            tokio::pin!(reset);
            tokio::select! {
                biased;
                _ = &mut reset => continue,
                _ = self.initialize(logs, generation) => {}
            }
            reset.await;
        }
    }

    pub(super) fn update(&self, generation: u64, change: impl FnOnce(&mut Startup)) -> bool {
        self.startup.send_if_modified(|s| {
            if s.generation != generation {
                return false;
            }
            change(s);
            true
        })
    }

    async fn initialize(&self, logs: &Path, generation: u64) {
        if generation != 0 {
            self.radio.reset().await;
        }
        if let Err(e) = self
            .session
            .device()
            .wait_for_firmware(self, logs, generation != 0)
            .await
        {
            let error = OperationError::new(e, ErrorCode::BootFailed);
            log::info!("固件启动检查失败，{error}");
            self.update(generation, |s| s.boot = BootState::Failed { error });
            return;
        }
        // A dedicated firmware session for this boot, independent of setup,
        // pairing, the debug sockets and the lifetime of any client window.
        if self.guest.is_some()
            && let Err(error) = self.session.keep_awake(true).await
        {
            log::warn!("未能启用调试常亮，{error:#}");
        }
        // Publish firmware readiness before opening the first companion link.
        if !self.update(generation, |s| s.boot = BootState::Ready) {
            return;
        }
        let result = self
            .sync_device(generation)
            .await
            .map_err(|e| OperationError::new(e, ErrorCode::DeviceOperationFailed));
        match &result {
            Ok(time) => log::info!("开机校时已入队 {time}"),
            Err(error) => log::info!("开机初始化失败，{error}"),
        }
        self.update(generation, |s| {
            s.clock = Some(result.map(|time| s.time_sent = Some(time)));
        });
    }

    async fn sync_device(&self, generation: u64) -> Result<String> {
        let sync = self.radio(
            Operation::BootSync {
                locale: self.setup.clone(),
                twelve_hour: None,
            },
            generation,
        );
        let outcome = if self.setup.is_some() {
            crate::guest::setup::with_confirmation(&self.session, &self.radio, &self.probe, sync)
                .await
        } else {
            log::info!("正在连接设备，若出现配对请求请在设备上确认");
            sync.await
        }?;
        let Outcome::Time { time_sent } = outcome else {
            anyhow::bail!("校时响应无效");
        };
        if self.setup.is_some() {
            self.preinstall_manager(generation)
                .await
                .context("预装 Canopus 开发版 Manager 失败")?;
        }
        Ok(time_sent)
    }

    async fn preinstall_manager(&self, generation: u64) -> Result<()> {
        let path = self
            .session
            .device()
            .path
            .join(crate::canopus_manager::PENDING);
        if !path.try_exists()? {
            return Ok(());
        }
        log::info!("首次初始化，正在预装 Canopus 开发版 Manager");
        let pending = tempfile::TempPath::try_from_path(path)?;
        let Outcome::Watchfaces { watchfaces } =
            self.radio(Operation::Watchfaces, generation).await?
        else {
            anyhow::bail!("表盘列表响应无效");
        };
        let previous = watchfaces
            .into_iter()
            .find(|f| f.current == Some(true))
            .context("无法确定当前表盘，未执行预装")?;
        let op = Operation::InstallWatchface {
            path: pending.to_owned(),
        };
        let Outcome::WatchfaceInstalled {
            installed_watchface,
        } = self.radio(op, generation).await?
        else {
            anyhow::bail!("表盘安装响应无效");
        };
        if installed_watchface.current != Some(false) {
            self.radio(Operation::SetWatchface { id: previous.id }, generation)
                .await?;
        }
        pending.close()?;
        log::info!("Canopus 开发版 Manager 已预装");
        Ok(())
    }

    pub(super) async fn request_generation(
        &self,
        io: &mut Channel,
        request: &Request,
    ) -> Result<u64> {
        let starting = matches!(request, Request::WaitBoot);
        let radio_action =
            matches!(request, Request::Radio(op, _) | Request::Transfer(op, _) if op.needs_boot());
        if !starting && !radio_action {
            return request.generation(self.startup.borrow().generation);
        }
        let wait_clock = !starting || self.setup.is_some();
        let mut rx = self.startup.subscribe();
        let before = rx.borrow().clone();
        // Reject an obsolete sequence before waiting on another boot. The
        // same snapshot anchors both this check and the reset observer.
        request.generation(before.generation)?;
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
}
