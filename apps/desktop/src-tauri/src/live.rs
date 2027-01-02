use crate::{device, message};
use emulator::{Device, Session, Touch};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Mutex;
use tauri::{
    async_runtime::{JoinHandle, spawn},
    ipc::{Channel, InvokeResponseBody},
};
use tokio::sync::mpsc::{self, error::TryRecvError, UnboundedReceiver, UnboundedSender};

#[derive(serde::Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Input {
    Down { xy: [u16; 2], raw: bool },
    Move { xy: [u16; 2] },
    Up,
    Wheel { steps: i16 },
}

// A window owns one subscription to a device, and at most one live session.
// A new binding invalidates work submitted by the old UI, even for the same name.
struct Binding {
    token: String,
    session: Option<Session>,
    official: Option<official::Session>,
    input: UnboundedSender<Input>,
    lifetime: tokio::sync::watch::Sender<()>,
    status: JoinHandle<()>,
    frames: Option<JoinHandle<()>>,
}
impl Drop for Binding {
    fn drop(&mut self) {
        self.status.abort();
        if let Some(frames) = &self.frames {
            frames.abort();
        }
    }
}
static ACTIVE: Mutex<Option<Binding>> = Mutex::new(None);

pub fn sdk_session(token: &str) -> Option<official::Session> {
    ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .filter(|a| a.token == token)
        .and_then(|a| a.official.clone())
}

pub fn session(token: &str) -> Result<Session, String> {
    ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .filter(|a| a.token == token)
        .and_then(|a| a.session.clone())
        .ok_or_else(|| "设备未连接或运行会话已结束".into())
}

pub async fn unbound(token: &str) {
    let signal = ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .filter(|binding| binding.token == token)
        .map(|binding| binding.lifetime.subscribe());
    if let Some(mut signal) = signal {
        let _ = signal.changed().await;
    }
}

pub fn close() {
    ACTIVE.lock().unwrap().take();
    crate::terminal::shutdown();
    crate::phone::shutdown();
}

pub async fn close_and_wait() {
    let previous = ACTIVE.lock().unwrap().take();
    crate::terminal::shutdown();
    crate::phone::shutdown();
    if let Some(mut binding) = previous {
        binding.status.abort();
        if let Some(frames) = binding.frames.take() {
            frames.abort();
            let _ = frames.await;
        }
        let _ = (&mut binding.status).await;
    }
}

#[tauri::command]
pub async fn bind(
    instance: String,
    token: String,
    running: bool,
    updates: Channel<Value>,
) -> Result<bool, String> {
    // Reading the SDK status is asynchronous. A later selection must retain ownership.
    static SELECT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _selection = SELECT.lock().await;
    close();
    if instance.is_empty() {
        return Ok(false);
    }
    if official::is_official(&instance) {
        let d = official::Device::load(&instance).map_err(message)?;
        let state = d.status().await.map_err(message)?;
        let official = state.session.as_deref().map(|id| d.bind(id));
        let connected = official.is_some();
        let (input, events) = mpsc::unbounded_channel();
        if let Some(s) = official.clone() {
            let out = updates.clone();
            spawn(async move {
                if let Err(e) = crate::sdk::input(s, events).await {
                    let _ = out.send(json!({"error":message(e)}));
                }
            });
        }
        let status = spawn(async move {
            if let Err(e) = crate::sdk::observe(d, state, &updates).await {
                let _ = updates.send(json!({"error":message(e)}));
            }
        });
        *ACTIVE.lock().unwrap() = Some(Binding {
            lifetime: tokio::sync::watch::channel(()).0,
            token,
            session: None,
            official,
            input,
            status,
            frames: None,
        });
        return Ok(connected);
    }
    let d = device(&instance)?;
    let s = if running {
        match d.session() {
            Ok(session) => Some(session),
            Err(e)
                if matches!(
                    e.downcast_ref::<emulator::InstanceError>(),
                    Some(emulator::InstanceError::NotRunning)
                ) =>
            {
                None
            }
            Err(e) => return Err(message(e)),
        }
    } else {
        None
    };
    let (input, events) = mpsc::unbounded_channel();
    if let Some(session) = s.as_ref() {
        spawn(input_loop(session.clone(), events, updates.clone()));
    }
    let status = spawn(async move {
        if let Err(e) = observe(d, &updates).await {
            let _ = updates.send(json!({"error":e}));
        }
    });
    let connected = s.is_some();
    *ACTIVE.lock().unwrap() = Some(Binding {
        lifetime: tokio::sync::watch::channel(()).0,
        token,
        session: s,
        official: None,
        input,
        status,
        frames: None,
    });
    Ok(connected)
}

async fn observe(device: Device, updates: &Channel<Value>) -> Result<(), String> {
    let tools = match device.config() {
        Ok(config) => config.debug_service == emulator::DebugService::Enabled,
        Err(error) => {
            updates
                .send(json!({"error": message(error)}))
                .map_err(message)?;
            false
        }
    };
    let mut stream = device.subscribe_status().await.map_err(message)?;
    loop {
        {
            let value = stream.borrow_and_update();
            let s = value.as_ref().map_err(message)?;
            let panel = s.probe.as_ref().map(|p| p.screen_state());
            let error = s
                .qmp_error
                .as_ref()
                .or(s.worker_error.as_ref())
                .map(ToString::to_string);
            if updates
                .send(json!({"status":{
                    "pid":s.device.pid,"started":s.started,"session":s.session,"running":s.device.pid.is_some(),
                    "paused":s.probe.as_ref().is_some_and(|p|p.paused()),"panel":panel,"bluetooth":s.bluetooth,"boot":s.boot,"fault":error,
                    "generation":s.boot_generation, "debug":s.debug.is_some(), "tools":tools,
                    "displayed":s.probe.as_ref().is_some_and(|p| p.last_frame.is_some())
                }}))
                .is_err()
            {
                break;
            }
        }
        if stream.changed().await.is_err() {
            break;
        }
    }
    Ok(())
}

// Replacing the screen stream must not interrupt input, status or terminals.
#[tauri::command]
pub fn watch_frames(
    token: String,
    frames: Channel<InvokeResponseBody>,
    errors: Channel<String>,
) -> Result<(), String> {
    let mut guard = ACTIVE.lock().unwrap();
    let binding = guard
        .as_mut()
        .filter(|b| b.token == token)
        .ok_or("设备连接已改变")?;
    if let Some(s) = binding.official.clone() {
        if let Some(old) = binding.frames.take() {
            old.abort()
        }
        binding.frames = Some(spawn(async move {
            if let Err(e) = crate::sdk::frames(s, frames).await {
                let _ = errors.send(message(e));
            }
        }));
        return Ok(());
    }
    let session = binding.session.clone().ok_or("设备未运行")?;
    if let Some(previous) = binding.frames.take() {
        previous.abort();
    }
    binding.frames = Some(spawn(async move {
        if let Err(error) = show_frames(session, frames).await {
            let _ = errors.send(error);
        }
    }));
    Ok(())
}

async fn show_frames(session: Session, frames: Channel<InvokeResponseBody>) -> Result<(), String> {
    let mut stream = session.subscribe_frames().await.map_err(message)?;
    loop {
        let data = stream
            .borrow_and_update()
            .as_ref()
            .map_err(message)?
            .rgb
            .to_vec();
        frames
            .send(InvokeResponseBody::Raw(data))
            .map_err(message)?;
        stream
            .changed()
            .await
            .map_err(|_| "画面订阅已结束".to_owned())?;
    }
}

#[tauri::command]
pub fn input(token: String, event: Input) -> Result<(), String> {
    let guard = ACTIVE.lock().unwrap();
    let a = guard
        .as_ref()
        .filter(|a| a.token == token)
        .ok_or("设备连接已改变")?;
    a.input.send(event).map_err(|_| "触摸通道已关闭".into())
}

async fn input_loop(session: Session, mut events: UnboundedReceiver<Input>, tx: Channel<Value>) {
    let mut finger: Option<Touch> = None;
    let mut raw_screen = false;
    let mut pending = None;
    loop {
        let event = match pending.take() {
            Some(event) => event,
            None => match events.recv().await {
                Some(event) => event,
                None => break,
            },
        };
        if events.is_closed() {
            break;
        }
        let result = match event {
            Input::Down { xy, raw } => {
                raw_screen = raw;
                session
                    .clone()
                    .with_raw_screen(raw)
                    .touch_down(xy)
                    .await
                    .map(|t| finger = Some(t))
            }
            Input::Move { mut xy } => {
                loop {
                    match events.try_recv() {
                        Ok(Input::Move { xy: next }) => xy = next,
                        Ok(event) => {
                            pending = Some(event);
                            break;
                        }
                        Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                    }
                }
                if let Some(t) = &mut finger {
                    let range = session.model().visible_span(xy[1]);
                    if !raw_screen && !range.is_empty() {
                        xy[0] = xy[0].clamp(range.start, range.end - 1)
                    }
                    t.move_to(xy).await
                } else {
                    continue;
                }
            }
            Input::Up => {
                if let Some(t) = finger.take() {
                    t.up().await
                } else {
                    continue;
                }
            }
            Input::Wheel { steps } => session.crown(steps).await,
        };
        if let Err(e) = result {
            let _ = tx.send(json!({"error":message(e)}));
        }
    }
    if let Some(t) = finger {
        let _ = t.up().await;
    }
}
