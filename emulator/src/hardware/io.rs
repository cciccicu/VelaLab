//! Closed set of peripheral commands on the existing supervisor connection.
use super::{
    audio::{PcmFormat, PlaybackPort},
    optical::OpticalChip,
};
use crate::{ErrorCode, Model, Session, protocol, qmp};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// Wired peripherals of one QEMU run, independent of guest driver readiness.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Peripherals {
    pub display: bool,
    pub haptic: bool,
    pub optical: Option<OpticalChip>,
    pub audio: bool,
    pub speaker: bool,
}

impl Peripherals {
    pub(crate) async fn discover(model: &Model, q: &mut qmp::Socket) -> Result<Self> {
        let list = q.execute("qom-list", json!({"path": "/machine"})).await?;
        let properties = list.as_array().context("QEMU 外设列表格式无效")?;
        let has = |name: &str| properties.iter().any(|p| p["name"] == name);
        let xring = model.is_xring() && has("xring-status");
        Ok(Self {
            display: xring || has("lcdc"),
            haptic: xring || has("haptic-status"),
            optical: properties
                .iter()
                .any(|p| p["name"] == "optical" && p["type"] == "child<gh3020>")
                .then_some(OpticalChip::Gh3020),
            audio: has("pcm-status"),
            speaker: has("speaker-status"),
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Operation {
    Capabilities,
    Display,
    Haptic,
    Optical,
    Samples(Vec<u32>),
    Signal { rate: u32, samples: Vec<u32> },
    ClearSignal,
    Audio,
    Microphone { format: PcmFormat, pcm: String },
    ClearMicrophone,
    Capture(PlaybackPort, bool),
    Playback(PlaybackPort),
}

impl Operation {
    // A full microphone queue is 350 KiB of base64 over QMP's byte-at-a-time
    // monitor. Keep it a single atomic write, with the same allowance on both
    // sides of the local IPC boundary.
    pub(crate) fn transfer_time(&self) -> std::time::Duration {
        match self {
            Self::Microphone { pcm, .. } => {
                std::time::Duration::from_secs_f64(pcm.len() as f64 / 32768.0)
            }
            _ => std::time::Duration::ZERO,
        }
    }

    pub(crate) async fn submit(
        self,
        model: &Model,
        devices: &Peripherals,
        q: &mut qmp::Socket,
    ) -> Result<Value> {
        use Operation::*;
        let require = |available: bool, name: &str| -> Result<()> {
            ensure!(
                available,
                ErrorCode::Unsupported.with_message(format!("{} 不支持{name}", model.name))
            );
            Ok(())
        };
        let machine = "/machine";
        let optical = || {
            devices.optical.ok_or_else(|| {
                ErrorCode::Unsupported.with_message(format!("{} 不支持光学采样", model.name))
            })
        };
        let optical_path = "/machine/optical";
        let get =
            |path: &str, property: &str| ("qom-get", json!({"path":path, "property":property}));
        let set = |path: &str, property: &str, value: Value| {
            (
                "qom-set",
                json!({"path":path, "property":property, "value":value}),
            )
        };
        let (command, args) = match self {
            Capabilities => return Ok(serde_json::to_value(devices)?),
            Display => {
                require(devices.display, "显示面板状态")?;
                if model.is_xring() {
                    get(machine, "xring-status")
                } else {
                    get("/machine/lcdc", "display-status")
                }
            }
            Haptic => {
                require(devices.haptic, "振动状态")?;
                get(
                    machine,
                    if model.is_xring() {
                        "xring-status"
                    } else {
                        "haptic-status"
                    },
                )
            }
            Optical => {
                let chip = optical()?;
                let (command, args) = get(optical_path, "status");
                let mut status = q.execute(command, args).await?;
                status["chip"] = json!(chip);
                return Ok(status);
            }
            Samples(words) => {
                optical()?;
                set(optical_path, "raw-samples", json!(words))
            }
            Signal { rate, samples } => {
                optical()?;
                set(
                    optical_path,
                    "signal",
                    json!({ "rate":rate, "samples":samples }),
                )
            }
            ClearSignal => {
                optical()?;
                set(optical_path, "signal", json!({"clear":true}))
            }
            Audio => {
                require(devices.audio, "PCM 录放音")?;
                if devices.speaker {
                    let [mut audio, speaker] = q
                        .commands([get(machine, "pcm-status"), get(machine, "speaker-status")])
                        .await?;
                    audio["speaker"] = speaker;
                    return Ok(audio);
                }
                get(machine, "pcm-status")
            }
            Microphone { format, pcm } => {
                require(devices.audio, "麦克风")?;
                set(
                    machine,
                    "pcm-input",
                    json!({"rate":format.sample_rate_hz,"channels":format.channels,"bits":format.bits,"pcm":pcm}),
                )
            }
            ClearMicrophone => {
                require(devices.audio, "麦克风")?;
                set(machine, "pcm-input", json!({"clear":true}))
            }
            Capture(port, _) | Playback(port) => {
                let (capture, output) = match port {
                    PlaybackPort::InternalDac => {
                        require(devices.audio, "内置音频输出")?;
                        ("pcm-capture", "pcm-output")
                    }
                    PlaybackPort::SpeakerI2s => {
                        require(devices.speaker, "扬声器输出")?;
                        ("speaker-capture", "speaker-output")
                    }
                };
                if let Capture(_, enabled) = self {
                    set(machine, capture, json!(enabled))
                } else {
                    get(machine, output)
                }
            }
        };
        q.execute(command, args).await
    }
}

impl Session {
    pub async fn peripherals(&self) -> Result<Peripherals> {
        Ok(self.peripheral(Operation::Capabilities).await?.1)
    }

    // The worker returns the boot generation of the same operation.
    pub(super) async fn peripheral<T: DeserializeOwned>(&self, op: Operation) -> Result<(u64, T)> {
        let run = self.active()?;
        tokio::time::timeout(
            protocol::REQUEST_TIMEOUT + op.transfer_time(),
            protocol::request(&run, protocol::Request::Peripheral(op)),
        )
        .await
        .context("等待外设响应超时")?
    }

    pub(super) async fn update_peripheral(&self, op: Operation) -> Result<()> {
        self.peripheral::<serde::de::IgnoredAny>(op).await?;
        Ok(())
    }
}
