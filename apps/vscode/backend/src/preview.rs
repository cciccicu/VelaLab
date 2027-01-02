//! A device can stay selected while its view is hidden. Only visible views
//! subscribe to frames. Each frame consumes one paint acknowledgement.
use crate::{Sender, device};
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::{Host, Session, Touch};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

pub(crate) fn notify(out: &Sender, token: &Value, value: Value) -> Result<()> {
    let mut progress = json!({"jsonrpc":"2.0","method":"$/progress","params":{"token":token}});
    progress["params"]["value"] = value;
    out.send(progress)?;
    Ok(())
}

pub async fn observe(host: &Host, params: Value, out: Sender) -> Result<Value> {
    let device = host.device(params["id"].as_str().context("请先选择设备")?)?;
    let mut feed = device.subscribe_status().await?;
    let mut last = Value::Null;
    loop {
        let state = device::state(
            &device,
            feed.borrow_and_update()
                .as_ref()
                .map_err(|e| anyhow::anyhow!("{e:#}"))?,
        )?;
        if state != last {
            notify(&out, &params["token"], state.clone())?;
            last = state;
        }
        feed.changed().await.context("设备状态订阅已结束")?;
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Input {
    Down { xy: [u16; 2] },
    Move { xy: [u16; 2] },
    Up,
    Wheel { steps: i16 },
    Painted,
}

async fn touch(session: &Session, finger: &mut Option<Touch>, event: Input) -> Result<()> {
    match event {
        Input::Down { xy } => {
            *finger = Some(session.touch_down(xy).await?);
        }
        Input::Move { mut xy } => {
            if let Some(t) = finger {
                let span = session.model().visible_span(xy[1]);
                if !span.is_empty() {
                    xy[0] = xy[0].clamp(span.start, span.end - 1);
                    t.move_to(xy).await?;
                }
            }
        }
        Input::Up => {
            if let Some(t) = finger.take() {
                t.up().await?;
            }
        }
        Input::Wheel { steps } => session.crown(steps).await?,
        Input::Painted => unreachable!(),
    }
    Ok(())
}

pub async fn show(
    host: &Host,
    params: Value,
    out: Sender,
    mut events: UnboundedReceiver<Value>,
) -> Result<Value> {
    let session = device::session(host, &params)?;
    let mut frames = session
        .clone()
        .with_raw_screen(true)
        .subscribe_frames()
        .await?;
    let token = &params["token"];
    let mut finger = None;
    let mut pending: Option<Input> = None;
    frames.mark_changed();
    let mut painted = true;
    loop {
        let next_input = if let Some(input) = pending.take() {
            input
        } else {
            tokio::select! {
                changed = frames.changed(), if painted => {
                    changed.context("画面订阅已结束")?;
                    let frame = frames.borrow_and_update().as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?.clone();
                    notify(&out, token, json!({"png": STANDARD.encode(frame.png()?)}))?;
                    painted = false;
                    continue;
                }
                event = events.recv() => {
                    let Some(event) = event else { return Ok(Value::Null) };
                    serde_json::from_value::<Input>(event)?
                }
            }
        };
        match next_input {
            Input::Painted => painted = true,
            Input::Move { mut xy } => {
                // Coalesce queued pointer/trackpad moves without dropping frame acks or release events.
                while let Ok(raw) = events.try_recv() {
                    match serde_json::from_value::<Input>(raw)? {
                        Input::Move { xy: next } => xy = next,
                        Input::Painted => painted = true,
                        other => {
                            pending = Some(other);
                            break;
                        }
                    }
                }
                if let Err(e) = touch(&session, &mut finger, Input::Move { xy }).await {
                    finger = None;
                    notify(&out, token, json!({"error":format!("{e:#}")}))?;
                }
            }
            input => {
                if let Err(e) = touch(&session, &mut finger, input).await {
                    finger = None;
                    notify(&out, token, json!({"error":format!("{e:#}")}))?;
                }
            }
        }
    }
}
