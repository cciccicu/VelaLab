//! First-pair consent is separate from the ROM startup mechanism. See
//! GuestSettings. A development instance has exactly one virtual peer.
use super::GuestPreferences;
use super::profile::{Confirmation, Pairing};
use crate::{Frame, Session, qmp, screen::Viewer};
use anyhow::{Context, Result, ensure};
use companion::Radio;
use serde_json::json;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep};

// Some stock implementations treat an omitted time format in the
// companion clock packet as "switch to 24h", even on an existing bond.
fn clock_flag(value: &[u8]) -> Result<Option<bool>> {
    match value {
        b"" => Ok(None),
        b"true" | b"1" => Ok(Some(true)),
        b"false" | b"0" => Ok(Some(false)),
        _ => anyhow::bail!("设备时制格式无效，未发送校时请求"),
    }
}

impl Session {
    pub(crate) async fn clock_format(&self) -> Result<Option<bool>> {
        if self.active()?.endpoints.guest.is_none() {
            return Ok(None);
        }
        let mut client = self.guest().await?;
        let format = client
            .exchange(super::wire::Op::ClockFormat, 0, &[])
            .await?;
        clock_flag(&format.data)
    }

    pub(crate) fn native_setup(&self) -> Result<bool> {
        Ok(self.device.guest_profile()?.confirmation.native())
    }

    /// Confirm that the actual system task can process a message. No
    /// assumptions about dial layout, splash images or the screen state.
    pub(crate) async fn setup_ready(&self) -> Result<bool> {
        let mut client = self.guest().await?;
        let response = client
            .exchange_for(super::wire::Op::SetupReady, 0, &[], PAIR_RPC)
            .await?;
        ensure!(
            response.data.is_empty() && response.arg <= 1,
            "初始化服务状态无效"
        );
        Ok(response.arg == 1)
    }

    /// Only a waiting start joins the native service. Neither polling the
    /// host status nor stopping QEMU ever acquires this channel.
    pub(crate) async fn guest_started(
        &self,
        setup: bool,
        limit: Duration,
    ) -> Result<Option<GuestPreferences>> {
        let mut client = self.guest().await?;
        if !setup {
            return Ok(None);
        }
        // Publication and the stability window both run in guest time.
        // Slow -icount guests can need >20 wall seconds even for 300 ms
        // of stable device time. The initial property read can block on
        // the first BLE commit, so it shares this deadline. Other frames
        // keep their normal timeout. Never resend a timed-out request.
        let boot = client.boot.clone();
        let mut previous = None;
        // On first pairing the clock message can sit in the BLE queue.
        // Observe publication, never resend. A firmware may normalize a
        // locale or use a different region. Report its actual preferences.
        loop {
            let prefs = client.preferences(limit).await?;
            if let Some(code) = prefs.setup_errno {
                return Err(super::GuestError(-(code as i32))).context("初始化系统偏好失败");
            }
            // Locale and clock arrive in separate packets. On a second
            // boot the old locale can coexist with the new zone briefly.
            match &previous {
                Some((old, since)) if old == &prefs => {
                    if prefs.time_zone_offset.is_some()
                        && prefs.locale.is_some()
                        && prefs.time_zone.is_some()
                        && client.virtual_ms.wrapping_sub(*since) >= 300
                    {
                        return Ok(Some(prefs));
                    }
                }
                _ => previous = Some((prefs, client.virtual_ms)),
            }
            drop(client);
            sleep(Duration::from_millis(300)).await;
            client = self.guest().await?;
            ensure!(client.boot == boot, crate::OperationError::changed());
        }
    }
}

/// Fingerprint just the two stock 48 px glyphs (cancel and accept).
/// Exclude text, language, animations, time, peer name and antialias colors.
/// Unknown layouts leave the decision on the watch.
fn confirmation(frame: &Frame, pairing: Pairing) -> Option<[u16; 2]> {
    let Pairing {
        cancel,
        accept,
        expected,
    } = pairing;
    const CRC: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);
    let mut digest = CRC.digest();
    let width = usize::from(frame.model.screen[0]);
    for [x, y] in [cancel, accept] {
        let [w, h] = frame.model.screen;
        if x < 24 || y < 24 || x > w.saturating_sub(24) || y > h.saturating_sub(24) {
            return None;
        }
        for row in y - 24..y + 24 {
            let at = (usize::from(row) * width + usize::from(x - 24)) * 3;
            let mut mask = [0; 48];
            for (slot, pixel) in mask
                .iter_mut()
                .zip(frame.rgb.get(at..at + 48 * 3)?.chunks_exact(3))
            {
                *slot = u8::from(pixel[1] > 190);
            }
            digest.update(&mask);
        }
    }
    (digest.finalize() == expected).then_some(accept)
}

// Under -icount a 200 ms wall tap can fit between two guest input scans.
// Aim for 120 ms on the device, with a bounded single press on the host.
fn confirmation_ms(wall: Duration, delta: u32) -> Result<u32> {
    ensure!(delta > 0, "配对期间设备虚拟时钟未推进，未提交确认");
    Ok((wall.as_millis() * 120 / u128::from(delta)).clamp(200, 1200) as u32)
}

// Startup queries may wait on the system loop for up to six device
// seconds. Leave room for slower Linux TCG hosts.
const PAIR_RPC: Duration = Duration::from_secs(25);

async fn pending_peer(probe: &Mutex<qmp::Endpoint>) -> Result<String> {
    let mut endpoint = probe.lock().await;
    let mut q = endpoint.take().await?;
    let value = q
        .execute(
            "qom-get",
            json!({
                "path": "/machine/btss",
                "property": "pending-just-works-peer"
            }),
        )
        .await?;
    endpoint.release(q);
    serde_json::from_value(value).context("控制器配对状态无效")
}

async fn wait_for_peer(
    route: Confirmation,
    session: &Session,
    radio: &Radio,
    probe: &Mutex<qmp::Endpoint>,
) -> Result<(super::Client, [u8; 6])> {
    // The worker cancels this observer on reset, timeout or completion of
    // the current connect. It never submits a second answer after an error.
    loop {
        let peer = pending_peer(probe).await?;
        if !peer.is_empty() {
            let mut client = session.guest().await?;
            let address = radio
                .setup_address(&peer)
                .context("未匹配到当前实例的首次虚拟配对")?;
            // The GAP event reaches the firmware asynchronously. A missing
            // request is observable and has no side effects. Never repeat a
            // submission, including on an ambiguous timeout.
            if matches!(route, Confirmation::System { .. }) {
                let response = client
                    .exchange_for(super::wire::Op::SetupPending, 0, &address, PAIR_RPC)
                    .await?;
                ensure!(response.data.is_empty(), "原厂配对状态长度异常");
                if response.arg == 11 {
                    drop(client);
                    sleep(Duration::from_millis(40)).await;
                    continue;
                }
                ensure!(
                    response.arg == 0,
                    "系统配对请求与虚拟伴侣不匹配，状态 {}",
                    response.arg
                );
            }
            ensure!(
                pending_peer(probe).await? == peer && radio.setup_address(&peer) == Some(address),
                "配对请求已变化，未提交确认"
            );
            return Ok((client, address));
        }
        sleep(Duration::from_millis(40)).await;
    }
}

/// Cancel passive observation as soon as the link finishes connecting. Once
/// submitted, drain the bounded RPC even if SPP finishes before the stock
/// Bluetooth client has released its resources. Otherwise the next Guest
/// Tools greeting can race a reply still in flight.
pub(crate) async fn with_confirmation<T>(
    session: &Session,
    radio: &Radio,
    probe: &Mutex<qmp::Endpoint>,
    sync: impl Future<Output = T>,
) -> T {
    tokio::pin!(sync);
    let pending = tokio::select! {
        outcome = &mut sync => return outcome,
        pending = prepare_confirmation(session, radio, probe) => pending,
    };
    let (mut client, address) = match pending {
        Ok(Some(request)) => request,
        Ok(None) => return sync.await,
        Err(error) => {
            eprintln!("未能提交开发配对确认，可在设备上确认，{error:#}");
            return sync.await;
        }
    };
    let submit = async move {
        let response = client
            .exchange_for(super::wire::Op::SetupConfirmation, 0, &address, PAIR_RPC)
            .await?;
        ensure!(response.data.is_empty(), "原厂蓝牙确认响应长度异常");
        ensure!(
            response.arg == 0,
            "原厂服务未接受确认，状态 {}",
            response.arg as i32
        );
        eprintln!("开发初始化已通过原厂配对服务提交本机虚拟配对确认");

        Ok::<_, anyhow::Error>(())
    };
    let (answer, outcome) = tokio::join!(biased; submit, sync);
    if let Err(error) = answer {
        eprintln!("原厂蓝牙确认未获成功回执，未重复提交，{error:#}");
    }
    outcome
}

async fn prepare_confirmation(
    session: &Session,
    radio: &Radio,
    probe: &Mutex<qmp::Endpoint>,
) -> Result<Option<(super::Client, [u8; 6])>> {
    if !radio.first_pair_attempt().await? {
        return Ok(None);
    }
    let profile = session.device.guest_profile()?;
    let pairing = match profile.confirmation {
        Confirmation::Screen(pairing) => pairing,
        route => return wait_for_peer(route, session, radio, probe).await.map(Some),
    };
    // The worker cancels this stream on reset or when the bounded pairing
    // operation ends. A cold display may take longer than a screenshot.
    let mut viewer = Viewer::open(session.active()?.endpoints.vnc, session.model(), false).await?;
    loop {
        let frame = viewer.next().await?;
        if let Some(pos) = confirmation(&frame, pairing)
            && radio.pairing_local_device()
        {
            // Do not act on a buffered frame. Use this short interval to
            // measure the rate of the current VM and check it still has
            // the same prompt and local peer just before pressing.
            drop(viewer);
            let before = session.guest_info(0).await?;
            let start = Instant::now();
            sleep(Duration::from_millis(200)).await;
            let after = session.guest_info(1).await?;
            let delta = after.virtual_ms.wrapping_sub(before.virtual_ms);
            let duration = confirmation_ms(start.elapsed(), delta)?;
            ensure!(
                before.service_start_ms == after.service_start_ms,
                crate::OperationError::changed()
            );
            ensure!(
                confirmation(&session.frame().await?, pairing) == Some(pos)
                    && radio.pairing_local_device(),
                "配对请求已变化，未提交确认"
            );
            session.tap(pos, duration).await?;
            eprintln!("开发初始化已提交本机虚拟配对确认，按压 {duration} ms");
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;

    #[test]
    fn absent_clock_format_and_explicit_24h_are_distinct() -> Result<()> {
        assert_eq!(clock_flag(b"")?, None);
        for raw in [b"true".as_slice(), b"1"] {
            assert_eq!(clock_flag(raw)?, Some(true));
        }
        for raw in [b"false".as_slice(), b"0"] {
            assert_eq!(clock_flag(raw)?, Some(false));
        }
        assert!(clock_flag(b"12:00").is_err());
        Ok(())
    }

    #[test]
    fn a_slow_clock_needs_a_longer_wall_press() -> Result<()> {
        let wall = Duration::from_millis(200);
        assert_eq!(confirmation_ms(wall, 200)?, 200);
        assert_eq!(confirmation_ms(wall, 40)?, 600);
        assert_eq!(confirmation_ms(wall, 2)?, 1200);
        assert!(confirmation_ms(wall, 0).is_err());
        Ok(())
    }

    #[test]
    fn no_consent_from_a_background_or_single_button() -> Result<()> {
        let model = Model::find("n62w")?;
        let Confirmation::Screen(pairing) =
            super::super::profile::profile("n62w", "2.6.0")?.confirmation
        else {
            panic!("n62w uses the on-screen prompt");
        };
        let [width, height] = model.screen.map(usize::from);
        let [x, y] = pairing.accept.map(usize::from);
        let mut rgb = vec![0; width * height * 3];
        for color in [0, 255] {
            for row in y - 24..y + 24 {
                rgb[(row * width + x - 24) * 3..(row * width + x + 24) * 3].fill(color);
            }
            assert_eq!(
                confirmation(
                    &Frame {
                        model,
                        rgb: rgb.clone().into(),
                        captured: String::new(),
                        raw_screen: false
                    },
                    pairing
                ),
                None
            );
        }
        Ok(())
    }
}
