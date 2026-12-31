//! A one-shot comparison of paired lists, Guest Tools and host observations.
//! Keep each result even when the guest stops or resets during the sample.
use super::{developer, release};
use anyhow::Result;
use serde::Serialize;
use std::time::Instant;
use velalab_emulator::{
    BluetoothState, BootState, OperationError, ScreenState, Session, guest::GuestInfo,
};

#[derive(Serialize)]
struct Sample<T> {
    elapsed_ms: u128,
    result: Result<T, OperationError>,
}

async fn timed<T>(request: impl Future<Output = Result<T>>) -> Sample<T> {
    let started = Instant::now();
    let result = request.await;
    Sample {
        elapsed_ms: started.elapsed().as_millis(),
        result: result.map_err(|e| OperationError::classify(&e)),
    }
}

#[derive(Serialize)]
struct State {
    boot: Option<BootState>,
    boot_generation: Option<u64>,
    bluetooth: Option<BluetoothState>,
    screen: Option<ScreenState>,
    last_frame: Option<String>,
}

async fn state(session: &Session) -> Result<State> {
    let status = session.status().await?;
    Ok(State {
        boot: status.boot,
        boot_generation: status.boot_generation,
        bluetooth: status.bluetooth,
        screen: status.probe.as_ref().map(|p| p.screen_state()),
        last_frame: status.probe.and_then(|p| p.last_frame),
    })
}

#[derive(Serialize)]
struct Apps {
    count: usize,
    pulsepad: bool,
}

#[derive(Serialize)]
struct Faces {
    count: usize,
    community: bool,
    developer: bool,
}

#[derive(Serialize)]
pub(super) struct Report {
    session: String,
    before: Sample<State>,
    apps: Sample<Apps>,
    faces: Sample<Faces>,
    guest: Sample<GuestInfo>,
    after: Sample<State>,
}

pub(super) async fn check(session: &Session) -> Report {
    let before = timed(state(session)).await;
    let apps = timed(async {
        let apps = session.registered_apps().await?;
        Ok(Apps {
            count: apps.len(),
            pulsepad: apps.iter().any(|app| app.package == "org.velalab.pulsepad"),
        })
    })
    .await;
    let faces = timed(async {
        let faces = session.watchfaces().await?;
        Ok(Faces {
            count: faces.len(),
            community: faces.iter().any(|face| face.id == release::FACE_ID),
            developer: faces.iter().any(|face| face.id == developer::FACE_ID),
        })
    })
    .await;
    let guest = timed(session.guest_info(3)).await;
    let after = timed(state(session)).await;
    Report {
        session: session.id().to_owned(),
        before,
        apps,
        faces,
        guest,
        after,
    }
}

#[cfg(test)]
impl Report {
    pub(super) fn require_paired_fixture(self) -> Result<()> {
        use anyhow::ensure;
        let before = self.before.result?;
        let after = self.after.result?;
        ensure!(
            before.bluetooth == Some(BluetoothState::Connected)
                && before.bluetooth == after.bluetooth,
            "内置伴侣连接状态不符合复测条件"
        );
        ensure!(
            before.boot_generation.is_some() && before.boot_generation == after.boot_generation,
            "复测期间开机代次发生改变"
        );
        ensure!(self.apps.result?.pulsepad, "未读到 PulsePad");
        let faces = self.faces.result?;
        ensure!(
            faces.community || faces.developer,
            "未读到已安装的 Manager 表盘"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::ErrorCode;

    fn ok<T>(value: T) -> Sample<T> {
        Sample {
            elapsed_ms: 1,
            result: Ok(value),
        }
    }

    fn fixture() -> Report {
        let state = || {
            ok(State {
                boot: None,
                boot_generation: Some(0),
                bluetooth: Some(BluetoothState::Connected),
                screen: None,
                last_frame: None,
            })
        };
        Report {
            session: "test".into(),
            before: state(),
            apps: ok(Apps {
                count: 1,
                pulsepad: true,
            }),
            faces: ok(Faces {
                count: 8,
                community: true,
                developer: false,
            }),
            guest: Sample {
                elapsed_ms: 0,
                result: Err(ErrorCode::GuestDisabled.with_message("未启用")),
            },
            after: state(),
        }
    }

    #[test]
    fn paired_results_are_independent_of_guest_tools_but_not_the_boot() {
        fixture().require_paired_fixture().unwrap();
        let mut changed = fixture();
        changed.after.result.as_mut().unwrap().boot_generation = Some(1);
        assert!(changed.require_paired_fixture().is_err());

        let mut disconnected = fixture();
        disconnected.after.result.as_mut().unwrap().bluetooth = None;
        assert!(disconnected.require_paired_fixture().is_err());
    }

    #[tokio::test]
    async fn list_timeout_retains_the_other_response() {
        let mut sample = fixture();
        sample.apps =
            timed(async { Err(ErrorCode::Timeout.with_message("列表超时").into()) }).await;
        let value = serde_json::to_value(&sample).unwrap();
        assert_eq!(value["apps"]["result"]["Err"]["code"], "timeout");
        assert_eq!(value["faces"]["result"]["Ok"]["count"], 8);
        assert!(sample.require_paired_fixture().is_err());

        let mut empty = fixture();
        empty.apps = ok(Apps {
            count: 0,
            pulsepad: false,
        });
        assert!(empty.require_paired_fixture().is_err());
    }
}
