//! Client of the official SDK controller. No dependency on stock firmware or QMP.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io, path::PathBuf, process::Stdio};
#[cfg(unix)]
use tokio::net::UnixStream as Pipe;
#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient as Pipe};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, ReadHalf, WriteHalf},
    process::Command,
};

pub const PREFIX: &str = "official/";
pub fn is_official(id: &str) -> bool {
    id.starts_with(PREFIX)
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Screen {
    pub width: u16,
    pub height: u16,
    pub shape: String,
    pub density: u16,
    pub flavor: String,
    pub radius: u16,
}
impl Screen {
    pub fn radius(&self) -> u16 {
        if self.shape == "rect" {
            self.radius
        } else {
            self.width.min(self.height) / 2
        }
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Part {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Device {
    #[serde(skip_serializing)]
    id: String,
    pub name: String,
    #[serde(rename = "displayName", default)]
    pub display_name: Option<String>,
    pub runtime: Part,
    pub image: Part,
    pub screen: Screen,
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    pub session: Option<String>,
    pub pid: Option<u32>,
    pub boot: Option<String>,
    pub paused: bool,
    pub fault: Option<String>,
    pub inspecting: bool,
    pub can_stop_app: bool,
}
impl Status {
    pub fn ready(&self) -> bool {
        self.boot.as_deref() == Some("ready") && self.fault.is_none()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InstanceNotRunning,
    InstanceNotFound,
    InvalidInstanceName,
    SessionChanged,
    BootFailed,
    TransportFailed,
    DeviceOperationFailed,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: ErrorCode,
    pub message: String,
}

impl Failure {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Failure {}

fn directory() -> Result<PathBuf> {
    Ok(velalab_paths::home()?.join("official/vvds"))
}
/// Preserve healthy entries even when an individual device cannot be read.
pub struct Entry {
    pub name: String,
    pub result: Result<(Device, Status)>,
}

pub async fn list() -> Result<Vec<Entry>> {
    let dir = directory()?;
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    let mut devices = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let result = match entry.file_type() {
            Ok(t) if !t.is_dir() => continue,
            Err(error) => Err(anyhow::Error::from(error)),
            Ok(_) => {
                async {
                    let device = Device::load(&name)?;
                    let status = device.status().await?;
                    Ok((device, status))
                }
                .await
            }
        };
        devices.push(Entry { name, result });
    }
    Ok(devices)
}

#[derive(Clone)]
pub struct Backend(PathBuf);
impl Backend {
    pub fn at_root(root: impl Into<PathBuf>) -> Self {
        Self(root.into().join("libexec/official/bridge.mjs"))
    }
    pub fn local() -> Result<Self> {
        let exe = std::env::current_exe()?;
        Ok(Self::at_root(
            exe.parent()
                .and_then(|v| v.parent())
                .context("无法定位核心组件")?,
        ))
    }
    async fn run(&self, request: Value, mut progress: impl FnMut(Value) + Send) -> Result<Value> {
        ensure!(self.0.is_file(), "找不到官方 SDK 后端 {}", self.0.display());
        let mut cmd = Command::new("node");
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd
            .arg(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context("无法启动官方 SDK 后端，请检查 Node.js")?;
        let mut input = child.stdin.take().unwrap();
        input.write_all(&serde_json::to_vec(&request)?).await?;
        drop(input);
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        while let Some(line) = output.next_line().await? {
            let mut value: Value = serde_json::from_str(&line).context("无效的官方 SDK 结果")?;
            if let Some(item) = value.get_mut("progress") {
                progress(item.take());
                continue;
            }
            return result(value);
        }
        bail!("官方 SDK 后端提前退出，请检查 Node.js 版本和安装目录")
    }
    pub async fn start(&self, device: &Device, wait: bool) -> Result<Status> {
        let value = self
            .run(
                json!({"action":"start","name":device.name,
            "identity":device.id,"debug":true,"wait":wait}),
                |_| {},
            )
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn delete(&self, device: &Device) -> Result<Value> {
        self.run(
            json!({"action":"delete","name":device.name,"identity":device.id}),
            |_| {},
        )
        .await
    }
}

impl Device {
    pub fn load(id: &str) -> Result<Self> {
        let name = id.strip_prefix(PREFIX).unwrap_or(id);
        ensure!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
            Failure::new(ErrorCode::InvalidInstanceName, "无效的官方设备标识")
        );
        let device: Self = serde_json::from_slice(
            &fs::read(directory()?.join(name).join(".velalab-vvd.json")).map_err(|err| {
                if err.kind() == io::ErrorKind::NotFound {
                    anyhow::Error::new(Failure::new(
                        ErrorCode::InstanceNotFound,
                        format!("找不到官方设备 {name}"),
                    ))
                } else {
                    err.into()
                }
            })?,
        )?;
        ensure!(
            device.name == name
                && device.id.len() == 36
                && device
                    .id
                    .bytes()
                    .all(|c| c == b'-' || c.is_ascii_hexdigit()),
            "官方设备标识与存档不符"
        );
        Ok(device)
    }
    pub fn instance(&self) -> String {
        format!("{PREFIX}{}", self.name)
    }
    pub fn label(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
    pub fn version(&self) -> String {
        format!("{}@{}", self.image.id, self.image.version)
    }
    async fn connect(&self) -> io::Result<Stream> {
        #[cfg(windows)]
        let pipe = ClientOptions::new().open(format!(r"\\.\pipe\velalab-official-{}", self.id))?;
        #[cfg(unix)]
        let pipe = Pipe::connect(format!("/tmp/velalab-official-{}.sock", self.id)).await?;
        let (rx, tx) = tokio::io::split(pipe);
        Ok(Stream {
            lines: BufReader::new(rx).lines(),
            tx,
        })
    }
    pub async fn status(&self) -> Result<Status> {
        let mut pipe = match self.connect().await {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Status::default()),
            Err(e) => return Err(e.into()),
        };
        pipe.send(json!({"action":"status"})).await?;
        Ok(serde_json::from_value(pipe.next().await?)?)
    }
    pub fn bind(&self, token: &str) -> Session {
        Session {
            device: self.clone(),
            token: token.to_owned(),
        }
    }
    pub async fn session(&self) -> Result<Session> {
        Ok(
            self.bind(&self.status().await?.session.context(Failure::new(
                ErrorCode::InstanceNotRunning,
                "官方设备未运行",
            ))?),
        )
    }
}

#[derive(Clone)]
pub struct Session {
    pub device: Device,
    pub token: String,
}
impl Session {
    pub async fn stream(&self, action: &str, arg: Value) -> Result<Stream> {
        let mut pipe = self.device.connect().await.map_err(|e| {
            Failure::new(
                if e.kind() == io::ErrorKind::NotFound {
                    ErrorCode::InstanceNotRunning
                } else {
                    ErrorCode::TransportFailed
                },
                format!("无法连接当前官方模拟器会话，{e}"),
            )
        })?;
        pipe.send(json!({"session":self.token,"action":action,"arg":arg}))
            .await?;
        Ok(pipe)
    }
    async fn call(&self, action: &str, arg: Value) -> Result<Value> {
        self.stream(action, arg).await?.next().await
    }
    pub async fn screenshot(&self) -> Result<Vec<u8>> {
        let frame = self.call("screenshot", Value::Null).await?;
        decode(&frame["png"])
    }
}
pub fn decode(value: &Value) -> Result<Vec<u8>> {
    Ok(STANDARD.decode(value.as_str().context("缺少官方模拟器数据")?)?)
}

pub struct Stream {
    lines: Lines<BufReader<ReadHalf<Pipe>>>,
    tx: WriteHalf<Pipe>,
}
impl Stream {
    pub async fn send(&mut self, request: Value) -> Result<()> {
        let mut data = serde_json::to_vec(&request)?;
        data.push(b'\n');
        self.tx.write_all(&data).await?;
        Ok(())
    }
    pub async fn next(&mut self) -> Result<Value> {
        let line = self.lines.next_line().await?.context("官方模拟器已断开")?;
        result(serde_json::from_str(&line)?)
    }
}
fn result(mut value: Value) -> Result<Value> {
    if let Some(error) = value["error"].as_str() {
        let code = match value.get("code") {
            Some(code) => serde_json::from_value(code.clone())?,
            None => ErrorCode::DeviceOperationFailed,
        };
        bail!(Failure::new(code, error))
    }
    Ok(value
        .get_mut("result")
        .context("缺少官方模拟器回执")?
        .take())
}

impl Session {
    pub async fn terminal(
        &self,
        mut rx: tokio::sync::mpsc::UnboundedReceiver<String>,
        output: impl Fn(Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        let mut term = self.stream("terminal", Value::Null).await?;
        loop {
            tokio::select! {
                data=rx.recv()=>match data{
                    Some(data)=>term.send(json!({"data":data})).await?,
                    None=>return Ok(()),
                },
                data=term.next()=>output(decode(&data?["data"])?)?,
            }
        }
    }
}

mod actions;
pub use actions::{Action, Display, Execution, Flavor, Key, SessionAction, Shape};
