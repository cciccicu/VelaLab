//! Active Manager navigation only. The caller owns the page deadline and
//! tap history. Display wakeups must never restart a step or its deadline.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::Duration;
use velalab_emulator::{ErrorCode, OperationError, ScreenState, Session, WidgetTree};

#[derive(Debug, PartialEq)]
enum Action {
    Stop,
    Wait,
    Wake,
}

fn action(code: ErrorCode, panel: Option<ScreenState>, gaps: usize) -> Action {
    if code != ErrorCode::DeviceOperationFailed {
        return Action::Stop;
    }
    match panel {
        Some(ScreenState::Off | ScreenState::AlwaysOn) => Action::Wake,
        Some(ScreenState::Awake) if gaps < 3 => Action::Wait,
        _ => Action::Stop,
    }
}

pub(super) async fn next_page(
    session: &Session,
    boot: u64,
    after: Option<&str>,
    sent: bool,
    receipt: &mut Value,
) -> Result<WidgetTree> {
    loop {
        let error = match session.wait_for_widgets(None, after).await {
            Ok(tree) => return Ok(tree),
            Err(e) => e,
        };
        let state = session.status().await?;
        ensure!(state.boot_generation == Some(boot), "观察期间固件已复位");
        let panel = state.probe.map(|p| p.screen_state());
        let issue = OperationError::classify(&error);
        let gaps = receipt["widget_issues"]
            .as_array_mut()
            .context("缺少控件观察记录")?;
        match action(issue.code, panel, gaps.len()) {
            Action::Stop => return Err(error),
            Action::Wait => {
                // During a wake transition never act on a partial tree.
                gaps.push(json!({"after_tap": sent, "observation": issue}));
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Action::Wake => {
                let wakes = receipt["display_wakes"]
                    .as_array_mut()
                    .context("缺少唤醒记录")?;
                let limit = if sent { 24 } else { 3 };
                ensure!(wakes.len() < limit, "屏幕频繁熄灭，请手动查看 Manager");
                wakes.push(json!({"after_tap": sent, "observation": issue}));
                let wake = session.wake().await?;
                wakes.last_mut().unwrap()["wake"] = json!(wake);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_only_a_known_sleeping_panel_after_a_widget_error() {
        let widget = ErrorCode::DeviceOperationFailed;
        assert_eq!(action(widget, None, 0), Action::Stop);
        for panel in [ScreenState::Off, ScreenState::AlwaysOn] {
            assert_eq!(action(widget, Some(panel), 0), Action::Wake);
            for code in [
                ErrorCode::SessionChanged,
                ErrorCode::Timeout,
                ErrorCode::TransportFailed,
            ] {
                assert_eq!(action(code, Some(panel), 0), Action::Stop);
            }
        }
        assert_eq!(action(widget, Some(ScreenState::Awake), 2), Action::Wait);
        assert_eq!(action(widget, Some(ScreenState::Awake), 3), Action::Stop);
    }
}
