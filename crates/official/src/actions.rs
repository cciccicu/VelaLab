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

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature="schema",derive(schemars::JsonSchema),schemars(extend("type"="object")))]
pub enum Action {
    Presets,
    List,
    Create {
        name: String,
        display_name: Option<String>,
        /// 从 presets 选择镜像，格式为 id@日期。
        image: String,
        /// 省略时按镜像版本自动匹配。
        runtime: Option<String>,
        screen: Option<Display>,
    },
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
#[derive(Deserialize)]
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
        use SessionAction::*;
        let (op, arg) = match action {
            Install(path) => ("install", json!(path)),
            Run(package) => ("run", json!(package)),
            AppStop(package) => ("app_stop", json!(package)),
            Inspect(package) => ("inspect", json!(package)),
            Shell(command) => ("shell", json!(command)),
            Logs { cursor, limit } => ("logs", json!({"cursor":cursor,"limit":limit})),
            Tree => ("tree", Value::Null),
            Heap => ("heap", Value::Null),
            Detach => ("detach", Value::Null),
        };
        self.call(op, arg).await
    }
}

impl Backend {
    pub async fn execute(&self, action: Action, token: Option<&str>) -> Result<Value> {
        self.execute_with_progress(action, token, |_| {}).await
    }

    pub async fn execute_with_progress(
        &self,
        action: Action,
        token: Option<&str>,
        progress: impl FnMut(Value) + Send,
    ) -> Result<Value> {
        use Action::*;
        use SessionAction as Op;
        async fn session(name: &str, token: Option<&str>) -> Result<Session> {
            let d = Device::load(name)?;
            match token {
                Some(t) => Ok(d.bind(t)),
                None => d.session().await,
            }
        }

        let (name, op) = match action {
            Presets => return self.run(json!({"action":"presets"}), progress).await,
            List => {
                let devices: Vec<_> = list().await?.into_iter().map(|entry| match entry.result {
                    Ok((d,status)) => json!({"name":d.name,"display_name":d.label(),"image":d.version(),"runtime":d.runtime.version,"screen":d.screen,"status":status}),
                    Err(e) => json!({"name":entry.name,"error":format!("{e:#}")}),
                }).collect();
                return Ok(json!(devices))
            }
            Create {name,display_name,image,runtime,screen} => return self.run(json!({"action":"create","name":name,"displayName":display_name,"image":image,"runtime":runtime,"screen":screen}),progress).await,
            Delete {name} => return self.delete(&Device::load(&name)?).await,
            Start {name,wait} => return Ok(json!(self.start(&Device::load(&name)?,wait.unwrap_or(true)).await?)),
            Status {name} => return Ok(json!(Device::load(&name)?.status().await?)),
            Stop {name} => return session(&name,token).await?.stop(false).await,
            Kill {name} => return session(&name,token).await?.stop(true).await,
            Pause {name} => return Ok(json!(session(&name,token).await?.set_paused(true).await?)),
            Resume {name} => return Ok(json!(session(&name,token).await?.set_paused(false).await?)),
            Screenshot {name} => return session(&name,token).await?.call("screenshot",Value::Null).await,
            Logs {name,cursor,limit} => (name,Op::Logs {cursor,limit}),
            Shell {name,command} => (name,Op::Shell(command)),
            Tap {name,x,y,duration_ms} => return session(&name,token).await?.call("tap",json!({"x":x,"y":y,"duration":duration_ms.unwrap_or(120)})).await,
            Swipe {name,from,to,duration_ms,steps} => return session(&name,token).await?.call("swipe",json!({"from":{"x":from[0],"y":from[1]},"to":{"x":to[0],"y":to[1]},"duration":duration_ms.unwrap_or(300),"steps":steps.unwrap_or(12)})).await,
            Press {name,key,duration_ms} => return session(&name,token).await?.press(key,duration_ms.unwrap_or(120)).await,
            Install {name,path} => (name,Op::Install(path)),
            Launch {name,package} => (name,Op::Run(package)),
            StopApp {name,package} => (name,Op::AppStop(package)),
            Inspect {name,package} => (name,Op::Inspect(package)),
            Tree {name} => (name,Op::Tree),
            Heap {name} => (name,Op::Heap),
            Detach {name} => (name,Op::Detach),
        };
        session(&name, token).await?.execute(op).await
    }
}
