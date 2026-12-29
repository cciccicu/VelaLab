//! Values shared by the watchface frontends and the native encoder.
//! Coordinates are local pixels. Angles are signed tenths of a degree.
mod condition;
pub(super) use condition::{Condition, Expression};
mod digits;
pub(super) use digits::{DigitRun, DigitSet, NumberOrigin};
mod groups;
mod images;
mod measure;
mod origin;
mod pointer;
mod slots;
pub(super) use pointer::Pointer;
mod progress;
pub(super) use images::{FrameMap, FrameStart, ImageRef, MissingFrame, Shade, Visibility};
mod selector;
mod subscriptions;
mod switch;
mod text;
mod turn;
use super::{
    files,
    picture::Picture,
    profiles::{self, Profile},
};
pub(super) use crate::geometry::Align;
use anyhow::{Context, Result, ensure};
pub(super) use groups::{
    Action, Arm, Branch, Choice, ChoiceOrder, Comparison, Cycle, Direction, Flow, GroupStyle,
    Operator, Panel, PanelRole, SlotMode, positions,
};
use indexmap::IndexSet;
pub(super) use progress::{ArcMarker, Geometry, LineMarker, Progress};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
pub(super) use text::{
    FieldFormat, Segment, SystemFont, SystemText, TextRun, Translations, Weight,
};
pub(super) use turn::Turn;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Rule {
    #[default]
    Always = 0,
    MatchUnit = 2,
    InRange = 4,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Binding {
    pub code: [u8; 2],
    pub rule: Rule,
    pub interval: u16,
}

impl From<[u8; 2]> for Binding {
    fn from(code: [u8; 2]) -> Self {
        Self {
            code,
            ..Self::default()
        }
    }
}

impl Binding {
    pub(super) fn is_temperature(code: [u8; 2]) -> bool {
        matches!(
            code,
            [0x20 | 0xd0, 0x31] | [0x18 | 0x20 | 0x68 | 0x70, 0x32 | 0x33]
        )
    }

    // Check the actual output kind. A prepainted pointer becomes a
    // selector, which cannot carry a minute hand's long tick.
    fn check_interval(&self, max: u16) -> Result<()> {
        ensure!(
            self.interval == 0 || (16..=max).contains(&self.interval),
            "刷新间隔应为 16..{max} 毫秒"
        );
        Ok(())
    }

    pub(super) fn new(code: [u8; 2], rule: Rule, interval: Option<u16>) -> Result<Self> {
        if matches!(rule, Rule::MatchUnit) {
            ensure!(
                Self::is_temperature(code),
                "按单位隐藏仅适用于摄氏或华氏的当前气温及日最高、最低气温"
            );
        }
        ensure!(
            interval != Some(0),
            "刷新间隔不能为零，使用默认值请省略此项"
        );
        Ok(Self {
            code,
            rule,
            interval: interval.unwrap_or(0),
        })
    }
}

pub(super) struct Theme {
    pub name: String,
    pub aod: bool,
    pub colors: Vec<u32>,
}

pub(super) struct Project {
    pub profile: &'static Profile,
    pub format: Format,
    pub inputs: super::assets::Inputs,
    pub editable: Option<bool>,
    pub version: u32,
    pub colors: Vec<u32>,
    pub title: String,
    pub localized_title: Option<Translations>,
    pub pages: Vec<Page>,
}

pub(super) use profiles::ImageMode;

/// The directory controls record widths and page ownership. It does not
/// constrain the bitmap codec. Only the FPRJ frontend couples these choices.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Standard(ImageMode),
    Indexed(ImageMode),
}

impl Format {
    pub fn extended(self) -> bool {
        matches!(self, Self::Indexed(_))
    }

    pub fn images(self) -> ImageMode {
        match self {
            Self::Standard(mode) | Self::Indexed(mode) => mode,
        }
    }
}

pub(super) struct Page {
    pub location: Location,
    pub theme: Theme,
    pub image_root: PathBuf,
    pub scripts: Scripts,
    pub dir: PathBuf,
    pub preview: Option<ImageRef>,
    pub rendered: IndexSet<Picture>,
    pub rendered_bytes: usize,
    pub font_cache: HashMap<(String, u16, String, DigitSet), Vec<ImageRef>>,
    pub widgets: Vec<Widget>,
}

/// A named JSON item or a span in the author's source document.
/// Keep positions through lowering, including generated sub-controls.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Location {
    pub path: String,
    pub position: Option<(u32, u32)>,
}

impl Location {
    pub fn item(path: String) -> Self {
        Self {
            path,
            position: None,
        }
    }
    pub fn at(path: String, row: u32, column: u32) -> Self {
        Self {
            path,
            position: Some((row, column)),
        }
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.path)?;
        if let Some((row, col)) = self.position {
            write!(f, "（行 {row} 列 {col}）")?;
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Widget {
    pub location: Location,
    pub name: String,
    pub x: i16,
    pub y: i16,
    pub size: (u16, u16),
    pub kind: Kind,
}

#[derive(Clone, PartialEq)]
pub(super) enum Kind {
    SystemText(SystemText),
    Group {
        style: GroupStyle,
        children: Vec<Widget>,
    },
    Static {
        file: ImageRef,
        button: Option<Action>,
    },
    Digits(DigitRun),
    Atlas {
        files: Vec<ImageRef>,
        source: Binding,
        mapping: FrameMap,
        rotation: Option<Rotation>,
    },
    Animation(super::animation::Animation),
    Pointer(Pointer),
    Progress(Progress),
    Entry(AppEntry),
}

/// App inputs are already resolved relative to the owning page's file table.
#[derive(Clone, PartialEq)]
pub(super) enum AppEntry {
    Lua(String),
    Rive(String),
}

impl AppEntry {
    pub fn key(&self) -> &str {
        match self {
            Self::Lua(path) | Self::Rive(path) => path,
        }
    }
}

impl Kind {
    fn is_switch(&self) -> bool {
        matches!(
            self,
            Self::Group {
                style: GroupStyle::Choose,
                ..
            }
        )
    }

    fn branch(&self) -> Option<(&Branch, &[Widget])> {
        if let Self::Group {
            style:
                GroupStyle::Panel(Panel {
                    role: PanelRole::Branch(test),
                    ..
                }),
            children,
        } = self
        {
            Some((test, children))
        } else {
            None
        }
    }

    /// Direct subscriptions of this control. Group children are visited
    /// independently to keep diagnostics at the original source position.
    fn visit_sources(&self, mut visit: impl FnMut([u8; 2])) {
        use crate::scale::Limit;
        match self {
            Kind::Group { .. } => {
                if let Some((Branch::When(condition), _)) = self.branch() {
                    condition.comparisons().for_each(|c| visit(c.source));
                }
            }
            Kind::SystemText(text) => text.sources().for_each(visit),
            Kind::Atlas { source, .. } => visit(source.code),
            Kind::Digits(run) => visit(run.source.code),
            Kind::Pointer(Pointer { source, scale, .. })
            | Kind::Progress(Progress { source, scale, .. }) => {
                visit(source.code);
                for bound in [scale.0, scale.1] {
                    if let Limit::Source(code) = bound {
                        visit(code);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Widget {
    fn action(&self) -> Option<&Action> {
        match &self.kind {
            Kind::Static { button, .. } => button.as_ref(),
            Kind::Group {
                style: GroupStyle::Panel(panel),
                ..
            } => panel.action.as_ref(),
            _ => None,
        }
    }

    fn visit_app_files(&self, visit: &mut impl FnMut(&str)) {
        if let Kind::Entry(entry) = &self.kind {
            visit(entry.key());
        }
        if let Some(Action::Lua(path)) = self.action() {
            visit(path);
        }
        if let Kind::Group { children, .. } = &self.kind {
            for child in children {
                child.visit_app_files(visit);
            }
        }
    }
}

/// A page either owns an app table or references a previously encoded one.
/// Both install paths and the original script keys are fixed before writing.
pub(super) enum Scripts {
    None,
    Files {
        encoding: super::assets::AppAssets,
        files: Vec<AppFile>,
    },
    Shared {
        owner: usize,
    },
}
pub(super) struct AppFile {
    pub key: String,
    pub installed: String,
    pub path: PathBuf,
}

impl Project {
    // Conditional layers and editable slots share a binary table. Only
    // the latter should enable the device editor on a single style.
    pub fn editable(&self) -> bool {
        self.editable.unwrap_or_else(|| {
            !self.colors.is_empty()
                || self.pages.iter().filter(|page| !page.theme.aod).count() > 1
                || self.pages.iter().flat_map(|page| &page.widgets).any(|w| {
                    matches!(
                        w.kind,
                        Kind::Group {
                            style: GroupStyle::Options { .. },
                            ..
                        }
                    ) && !w.is_time_zone_slot()
                })
        })
    }

    pub fn has_aod(&self) -> bool {
        self.pages.iter().any(|page| page.theme.aod)
    }

    pub fn check(&self, selection: profiles::Selection) -> Result<RenderSettings> {
        let mut settings = RenderSettings::default();
        let short =
            self.format.extended() && self.profile.indexed_layout == profiles::IndexedLayout::Short;
        if short && let Some(page) = self.pages.iter().find(|p| !p.theme.colors.is_empty()) {
            ensure!(
                self.profile.global_recolor(),
                "{} 此目标暂不支持配色 colors",
                page.location
            );
            ensure!(
                self.pages.len() == 1 + usize::from(self.has_aod()),
                "{} 全局配色 colors 需要单一主屏，可带固定颜色的息屏",
                page.location
            );
            ensure!(
                matches!(
                    self.format.images(),
                    ImageMode::Adaptive | ImageMode::IndexedRle
                ),
                "{} 全局配色 colors 需要 auto 或 i8-rle",
                page.location
            );
        }
        for (index, page) in self.pages.iter().enumerate() {
            if short {
                ensure!(
                    !page.theme.aod || index == 1,
                    "{} 此目标只支持一个共用息屏，请放在第一张主屏之后",
                    page.location
                );
            }
            settings.visit(&page.widgets, selection, self.format, false)?;
        }
        ensure!(
            !short || !settings.version.wide_groups(),
            "短页目录不能包含扩展分组或实时条件"
        );
        Ok(settings)
    }
}

// The directory version belongs to the file, including every AOD
// and every animation in a different style. Choose it before encoding.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Version {
    #[default]
    V8 = 0x800,
    V9 = 0x900,
    V903 = 0x903,
}

impl Version {
    pub fn wide_groups(self) -> bool {
        self >= Self::V9
    }
}

#[derive(Default)]
pub(super) struct RenderSettings {
    pub version: Version,
    pub weights: Option<profiles::Weights>,
}

impl RenderSettings {
    fn visit(
        &mut self,
        widgets: &[Widget],
        selection: profiles::Selection,
        format: Format,
        picker: bool,
    ) -> Result<()> {
        for widget in widgets {
            self.control(widget, selection, format, picker)
                .with_context(|| widget.location.clone())?;
        }
        Ok(())
    }

    fn control(
        &mut self,
        widget: &Widget,
        selection: profiles::Selection,
        format: Format,
        picker: bool,
    ) -> Result<()> {
        use profiles::Feature;
        let mut sources = Ok(());
        widget.kind.visit_sources(|code| {
            if sources.is_ok() {
                sources = selection.check_source(code);
            }
        });
        sources?;
        match widget.action() {
            Some(Action::QuickApp(name)) => {
                selection.check_app(name)?;
                ensure!(
                    format.extended(),
                    "从表盘打开快应用需要扩展格式（v:format=auto、i8-rle 或 i8-raw）"
                );
                self.version = self.version.max(Version::V9);
            }
            Some(Action::TimeZone) => {
                selection.check_source(crate::sources::WORLD_CITY)?;
                ensure!(picker, "timezone 需要页面顶层的独立点击区域");
                ensure!(
                    format.extended(),
                    "timezone 需要扩展格式，请使用 auto、i8-rle 或 i8-raw"
                );
            }
            Some(Action::Workout(id)) => selection.check(Feature::Workout(*id))?,
            Some(Action::Lua(_)) => selection.check(Feature::LuaShortcut)?,
            _ => {}
        }
        match &widget.kind {
            Kind::Group { style, children } => {
                let feature = match style {
                    GroupStyle::Choose => Some(Feature::Conditions),
                    GroupStyle::Options {
                        mode: SlotMode::Linked { .. },
                        ..
                    } => Some(Feature::LinkedOptions),
                    _ => None,
                };
                if let Some(feature) = feature {
                    selection.check(feature)?;
                    ensure!(
                        format.extended(),
                        "实时条件或联动组件需要扩展格式（v:format=auto、i8-rle 或 i8-raw）"
                    );
                    self.version = self.version.max(Version::V9);
                }
                self.visit(children, selection, format, widget.is_time_zone_slot())?;
            }
            Kind::Animation(anim) if anim.needs_clips() => {
                selection.check(Feature::AnimationClips)?;
                ensure!(format.extended(), "分段动画需要扩展格式");
                self.version = Version::V903;
            }
            Kind::Pointer(hand) => hand.source.check_interval(u16::MAX)?,
            Kind::Digits(DigitRun { source, .. })
            | Kind::Atlas { source, .. }
            | Kind::Progress(Progress { source, .. }) => source.check_interval(1000)?,
            Kind::SystemText(label) => {
                label.check_features(selection)?;
                if label.weight != Weight::Default && self.weights.is_none() {
                    self.weights = Some(selection.weights()?);
                }
            }
            Kind::Entry(AppEntry::Lua(_)) => selection.check(Feature::LuaEntry)?,
            Kind::Entry(AppEntry::Rive(_)) => selection.check(Feature::Rive)?,
            _ => {}
        }
        Ok(())
    }
}

impl Page {
    pub fn uses_app(&self) -> bool {
        let mut used = false;
        self.visit_app_files(|_| used = true);
        used
    }

    pub fn visit_app_files(&self, mut visit: impl FnMut(&str)) {
        for widget in &self.widgets {
            widget.visit_app_files(&mut visit);
        }
    }

    pub fn new(path: &Path, theme: Theme, preview: Option<ImageRef>) -> Self {
        Self {
            location: Location::item(path.display().to_string()),
            theme,
            scripts: Scripts::None,
            image_root: files::parent(path).to_path_buf(),
            dir: files::parent(path).to_path_buf(),
            preview,
            rendered: IndexSet::new(),
            rendered_bytes: 0,
            font_cache: HashMap::new(),
            widgets: vec![],
        }
    }
}

// Selection records, unlike digit runs, store whole degrees. They rotate
// around the top left pixel; move that pixel to pin the author's pivot.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::engine) struct Rotation {
    pub degrees: i16,
    pub pivot: Option<(i16, i16)>,
}

impl Rotation {
    pub(in crate::engine) fn placement(
        &self,
        (x, y): (i16, i16),
        (w, h): (u16, u16),
    ) -> Result<(i16, i16)> {
        let (px, py) = match self.pivot {
            Some((a, b)) => (f64::from(a), f64::from(b)),
            None => ((f64::from(w) - 1.) * 0.5, (f64::from(h) - 1.) * 0.5),
        };
        let (sin, cos) = f64::from(self.degrees).to_radians().sin_cos();
        let offset = |pos: i16, delta: f64| {
            i16::try_from(i32::from(pos) + delta.round() as i32).context("图集旋转后的坐标溢出")
        };
        Ok((
            offset(x, px * (1. - cos) + py * sin)?,
            offset(y, py * (1. - cos) - px * sin)?,
        ))
    }
}
