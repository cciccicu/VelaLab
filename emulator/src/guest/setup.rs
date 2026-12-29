//! First-pair consent is separate from the ROM startup mechanism. See
//! GuestSettings. A development instance has exactly one virtual peer.
use super::GuestPreferences;
use super::profile::Pairing;
use crate::{Frame, Session, screen::Viewer};
use anyhow::{Context, Result, ensure};
use companion::Radio;
use tokio::time::{Duration, Instant, sleep};

impl Session {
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
        dark,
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
                *slot = u8::from(if dark { pixel[1] < 128 } else { pixel[1] > 190 });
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

pub(crate) async fn confirm_pairing(session: Session, radio: &Radio) -> Result<()> {
    if !radio.first_pair_attempt().await? {
        return Ok(());
    }
    let pairing = session
        .device
        .guest_profile()?
        .pairing
        .context("当前固件尚未验证自动配对确认")?;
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
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;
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
        let model = Model::find("n66")?;
        let pairing = super::super::profile::profile("n66", "3.1.32")?
            .pairing
            .unwrap();
        let mut rgb = vec![0; 192 * 490 * 3];
        for color in [0, 255] {
            for y in 420..468 {
                rgb[(y * 192 + 72) * 3..(y * 192 + 120) * 3].fill(color);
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
