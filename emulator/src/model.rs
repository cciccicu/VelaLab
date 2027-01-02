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

/// Single-threaded boards use an instruction clock on Unix and on XRING.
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
    // on every host.
    pub(crate) const VGLITE: Self = Self::Single {
        shift: 3,
        timed_graphics: true,
    };

    pub(crate) fn uses_instruction_clock(self, xring: bool) -> bool {
        match self {
            Self::Parallel => false,
            Self::Single { timed_graphics, .. } => timed_graphics || xring || cfg!(unix),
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
// under Unix TCG. These are ceilings, never sleeps. The guest's own signals
// still decide readiness. Keep the existing Windows limits.
const fn boot_limit(seconds: u64) -> u64 {
    if cfg!(unix) { 4 * seconds } else { seconds }
}

/// A product is identified by its standard board. Product names are display text only.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Variant {
    pub primary: &'static str,
    pub label: &'static str,
    pub advanced: bool,
}

// Each row registers a standard board, common variants, and optional regional
// variants. The board list and grouping come from the same declaration.
macro_rules! boards {
    ($($primary:ident { $($common:ident: $label:literal),* } [ $($extra:ident: $detail:literal),* ])+) => {
        $(mod $primary; $(mod $common;)* $(mod $extra;)*)+
        pub static MODELS: &[Model] = &[
            $($primary::PRESET, $($common::PRESET,)* $($extra::PRESET,)*)+
        ];

        impl Model {
            pub fn variant(&self) -> Variant {
                match self.board {
                    $(
                        stringify!($primary) => Variant {
                            primary: stringify!($primary), label: "标准版", advanced: false,
                        },
                        $(stringify!($common) => Variant {
                            primary: stringify!($primary), label: $label, advanced: false,
                        },)*
                        $(stringify!($extra) => Variant {
                            primary: stringify!($primary), label: $detail, advanced: true,
                        },)*
                    )+
                    _ => unreachable!("unregistered board"),
                }
            }
        }
    };
}

boards! {
    n66 { n66nfc: "NFC 版", n66gl: "国际版" } [n66gln: "国际版 GLN", n66tc: "TC"]
    n67 { n67gl: "国际版" } []
    o66 { o66nfc: "NFC 版", o66gl: "国际版" }
        [o66gln: "国际版 GLN", o66glt: "国际版 GLT", o66glp: "国际版 GLP", o66tc: "TC", o66lj: "LJ", o6610: "O6610"]
    p67 { p67gl: "国际版" } [p67gln: "国际版 GLN", p67glt: "国际版 GLT", p67tc: "TC"]
    q66 { q66nfc: "NFC 版", q66gl: "国际版" }
        [q66gln: "国际版 GLN", q66glt: "国际版 GLT", q66glu: "国际版 GLU", q66tc: "TC", q66ys: "YS", q66u: "U"]
    r66 { r66nfc: "NFC 版", r66tc: "TC" } []
    n62 { n62lte: "eSIM 版", n62w: "国际版" } [n62car: "SU7 限定版（CAR）", n62cg: "SU7 限定版（CG）"]
    o62 { o62lte: "eSIM 版", o62gl: "国际版", o62m: "15 周年版" } []
    o63 { o63w: "国际版" } []
    n62s {} []
    p62 { p62lte: "eSIM 版", p62g: "国际版" } []
    q63 { q63gl: "国际版" } []
    o65 { o65m: "eSIM 版", o65w: "国际版" } []
    p65 { p65gl: "国际版" } [p65gln: "国际版 GLN"]
    q65 { q65gl: "国际版" } []
}

pub(crate) fn registered() -> impl Iterator<Item = &'static Model> {
    MODELS.iter()
}

#[test]
fn board_identifiers_and_aliases_are_unique() {
    let mut identifiers = std::collections::BTreeSet::new();
    for m in MODELS {
        assert!(identifiers.insert(m.board));
        assert!(std::ptr::eq(Model::find(m.board).unwrap(), m));
        assert_eq!(m.variants().next().unwrap().board, m.variant().primary);
        if let Some(alias) = m.alias() {
            assert!(identifiers.insert(alias));
            assert_eq!(Model::resolve(alias).unwrap().board, m.board);
        }
    }
}

impl Model {
    /// Standard boards by default. Details include every registered variant.
    pub fn presets(details: bool) -> impl Iterator<Item = &'static Model> {
        MODELS
            .iter()
            .filter(move |m| details || m.variant().primary == m.board)
    }

    pub fn variants(&self) -> impl Iterator<Item = &'static Model> {
        let primary = self.variant().primary;
        MODELS
            .iter()
            .filter(move |m| m.variant().primary == primary)
    }

    /// Shared AstroBox resource IDs explicitly select a standard board.
    /// An unmapped board has no alias, even if its siblings do.
    pub fn alias(&self) -> Option<&'static str> {
        let board = match self.astrobox_id {
            "" => return None,
            "xmb9" => "n66",
            "xmb9p" => "n67",
            "xmws3" => "n62",
            "xmws4" => "o62",
            "xmws5" => "p62",
            "xmrw6" => "p65",
            _ => self.board,
        };
        (board == self.board).then_some(self.astrobox_id)
    }

    /// Resolve a user-supplied board or AstroBox resource ID. Persist only the board.
    pub fn resolve(id: &str) -> Result<&'static Self> {
        MODELS
            .iter()
            .find(|m| m.board == id || m.alias() == Some(id))
            .with_context(|| format!("未知板型或 AstroBox 资源 ID「{id}」"))
    }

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

    /// Local-only boards accept original full OTA files, never downloads.
    pub fn requires_local_firmware(&self) -> bool {
        self.versions.iter().any(|fw| fw.local_only)
    }

    /// Factory board id for a specific release; most boards keep one id.
    pub(crate) fn board_id_for(&self, version: &str) -> Option<u8> {
        match self.board {
            "r66nfc" if version == "5.100.002" => Some(3),
            "r66tc" if version == "5.100.002" => Some(4),
            _ => self.board_id,
        }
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
