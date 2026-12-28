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
pub(crate) enum Format {
    Standard,
    TrueColorRle,
    TrueColorRaw,
    IndexedRle,
    IndexedRaw,
    Adaptive,
}

impl Format {
    pub fn extended(self) -> bool {
        matches!(self, Self::IndexedRle | Self::IndexedRaw | Self::Adaptive)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::TrueColorRle => "truecolor-rle",
            Self::TrueColorRaw => "truecolor-raw",
            Self::IndexedRle => "i8-rle",
            Self::IndexedRaw => "i8-raw",
            Self::Adaptive => "auto",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Profile {
    pub device_type: u32,
    pub canvas: (u16, u16),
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
    pub fn native_alpha(&self) -> Result<LuaFormat> {
        self.lua_native_alpha.with_context(|| {
            format!(
                "DeviceType={} 的 Lua 原生色深未确认，请用 PNG 或 I8",
                self.device_type
            )
        })
    }

    pub(crate) fn format(&self, name: Option<&str>) -> Result<Format> {
        let Some(key) = name.filter(|s| *s != "standard") else {
            return Ok(Format::Standard);
        };
        EXTENSIONS
            .iter()
            .copied()
            .find(|f| f.name() == key)
            .with_context(|| format!("DeviceType={} 不支持 v:format={key:?}", self.device_type))
    }
    pub(crate) fn encoding(&self, format: Format) -> Encoding {
        match format {
            Format::IndexedRle => Encoding::I8Rle,
            Format::IndexedRaw => Encoding::I8Raw,
            Format::TrueColorRle => self.default_encoding.native(true),
            Format::TrueColorRaw => self.default_encoding.native(false),
            Format::Standard | Format::Adaptive => self.default_encoding,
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

const EXTENSIONS: &[Format] = &[
    Format::TrueColorRle,
    Format::TrueColorRaw,
    Format::IndexedRle,
    Format::IndexedRaw,
    Format::Adaptive,
];

const S5: Profile = Profile {
    device_type: 562,
    system_arc_text: true,
    lua_native_alpha: None,
    targets: &["xmws5"],
    canvas: (480, 480),
    preview_sizes: &[(480, 480)],
    default_encoding: Encoding::BgraRle,
};

// Some authoring tools keep the S5 editor number and cover for the
// smaller model. These layouts need both an explicit target and a
// declared canvas. Never infer the artwork size from a preview.
static DECLARED_LAYOUTS: &[Profile] = &[Profile {
    targets: &["xmws541"],
    canvas: (466, 466),
    lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
    ..S5
}];

// Screen size is not the preview size. The 41 mm models use 466 px artwork,
// including the S5 41 mm. Never send a 480 px S5 project to it.
pub(crate) static PROFILES: &[Profile] = &[
    Profile {
        device_type: 362,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmws3"],
        canvas: (466, 466),
        preview_sizes: &[(326, 326), (464, 464), (466, 466)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 366,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha16),
        targets: &["xmb9"],
        canvas: (192, 490),
        preview_sizes: &[(122, 310), (192, 490)],
        default_encoding: Encoding::Rgb565a8Rle,
    },
    Profile {
        device_type: 367,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmb9p"],
        canvas: (336, 480),
        preview_sizes: &[(230, 328), (336, 480)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 462,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmws4", "xmws4xring", "xmws441", "xmws541"],
        canvas: (466, 466),
        preview_sizes: &[(326, 326), (464, 464), (466, 466)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 465,
        system_arc_text: false,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmrw5", "xmrw5xring"],
        canvas: (432, 514),
        preview_sizes: &[(432, 514)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 466,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha16),
        targets: &["xmb10", "xmb10nfc", "xmb11", "xmb11nfc"],
        canvas: (212, 520),
        preview_sizes: &[(212, 520), (134, 328)],
        default_encoding: Encoding::Bgra,
    },
    S5,
    Profile {
        device_type: 565,
        system_arc_text: true,
        lua_native_alpha: Some(LuaFormat::TrueColorAlpha32),
        targets: &["xmrw6"],
        canvas: (432, 514),
        preview_sizes: &[(432, 514)],
        default_encoding: Encoding::BgraRle,
    },
    Profile {
        device_type: 567,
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
    pub conditional_groups: bool,
    /// Can open an installed quick app by package name from a tap group.
    pub quick_app_shortcuts: bool,
    /// Opens a separate Lua page packaged with this watchface.
    pub lua_shortcuts: bool,
    /// Can jump directly to the ready page for a specific sport.
    pub workout_shortcuts: bool,
    /// Signed text rotation applies only to straight system labels.
    pub rotated_system_text: bool,
    pub system_text_weights: bool,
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
const RAW: &[Compression] = &[Compression::None];
const RLE: &[Compression] = &[Compression::None, Compression::Rle];
const LZ4: &[Compression] = &[Compression::None, Compression::Rle, Compression::Lz4];

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum LongText {
    #[default]
    Unconfirmed,
    WrapOnly,
    All,
}

#[derive(Clone, Copy, Default)]
struct Renderer {
    conditional: bool,
    quick_app: bool,
    lua: bool,
    workout: bool,
    rotation: bool,
    long_text: LongText,
    rive: bool,
    weights: Option<Weights>,
    lvgl9: &'static [Compression],
}

fn renderer(id: &str) -> Result<Renderer> {
    // Four weight bits straddle the font and spacing bytes. In stock
    // renderers, slot 7 is regular and 5 is medium. Two panels need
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
    let early = Renderer::default();
    let current = Renderer {
        conditional: true,
        workout: true,
        quick_app: true,
        lvgl9: RLE,
        ..early
    };
    let watch = Renderer {
        rive: true,
        lvgl9: LZ4,
        ..current
    };
    Ok(match id {
        "xmws3" | "xmws4xring" | "xmrw5xring" => Renderer {
            lvgl9: RLE,
            ..early
        },
        // Shipped n62s themes use sport-specific hit areas.
        "xmws4" => Renderer {
            workout: true,
            lvgl9: RLE,
            ..early
        },
        "xmrw5" => Renderer {
            lvgl9: RAW,
            ..early
        },
        "xmws441" => current,
        "xmws5" => watch,
        "xmws541" => Renderer {
            rotation: true,
            long_text: LongText::All,
            weights: book,
            ..watch
        },
        "xmb9" => Renderer {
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
            // Route 0x38 (a file ID, unlike a quick-app package) has
            // only been confirmed on the non-NFC Band 10.
            lua: id == "xmb10",
            quick_app: false,
            weights: book,
            long_text: LongText::All,
            ..current
        },
        "xmrw6" => Renderer {
            weights: compact,
            long_text: LongText::All,
            ..current
        },
        "xmb10p" | "xmb11" | "xmb11nfc" => Renderer {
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
        "o65" => &["xmrw5"],
        "o65m" => &["xmrw5xring"],
        "p65" | "p65gl" => &["xmrw6"],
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

impl Selection {
    pub fn check_product(self, code: &str) -> Result<()> {
        let target = self
            .target
            .context("manifest.xml 需要指定资源目标 --target")?;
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

    pub fn check(self, features: &Features) -> Result<Option<Weights>> {
        if features.conditions {
            self.require(" v:choose 条件分组", |r| r.conditional)?;
        }
        if features.quick_app {
            self.require("从表盘打开快应用", |r| r.quick_app)?;
        }
        if features.lua_shortcut {
            self.require(
                "使用点击区域打开内置 Lua 页面，请改用 Lua 入口和脚本内的按钮",
                |r| r.lua,
            )?;
        }
        if features.workout {
            self.require("跳转到指定运动，请使用 workout 打开运动列表", |r| r.workout)?;
        }
        if features.rotated_text {
            self.require("系统文字旋转", |r| r.rotation)?;
        }
        if features.wrap {
            self.require("系统文字自动折行", |r| {
                r.long_text != LongText::Unconfirmed
            })?;
        }
        if features.overflow {
            self.require(
                "系统文字的滚动、省略号或硬裁剪，请使用 wrap 或缩短内容",
                |r| r.long_text == LongText::All,
            )?;
        }
        if features.rive {
            self.require(" Rive 矢量动画", |r| r.rive)?;
        }
        if !features.named_weight {
            return Ok(None);
        }
        self.require("系统字重，请去掉字重属性使用默认值", |r| {
            r.weights.is_some()
        })?;
        if let Some(id) = self.target {
            return Ok(renderer(id)?.weights);
        }
        let weights = renderer(self.profile.targets[0])?.weights;
        for id in &self.profile.targets[1..] {
            ensure!(
                renderer(id)?.weights == weights,
                "DeviceType={} 各机型字重不同，请明确 --target",
                self.profile.device_type
            );
        }
        Ok(weights)
    }
}

#[derive(Default)]
pub(crate) struct Features {
    pub conditions: bool,
    pub quick_app: bool,
    pub lua_shortcut: bool,
    pub workout: bool,
    pub rive: bool,
    pub rotated_text: bool,
    pub named_weight: bool,
    pub wrap: bool,
    pub overflow: bool,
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
        conditional_groups: r.conditional,
        quick_app_shortcuts: r.quick_app,
        lua_shortcuts: r.lua,
        workout_shortcuts: r.workout,
        rotated_system_text: r.rotation,
        system_text_weights: r.weights.is_some(),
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

pub(crate) fn for_target(target: &Target) -> Result<Selection> {
    let profile = target_capabilities(target)?.profile;
    Ok(Selection {
        profile,
        target: Some(target.id),
    })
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
            canvas == Some(layout.canvas),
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
