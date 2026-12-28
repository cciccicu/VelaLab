//! Access to the **peer** end of QEMU's local H4 controller. Never attach a
//! second client to a running companion or a radio already in use.
use crate::{Device, qmp::Endpoint};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};

fn controller(rows: &Value) -> Result<u16> {
    let dev = rows
        .as_array()
        .and_then(|list| list.iter().find(|r| r["label"] == "bt"))
        .context("QEMU 未提供 XRING 虚拟蓝牙端点")?;
    let address = dev["filename"].as_str().context("虚拟控制器地址无效")?;
    let port = address
        .strip_prefix("disconnected:tcp:127.0.0.1:")
        .and_then(|s| s.split_once(','))
        .filter(|(_, opts)| opts.split(',').any(|x| x == "server=on"))
        .and_then(|(p, _)| p.parse::<u16>().ok())
        .filter(|p| *p != 0);
    port.context("虚拟控制器已连接或不是本机回环监听端点")
}

// Closing the previous peer can immediately trigger a new page attempt
// from the watch. An open TCP listener alone does not mean the controller
// is ready for the next peer. Observe the guest clock and scan state, never
// resubmit a Create Connection request.
#[derive(Default)]
struct PageScan {
    since: Option<u64>,
}

impl PageScan {
    fn stable(&mut self, scanning: bool, now_ms: u64, last_page_ms: u64, interval_ms: u64) -> bool {
        if !scanning || self.since.is_some_and(|start| now_ms < start) {
            self.since = None;
            return false;
        }
        let observed = now_ms - *self.since.get_or_insert(now_ms);
        let Some(age) = now_ms.checked_sub(last_page_ms) else {
            self.since = None;
            return false;
        };
        // On first use there may be no guest page. Observe long enough to
        // cover the initial startup burst on a previously paired watch.
        if last_page_ms == 0 {
            return observed >= 2100;
        }
        if observed < 300 || age < 300 {
            return false;
        }
        // Scan enable can stay set during outbound paging. Both watches
        // initially wait 2 s, then back off. Estimate contention from the
        // *observed* interval. Keep the 13-command H4 setup (~520 guest ms)
        // clear of the next fixed or doubled interval, including jitter.
        // This is scheduling advice, not a prediction of link success.
        let gap = if interval_ms == 0 { 2000 } else { interval_ms };
        [gap, gap.saturating_mul(2)]
            .into_iter()
            .all(|due| age.saturating_add(900) < due || age > due.saturating_add(300))
    }
}

// The initial 2.1 s scan window uses guest time. During the initial
// RPK scan under Win64/Wine this can exceed ten host seconds.
pub(crate) const CONTROLLER_TIMEOUT: Duration =
    Duration::from_secs(if cfg!(windows) { 60 } else { 10 });

pub(crate) async fn controller_ready(probe: &Mutex<Endpoint>, require_scan: bool) -> Result<u16> {
    let mut progress = None;
    timeout(CONTROLLER_TIMEOUT, async {
        let mut scan = PageScan::default();
        loop {
            let mut endpoint = probe.lock().await;
            let mut q = endpoint.take().await?;
            let p = super::probe(&mut q).await?;
            ensure!(p.qmp == "running", "XRING 设备未运行");
            let hw = p.xring.context("缺少 XRING 时钟")?;
            progress = Some((hw.virtual_ms, p.bt_page_scan));
            if !require_scan
                || scan.stable(
                    p.bt_page_scan,
                    hw.virtual_ms,
                    hw.hci_last_page_ms,
                    hw.hci_page_interval_ms,
                )
            {
                let devices = q.execute("query-chardev", json!({})).await?;
                endpoint.release(q);
                break controller(&devices);
            }
            // Keep status queries available throughout the controller wait.
            endpoint.release(q);
            drop(endpoint);
            sleep(Duration::from_millis(60)).await;
        }
    })
    .await
    .with_context(|| match progress {
        Some((ms, scan)) => format!("等待 XRING H4 控制器就绪超时，来宾 {ms} ms，寻呼扫描 {scan}"),
        None => "等待 XRING H4 控制器就绪超时，未收到状态".to_owned(),
    })?
}

impl Device {
    /// Loopback port for a developer-supplied H4 peer during the current
    /// XRING session. Release the built-in companion first. The next device
    /// operation can reconnect it after the external peer closes its link.
    pub async fn xring_hci_port(&self) -> Result<u16> {
        ensure!(
            self.model.is_xring(),
            "{} 不支持独占 XRING H4 连接",
            self.name
        );
        let run = self.active()?;
        if self.paired() {
            self.radio(companion::Operation::Disconnect)
                .await
                .context("释放内置伴侣的 XRING H4 连接")?;
        }
        let probe = Mutex::new(Endpoint::new(run.endpoints()?.control));
        let port = controller_ready(&probe, self.paired())
            .await
            .with_context(|| format!("{} 获取 XRING 独占 H4 端点", self.name))?;
        let active = self.active()?;
        ensure!(
            run.session == active.session && run.pid == active.pid,
            "查询控制器时实例已重启"
        );
        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_scan_requires_a_continuous_guest_interval() {
        let mut state = PageScan::default();
        assert!(!state.stable(true, 80408, 0, 0));
        assert!(!state.stable(false, 80522, 80515, 0));
        assert!(!state.stable(true, 80666, 80515, 0));
        assert!(!state.stable(true, 80800, 80515, 0));
        assert!(state.stable(true, 80966, 80515, 0));
        assert!(!state.stable(true, 15, 0, 0));
        assert!(!state.stable(false, 650, 0, 0));
    }

    #[test]
    fn guest_paging_can_be_invisible_between_scan_polls() {
        let mut state = PageScan::default();
        assert!(!state.stable(true, 14120, 12947, 0));
        assert!(!state.stable(true, 14438, 12947, 0));
        assert!(!state.stable(true, 14997, 14961, 0));
        assert!(state.stable(true, 15261, 14961, 0));
        let mut first_pair = PageScan::default();
        assert!(!first_pair.stable(true, 15000, 0, 0));
        assert!(!first_pair.stable(true, 15300, 0, 0));
        assert!(first_pair.stable(true, 17100, 0, 0));
    }

    #[test]
    fn avoid_starting_a_peer_handshake_across_a_guest_page() {
        let mut state = PageScan::default();
        assert!(!state.stable(true, 21930, 20054, 2031));
        // On S4 a full peer setup here would overlap the 24067 ms page.
        assert!(!state.stable(true, 24030, 20054, 2031));
        assert!(!state.stable(false, 24067, 24067, 4013));
        assert!(!state.stable(true, 24272, 24067, 4013));
        assert!(state.stable(true, 24590, 24067, 4013));
        assert!(state.stable(true, 26300, 24067, 4013));
    }

    #[test]
    fn local_peer_only() {
        let read = |s| controller(&json!([{"label": "bt", "filename": s}]));
        assert_eq!(
            read("disconnected:tcp:127.0.0.1:13444,server=on").unwrap(),
            13444
        );
        for bad in [
            "tcp:127.0.0.1:13444,server=on",
            "disconnected:tcp:0.0.0.0:1234,server=on",
            "disconnected:tcp:127.0.0.1:0,server=on",
            "disconnected:tcp:127.0.0.1:4444,server=off",
        ] {
            assert!(read(bad).is_err());
        }
    }
}
