//! Each board lists supported releases in default-first order.
use crate::{Firmware, InstanceIdentity, firmware::catalog};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Bes,
    Xring,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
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

/// Some receivers ship with the program installed from the vendor volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GnssReceiver {
    Uart,
    /// The AP chooses a receiver by factory name and reads its version over UART.
    UartWithChip {
        chip: &'static str,
    },
    UartWithFlash,
    Spi,
}

/// Sensors connected to this board. Power and platform inputs are independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SensorSet {
    pub(crate) gnss: Option<GnssReceiver>,
    pub(crate) imu: bool,
    pub(crate) compass: bool,
    pub(crate) light: bool,
    pub(crate) barometer: bool,
}

impl SensorSet {
    pub(crate) const NONE: Self = Self {
        gnss: None,
        imu: false,
        compass: false,
        light: false,
        barometer: false,
    };
    pub(crate) const fn with_gnss(self, receiver: GnssReceiver) -> Self {
        Self {
            gnss: Some(receiver),
            ..self
        }
    }
    pub(crate) const IMU: Self = Self {
        imu: true,
        ..Self::NONE
    };
    pub(crate) const IMU_LIGHT: Self = Self {
        light: true,
        ..Self::IMU
    };
    pub(crate) const NINE_AXIS: Self = Self {
        compass: true,
        ..Self::IMU
    };
    pub(crate) const NINE_AXIS_LIGHT: Self = Self {
        light: true,
        ..Self::NINE_AXIS
    };
    pub(crate) const ENVIRONMENT: Self = Self {
        barometer: true,
        ..Self::NINE_AXIS_LIGHT
    };
}

/// Single-threaded boards use an instruction clock on Linux and on XRING.
/// Modelling VGLite completion also requires that clock on every host.
/// The shift is log2 nanoseconds per instruction across all virtual CPUs.
/// Wall timers and the firmware's RTC are independent of this budget.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Tcg {
    Parallel,
    Single { shift: u8, timed_graphics: bool },
}

impl Tcg {
    const SINGLE: Self = Self::single(4);

    // Timed VGLite completion uses the same 125 MIPS instruction budget
    // on every host. Only the experimental boards use it so far.
    #[cfg(any(velalab_device_lab, test))]
    pub(crate) const VGLITE: Self = Self::Single {
        shift: 3,
        timed_graphics: true,
    };

    pub(crate) fn uses_instruction_clock(self, xring: bool) -> bool {
        match self {
            Self::Parallel => false,
            Self::Single { timed_graphics, .. } => {
                timed_graphics || xring || cfg!(target_os = "linux")
            }
        }
    }

    const fn single(shift: u8) -> Self {
        Self::Single {
            shift,
            timed_graphics: false,
        }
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

#[derive(Debug, Clone, Copy)]
pub(crate) enum Factory {
    Xring,
    RawInfo {
        // Optional two-byte hardware variant inside the factory serial.
        fsn_code: Option<[u8; 2]>,
    },
    SerFlash,
    WatchRecord,
    LittleFs {
        offset: usize,
        persist_board_id: bool,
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
    /// Images required by the QEMU machine on every boot.
    pub firmware_files: &'static [&'static str],
    #[serde(skip)]
    pub(crate) factory: Factory,
    #[serde(skip)]
    pub(crate) board_id: Option<u8>,
    #[serde(skip)]
    pub(crate) xring: Option<XringBoard>,
    #[serde(skip)]
    pub(crate) tcg: Tcg,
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

// A verified test board may still lack a published watchface target.
// Do not publish it in MODELS or reuse another device's AstroBox ID.
// The worker and test driver must be built with the same private cfg.
macro_rules! lab_boards {
    ($($board:ident),* $(,)?) => {
        $(#[cfg(velalab_device_lab)] mod $board;)*
        static LAB_MODELS: &[Model] = &[$(#[cfg(velalab_device_lab)] $board::PRESET),*];
    };
}

lab_boards!(
    o63w, q63gl, p62g, q66gl, o65w, q66gln, q66glt, q66glu, n66gl, o66gl, o66glt, o66glp, n66gln,
    o66gln, n66tc, p67tc, p67gl, p67gln, p67glt, o66tc, q66ys, q66tc, q66u, q65, p65gln, o66lj,
    o6610, q65gl
);

pub(crate) fn registered() -> impl Iterator<Item = &'static Model> {
    MODELS.iter().chain(LAB_MODELS)
}

#[cfg(test)]
#[test]
fn public_and_lab_boards_have_unique_names() {
    let mut boards = std::collections::BTreeSet::new();
    for model in registered() {
        assert!(
            boards.insert(model.board),
            "duplicate board {}",
            model.board
        );
        assert!(std::ptr::eq(Model::find(model.board).unwrap(), model));
    }
    for model in LAB_MODELS {
        assert!(model.experimental);
    }
}

impl Model {
    /// Known quick-app restrictions by firmware version, for device pickers.
    pub fn quick_app_notes(&self) -> std::collections::BTreeMap<&'static str, String> {
        self.versions
            .iter()
            .filter_map(|fw| fw.quick_app_note.map(|note| (fw.version, note.to_string())))
            .collect()
    }

    // The wired receiver determines whether an image is attached. The
    // selected firmware determines where that image lives in the OTA.
    pub(crate) fn needs_gnss_image(&self) -> bool {
        use GnssReceiver::*;
        matches!(
            self.sensors.gnss,
            Some(UartWithChip { .. } | UartWithFlash | Spi)
        )
    }

    pub(crate) fn is_xring(&self) -> bool {
        self.platform == Platform::Xring
    }

    pub(crate) fn uses_bes_instruction_clock(&self) -> bool {
        self.platform == Platform::Bes && self.tcg.uses_instruction_clock(false)
    }

    pub fn from_identity(config: &InstanceIdentity) -> Result<&'static Self> {
        Ok(Selection::from_identity(config)?.model)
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
        registered()
            .find(|m| m.board == board)
            .with_context(|| format!("不支持的设备预设 {board}"))
    }

    pub(crate) fn indexed(&self) -> bool {
        matches!(self.storage, Storage::IndexedYaffs { .. })
    }

    pub(crate) fn images(&self) -> impl Iterator<Item = &'static str> {
        let storage: &[&str] = match self.storage {
            Storage::XringEmmc { .. } => &["emmc.img", "xring.nvram"],
            Storage::Emmc {
                modem_nor: true, ..
            } => &["sensor-nor.img", "emmc.img", "modem-nor.img"],
            Storage::Emmc { .. } => &["sensor-nor.img", "emmc.img"],
            Storage::DualNorEmmc { .. } => &["nor.img", "bth-nor.img", "emmc.img"],
            _ => &["nor.img", "nand.img"],
        };
        storage.iter().copied().chain(
            self.needs_gnss_image()
                .then_some(crate::peripheral::GNSS_IMAGE),
        )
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
    pub(crate) fn from_identity(config: &InstanceIdentity) -> Result<Self> {
        let selected = Model::select(&config.board, Some(&config.version))?;
        ensure!(
            selected.model.product == config.product,
            "{} 的固件产品标识不匹配",
            config.board
        );
        Ok(selected)
    }

    pub(crate) fn config(&self, firmware: String, mac: String) -> InstanceIdentity {
        InstanceIdentity {
            display_name: None,
            board: self.model.board.into(),
            product: self.model.product.into(),
            version: self.firmware.version.into(),
            mac,
            firmware,
            system_files: None,
            system_pages: None,
        }
    }
}
