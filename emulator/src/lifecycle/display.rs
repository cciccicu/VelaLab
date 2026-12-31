//! Observe the firmware's effective screen mode without taking a wake lock.
use super::{Probe, SystemSignals};
use crate::{
    Model,
    firmware::layout::{DisplayService, Layout},
    qmp,
};
use anyhow::Result;
use std::ops::Range;

impl DisplayService {
    fn ranges(self, base: u32) -> Vec<Range<u32>> {
        match self {
            Self::Held { mode, enable } => {
                let mode = base + mode;
                std::iter::once(mode - 8..mode + 1)
                    .chain(enable.map(|offset| base + offset..base + offset + 1))
                    .collect()
            }
            Self::Applied { state } => std::iter::once(base + state..base + state + 1).collect(),
        }
    }

    fn always_on(self, sample: &[u8]) -> bool {
        match self {
            // The selected preference can be AOD while a foreground hold
            // keeps the screen interactive.
            Self::Held { enable, .. } => {
                let holds = i32::from_le_bytes(sample[..4].try_into().unwrap());
                holds <= 0 && sample[8] == 1 && (enable.is_none() || sample[9] != 0)
            }
            // MiwearScreen states in order: OFF, AOD, ON, UNCONTROLLED.
            Self::Applied { .. } => sample == [1],
        }
    }
}

impl Probe {
    pub(crate) async fn observe(
        q: &mut qmp::Socket,
        model: &Model,
        layout: &Layout,
        signals: Option<SystemSignals>,
    ) -> Result<Self> {
        let mut p = q.probe(model).await?;
        if p.panel_visible
            && p.last_frame.is_some()
            && let Some(signals) = signals
        {
            let screen = layout.display;
            let values = q.read_ram(&screen.ranges(signals.screen)).await?;
            p.firmware_aod = Some(screen.always_on(&values));
        }
        if !matches!(model.wake, crate::WakeMethod::Home)
            && p.screen_state() != crate::ScreenState::Awake
            && let Some(addr) = signals.and_then(|s| s.slide_up)
        {
            let value = q.read_ram(&[addr..addr + 1]).await?;
            p.slide_up = Some(value[0] != 0);
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ScreenState;

    #[test]
    fn a_visible_dial_is_not_necessarily_interactive() {
        let mut p = Probe {
            qmp: "running".into(),
            panel_visible: true,
            last_frame: Some("unchanged".into()),
            bt_page_scan: false,
            xring: None,
            firmware_aod: Some(true),
            slide_up: None,
        };
        assert_eq!(p.screen_state(), ScreenState::AlwaysOn);
        let value = serde_json::to_value(&p).unwrap();
        let restored: Probe = serde_json::from_value(value).unwrap();
        assert_eq!(restored.screen_state(), ScreenState::AlwaysOn);
        p.panel_visible = false;
        assert_eq!(p.screen_state(), ScreenState::Off);
        p.panel_visible = true;
        p.xring = Some(crate::XringDiagnostics::default());
        p.xring.as_mut().unwrap().panel_idle = true;
        p.firmware_aod = Some(false);
        assert_eq!(p.screen_state(), ScreenState::Awake);
    }

    #[test]
    fn stock_holds_and_display_gate_precede_aod() {
        for model in crate::model::registered() {
            for f in model.versions {
                let service = f.layout.display;
                let ranges = service.ranges(0x20000000);
                let DisplayService::Held { enable, .. } = service else {
                    assert_eq!(ranges.len(), 1);
                    assert_eq!(ranges[0].len(), 1);
                    continue;
                };
                assert_eq!(ranges[0].len(), 9);
                let mut sample = vec![0; ranges.iter().map(|r| r.len()).sum()];
                assert!(!service.always_on(&sample));
                sample[8] = 1;
                if enable.is_some() {
                    assert_eq!(ranges.len(), 2);
                    assert!(ranges[0].end <= ranges[1].start);
                    assert!(!service.always_on(&sample));
                    sample[9] = 1;
                }
                assert!(service.always_on(&sample));
                sample[0] = 1;
                assert!(!service.always_on(&sample));
                sample[0] = 0;
                for mode in [0, 2, 3, 255] {
                    sample[8] = mode;
                    assert!(!service.always_on(&sample));
                }
            }
        }
    }

    #[test]
    fn applied_mode_ignores_the_preference_and_hold_counter() {
        let service = DisplayService::Applied { state: 0x549 };
        let ranges = service.ranges(0x20000000);
        assert_eq!(ranges.len(), 1);
        assert_eq!(ranges[0], 0x20000549..0x2000054a);
        assert!(service.always_on(&[1]));
        for state in [0, 2, 3, 255] {
            assert!(!service.always_on(&[state]));
        }
    }
}
