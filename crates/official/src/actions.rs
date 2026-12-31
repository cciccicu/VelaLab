//! Typed operations shared by automation clients. A caller may pin the boot
//! token to keep a sequence of operations on the same running guest.
use crate::{Backend, Device, Session, list};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Display {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flavor: Option<Flavor>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Shape {
    Rect,
    Circle,
    PillShaped,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Flavor {
    Watch,
    Band,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Key {
    Code(u16),
    Name(String),
}

impl Key {
    pub const HOME: Self = Self::Code(102);
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all(serialize = "camelCase"))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(inline))]
pub struct CreateOptions {
    pub name: String,
    pub display_name: Option<String>,
    /// 从 presets 选择镜像，格式为 id@日期。
    pub image: String,
    /// 省略时按镜像版本自动匹配。
    pub runtime: Option<String>,
    pub screen: Option<Display>,
}

/// Only image selection and provisioning may run through the UI's setup channel.
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Setup {
    Presets,
    Create(CreateOptions),
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature="schema",derive(schemars::JsonSchema),schemars(extend("type"="object")))]
pub enum Action {
    Presets,
    List,
    Create(CreateOptions),
    Delete {
        name: String,
    },
    Start {
        name: String,
        wait: Option<bool>,
    },
    Status {
        name: String,
    },
    Stop {
        name: String,
    },
    Kill {
        name: String,
    },
    Pause {
        name: String,
    },
    Resume {
        name: String,
    },
    Screenshot {
        name: String,
    },
    Logs {
        name: String,
        cursor: Option<u64>,
        limit: Option<u32>,
    },
    Shell {
        name: String,
        command: String,
    },
    Tap {
        name: String,
        x: u16,
        y: u16,
        duration_ms: Option<u32>,
    },
    Swipe {
        name: String,
        from: [u16; 2],
        to: [u16; 2],
        duration_ms: Option<u32>,
        steps: Option<u16>,
    },
    Press {
        name: String,
        key: Key,
        duration_ms: Option<u32>,
    },
    Install {
        name: String,
        path: String,
    },
    Launch {
        name: String,
        package: String,
    },
    StopApp {
        name: String,
        package: String,
    },
    Inspect {
        name: String,
        package: String,
    },
    Tree {
        name: String,
    },
    Heap {
        name: String,
    },
    Detach {
        name: String,
    },
}

/// Operations available on a bound run. The IPC verbs stay inside this crate.
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", content = "arg", rename_all = "snake_case")]
pub enum SessionAction {
    Install(String),
    Run(String),
    AppStop(String),
    Inspect(String),
    Shell(String),
    Logs {
        cursor: Option<u64>,
        limit: Option<u32>,
    },
    Tree,
    Heap,
    Detach,
}

#[derive(Serialize, Deserialize)]
pub struct Execution {
    pub changed: bool,
    pub requested: String,
    pub observed: String,
}

impl Session {
    pub async fn set_paused(&self, paused: bool) -> Result<Execution> {
        let op = if paused { "pause" } else { "resume" };
        Ok(serde_json::from_value(self.call(op, Value::Null).await?)?)
    }

    pub async fn stop(&self, force: bool) -> Result<Value> {
        self.call(if force { "kill" } else { "stop" }, Value::Null)
            .await
    }

    pub async fn press(&self, key: Key, duration_ms: u32) -> Result<Value> {
        self.call("press", json!({"key":key,"duration":duration_ms}))
            .await
    }

    pub async fn execute(&self, action: SessionAction) -> Result<Value> {
        self.stream(action).await?.next().await
    }

    async fn tap(&self, x: u16, y: u16, duration: u32) -> Result<Value> {
        self.call("tap", json!({ "x": x, "y": y, "duration": duration }))
            .await
    }

    async fn swipe(
        &self,
        from: [u16; 2],
        to: [u16; 2],
        duration: u32,
        steps: u16,
    ) -> Result<Value> {
        self.call(
            "swipe",
            json!({
                "from": { "x": from[0], "y": from[1] },
                "to": { "x": to[0], "y": to[1] },
                "duration": duration, "steps": steps,
            }),
        )
        .await
    }
}

async fn device_list() -> Result<Value> {
    let devices: Vec<_> = list()
        .await?
        .into_iter()
        .map(|entry| match entry.result {
            Ok((device, status)) => json!({
                "name": device.name,
                "display_name": device.label(),
                "image": device.version(),
                "runtime": device.runtime.version,
                "screen": device.screen,
                "status": status,
            }),
            Err(error) => json!({ "name": entry.name, "error": format!("{error:#}") }),
        })
        .collect();
    Ok(json!(devices))
}

impl Backend {
    pub async fn setup(&self, request: Setup, progress: impl FnMut(Value) + Send) -> Result<Value> {
        self.run(serde_json::to_value(request)?, progress).await
    }

    /// Automation may target a device by name or pin an existing boot.
    /// Interactive clients keep their bound Session for all live operations.
    pub async fn execute(&self, action: Action, token: Option<&str>) -> Result<Value> {
        use Action::*;
        use SessionAction as Op;

        let session = async |name: String| -> Result<Session> {
            let device = Device::load(&name)?;
            match token {
                Some(t) => Ok(device.bind(t)),
                None => device.session().await,
            }
        };

        let (name, op) = match action {
            Presets => return self.setup(Setup::Presets, |_| {}).await,
            Create(options) => return self.setup(Setup::Create(options), |_| {}).await,
            List => return device_list().await,
            Delete { name } => return self.delete(&Device::load(&name)?).await,
            Start { name, wait } => {
                let state = self
                    .start(&Device::load(&name)?, wait.unwrap_or(true))
                    .await?;
                return Ok(json!(state));
            }
            Status { name } => return Ok(json!(Device::load(&name)?.status().await?)),
            Stop { name } => return session(name).await?.stop(false).await,
            Kill { name } => return session(name).await?.stop(true).await,
            Pause { name } => return Ok(json!(session(name).await?.set_paused(true).await?)),
            Resume { name } => return Ok(json!(session(name).await?.set_paused(false).await?)),
            Screenshot { name } => return session(name).await?.capture().await,
            Tap {
                name,
                x,
                y,
                duration_ms,
            } => {
                return session(name)
                    .await?
                    .tap(x, y, duration_ms.unwrap_or(120))
                    .await;
            }
            Swipe {
                name,
                from,
                to,
                duration_ms,
                steps,
            } => {
                return session(name)
                    .await?
                    .swipe(from, to, duration_ms.unwrap_or(300), steps.unwrap_or(12))
                    .await;
            }
            Press {
                name,
                key,
                duration_ms,
            } => {
                return session(name)
                    .await?
                    .press(key, duration_ms.unwrap_or(120))
                    .await;
            }
            Logs {
                name,
                cursor,
                limit,
            } => (name, Op::Logs { cursor, limit }),
            Shell { name, command } => (name, Op::Shell(command)),
            Install { name, path } => (name, Op::Install(path)),
            Launch { name, package } => (name, Op::Run(package)),
            StopApp { name, package } => (name, Op::AppStop(package)),
            Inspect { name, package } => (name, Op::Inspect(package)),
            Tree { name } => (name, Op::Tree),
            Heap { name } => (name, Op::Heap),
            Detach { name } => (name, Op::Detach),
        };
        session(name).await?.execute(op).await
    }
}
