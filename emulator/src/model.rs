//! Device identity and firmware selection. Each board owns its entire preset.
use crate::Config;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Bes,
    Xring,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(clap::ValueEnum, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Home,
    Down,
    Sport,
}

impl Button {
    pub(crate) fn qcode(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Down => "pgdn",
            Self::Sport => "pgup",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenShape {
    Pill,
    RoundedRect,
    Round,
}

/// Sensors connected to this board. Power and platform inputs are independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SensorSet {
    PowerOnly,
    Imu,
    ImuAndEnvironment { barometer: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BootGate {
    /// The UI is up by the time the radio is available.
    Scan,
    /// The radio starts while a static logo is visible.
    NextFrame,
    /// A burst of animation frames continues after the radio becomes available.
    AnimationEnd,
    /// Linux TCG can keep a static logo on screen through radio startup.
    ActivePage,
}

// The firmware can open the radio before OR after the dial's last transfer.
// Preserve the native Windows timing rules and avoid requiring a Windows
// disk-backed RAM snapshot as part of startup.
const fn panel_gate(native: BootGate) -> BootGate {
    if cfg!(target_os = "linux") {
        BootGate::ActivePage
    } else {
        native
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeMethod {
    Tap,
    DoubleTap,
    Home,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    /// Firmware identifier in ota.json, independent of the selected hardware.
    Yaffs { pages: u32, magic: &'static str },
    IndexedYaffs {
        pages: u32,
        #[serde(skip)]
        required: &'static [&'static str],
    },
    /// A single ROMFS image in the NAND resource partition.
    Resource { pages: u32 },
    /// eMMC with independent boot and RPMB state on XRING.
    XringEmmc { gib: u32 },
    /// Sensor NOR and a GPT disk, with a separate TEE image.
    Emmc {
        gib: u32,
        sensor_mib: u32,
        #[serde(skip)]
        modem_nor: bool,
        factory_partition: bool,
    },
    /// SYS NOR (AP/TEE/HiFi), BTH NOR (CP and optional sensor) and GPT.
    DualNorEmmc {
        gib: u32,
        sensor: bool,
        /// Separate OTA boot program in SYS flash and recovery file system on GPT.
        recovery: bool,
        log_partition: &'static str,
    },
}

/// How an existing Mirage import handles the first Bluetooth connection.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MiragePairing {
    Imported,
    OnDevice,
    Unsupported,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Factory {
    Xring,
    RawInfo,
    SerFlash,
    WatchRecord,
    LittleFs {
        offset: usize,
        persist_board_id: bool,
    },
}

/// LVGL layout of the tested AP build. This can change independently of
/// board wiring, panel geometry and the AstroBox resource family.
#[derive(Debug, Clone, Copy)]
pub(crate) enum WidgetAbi {
    V8 {
        names: bool,
        wire_width: bool,
    },
    /// Offset in lv_obj_spec_attr_t, lv_spangroup_t size, lv_span_t stride.
    V9 {
        attr_count: u32,
        span_size: u32,
        span_entry: u32,
    },
}

#[derive(Debug)]
pub(crate) enum Nfc {
    Thn31,
    Sn220,
}

/// Partition layout and peripherals on an XRING board.
#[derive(Debug)]
pub(crate) struct XringBoard {
    pub romfs: &'static [&'static str],
    pub writable_mib: &'static [(&'static str, u64)],
    pub nv_prefix: &'static str,
    pub gnss: &'static str,
    pub touch: &'static str,
    pub nfc: Nfc,
}

#[derive(Debug)]
pub struct Firmware {
    pub version: &'static str,
    pub url: &'static str,
}

/// Only a verified firmware revision can disable a quick-app operation.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAppNote {
    NoService(&'static str),
    LaunchCrash(&'static str),
    InstallHint(&'static str),
}

impl std::fmt::Display for QuickAppNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoService(v) => write!(
                f,
                "固件 {v} 未提供可用的快应用服务，无法查询、安装、卸载或启动快应用"
            ),
            Self::LaunchCrash(v) => write!(
                f,
                "固件 {v} 初始化快应用界面时会崩溃重启，已禁用快应用启动命令。仍可查询、安装或卸载快应用"
            ),
            Self::InstallHint(text) => f.write_str(text),
        }
    }
}

// The first entry is the explicitly chosen default, never inferred by sorting.
fn serialize_versions<S: serde::Serializer>(
    versions: &[Firmware],
    s: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut out = s.serialize_struct("Versions", 2)?;
    out.serialize_field("default_version", versions[0].version)?;
    out.serialize_field(
        "versions",
        &versions.iter().map(|f| f.version).collect::<Vec<_>>(),
    )?;
    out.end()
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Selection {
    pub model: &'static Model,
    pub firmware: &'static Firmware,
}

#[derive(Debug, Serialize)]
pub struct Model {
    pub experimental: bool,
    pub name: &'static str,
    pub board: &'static str,
    /// Exact AstroBox resource family, independent of firmware revisions.
    pub astrobox_id: &'static str,
    pub model_number: &'static str,
    pub platform: Platform,
    pub product: &'static str,
    #[serde(flatten, serialize_with = "serialize_versions")]
    pub versions: &'static [Firmware],
    pub chip: &'static str,
    #[serde(skip)]
    pub(crate) sensors: SensorSet,
    pub screen: [u16; 2],
    pub shape: ScreenShape,
    /// Logical corner radius in screen pixels, excluding skin artwork.
    pub corner_radius: u16,
    pub uart: u8,
    pub buttons: &'static [Button],
    /// Rotation is independent of pressing the Home key.
    pub crown: bool,
    pub wake: WakeMethod,
    pub storage: Storage,
    pub boot_seconds: u64,
    pub mirage_pairing: MiragePairing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quick_app_note: Option<QuickAppNote>,
    #[serde(skip)]
    pub(crate) widgets: WidgetAbi,
    pub firmware_files: &'static [&'static str],
    #[serde(skip)]
    pub(crate) required_images: &'static [&'static str],
    #[serde(skip)]
    pub(crate) factory: Factory,
    #[serde(skip)]
    pub(crate) board_id: Option<u8>,
    #[serde(skip)]
    pub(crate) xring: Option<XringBoard>,
    #[serde(skip)]
    pub(crate) splash_crc: &'static [u32],
    #[serde(skip)]
    pub(crate) boot_gate: BootGate,
    #[serde(skip)]
    pub(crate) single_thread_tcg: bool,
}

// Cold flash formatting and the first app database import can take minutes
// under Linux TCG. These are ceilings, never sleeps. The guest's own signals
// still decide readiness. Keep the existing Windows limits.
const fn boot_limit(seconds: u64) -> u64 {
    if cfg!(target_os = "linux") {
        4 * seconds
    } else {
        seconds
    }
}

// One module per device. Registration never supplies hardware defaults.
macro_rules! boards {
    ($($board:ident),+ $(,)?) => {
        $(mod $board;)+
        pub static MODELS: &[Model] = &[$($board::PRESET),+];
    };
}

boards!(
    n66, n66nfc, n67, n67gl, o66, o66nfc, p67, q66, q66nfc, n62, n62lte, n62w, n62car, n62cg, o62,
    o62lte, o62gl, n62s, o63, o62m, p62, p62lte, q63, o65, o65m, p65, p65gl,
);

impl Model {
    pub(crate) fn is_xring(&self) -> bool {
        self.platform == Platform::Xring
    }

    pub fn from_config(config: &Config) -> Result<&'static Self> {
        let selected = Self::select(&config.board, Some(&config.version))?;
        ensure!(
            selected.model.product == config.product,
            "{} 的固件产品标识不匹配",
            config.board
        );
        Ok(selected.model)
    }

    pub(crate) fn select(board: &str, version: Option<&str>) -> Result<Selection> {
        let model = Self::find(board)?;
        let firmware = match version {
            None => model.versions.first().context("设备未设置默认固件")?,
            Some(v) => model
                .versions
                .iter()
                .find(|f| f.version == v)
                .with_context(|| format!("{board} 未支持固件 {v}，请查看预设的可选版本"))?,
        };
        Ok(Selection { model, firmware })
    }

    pub fn find(board: &str) -> Result<&'static Self> {
        MODELS
            .iter()
            .find(|m| m.board == board)
            .with_context(|| format!("不支持的设备预设 {board}"))
    }

    pub(crate) fn indexed(&self) -> bool {
        matches!(self.storage, Storage::IndexedYaffs { .. })
    }

    pub(crate) fn images(&self) -> &'static [&'static str] {
        match self.storage {
            Storage::XringEmmc { .. } => &["emmc.img", "xring.nvram"],
            Storage::Emmc {
                modem_nor: true, ..
            } => &["sensor-nor.img", "emmc.img", "modem-nor.img"],
            Storage::Emmc { .. } => &["sensor-nor.img", "emmc.img"],
            Storage::DualNorEmmc { .. } => &["nor.img", "bth-nor.img", "emmc.img"],
            _ => &["nor.img", "nand.img"],
        }
    }

    pub(crate) fn machine(&self) -> String {
        let media = match self.storage {
            Storage::XringEmmc { .. } => return format!("xring-t1,profile={}", self.board),
            Storage::Emmc {
                modem_nor: true, ..
            } => "sensor-nor=sensor-nor.img,modem-nor=modem-nor.img",
            Storage::Emmc { .. } => "sensor-nor=sensor-nor.img",
            Storage::DualNorEmmc { .. } => "flash-image=nor.img,sensor-nor=bth-nor.img",
            _ => "flash-image=nor.img,nand-image=nand.img",
        };
        format!("miwear,profile={},{media}", self.board)
    }
}

impl Selection {
    pub(crate) fn config(&self, firmware: String, mac: String) -> Config {
        Config {
            board: self.model.board.into(),
            product: self.model.product.into(),
            version: self.firmware.version.into(),
            mac,
            firmware,
            source: None,
            system_files: None,
            system_pages: None,
        }
    }
}
