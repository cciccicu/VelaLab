use super::*;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, duplex, split};

fn state(id: u64, status: &str) -> Value {
    json!({"id":id,"return":{"status":status,"running":status=="running"}})
}

async fn scripted(target: Target, replies: &[Value], expected: &[&str]) -> Result<Receipt> {
    let mut input = String::from("{\"QMP\":{}}\n{\"id\":1,\"return\":{}}\n");
    for reply in replies {
        input.push_str(&format!("{reply}\n"));
    }
    let mut output = Vec::new();
    let mut monitor = Monitor::init(input.as_bytes(), &mut output).await?;
    let startup = watch::channel(Startup::new(12)).0;
    let receipt = target
        .apply(&mut monitor, &startup, 12, Instant::now() + IO_TIMEOUT)
        .await;
    drop(monitor);
    let wire = String::from_utf8(output)?;
    let commands: Vec<Value> = wire
        .lines()
        .skip(1)
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    assert_eq!(commands.len(), expected.len());
    for (i, (request, name)) in commands.iter().zip(expected).enumerate() {
        assert_eq!(request, &json!({"id":2+i,"execute":name,"arguments":{}}));
    }
    receipt
}

#[tokio::test]
async fn only_running_and_paused_are_mutable_and_the_target_is_idempotent() -> Result<()> {
    for (target, command, event, before, after) in [
        (Target::Paused, "stop", "STOP", "running", "paused"),
        (Target::Running, "cont", "RESUME", "paused", "running"),
    ] {
        assert_eq!(
            scripted(target, &[state(2, after)], &["query-status"]).await?,
            Receipt::Unchanged
        );
        let replies = [
            state(2, before),
            json!({"event":event}),
            json!({"id":3,"return":{}}),
            state(4, after),
        ];
        assert_eq!(
            scripted(target, &replies, &["query-status", command, "query-status"]).await?,
            Receipt::Confirmed
        );
        for blocked in [
            "debug",
            "shutdown",
            "io-error",
            "guest-panicked",
            "prelaunch",
            "suspended",
            "inmigrate",
        ] {
            let err = scripted(target, &[state(2, blocked)], &["query-status"])
                .await
                .unwrap_err();
            assert_eq!(OperationError::classify(&err).code, ErrorCode::Unsupported);
        }
    }
    let invalid = json!({"id":2, "return":{"status":"running","running":false}});
    assert!(
        scripted(Target::Paused, &[invalid], &["query-status"])
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn rejection_missing_ack_and_failed_readback_are_different_stages() -> Result<()> {
    let before = state(2, "running");
    let ack = json!({"id":3,"return":{}});
    let action = &["query-status", "stop"];
    let readback = &["query-status", "stop", "query-status"];
    let refused = json!({"id":3,"error":{"class":"GenericError","desc":"busy"}});
    assert!(matches!(
        scripted(Target::Paused, &[before.clone(), refused], action).await?,
        Receipt::Rejected(_)
    ));
    for lost in [json!({"event":"STOP"}), json!({"id":4,"return":{}})] {
        let r = scripted(Target::Paused, &[before.clone(), lost], action).await?;
        assert!(matches!(
            r,
            Receipt::Unknown(OperationError {
                code: ErrorCode::TransportFailed,
                ..
            })
        ));
    }
    let r = scripted(Target::Paused, &[before.clone(), ack.clone()], readback).await?;
    assert!(matches!(
        r,
        Receipt::Accepted {
            readback: Err(OperationError {
                code: ErrorCode::ReadbackFailed,
                ..
            })
        }
    ));
    let r = scripted(
        Target::Paused,
        &[before, ack, state(4, "running")],
        readback,
    )
    .await?;
    assert_eq!(
        r,
        Receipt::Accepted {
            readback: Ok("running".into())
        }
    );
    Ok(())
}

// Advance the worker's reset generation at each of the three QMP replies.
// No further action may be sent after the worker observes that boundary.
#[tokio::test]
async fn reset_before_dispatch_or_during_confirmation() -> Result<()> {
    for reset_at in 2..=4 {
        let (client, peer) = duplex(2048);
        let mut peer = BufReader::new(peer);
        peer.write_all(b"{\"QMP\":{}}\n{\"id\":1,\"return\":{}}\n")
            .await?;
        let (r, w) = split(client);
        let mut monitor = Monitor::init(r, w).await?;
        let mut line = String::new();
        peer.read_line(&mut line).await?;
        let startup = watch::channel(Startup::new(1)).0;
        let transition = async {
            let result = Target::Paused
                .apply(&mut monitor, &startup, 1, Instant::now() + IO_TIMEOUT)
                .await;
            drop(monitor);
            result
        };
        let server = async {
            for id in 2..=reset_at {
                line.clear();
                peer.read_line(&mut line).await?;
                let req: Value = serde_json::from_str(&line)?;
                assert_eq!(req["id"], id);
                if id == reset_at {
                    startup.send_modify(|s| *s = Startup::new(2));
                }
                let response = match id {
                    2 => state(2, "running"),
                    3 => json!({"id":3, "return":{}}),
                    _ => state(4, "paused"),
                };
                peer.write_all(format!("{response}\n").as_bytes()).await?;
            }
            assert_eq!(peer.read_line(&mut line).await?, 0);
            anyhow::Ok(())
        };
        let (result, served) = tokio::join!(transition, server);
        served?;
        if reset_at == 2 {
            assert_eq!(
                OperationError::classify(&result.unwrap_err()).code,
                ErrorCode::SessionChanged
            );
        } else {
            assert_eq!(
                result?,
                Receipt::Accepted {
                    readback: Err(OperationError::changed())
                }
            );
        }
    }
    Ok(())
}
