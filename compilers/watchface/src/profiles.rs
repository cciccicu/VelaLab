//! An authoring profile describes the bytes the compiler can emit. Only the
//! catalogue identifies the actual resource target. Several share a profile.
use crate::catalog::{self as devices, Platform, Target};
use crate::lvgl::Format as LuaFormat;
use anyhow::{Context, Result, ensure};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Encoding {
    Bgra,
    BgraRle,
    Rgb565a8Raw,
    Rgb565a8Rle,
    I8Rle,
    I8Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageMode {
    DeviceDefault,
    TrueColorRle,
    TrueColorRaw,
    IndexedRle,
    IndexedRaw,
    Adaptive,
}

impl ImageMode {
    pub fn parse(key: &str) -> Result<Self> {
        EXTENSIONS
            .iter()
            .copied()
            .find(|f| f.name() == key)
            .with_context(|| {
                let choices = EXTENSIONS.iter().map(|m| m.name()).collect::<Vec<_>>();
                format!("未知图片编码 {key:?}，请使用 {}", choices.join("、"))
            })
    }

    fn name(self) -> &'static str {
        match self {
            Self::DeviceDefault => "standard",
            Self::TrueColorRle => "truecolor-rle",
            Self::TrueColorRaw => "truecolor-raw",
            Self::IndexedRle => "i8-rle",
            Self::IndexedRaw => "i8-raw",
            Self::Adaptive => "auto",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenShape {
    Pill,
    RoundedRect,
    Round,
}

/// Shape of an indexed style directory, independently of its bitmap codec.
/// Short directories select styles by preview and reserve slot 1 for AOD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IndexedLayout {
    Short,
    Named,
}

impl IndexedLayout {
    /// In a named directory each normal page needs its own AOD entry.
    pub(crate) fn attach_shared_aod(self, style: usize) -> bool {
        self == Self::Named || style == 0
    }
}

#[derive(Debug, Serialize)]
pub struct Profile {
    pub indexed_layout: IndexedLayout,
    pub device_type: u32,
    pub canvas: (u16, u16),
    pub shape: ScreenShape,
    /// A two-state atlas driven by the charging status.
    pub charging_visibility: bool,
    pub preview_sizes: &'static [(u16, u16)],
    pub default_encoding: Encoding,
    /// Native curved labels. Flat system text is available separately.
    pub system_arc_text: bool,
    /// LVGL CF_TRUE_COLOR_ALPHA in Lua resources. Independent of .face textures.
    pub lua_native_alpha: Option<LuaFormat>,
    #[serde(skip)]
    targets: &'static [&'static str],
}

impl Profile {
    /// The S3 preflight counts slot entries in eight-byte steps even
    /// though the subsequent decoder walks the variable-sized entries.
    pub(crate) fn fixed_slot_stride(&self) -> bool {
        self.targets == ["xmws3"]
    }

    /// M67 stores one palette for the file. Its tinted I8 blocks have
    /// no per-color resource IDs or per-page palette index lists.
    pub(crate) fn global_recolor(&self) -> bool {
        self.device_type == 11
    }

    /// The Pro band editors share a coordinate system for native AOD
    /// layers. Always rebind controls and encode images for the main project.
    pub(crate) fn shares_native_aod(&self, other: u32) -> bool {
        const PRO_BANDS: &[u32] = &[11, 367, 567];
        PRO_BANDS.contains(&self.device_type) && PRO_BANDS.contains(&other)
    }

    pub(crate) fn supports_visibility(&self, status: [u8; 2]) -> bool {
        match u16::from_be_bytes(status) {
            0x1041 => self.charging_visibility,
            0x0813 | 0x1013 | 0x1813 | 0x1841 | 0x2041 | 0x3041 => true,
            _ => false,
        }
    }
    pub fn native_alpha(&self) -> Result<LuaFormat> {
        self.lua_native_alpha.with_context(|| {
            format!(
                "DeviceType={} 的 Lua 原生色深未确认，请用 PNG 或 I8",
                self.device_type
            )
        })
    }

    pub(crate) fn encoding(&self, format: ImageMode) -> Encoding {
        match format {
            ImageMode::IndexedRle => Encoding::I8Rle,
            ImageMode::IndexedRaw => Encoding::I8Raw,
            ImageMode::TrueColorRle => self.default_encoding.native(true),
            ImageMode::TrueColorRaw => self.default_encoding.native(false),
            ImageMode::DeviceDefault | ImageMode::Adaptive => self.default_encoding,
        }
    }
}

impl Encoding {
    // The native .face renderer and Lua LVGL do not share a pixel format.
    // In particular, 16-bit Lua rendering on the 10/11 still needs BGRA
    // in native watchface image blocks.
    pub(crate) fn native(self, compress: bool) -> Self {
        use Encoding::*;
        match (self, compress) {
            (Rgb565a8Rle | Rgb565a8Raw, true) => Rgb565a8Rle,
            (Rgb565a8Rle | Rgb565a8Raw, false) => Rgb565a8Raw,
            (_, true) => BgraRle,
            (_, false) => Bgra,
        }
    }
}

const EXTENSIONS: &[ImageMode] = &[
    ImageMode::TrueColorRle,
    ImageMode::TrueColorRaw,
    ImageMode::IndexedRle,
    ImageMode::IndexedRaw,
    ImageMode::Adaptive,
];

const S5: Profile = Profile {
    device_type: 562,
    indexed_layout: IndexedLayout::Named,
    shape: ScreenShape::Round,
    charging_visibility: true,
    system_arc_text: true,
    lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
    targets: &["xmws5"],
    canvas: (480, 480),
    preview_sizes: &[(480, 480)],
    default_encoding: Encoding::BgraRle,
};

const REDMI6: Profile = Profile {
    device_type: 565,
    indexed_layout: IndexedLayout::Named,
    shape: ScreenShape::RoundedRect,
    charging_visibility: true,
    system_arc_text: true,
    lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
    targets: &["xmrw6"],
    canvas: (432, 514),
    preview_sizes: &[(432, 514)],
    default_encoding: Encoding::BgraRle,
};

// An editor number is not always a firmware identifier. A second layout
// requires an explicit --target and, if the artwork size changes, v:canvas.
// Never infer the layout from the preview or the presence of a Lua entry.
static DECLARED_LAYOUTS: &[Profile] = &[
    Profile {
        targets: &["xmws541"],
        canvas: (466, 466),
        ..S5
    },
    Profile {
        // Existing Watch 6 calendar projects use the Watch 5 editor.
        device_type: 465,
        ..REDMI6
    },
];

// Screen size is not the preview size. The 41 mm models use 466 px artwork,
// including the S5 41 mm. Never send a 480 px S5 project to it.
pub(crate) static PROFILES: &[Profile] = &[
    Profile {
        device_type: 11,
        indexed_layout: IndexedLayout::Short,
        shape: ScreenShape::RoundedRect,
        charging_visibility: true,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmb8p"],
        canvas: (336, 480),
        preview_sizes: &[(230, 328), (336, 480)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 362,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::Round,
        charging_visibility: true,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmws3"],
        canvas: (466, 466),
        preview_sizes: &[(326, 326), (464, 464), (466, 466)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 365,
        indexed_layout: IndexedLayout::Short,
        shape: ScreenShape::RoundedRect,
        charging_visibility: true,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmrw4"],
        canvas: (390, 450),
        preview_sizes: &[(234, 270), (390, 450)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 366,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::Pill,
        charging_visibility: true,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha16),
        targets: &["xmb9"],
        canvas: (192, 490),
        preview_sizes: &[(122, 310), (192, 490)],
        default_encoding: Encoding::Rgb565a8Rle,
    },
    Profile {
        device_type: 367,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::RoundedRect,
        charging_visibility: true,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmb9p"],
        canvas: (336, 480),
        preview_sizes: &[(230, 328), (336, 480)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 462,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::Round,
        charging_visibility: true,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmws4", "xmws4xring", "xmws441", "xmws541"],
        canvas: (466, 466),
        preview_sizes: &[(326, 326), (464, 464), (466, 466)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 465,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::RoundedRect,
        charging_visibility: true,
        system_arc_text: true,
        lua_native_alpha: None,
        targets: &["xmrw5", "xmrw5xring"],
        canvas: (432, 514),
        preview_sizes: &[(432, 514)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 466,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::Pill,
        charging_visibility: true,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha16),
        targets: &["xmb10", "xmb10nfc", "xmb11", "xmb11nfc"],
        canvas: (212, 520),
        preview_sizes: &[(212, 520), (134, 328)],
        default_encoding: Encoding::Bgra,
    },
    S5,
    REDMI6,
    Profile {
        device_type: 567,
        indexed_layout: IndexedLayout::Named,
        shape: ScreenShape::RoundedRect,
        charging_visibility: true,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmb10p"],
        canvas: (336, 480),
        preview_sizes: &[(336, 480), (230, 328)],
        default_encoding: Encoding::Bgra,
    },
];

pub fn profile(device_type: u32) -> Result<&'static Profile> {
    PROFILES
        .iter()
        .find(|p| p.device_type == device_type)
        .with_context(|| {
            format!("尚不支持 DeviceType={device_type}，请用 targets 查看当前小米资源目标")
        })
}

/// Short names translated by the native watchface click handler. A
/// package can be a system app and need not be installed as an RPK.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct AppRoute {
    pub name: &'static str,
    pub package: &'static str,
}

const WECHAT: AppRoute = AppRoute {
    name: "wechat",
    package: "com.tencent.wechatrtos",
};
const CAR: AppRoute = AppRoute {
    name: "micar",
    package: "com.mi.car.mobile",
};
// This table includes all named routes known across the current targets.
const S5_41_ROUTES: &[AppRoute] = &[
    WECHAT,
    AppRoute {
        name: CAR.name,
        package: "com.xiaomi.miwear.car",
    },
    AppRoute {
        name: "appsMarket",
        package: "com.xiaomi.market",
    },
    AppRoute {
        name: "watchfaceMarket",
        package: "com.xiaomi.miwear.market.wf",
    },
];

// All renderers with this route resolve "wechat" to the same package.
// On S4 41mm a full package name is discarded before navigation.
pub(crate) fn app_name(value: &str) -> Result<&str> {
    if value == WECHAT.package {
        return Ok(WECHAT.name);
    }
    ensure!(
        S5_41_ROUTES.iter().any(|route| value == route.name)
            || (value.len() <= 255
                && value.contains('.')
                && value.split('.').all(|part| !part.is_empty()
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))),
        "快应用目标应为安装包名或固件路由名，例如 app:org.vela.keytrial"
    );
    Ok(value)
}

/// Compile-time capabilities, independent of which boards can be emulated.
#[derive(Debug, Serialize)]
pub struct TargetCapabilities {
    pub id: &'static str,
    pub name: &'static str,
    pub platform: &'static str,
    pub model_numbers: &'static [&'static str],
    #[serde(flatten)]
    pub profile: &'static Profile,
    /// Other input layouts requiring an explicit v:canvas declaration.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub declared_layouts: Vec<&'static Profile>,
    pub extensions: Vec<&'static str>,
    /// Single-style palette applied to generated monochrome images.
    pub global_recolor: bool,
    pub conditional_groups: bool,
    /// Native table-8 parse limits. Count the otherwise arm, too.
    pub max_branches: usize,
    pub max_choices: usize,
    pub max_positions: usize,
    /// Current weather and native conditional groups can share a page.
    pub conditional_weather: bool,
    /// The first normal page can contain native switches with the editor enabled.
    pub conditional_editing: bool,
    /// Distinct day/night weather icon index (0..39, unknown = 38/39).
    pub weather_icon: bool,
    /// Signed roll and pitch readings from the watchface attitude service.
    pub wrist_attitude: bool,
    /// Training state, seven-day load level and remaining recovery hours.
    pub training_metrics: bool,
    /// Today's UVA and UVB levels, independent of the weather UV index.
    pub uv_exposure: bool,
    /// Native 12-hour sunrise and sunset fields.
    pub solar_hours_12: bool,
    /// Tap a slot on the normal screen to change the second clock's city.
    pub timezone_picker: bool,
    /// Each normal style can have its own always-on page.
    pub per_theme_aod: bool,
    /// Named option slots on a normal page and its paired always-on page.
    pub linked_options: bool,
    /// Native v9.3 sprites can cycle through atlases on tap.
    pub animation_clips: bool,
    /// Can forward arbitrary installed quick-app package names.
    pub quick_app_shortcuts: bool,
    /// Named exceptions, even on devices without generic package lookup.
    pub quick_app_routes: &'static [AppRoute],
    /// Native Lua widget in a panel or as the entire watchface.
    pub lua_entry: bool,
    /// Opens a separate Lua page packaged with this watchface.
    pub lua_shortcuts: bool,
    /// Can jump directly to the ready page for a specific sport.
    pub workout_shortcuts: bool,
    /// Signed text rotation applies only to straight system labels.
    pub rotated_system_text: bool,
    pub system_text_weights: bool,
    /// Native fixed-advance digit face, distinct from a full Unicode font.
    pub system_digits: bool,
    /// Explicit wrapping and inter-line spacing on firmware labels.
    pub system_text_wrap: bool,
    /// Scrolling, ellipsis and clipping in a fixed-width box.
    pub system_text_overflow: bool,
    /// Native Rive v7 entry points in the app table.
    pub rive: bool,
    /// Verified or evidenced codecs for Lua v9 image resources.
    pub lvgl9: &'static [crate::lvgl::Compression],
}

// This table describes the firmware renderer, separately from the
// authoring profile. For example three renderers accept 462 projects.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Weights {
    pub normal: u8,
    pub medium: u8,
    pub bold: u8,
}

use crate::lvgl::Compression;
const RLE: &[Compression] = &[Compression::None, Compression::Rle];
const LZ4: &[Compression] = &[Compression::None, Compression::Rle, Compression::Lz4];

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum LongText {
    #[default]
    Unconfirmed,
    WrapOnly,
    All,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LuaSupport {
    #[default]
    None,
    Entry,
    EntryAndShortcut,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ConditionalGroups {
    #[default]
    None,
    // Rebuilding any slot also refreshes the entire page. The S3 and
    // Watch 5 eSIM cache paths shift current weather twice by 8 bits.
    ExceptCurrentWeather,
    Full,
}

#[derive(Clone, Copy, Default)]
struct Renderer {
    conditional: ConditionalGroups,
    conditional_editing: bool,
    slot_capacity: usize,
    weather_icon: bool,
    wrist_attitude: bool,
    training_metrics: bool,
    uv_exposure: bool,
    solar_hours_12: bool,
    timezone_picker: bool,
    linked_options: bool,
    animation_clips: bool,
    quick_app: bool,
    routes: &'static [AppRoute],
    lua: LuaSupport,
    // None opens the list only. A direct route accepts the common
    // firmware IDs plus these additional sports, independent of canvas.
    workouts: Option<&'static [u32]>,
    rotation: bool,
    long_text: LongText,
    rive: bool,
    weights: Option<Weights>,
    system_digits: bool,
    lvgl9: &'static [Compression],
}

impl Renderer {
    fn opens(self, name: &str) -> bool {
        (self.quick_app && name.contains('.')) || self.routes.iter().any(|r| r.name == name)
    }

    fn offers(self, sport: &crate::Workout) -> bool {
        self.workouts
            .is_some_and(|extra| sport.common || extra.contains(&sport.id))
    }
}

fn renderer(id: &str) -> Result<Renderer> {
    // Four weight bits straddle the font and spacing bytes. In stock
    // renderers, slot 7 is regular and 5 is medium. Compact fonts need
    // slot 1 for bold text as slot 8 renders regular there.
    let book = Some(Weights {
        normal: 7,
        medium: 5,
        bold: 8,
    });
    let compact = Some(Weights {
        normal: 7,
        medium: 5,
        bold: 1,
    });
    let early = Renderer {
        slot_capacity: u8::MAX as usize,
        lua: LuaSupport::Entry,
        ..Renderer::default()
    };
    let classic = Renderer {
        timezone_picker: true,
        slot_capacity: 32,
        conditional: ConditionalGroups::Full,
        conditional_editing: true,
        workouts: Some(&[10, 17, 112]),
        lvgl9: RLE,
        ..early
    };
    let current = Renderer {
        animation_clips: true,
        system_digits: true,
        quick_app: true,
        routes: &[WECHAT],
        ..classic
    };
    Ok(match id {
        "xmb8p" | "xmrw4" => early,
        "xmws3" => Renderer {
            conditional: ConditionalGroups::ExceptCurrentWeather,
            // generate_default_slot_config rejects mode 7 only while
            // creating the first editable page's default configuration.
            conditional_editing: false,
            weights: book,
            long_text: LongText::WrapOnly,
            ..classic
        },
        "xmws4" | "xmws4xring" => Renderer {
            animation_clips: id == "xmws4xring",
            weights: book,
            long_text: LongText::All,
            ..classic
        },
        // Both boards omit Lua entirely. Only o65m reliably updates
        // conditional slots immediately after an installation.
        "xmrw5" | "xmrw5xring" => Renderer {
            slot_capacity: 32,
            conditional_editing: id == "xmrw5xring",
            conditional: if id == "xmrw5xring" {
                ConditionalGroups::ExceptCurrentWeather
            } else {
                ConditionalGroups::None
            },
            workouts: Some(&[10, 17, 112]),
            weights: compact,
            long_text: LongText::All,
            ..Renderer::default()
        },
        "xmws441" => Renderer {
            quick_app: false,
            weights: book,
            long_text: LongText::All,
            ..current
        },
        "xmws5" | "xmws541" => Renderer {
            routes: if id == "xmws5" {
                &[WECHAT, CAR]
            } else {
                S5_41_ROUTES
            },
            workouts: Some(if id == "xmws5" {
                &[10, 17, 112, 208, 813]
            } else {
                &[10, 17, 208, 812]
            }),
            slot_capacity: 128,
            weather_icon: true,
            wrist_attitude: true,
            training_metrics: true,
            uv_exposure: id == "xmws541",
            solar_hours_12: id == "xmws5",
            linked_options: true,
            rive: true,
            lvgl9: LZ4,
            rotation: true,
            long_text: LongText::All,
            weights: book,
            ..current
        },
        "xmb9" => Renderer {
            timezone_picker: true,
            weights: book,
            long_text: LongText::All,
            ..early
        },
        "xmb9p" => Renderer {
            weights: compact,
            long_text: LongText::All,
            ..early
        },
        "xmb10" | "xmb10nfc" => Renderer {
            workouts: Some(&[112, 812]),
            // Route 0x38 opens an app-table script on both o66 builds.
            lua: LuaSupport::EntryAndShortcut,
            quick_app: false,
            routes: &[],
            weights: book,
            long_text: LongText::All,
            ..current
        },
        "xmrw6" => Renderer {
            timezone_picker: false,
            workouts: Some(&[10, 17, 112, 812]),
            slot_capacity: 128,
            linked_options: true,
            weights: compact,
            long_text: LongText::All,
            ..current
        },
        "xmb10p" | "xmb11" | "xmb11nfc" => Renderer {
            routes: &[WECHAT, CAR],
            workouts: Some(if id == "xmb10p" {
                &[10, 17, 112, 208, 812]
            } else {
                &[112, 812]
            }),
            slot_capacity: 128,
            weather_icon: id != "xmb10p",
            training_metrics: id != "xmb10p",
            linked_options: true,
            rotation: true,
            weights: book,
            long_text: if id == "xmb10p" {
                LongText::WrapOnly
            } else {
                LongText::All
            },
            ..current
        },
        _ => anyhow::bail!("表盘目标 {id} 缺少渲染配置"),
    })
}

// Bits 24..27 hold the position count. The high nibble is reserved.
pub(crate) const MAX_POSITIONS: usize = 15;

#[derive(Clone, Copy)]
pub(crate) struct Selection {
    pub profile: &'static Profile,
    target: Option<&'static str>,
}

/// Product tags narrow the candidate set but do not select a target.
pub(crate) fn product_targets(code: &str) -> Result<&'static [&'static str]> {
    Ok(match code.to_ascii_lowercase().as_str() {
        "n62" | "n62lte" | "n62w" | "n62car" | "n62cg" => &["xmws3"],
        "n62s" | "o62" | "o62lte" | "o62gl" => &["xmws4"],
        "o62m" => &["xmws4xring"],
        "o63" => &["xmws441"],
        "p62" | "p62lte" => &["xmws5"],
        "q63" => &["xmws541"],
        "n65" | "n65gl" => &["xmrw4"],
        "o65" => &["xmrw5"],
        "o65m" => &["xmrw5xring"],
        "p65" | "p65gl" => &["xmrw6"],
        "m67" | "m67gl" | "m67ys" => &["xmb8p"],
        "n66" | "n66cn" | "n66nfc" => &["xmb9"],
        "n67" | "n67cn" | "n67gl" => &["xmb9p"],
        "o66" | "xiaomi_band_10" => &["xmb10", "xmb10nfc"],
        "o66cn" => &["xmb10"],
        "o66nfc" => &["xmb10nfc"],
        "p67" | "p67cn" => &["xmb10p"],
        "q66" => &["xmb11", "xmb11nfc"],
        "q66cn" => &["xmb11"],
        "q66nfc" => &["xmb11nfc"],
        _ => anyhow::bail!("deviceType={code:?} 尚无对应目标"),
    })
}

// A target query and the final check must apply the same rule even
// when a legacy input declares an unnamed, numeric source.
struct SourceRule {
    label: &'static str,
    supported: fn(Renderer) -> bool,
}

fn source_rule(code: [u8; 2]) -> Option<SourceRule> {
    Some(match code {
        crate::sources::WORLD_CITY => SourceRule {
            label: "表盘时区选择器和 world_city，请按 timezone_picker 选择内容",
            supported: |r| r.timezone_picker,
        },
        crate::sources::WEATHER_ICON => SourceRule {
            label: "昼夜天气图标 weather_icon，请用 weather 或按能力选择素材",
            supported: |r| r.weather_icon,
        },
        [0x28 | 0x30 | 0x38, 0x52] => SourceRule {
            label: "训练状态、训练负荷等级与恢复小时数，请按 training_metrics 选择内容",
            supported: |r| r.training_metrics,
        },
        [0x60 | 0x68, 0x42] => SourceRule {
            label: "手腕姿态 wrist_roll、wrist_pitch，请按 wrist_attitude 选择内容",
            supported: |r| r.wrist_attitude,
        },
        [0x08 | 0x10, 0x2e] => SourceRule {
            label: "当日 UVA、UVB 等级，请按 uv_exposure 选择内容",
            supported: |r| r.uv_exposure,
        },
        [0x10 | 0x20, 0x34] => SourceRule {
            label: "12 小时制日出日落，请按 solar_hours_12 选择内容",
            supported: |r| r.solar_hours_12,
        },
        _ => return None,
    })
}

impl Selection {
    pub fn slot_capacity(self) -> Result<usize> {
        if let Some(id) = self.target {
            return Ok(renderer(id)?.slot_capacity);
        }
        self.profile
            .targets
            .iter()
            .try_fold(usize::MAX, |limit, id| {
                Ok(limit.min(renderer(id)?.slot_capacity))
            })
    }

    pub fn target_id(self) -> Result<&'static str> {
        self.target.context("请用 --target 明确指定资源目标")
    }
    pub fn check_product(self, code: &str) -> Result<()> {
        let target = self.target_id()?;
        let variants = product_targets(code)?;
        ensure!(
            variants.contains(&target),
            "deviceType={code:?} 与目标 {target} 不符，请核对 {}",
            variants.join(" 或 ")
        );
        Ok(())
    }

    fn require(self, label: &str, supported: impl Fn(Renderer) -> bool) -> Result<()> {
        if let Some(id) = self.target {
            ensure!(
                supported(renderer(id)?),
                "目标 {id} 不支持或无法确认{label}"
            );
            return Ok(());
        }
        let mut eligible = Vec::new();
        for &id in self.profile.targets {
            if supported(renderer(id)?) {
                eligible.push(id);
            }
        }
        if eligible.is_empty() {
            for &id in DECLARED_LAYOUTS
                .iter()
                .filter(|p| {
                    p.device_type == self.profile.device_type && p.canvas == self.profile.canvas
                })
                .flat_map(|p| p.targets)
            {
                if supported(renderer(id)?) {
                    anyhow::bail!(
                        "DeviceType={} 默认机型不支持{label}。若工程面向 {id}，请明确 --target {id}",
                        self.profile.device_type
                    );
                }
            }
        }
        ensure!(
            !eligible.is_empty(),
            "DeviceType={} 暂不支持{label}",
            self.profile.device_type
        );
        ensure!(
            eligible.len() == self.profile.targets.len(),
            "DeviceType={} 各机型对{label}的支持不同，请明确 --target {}",
            self.profile.device_type,
            eligible.join(" 或 ")
        );
        Ok(())
    }

    pub fn check_v9(self, compression: Compression) -> Result<()> {
        let feature = match compression {
            Compression::None => " LVGL v9 图片",
            Compression::Rle => " LVGL v9 RLE 图片",
            Compression::Lz4 => " LVGL v9 LZ4 图片",
        };
        self.require(feature, |r| r.lvgl9.contains(&compression))
    }

    pub fn check_app(self, name: &str) -> Result<()> {
        self.require(
            &format!("从表盘打开快应用 {name:?}，请按 (app: {name}) 选择入口"),
            |r| r.opens(name),
        )
    }

    pub fn check_source(self, code: [u8; 2]) -> Result<()> {
        if let Some(rule) = source_rule(code) {
            self.require(rule.label, rule.supported)?;
        }
        Ok(())
    }

    pub fn check(self, feature: Feature) -> Result<()> {
        use Feature::*;
        match feature {
            AnimationClips => self.require("分段动画与暂停帧（animation_clips），请改用普通 animation", |r| r.animation_clips),
            LinkedOptions => self.require("主屏和息屏组件联动", |r| r.linked_options),
            Conditions => self.require("实时条件分组", |r| {
                r.conditional != ConditionalGroups::None
            }),
            ConditionalEditing => self.require(
                "可编辑表盘首张主屏的原生条件组（conditional_editing），可把条件放到其他样式或使用单源图层",
                |r| r.conditional_editing,
            ),
            ConditionalWeather => self.require(
                "当前天气与实时条件组同页（conditional_weather），请按能力选择图层或分开显示",
                |r| r.conditional == ConditionalGroups::Full,
            ),
            LuaEntry => self.require("表盘 Lua 脚本，请使用原生控件", |r| {
                r.lua != LuaSupport::None
            }),
            LuaShortcut => self.require("使用点击区域打开内置 Lua 页面", |r| {
                r.lua == LuaSupport::EntryAndShortcut
            }),
            Workout(id) => {
                let sport = crate::workouts::lookup(id)?;
                self.require(
                    &format!(
                        "跳转到运动项目 {}（{id}），请使用 workout 打开运动列表",
                        sport.name
                    ),
                    |r| r.offers(sport),
                )
            }
            SystemDigits => self.require(
                "system-digits 数字字体，请改用 system 或本地字形",
                |r| r.system_digits,
            ),
            RotatedText => self.require("系统文字旋转", |r| r.rotation),
            Wrap => self.require("系统文字自动折行", |r| {
                r.long_text != LongText::Unconfirmed
            }),
            Overflow => self.require(
                "系统文字的滚动、省略号或硬裁剪，请使用 wrap 或缩短内容",
                |r| r.long_text == LongText::All,
            ),
            Rive => self.require(" Rive 矢量动画", |r| r.rive),
        }
    }

    pub fn weights(self) -> Result<Weights> {
        self.require("系统字重，请去掉字重属性使用默认值", |r| {
            r.weights.is_some()
        })?;
        if let Some(id) = self.target {
            return renderer(id)?.weights.context("未指定系统字重编码");
        }
        let weights = renderer(self.profile.targets[0])?.weights;
        for id in &self.profile.targets[1..] {
            ensure!(
                renderer(id)?.weights == weights,
                "DeviceType={} 各机型字重不同，请明确 --target",
                self.profile.device_type
            );
        }
        weights.context("未指定系统字重编码")
    }
}

pub(crate) enum Feature {
    LinkedOptions,
    AnimationClips,
    Conditions,
    ConditionalWeather,
    ConditionalEditing,
    LuaEntry,
    LuaShortcut,
    Workout(u32),
    RotatedText,
    SystemDigits,
    Wrap,
    Overflow,
    Rive,
}

pub fn target_capabilities(target: &Target) -> Result<TargetCapabilities> {
    ensure!(
        devices::by_id(target.id) == Some(target),
        "设备目录中没有匹配的资源目标 {}",
        target.id
    );
    let profile = PROFILES
        .iter()
        .find(|p| p.targets.contains(&target.id))
        .with_context(|| format!("{} 尚无可确认的编译配置", target.id))?;
    let r = renderer(target.id)?;
    Ok(TargetCapabilities {
        id: target.id,
        global_recolor: profile.global_recolor(),
        conditional_groups: r.conditional != ConditionalGroups::None,
        max_branches: if r.conditional == ConditionalGroups::None {
            0
        } else {
            r.slot_capacity
        },
        max_choices: r.slot_capacity,
        max_positions: MAX_POSITIONS,
        conditional_weather: r.conditional == ConditionalGroups::Full,
        conditional_editing: r.conditional_editing,
        weather_icon: r.weather_icon,
        wrist_attitude: r.wrist_attitude,
        training_metrics: r.training_metrics,
        uv_exposure: r.uv_exposure,
        solar_hours_12: r.solar_hours_12,
        timezone_picker: r.timezone_picker,
        per_theme_aod: profile.indexed_layout == IndexedLayout::Named,
        linked_options: r.linked_options,
        animation_clips: r.animation_clips,
        quick_app_shortcuts: r.quick_app,
        quick_app_routes: r.routes,
        lua_entry: r.lua != LuaSupport::None,
        lua_shortcuts: r.lua == LuaSupport::EntryAndShortcut,
        workout_shortcuts: r.workouts.is_some(),
        rotated_system_text: r.rotation,
        system_text_weights: r.weights.is_some(),
        system_digits: r.system_digits,
        system_text_wrap: r.long_text != LongText::Unconfirmed,
        system_text_overflow: r.long_text == LongText::All,
        rive: r.rive,
        lvgl9: r.lvgl9,
        name: target.name,
        model_numbers: target.model_numbers,
        platform: match target.platform {
            Platform::Bes => "bes",
            Platform::Xring => "xring",
        },
        profile,
        declared_layouts: DECLARED_LAYOUTS
            .iter()
            .filter(|p| p.targets.contains(&target.id))
            .collect(),
        extensions: EXTENSIONS.iter().map(|f| f.name()).collect(),
    })
}

pub fn targets() -> Result<Vec<TargetCapabilities>> {
    devices::TARGETS.iter().map(target_capabilities).collect()
}

/// Validate a conventional project without an explicit canvas.
pub fn validate_target(device_type: u32, target: &Target) -> Result<()> {
    project_profile(device_type, None, Some(target)).map(|_| ())
}

impl TargetCapabilities {
    /// Tests the firmware route, not whether the package is installed.
    pub fn opens_app(&self, value: &str) -> Result<bool> {
        Ok(renderer(self.id)?.opens(app_name(value)?))
    }

    /// Workouts registered by this firmware with a direct watchface route.
    pub fn workouts(&self) -> Result<Vec<&'static crate::Workout>> {
        let r = renderer(self.id)?;
        Ok(crate::WORKOUTS.iter().filter(|w| r.offers(w)).collect())
    }

    pub(crate) fn offers_workout(&self, value: &str) -> Result<bool> {
        let sport = crate::workouts::lookup(crate::workouts::parse(value)?)?;
        Ok(renderer(self.id)?.offers(sport))
    }

    /// Named sources accepted by the compiler. Values can still be
    /// unavailable on the selected device at runtime.
    pub fn sources(&self) -> Result<Vec<&'static crate::DataSource>> {
        let r = renderer(self.id)?;
        let mut fields = Vec::new();
        for field in crate::DATA_SOURCES {
            let code = u16::from_str_radix(field.code, 16)?.to_be_bytes();
            if source_rule(code).is_none_or(|rule| (rule.supported)(r)) {
                fields.push(field);
            }
        }
        Ok(fields)
    }

    pub(crate) fn selection(&self) -> Selection {
        Selection {
            profile: self.profile,
            target: Some(self.id),
        }
    }
}

pub(crate) fn select(
    device_type: u32,
    canvas: Option<(u16, u16)>,
    target: Option<&Target>,
) -> Result<Selection> {
    Ok(Selection {
        profile: project_profile(device_type, canvas, target)?,
        target: target.map(|t| t.id),
    })
}

fn project_profile(
    device_type: u32,
    canvas: Option<(u16, u16)>,
    target: Option<&Target>,
) -> Result<&'static Profile> {
    let source = profile(device_type)?;
    let Some(t) = target else {
        ensure!(
            canvas.is_none_or(|size| size == source.canvas),
            "DeviceType={device_type} 默认画布为 {}x{}，其他 v:canvas 请核对尺寸并明确指定 --target",
            source.canvas.0,
            source.canvas.1
        );
        return Ok(source);
    };
    target_layout(source, canvas, &target_capabilities(t)?)
}

pub(crate) fn target_layout(
    source: &'static Profile,
    canvas: Option<(u16, u16)>,
    caps: &TargetCapabilities,
) -> Result<&'static Profile> {
    let device_type = source.device_type;
    if let Some(layout) = caps
        .declared_layouts
        .iter()
        .find(|p| p.device_type == device_type)
    {
        ensure!(
            canvas.unwrap_or(source.canvas) == layout.canvas,
            "目标 {} 需要 {}×{} 的布局。DeviceType={device_type} 默认为 {}×{}，只有已按小屏排版的工程才能显式声明 v:canvas=\"{}x{}\"。不会自动缩放",
            caps.id,
            layout.canvas.0,
            layout.canvas.1,
            source.canvas.0,
            source.canvas.1,
            layout.canvas.0,
            layout.canvas.1
        );
        return Ok(layout);
    }
    let expected = caps.profile;
    ensure!(
        device_type == expected.device_type && canvas.is_none_or(|size| size == expected.canvas),
        "目标 {} ({}) 需要 DeviceType={}、画布 {}×{}，工程为 DeviceType={device_type}、画布 {}×{}",
        caps.id,
        caps.name,
        expected.device_type,
        expected.canvas.0,
        expected.canvas.1,
        canvas.unwrap_or(source.canvas).0,
        canvas.unwrap_or(source.canvas).1
    );
    Ok(expected)
}

pub fn resolve_target(id: &str) -> Result<&'static Target> {
    devices::by_id(id).with_context(|| {
        format!("未知表盘资源目标 {id:?}，请填写 xmb10 等资源 ID，DeviceType 由工程指定")
    })
}
