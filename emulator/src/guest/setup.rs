//! First-pair consent is separate from the ROM startup mechanism. See
//! GuestSettings. A development instance has exactly one virtual peer.
use super::profile::{Confirmation, Pairing};
use crate::{Frame, Session, qmp, screen::Viewer};
use anyhow::{Context, Result, ensure};
use companion::Radio;
use serde_json::json;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep};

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
const PAIR_WINDOW: Duration = Duration::from_secs(25);

async fn pending_peer(probe: &Mutex<qmp::Endpoint>) -> Result<String> {
    let value = probe
        .lock()
        .await
        .exchange(async |q| {
            q.execute(
                "qom-get",
                json!({
                    "path": "/machine/btss",
                    "property": "pending-just-works-peer"
                }),
            )
            .await
        })
        .await?;
    serde_json::from_value(value).context("控制器配对状态无效")
}

struct NativeConsent {
    client: super::Client,
    address: [u8; 6],
    system: bool,
}

fn accepted(system: bool, status: u32) -> Result<bool> {
    match status {
        0 => Ok(true),
        super::wire::NO_PAIR_REQUEST if system => Ok(false),
        code => anyhow::bail!("原厂服务未接受确认，状态 {}", code as i32),
    }
}

async fn wait_for_peer(
    route: Confirmation,
    session: &Session,
    radio: &Radio,
    probe: &Mutex<qmp::Endpoint>,
) -> Result<NativeConsent> {
    // Wait for this controller request only. Once observed, the mailbox
    // greeting, native query and single reply share a startup budget.
    // A busy first boot can outlast the interactive Info frame timeout.
    let peer = loop {
        let pending = pending_peer(probe).await?;
        if !pending.is_empty() {
            break pending;
        }
        sleep(Duration::from_millis(40)).await;
    };
    let address = radio
        .setup_address(&peer)
        .context("未匹配到当前实例的首次虚拟配对")?;
    Ok(NativeConsent {
        client: session.guest_until(Instant::now() + PAIR_WINDOW).await?,
        address,
        system: matches!(route, Confirmation::System { .. }),
    })
}

impl NativeConsent {
    async fn submit(mut self, radio: &Radio, probe: &Mutex<qmp::Endpoint>) -> Result<()> {
        loop {
            ensure!(
                radio.setup_address(&pending_peer(probe).await?) == Some(self.address),
                "配对请求已变化，未提交确认"
            );
            // The stock owner checks the request, transport and peer
            // before answering, all in the same event. Never replay a
            // timeout, failed dispatch or rejected decision.
            let response = self
                .client
                .exchange(super::wire::Op::SetupConfirmation, 0, &self.address)
                .await?;
            ensure!(response.data.is_empty(), "原厂蓝牙确认响应长度异常");
            if accepted(self.system, response.arg)? {
                log::info!("开发初始化已通过原厂配对服务提交本机虚拟配对确认");
                return Ok(());
            }
            sleep(Duration::from_millis(40)).await;
            ensure!(
                self.client.deadline.is_some_and(|end| Instant::now() < end),
                "原厂系统服务在配对时限内未收到待确认请求"
            );
            self.client.share_slot().await?;
        }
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
    let request = match pending {
        Ok(Some(request)) => request,
        Ok(None) => return sync.await,
        Err(error) => {
            log::info!("未能提交开发配对确认，可在设备上确认，{error:#}");
            return sync.await;
        }
    };
    let submit = request.submit(radio, probe);
    let (answer, outcome) = tokio::join!(biased; submit, sync);
    if let Err(error) = answer {
        log::info!("原厂蓝牙确认未获成功回执，未重复提交，{error:#}");
    }
    outcome
}

async fn prepare_confirmation(
    session: &Session,
    radio: &Radio,
    probe: &Mutex<qmp::Endpoint>,
) -> Result<Option<NativeConsent>> {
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
            let peer = pending_peer(probe).await?;
            // A pair of glyphs alone is not proof that the prompt belongs
            // to this session. Require the controller's exact peer as well.
            if peer.is_empty() {
                continue;
            }
            let address = radio
                .setup_address(&peer)
                .context("屏幕配对请求不属于本实例虚拟伴侣")?;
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
                    && pending_peer(probe).await? == peer
                    && radio.setup_address(&peer) == Some(address),
                "配对请求已变化，未提交确认"
            );
            session.tap(pos, duration).await?;
            log::info!("开发初始化已提交本机虚拟配对确认，按压 {duration} ms");
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;

    #[test]
    fn only_an_explicit_absence_on_the_owner_permits_another_observation() -> Result<()> {
        for system in [false, true] {
            assert!(accepted(system, 0)?);
            for code in [1, 22, 38, 125, u32::MAX] {
                assert!(accepted(system, code).is_err());
            }
        }
        assert!(!accepted(true, super::super::wire::NO_PAIR_REQUEST)?);
        assert!(accepted(false, super::super::wire::NO_PAIR_REQUEST).is_err());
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
