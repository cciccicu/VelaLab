//! Typed operations shared by automation clients. A caller may pin the boot
//! token to keep a sequence of operations on the same running guest.
use crate::{Backend, Device, list};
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

impl Backend {
    pub async fn execute(&self, action: Action, token: Option<&str>) -> Result<Value> {
        use Action::*;
        let (name,op,arg)=match action {
            Presets=>return self.call(json!({"action":"presets"})).await,
            List=>{
                let mut devices=vec![];
                for entry in list()? {
                    let d=entry?;
                    devices.push(json!({"name":d.name,"display_name":d.label(),"image":d.version(),"runtime":d.runtime.version,"screen":d.screen,"status":d.status().await?}));
                }
                return Ok(json!(devices))
            }
            Create{name,display_name,image,runtime,screen}=>return self.call(json!({"action":"create","name":name,"displayName":display_name,"image":image,"runtime":runtime,"screen":screen})).await,
            Delete{name}=>return self.call(json!({"action":"delete","name":name})).await,
            Start { name, wait } => return self.call(json!({
                "action": "start", "name": name, "debug": true, "wait": wait.unwrap_or(true)
            })).await,
            Status{name}=>return Ok(json!(Device::load(&name)?.status().await?)),
            Stop{name}=>(name,"stop",Value::Null),
            Kill{name}=>(name,"kill",Value::Null),
            Pause{name}=>(name,"pause",Value::Null),
            Resume{name}=>(name,"resume",Value::Null),
            Screenshot{name}=>(name,"screenshot",Value::Null),
            Logs{name,cursor,limit}=>(name,"logs",json!({"cursor":cursor,"limit":limit})),
            Shell{name,command}=>(name,"shell",json!(command)),
            Tap{name,x,y,duration_ms}=>(name,"tap",json!({"x":x,"y":y,"duration":duration_ms.unwrap_or(120)})),
            Swipe{name,from,to,duration_ms,steps}=>(name,"swipe",json!({"from":{"x":from[0],"y":from[1]},"to":{"x":to[0],"y":to[1]},"duration":duration_ms.unwrap_or(300),"steps":steps.unwrap_or(12)})),
            Press{name,key,duration_ms}=>(name,"press",json!({"key":key,"duration":duration_ms.unwrap_or(120)})),
            Install{name,path}=>(name,"install",json!(path)),
            Launch{name,package}=>(name,"run",json!(package)),
            StopApp{name,package}=>(name,"app_stop",json!(package)),
            Inspect{name,package}=>(name,"inspect",json!(package)),
            Tree{name}=>(name,"tree",Value::Null),
            Heap{name}=>(name,"heap",Value::Null),
            Detach{name}=>(name,"detach",Value::Null),
        };
        let d = Device::load(&name)?;
        let session = match token {
            Some(t) => d.bind(t),
            None => d.session().await?,
        };
        session.call(op, arg).await
    }
}
