//! Observe the service and published preferences within one boot.
//! This path never opens a Bluetooth connection or submits pairing consent.
use super::GuestPreferences;
use crate::Session;
use anyhow::{Context, Result, ensure};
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

    /// Only a waiting start joins the native service. Neither polling the
    /// host status nor stopping QEMU ever acquires this channel.
    pub(crate) async fn guest_started(
        &self,
        setup: bool,
        limit: Duration,
    ) -> Result<Option<GuestPreferences>> {
        // A waiting start owns one overall deadline. Reconnecting for a
        // second sample must not reset that budget or shorten a slow
        // first Info exchange to the interactive frame timeout.
        let deadline = Instant::now() + limit;
        let mut client = self.guest_until(deadline).await?;
        if !setup {
            return Ok(None);
        }
        // Publication and the stability window both run in guest time.
        // Slow -icount guests can need >20 wall seconds even for 300 ms
        // of stable device time. The initial property read can block on
        // the first BLE commit. Never resend a timed-out request.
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
                        // Applying the first phone settings can occupy the UI
                        // loop well after the properties are published. Join
                        // its read-only barrier in the same startup budget.
                        && client.system_ready().await?
                    {
                        return Ok(Some(prefs));
                    }
                }
                _ => previous = Some((prefs, client.virtual_ms)),
            }
            drop(client);
            sleep(Duration::from_millis(300)).await;
            client = self.guest_until(deadline).await?;
            ensure!(client.boot == boot, crate::OperationError::changed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
