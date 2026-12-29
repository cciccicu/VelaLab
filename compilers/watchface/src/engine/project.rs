//! Parse into supported semantic operations before reading pixels or opening outputs.
//! An unrecognized shape must never turn into a zero target in a successful build.
use super::{
    files,
    picture::Picture,
    profiles::{self, Profile},
    runtime::validate_id,
    xml,
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    str::FromStr,
};

mod actions;
mod animation;
mod binding;
pub(super) use binding::Binding;
mod condition;
pub(super) use condition::Branch;
pub(super) mod gmf;
mod groups;
mod labels;
mod localized;
pub(super) mod manifest;
mod motion;
mod progress_frames;
mod themes;
pub(super) use actions::Action;
pub(super) use groups::{GroupStyle, Panel};
pub(super) use themes::Theme;

pub(super) struct Project {
    pub profile: &'static Profile,
    pub format: Format,
    pub app: super::assets::AppAssets,
    pub declared: Option<super::assets::Declared>,
    pub version: u32,
    pub colors: Vec<u32>,
    pub title: String,
    pub localized_title: Option<Vec<u8>>,
    pub pages: Vec<Page>,
    pub has_aod: bool,
}

pub(super) use profiles::Format;

pub(super) struct Page {
    device: u32,
    pub theme: Option<Theme>,
    pub dir: PathBuf,
    pub preview: Option<String>,
    pub rendered: HashMap<Rc<Picture>, String>,
    pub rendered_bytes: usize,
    pub font_cache: HashMap<(String, u16, String, bool), Vec<String>>,
    pub widgets: Vec<Widget>,
}

pub(super) struct Widget {
    pub location: String,
    pub name: String,
    pub x: i16,
    pub y: i16,
    pub size: (u16, u16),
    pub kind: Kind,
}

/// EasyFace anchors the maximum run's left edge, a manifest supplies
/// the alignment point directly (independent of the suffix width).
pub(super) enum NumberOrigin {
    LeftEdge,
    Anchor { point_spacing: i8 },
}

pub(super) enum Marker {
    Arc { image: String, radius: u16 },
    Line { image: String, offset: (i16, i16) },
}

pub(super) enum Kind {
    SystemText(labels::SystemText),
    Group {
        style: GroupStyle,
        children: Vec<Widget>,
    },
    Attachment {
        file: String,
        target: String,
    },
    Static {
        file: String,
        button: Option<Action>,
    },
    Digits {
        files: Vec<String>,
        source: Binding,
        digits: u8,
        decimals: u8,
        suffix: Option<String>,
        align: u8,
        spacing: i8,
        blanking: bool,
        trailing_zero: bool,
        angle: i16,
        origin: NumberOrigin,
    },
    Atlas {
        files: Vec<String>,
        source: Binding,
        values: Vec<i32>,
        explicit_keys: bool,
        rotation: Option<motion::Rotation>,
    },
    Animation {
        files: Vec<String>,
        repeat: u16,
        delay: u16,
    },
    Pointer {
        file: String,
        source: Binding,
        scale: crate::scale::Scale,
        start: i16,
        sweep: i16,
        pivot: (i16, i16),
    },
    Progress {
        source: Binding,
        foreground: String,
        background: Option<String>,
        scale: crate::scale::Scale,
        marker: Option<Marker>,
        origin: (i16, i16),
        from: i16,
        extent: i16,
        radius: u16,
        thickness: u16,
        round: bool,
        line: bool,
    },
    Entry(String),
}

struct SourcePage {
    device: u32,
    format: Format,
    title: String,
    page: Page,
    themes: Vec<String>,
}

// Native tools may include every neighbouring .fprj in filesystem order,
// even projects for other devices. A concrete CompileRequest must not
// silently turn unrelated projects into watchface pages. Opt in explicitly.
pub(super) const THEME_NAMESPACE: &str = "urn:velalab:watchface";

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

    fn uses_app(&self) -> bool {
        matches!(self.kind, Kind::Entry(_))
            || matches!(self.action(), Some(Action::Lua(_)))
            || matches!(&self.kind, Kind::Group { children, .. } if children.iter().any(Self::uses_app))
    }
}

impl Project {
    pub fn features(&self) -> profiles::Features {
        fn scan(widgets: &[Widget], used: &mut profiles::Features) {
            for widget in widgets {
                match widget.action() {
                    Some(Action::QuickApp(_)) => used.quick_app = true,
                    Some(Action::Workout(_)) => used.workout = true,
                    Some(Action::Lua(_)) => used.lua_shortcut = true,
                    _ => {}
                }
                match &widget.kind {
                    Kind::Group { style, children } => {
                        used.conditions |= matches!(style, GroupStyle::Choose);
                        scan(children, used);
                    }
                    Kind::SystemText(label) => {
                        label.features(used);
                    }
                    Kind::Entry(path) => used.rive |= path.ends_with(".riv"),
                    _ => {}
                }
            }
        }
        let mut used = profiles::Features::default();
        for page in &self.pages {
            scan(&page.widgets, &mut used);
        }
        used
    }

    pub fn load(path: &Path, root: Node<'_, '_>, selection: profiles::Selection) -> Result<Self> {
        let profile = selection.profile;
        let format = profile.format(root.attribute((THEME_NAMESPACE, "format")))?;
        ensure!(
            format.extended() || !localized::specified(root),
            "多语言标题需要 auto、i8-rle 或 i8-raw"
        );
        let inline = themes::inline(root);
        ensure!(
            !inline || format.extended(),
            "内联主题需要 v:format 为 auto、i8-rle 或 i8-raw"
        );
        let explicit_version = root
            .attribute((THEME_NAMESPACE, "version"))
            .map(|s| parse::<u32>(s, "v:version"))
            .transpose()?;
        let version = explicit_version.unwrap_or(match format {
            _ if inline => 0x00060606,
            Format::IndexedRaw | Format::IndexedRle | Format::Adaptive => 0x00010a00,
            _ => 0x0a00,
        });
        let app = app_assets(root, selection, explicit_version)?;
        if inline {
            return themes::project(root, path, profile, format, version, app);
        }
        let main = parse_page(root, path, false)?;
        ensure!(main.page.preview.is_some(), "主屏缺少预览图 Bitmap");
        let device = main.device;
        let mut pages = vec![main.page];
        let mut names = vec![main.title.clone()];
        if let Some(aod) = aod_directory(&pages[0].dir)? {
            let source = aod_source(&aod)?
                .with_context(|| format!("{} 中应有唯一的 .fprj", aod.display()))?;
            let aod = source_page(&source, true, profile)
                .with_context(|| format!("读取息屏工程 {} 失败", source.display()))?;
            ensure!(aod.themes.is_empty(), "AOD 工程不能再指定主题");
            ensure!(aod.format == Format::Standard, "仅主工程能指定 v:format");
            ensure!(
                aod.device == device,
                "息屏 DeviceType={} 与主工程 {device} 不同",
                aod.device
            );
            ensure!(
                aod_directory(&aod.page.dir)?.is_none(),
                "不支持嵌套 AOD 工程"
            );
            names.push(main.title.clone());
            pages.push(aod.page);
        }
        let has_aod = pages.len() == 2;
        let mut used = HashSet::new();
        used.insert(
            path.file_name()
                .context("工程文件名无效")?
                .to_string_lossy()
                .to_lowercase(),
        );
        for name in main.themes {
            // Both 4.23 and 4.51 wrapped the count to zero at 256.
            ensure!(pages.len() < 255, "包含主屏和 AOD 在内最多支持 255 页");
            files::relative_name(&name)?;
            ensure!(
                !name.contains('/') && name.to_ascii_lowercase().ends_with(".fprj"),
                "附加主题须为同目录下的 .fprj 文件名，收到 {name:?}"
            );
            ensure!(
                used.insert(name.to_lowercase()),
                "主题 {name:?} 重复或指向主工程"
            );
            let other = pages[0].dir.join(&name);
            let meta = other
                .symlink_metadata()
                .with_context(|| format!("缺少主题 {}", other.display()))?;
            ensure!(meta.is_file(), "主题 {name:?} 必须是普通文件");
            let page = source_page(&other, false, profile)
                .with_context(|| format!("读取主题 {} 失败", other.display()))?;
            ensure!(
                page.device == device,
                "主题 {name:?} 的 DeviceType={} 与主工程 {device} 不同",
                page.device
            );
            ensure!(page.themes.is_empty(), "主题 {name:?} 不能再引用其他主题");
            ensure!(page.format == Format::Standard, "仅主工程能指定 v:format");
            names.push(page.title);
            pages.push(page.page);
            ensure!(
                pages.iter().map(|p| p.rendered_bytes).sum::<usize>() <= files::MAX_FACE,
                "工程中生成的图像超过内存限制"
            );
        }
        if main.format.extended() {
            for (i, (page, name)) in pages.iter_mut().zip(names).enumerate() {
                let aod = i == 1 && has_aod;
                ensure!(
                    aod || page.preview.is_some(),
                    "样式 {name:?} 缺少预览图 Bitmap"
                );
                page.theme = Some(Theme {
                    name,
                    aod,
                    colors: Vec::new(),
                });
            }
        }
        Ok(Self {
            profile,
            format,
            version,
            app,
            declared: None,
            colors: vec![],
            localized_title: localized::encode(root, &main.title, 64)?,
            title: main.title,
            pages,
            has_aod,
        })
    }
}

fn app_assets(
    root: Node<'_, '_>,
    selection: profiles::Selection,
    explicit_version: Option<u32>,
) -> Result<super::assets::AppAssets> {
    let app_version = match root.attribute((THEME_NAMESPACE, "app-paths")) {
        None => explicit_version,
        Some("fixed") => None,
        Some("versioned") => Some(explicit_version.context(
            "v:app-paths=versioned 需要 v:version 或 manifest 工程的 description.xml 版本",
        )?),
        Some(value) => bail!("v:app-paths={value:?} 无效，请使用 fixed 或 versioned"),
    };
    super::assets::AppAssets::parse(
        root.attribute((THEME_NAMESPACE, "lua-images")),
        selection,
        app_version,
    )
}

pub fn subdirectory(dir: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut found = None;
    for item in fs::read_dir(dir).with_context(|| format!("读取目录 {} 失败", dir.display()))?
    {
        let item = item?;
        if item.file_name().eq_ignore_ascii_case(name) {
            ensure!(
                item.file_type()?.is_dir(),
                "{} 应为目录且不能是符号链接",
                item.path().display()
            );
            ensure!(
                found.is_none(),
                "{} 下有多个仅大小写不同的 {name} 目录",
                dir.display()
            );
            found = Some(item.path());
        }
    }
    Ok(found)
}

// A nested project can live under a directory named AOD. Its own project
// file takes precedence over the EasyFace directory convention.
fn aod_directory(root: &Path) -> Result<Option<PathBuf>> {
    let Some(dir) = subdirectory(root, "AOD")? else {
        return Ok(None);
    };
    Ok((!dir.join("velalab.json").is_file()).then_some(dir))
}

fn is_fprj(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fprj"))
}

fn aod_source(dir: &Path) -> Result<Option<PathBuf>> {
    let mut source = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if is_fprj(&path) {
            ensure!(entry.file_type()?.is_file(), "AOD 工程必须是普通文件");
            if source.replace(path).is_some() {
                return Ok(None);
            }
        }
    }
    Ok(source)
}

/// Whether a discovered entry is the separate always-on page of a main
/// EasyFace project. An ambiguous folder stays visible for manual selection.
pub fn is_aod_page(main: &Path, candidate: &Path) -> Result<bool> {
    if !is_fprj(main) || !is_fprj(candidate) {
        return Ok(false);
    }
    let Some(dir) = aod_directory(files::parent(main))? else {
        return Ok(false);
    };
    if candidate.parent() != Some(dir.as_path()) || aod_source(&dir)?.as_deref() != Some(candidate)
    {
        return Ok(false);
    }
    let text = project_text(main)?;
    let doc = xml::parse(&text)?;
    Ok(!themes::inline(doc.root_element()))
}

pub(super) fn project_text(path: &Path) -> Result<String> {
    xml::decode(&files::read(path, 4 * 1024 * 1024)?)
}

pub(super) fn canvas(root: Node<'_, '_>) -> Result<Option<(u16, u16)>> {
    let Some(text) = root.attribute((THEME_NAMESPACE, "canvas")) else {
        return Ok(None);
    };
    let (w, h) = text
        .split_once('x')
        .context("v:canvas 应为宽x高，如 466x466")?;
    Ok(Some((parse(w, "v:canvas 宽")?, parse(h, "v:canvas 高")?)))
}

fn source_page(path: &Path, aod: bool, profile: &Profile) -> Result<SourcePage> {
    let text = project_text(path)?;
    let doc = xml::parse(&text)?;
    ensure!(
        canvas(doc.root_element())?.is_none_or(|size| size == profile.canvas),
        "v:canvas 与主工程的画布不符"
    );
    for key in ["version", "lua-images", "app-paths"] {
        ensure!(
            !doc.root_element().has_attribute((THEME_NAMESPACE, key)),
            "仅主工程能指定 v:{key}"
        );
    }
    ensure!(
        !localized::specified(doc.root_element()),
        "仅主工程能指定多语言标题"
    );
    ensure!(
        !themes::inline(doc.root_element()),
        "独立主题和息屏工程不能再声明内联主题或配色"
    );
    parse_page(doc.root_element(), path, aod)
}

pub(super) fn device_type(root: Node<'_, '_>) -> Result<u32> {
    ensure!(root.has_tag_name("FaceProject"), "无效的 FaceProject");
    required(root, "DeviceType")?
        .parse::<u32>()
        .context("DeviceType 应为十进制设备编号")
}

fn parse_page(root: Node<'_, '_>, path: &Path, aod: bool) -> Result<SourcePage> {
    check_tag(root, "FaceProject", &["DeviceType", "Id"])?;
    let device = device_type(root)?;
    let format = profiles::profile(device)?.format(root.attribute((THEME_NAMESPACE, "format")))?;
    if let Some(id) = root.attribute("Id").filter(|s| !s.is_empty()) {
        validate_id(id).context("FaceProject.Id 无效")?;
    }
    let mut screens = root.children().filter(Node::is_element);
    let screen = screens.next().context("工程缺少 Screen")?;
    ensure!(
        screens.next().is_none(),
        "DeviceType={device} 只支持一个 Screen，息屏工程应在 AOD/ 中"
    );
    check_tag(screen, "Screen", &["Title", "Bitmap"])?;
    let title = screen.attribute("Title").unwrap_or_default().to_owned();
    ensure!(
        title.len() <= 64,
        "Screen.Title 的 UTF-8 长度为 {}，最多 64 字节",
        title.len()
    );
    let bitmap = screen
        .attribute("Bitmap")
        .filter(|s| !s.is_empty())
        .map(resource)
        .transpose()?;
    let mut page = Page::new(path, device, bitmap);
    let themes = root
        .attribute((THEME_NAMESPACE, "themes"))
        .map(|s| s.split('|').map(|n| n.trim().to_owned()).collect())
        .unwrap_or_default();
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let location = format!("{filename}/{}", if aod { "AOD" } else { "Screen" });
    walk(screen, (0, 0), &location, 0, &mut page)
        .with_context(|| format!("解析控件，DeviceType={device}"))?;
    Ok(SourcePage {
        device,
        format,
        title,
        page,
        themes,
    })
}

impl Page {
    pub fn uses_app(&self) -> bool {
        self.widgets.iter().any(Widget::uses_app)
    }

    fn new(path: &Path, device: u32, preview: Option<String>) -> Self {
        Self {
            device,
            theme: None,
            dir: files::parent(path).to_path_buf(),
            preview,
            rendered: HashMap::new(),
            rendered_bytes: 0,
            font_cache: HashMap::new(),
            widgets: vec![],
        }
    }
}

pub(super) fn check_tag(n: Node<'_, '_>, tag: &str, attrs: &[&str]) -> Result<()> {
    ensure!(
        n.has_tag_name(tag) && n.tag_name().namespace().is_none(),
        "期望 <{tag}>，不支持 <{}>",
        n.tag_name().name()
    );
    for a in n.attributes() {
        if tag == "Widget"
            && a.namespace() == Some(THEME_NAMESPACE)
            && matches!(
                (n.attribute("Shape"), a.name()),
                (
                    Some("29" | "42"),
                    "render" | "marker" | "marker-radius" | "marker-offset"
                ) | (Some("31" | "33" | "41" | "1000" | "1001"), "missing")
                    | (Some("31" | "41" | "1000" | "1001"), "pivot")
                    | (Some("32"), "decimals" | "suffix" | "trailing-zero")
                    | (Some("29" | "32" | "42"), "match-unit")
                    | (
                        Some("29" | "31" | "32" | "41" | "42" | "43" | "1000" | "1001"),
                        "refresh-ms"
                    )
                    | (Some("43"), "render" | "outside")
                    | (
                        Some("31" | "41"),
                        "animation" | "repeat" | "interval-ms" | "play"
                    )
            )
        {
            continue;
        }
        if a.namespace() == Some(THEME_NAMESPACE)
            && (localized::allowed(n, a.name())
                || themes::allowed(tag, n, a.name())
                || (tag == "Widget"
                    && n.attribute("Shape") == Some("34")
                    && groups::ATTRS.contains(&a.name())))
        {
            continue;
        }
        if tag == "Widget"
            && matches!(n.attribute("Shape"), Some("32" | "33"))
            && a.namespace() == Some(THEME_NAMESPACE)
            && matches!(a.name(), "font" | "size" | "color")
        {
            continue;
        }
        if tag == "Widget"
            && n.attribute("Shape") == Some("33")
            && a.namespace() == Some(THEME_NAMESPACE)
            && matches!(
                a.name(),
                "values" | "weight" | "overflow" | "line-gap" | "radial"
            )
        {
            continue;
        }
        if tag == "FaceProject"
            && a.namespace() == Some(THEME_NAMESPACE)
            && matches!(
                a.name(),
                "themes" | "format" | "version" | "lua-images" | "app-paths" | "canvas"
            )
        {
            continue;
        }
        if tag == "Widget"
            && a.namespace() == Some("http://www.w3.org/2001/XMLSchema-instance")
            && a.name() == "type"
        {
            let shape = n.attribute("Shape").unwrap_or_default();
            let expected = match shape {
                "27" => "FaceWidgetAnalogClock",
                "29" => "FaceWidgetCircleProgress",
                "30" => "FaceWidgetImage",
                "31" => "FaceWidgetImageList",
                "32" => "FaceWidgetDigitalNum",
                "33" => "FaceWidgetTextPlus",
                "34" => "FaceWidgetContainer",
                "35" => "FaceWidgetSelectList",
                "36" => "FaceWidgetSelectItem",
                "37" => "FaceWidgetSelector",
                "38" => "FaceWidgetCustomBackgroundImage",
                "39" => "FaceWidgetConcatenate",
                "40" => "FaceWidgetRotationTextureMapper",
                "41" => "FaceWidgetImageCacheList",
                "42" => "FaceWidgetCircleProgressPlus",
                "43" => "FaceWidgetCircularGauge",
                "44" => "FaceWidgetBox",
                "1000" => "FaceWidgetWeatherIcon",
                "1001" => "FaceWidgetWeekIcon",
                _ => bail!("无法验证 xsi:type"),
            };
            ensure!(
                a.value() == expected,
                "xsi:type={} 与 Shape={shape} 不符，应为 {expected}",
                a.value()
            );
            continue;
        }
        ensure!(
            a.namespace().is_none() && attrs.contains(&a.name()),
            "<{tag}> 不支持属性 {}",
            a.name()
        );
    }
    ensure!(
        !n.children()
            .any(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty())),
        "<{tag}> 包含无法识别的文本"
    );
    ensure!(!n.children().any(|c| c.is_pi()), "<{tag}> 不支持处理指令");
    Ok(())
}

pub(super) fn required<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str> {
    n.attribute(key)
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("缺少 {key}"))
}

pub(super) fn parse<T: FromStr>(s: &str, key: &str) -> Result<T> {
    s.trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("{key}={s:?} 不是有效整数或超出允许范围"))
}

pub(super) fn num<T: FromStr>(n: Node<'_, '_>, key: &str, default: T) -> Result<T> {
    n.attribute(key).map_or(Ok(default), |s| parse(s, key))
}

fn resource(name: &str) -> Result<String> {
    let name = name.replace('\\', "/");
    files::relative_name(&name)?;
    Ok(name)
}

fn source(value: &str, key: &str) -> Result<[u8; 2]> {
    let code = source_code(value, key)?;
    ensure!(
        crate::sources::value_type(code) != Some(crate::ValueType::Text),
        "{key}={value:?} 是文字数据源，请使用 v:font=\"system\" 的 Shape=33"
    );
    Ok(code)
}

fn source_code(value: &str, key: &str) -> Result<[u8; 2]> {
    // EasyFace's extended source IDs combine two hex words, e.g. 1000911
    // selects 0A11, and 10951 selects 0952. The resulting two bytes are BE.
    let mut s = value.trim();
    if s.starts_with('@') {
        s = crate::DATA_SOURCES
            .iter()
            .find(|entry| entry.name == s)
            .with_context(|| format!("{key}={value:?} 数据源名称无效。用 sources 列出可用名称"))?
            .code;
    }
    ensure!(
        (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "{key}={value:?} 应为 1 至 8 位十六进制数据源编号"
    );
    let v = u32::from_str_radix(s, 16)?;
    let id = (v as u16)
        .checked_add((v >> 16) as u16)
        .with_context(|| format!("{key}={value} 数据源编号溢出"))?;
    Ok(id.to_be_bytes())
}

// Flattening a static group distributes its single boolean signal to
// each leaf. No verified atlas can express an AND of independent sources.
fn visibility(n: Node<'_, '_>, device: u32, shape: u16, name: &str) -> Result<[u8; 2]> {
    let mut selected = [0, 0];
    for owner in n.ancestors().take_while(|p| p.has_tag_name("Widget")) {
        let Some(value) = owner.attribute("Visible_Src") else {
            continue;
        };
        let code = source(value, "Visible_Src")?;
        if code == [0, 0] {
            continue;
        }
        ensure!(
            selected == [0, 0] || selected == code,
            "子控件与分组的 Visible_Src 冲突，不能同时绑定两个可见性信号"
        );
        selected = code;
    }
    if selected == [0, 0] {
        return Ok(selected);
    }
    let known = match u16::from_be_bytes(selected) {
        0x1041 => matches!(device, 362 | 367 | 462 | 465 | 562 | 565 | 567),
        0x0813 | 0x1013 | 0x1813 | 0x1841 | 0x2041 | 0x3041 => true,
        _ => false,
    };
    let static_group = shape == 34
        && !name.starts_with("app_")
        && !groups::ATTRS
            .iter()
            .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
    ensure!(
        known
            && (static_group || matches!(shape, 30 | 33 | 39 | 44))
            && !name.starts_with("btn_")
            && !name.contains("_ref[")
            && (!name.contains("_rgb") || name.ends_with("_rgba")),
        "此控件或设备尚不支持按 Visible_Src={:04X} 切换可见性",
        u16::from_be_bytes(selected)
    );
    Ok(selected)
}

fn walk(
    parent: Node<'_, '_>,
    offset: (i16, i16),
    prefix: &str,
    depth: u8,
    page: &mut Page,
) -> Result<()> {
    ensure!(depth <= 32, "控件嵌套超过 32 层");
    for (index, n) in parent.children().filter(Node::is_element).enumerate() {
        parse_child(n, index, offset, prefix, depth, page)?;
    }
    Ok(())
}

fn parse_child(
    n: Node<'_, '_>,
    index: usize,
    offset: (i16, i16),
    prefix: &str,
    depth: u8,
    page: &mut Page,
) -> Result<()> {
    let pos = n.document().text_pos_at(n.range().start);
    let name = n.attribute("Name").unwrap_or_default();
    let shape = n.attribute("Shape").unwrap_or("?");
    let location = format!(
        "{prefix}/{}[{}] {name:?} Shape={shape}（行 {} 列 {}）",
        n.tag_name().name(),
        index + 1,
        pos.row,
        pos.col
    );
    parse_widget(n, offset, &location, depth, page).with_context(|| location.clone())?;
    ensure!(
        page.widgets.len() <= 256,
        "{location} 单屏超过 256 个元素，编号将重复"
    );
    Ok(())
}

fn parse_widget(
    n: Node<'_, '_>,
    offset: (i16, i16),
    location: &str,
    depth: u8,
    page: &mut Page,
) -> Result<()> {
    ensure!(
        n.has_tag_name("Widget"),
        "无法识别的节点 <{}>",
        n.tag_name().name()
    );
    let shape: u16 = parse(required(n, "Shape")?, "Shape")?;
    let specific: &[&str] = match shape {
        30 => &["Bitmap"],
        31 | 32 | 41 | 1000 | 1001 => &[
            "BitmapList",
            "DefaultIndex",
            "Alignment",
            "Spacing",
            "Blanking",
            "Value_Src",
            if shape == 32 { "Digits" } else { "Index_Src" },
        ],
        33 => &[
            "FontIndex",
            "Spacing",
            "Color",
            "MaxLength",
            "Alignment",
            "Data_Src_List",
            "Format",
            "Radius",
            "StartAngle",
            "EndAngle",
        ],
        34 => &[],
        44 => &["Color"],
        39 => &["Alignment", "Spacing", "AutoWidth_En"],
        43 => &[
            "Origo_x",
            "Origo_y",
            "StartAngle",
            "EndAngle",
            "Range_Min",
            "Range_Max",
            "Range_MinStep",
            "Range_Step",
            "Range_Min_Src",
            "Range_Max_Src",
            "Range_Val_Src",
            "Pointer_Bitmap",
            "Pointer_Rotate_xc",
            "Pointer_Rotate_yc",
            "Render_Height_Quality_En",
        ],
        27 => &[
            "HourHandCorrection_En",
            "MinuteHandCorrection_En",
            "Background_ImageName",
            "BgImage_rotate_xc",
            "BgImage_rotate_yc",
            "HourHand_ImageName",
            "HourImage_rotate_xc",
            "HourImage_rotate_yc",
            "MinuteHand_Image",
            "MinuteImage_rotate_xc",
            "MinuteImage_rotate_yc",
            "SecondHand_Image",
            "SecondImage_rotate_xc",
            "SecondImage_rotate_yc",
        ],
        29 | 42 => &[
            "Rotate_xc",
            "Rotate_yc",
            "Radius",
            "Line_Width",
            "Butt_cap_ending_style_En",
            "StartAngle",
            "EndAngle",
            "Range_Min",
            "Range_Max",
            "Range_MinStep",
            "Range_Step",
            "Range_Min_Src",
            "Range_Max_Src",
            "Range_Val_Src",
            "Background_ImageName",
            "Foreground_ImageName",
        ],
        _ => bail!("不支持该 Shape，无法生成可靠的控件记录"),
    };
    let mut attrs = vec![
        "Shape",
        "Name",
        "X",
        "Y",
        "Width",
        "Height",
        "Alpha",
        "Visible_Src",
    ];
    attrs.extend_from_slice(specific);
    check_tag(n, "Widget", &attrs)?;
    let raw_name = n.attribute("Name").unwrap_or_default();
    ensure!(raw_name.len() <= 1024, "Name 过长");
    // Directive words are case-insensitive. The bytes after app_ describe
    // an actual path and must retain their original case, even on Windows.
    let folded = raw_name.to_ascii_lowercase();
    let name = folded.as_str();
    // A prefix directive owns its parameter block. For example the "ref"
    // in anim_ref[2@100] is an animation name, not an image attachment.
    let modifiers = if ["anim_", "btn_", "app_"]
        .iter()
        .any(|p| name.starts_with(p))
    {
        ""
    } else {
        name
    };
    ensure!(
        !modifiers.contains("_ref[") || shape == 30,
        "_ref 只支持普通图片关联数字控件"
    );
    ensure!(
        !name.starts_with("anim_") || matches!(shape, 31 | 41),
        "anim_ 仅用于 Shape=31 或 41"
    );
    ensure!(
        !name.starts_with("btn_") || matches!(shape, 30 | 44),
        "btn_ 仅用于 Shape=30 或 44"
    );
    ensure!(
        !name.starts_with("app_") || shape == 34,
        "app_ 仅用于 Shape=34"
    );
    ensure!(
        !name.starts_with("lineprogress_") || matches!(shape, 29 | 42),
        "进度条应为 Shape=42 或 29"
    );
    ensure!(
        !modifiers.contains("_angle[") || matches!(shape, 31 | 32 | 33 | 41 | 1000 | 1001),
        "仅数字、文字及按数据选择的图集支持 _angle"
    );
    ensure!(
        !modifiers.contains("_smooth") || shape == 27,
        "仅指针支持 _smooth"
    );
    ensure!(
        !modifiers.contains("_color["),
        "此配置不支持 _color 着色，请使用已着色的图片"
    );
    let x = offset
        .0
        .checked_add(num(n, "X", 0i16)?)
        .context("叠加后 X 坐标溢出")?;
    let y = offset
        .1
        .checked_add(num(n, "Y", 0i16)?)
        .context("叠加后 Y 坐标溢出")?;
    let width = num(n, "Width", 0u16)?;
    let height = num(n, "Height", 0u16)?;
    ensure!(width != 0 || !n.has_attribute("Width"), "Width 必须大于 0");
    ensure!(
        height != 0 || !n.has_attribute("Height"),
        "Height 必须大于 0"
    );
    // Alpha does not modify a source PNG. A generated Box, however,
    // needs its opacity to be baked into its own pixels.
    let alpha = num(n, "Alpha", 255u8)?;
    let visible = visibility(n, page.device, shape, name)?;
    let widget = |x, y, kind| Widget {
        location: location.into(),
        name: name.into(),
        x,
        y,
        size: (width, height),
        kind,
    };
    if shape == 39 {
        return labels::concatenate(n, (x, y), width, location, depth, page);
    }
    let group_attr = groups::ATTRS
        .iter()
        .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
    if n.children().any(|c| c.is_element()) || group_attr {
        ensure!(
            shape == 34 && !name.starts_with("app_"),
            "仅普通 Shape=34 分组允许子控件"
        );
        if group_attr {
            let style = groups::group(n)?;
            // Some firmwares follow the first member even for transparent
            // actions. Give them a tiny, aligned, invisible image. The touch
            // rectangle is stored separately and never resizes the image.
            if let GroupStyle::Panel(Panel {
                action: Some(action),
                layout: None,
                choice: None,
                branch: None,
            }) = &style
                && !n.children().any(|child| child.is_element())
            {
                ensure!(width > 0 && height > 0, "点击区域必须给出 Width 和 Height");
                let file = page.solid_box(4, 4, "000000", 0)?;
                page.widgets.push(widget(
                    x,
                    y,
                    Kind::Static {
                        file,
                        button: Some(action.clone()),
                    },
                ));
                return Ok(());
            }
            // A choice has no placement of its own. Its children are positioned
            // relative to the parent option slot, including the choice offset.
            let offset = if matches!(&style, GroupStyle::Panel(panel) if panel.choice.is_some() || panel.branch.is_some())
            {
                (x, y)
            } else {
                (0, 0)
            };
            let start = page.widgets.len();
            walk(n, offset, location, depth + 1, page)?;
            let children = page.widgets.split_off(start);
            if matches!(&style, GroupStyle::Choose) {
                condition::check_content(&children)?;
            }
            let mut group = widget(x, y, Kind::Group { style, children });
            group.name = raw_name.to_owned();
            page.widgets.push(group);
            return Ok(());
        }
        ensure!(
            !name.starts_with("group_rot_"),
            "当前设备不支持旋转分组 group_rot"
        );
        return walk(n, (x, y), location, depth + 1, page);
    }
    let kind = match shape {
        30 | 44 => {
            let file = if shape == 44 {
                page.solid_box(width, height, required(n, "Color")?, alpha)?
            } else {
                resource(required(n, "Bitmap")?)?
            };
            if let Some((_, suffix)) = modifiers.split_once("_ref[") {
                let target = suffix
                    .strip_suffix(']')
                    .filter(|s| !s.is_empty() && !s.contains(['[', ']']))
                    .context("_ref 需要一个目标控件名")?;
                page.widgets.push(widget(
                    x,
                    y,
                    Kind::Attachment {
                        file,
                        target: target.to_lowercase(),
                    },
                ));
                return Ok(());
            }
            let button = if name.starts_with("btn_") {
                ensure!(width > 0 && height > 0, "点击区域必须给出 Width 和 Height");
                Some(Action::parse(brackets(raw_name)?)?)
            } else {
                None
            };
            Kind::Static { file, button }
        }
        31 | 32 | 41 | 1000 | 1001 => list_widget(n, shape, name, page)?,
        33 => {
            let text = labels::label(n, (width, height), angle(name)?, page)?;
            for (offset, kind) in text.cells {
                let mut item = widget(x.checked_add(offset).context("文字 X 溢出")?, y, kind);
                item.size.0 = text.width;
                push_visible(page, item, visible)?;
            }
            return Ok(());
        }
        43 => {
            let (gx, gy, kind) = motion::gauge(n, page, (width, height), (x, y))?;
            page.widgets.push(widget(gx, gy, kind));
            return Ok(());
        }
        34 => {
            let target = name
                .starts_with("app_")
                .then(|| &raw_name[4..])
                .context("空分组无控件，Lua 入口应名为 app_lua%2Fmain.lua 等")?;
            let entry = decode_target(target)?;
            ensure!(
                entry.to_ascii_lowercase().ends_with(".lua") || entry.ends_with(".riv"),
                "app 入口应以 .lua 或 .riv 结尾"
            );
            Kind::Entry(entry)
        }
        27 => {
            ensure!(width > 0 && height > 0, "指针需要 Width 和 Height");
            for hand in motion::hands(n, name, (x, y), (width, height))? {
                page.widgets.push(widget(hand.0, hand.1, hand.2));
            }
            return Ok(());
        }
        29 | 42 => motion::progress(n, name.starts_with("lineprogress_"), page, (width, height))?,
        _ => unreachable!("shape checked above"),
    };
    push_visible(page, widget(x, y, kind), visible)
}

fn push_visible(page: &mut Page, mut item: Widget, visible: [u8; 2]) -> Result<()> {
    if visible != [0, 0] {
        let Kind::Static { file, button: None } = item.kind else {
            bail!("Visible_Src 只能绑定静态内容，不能与动态文字的数据源组合");
        };
        item.kind = page.conditional(file, visible)?;
        item.name.clear();
    }
    page.widgets.push(item);
    Ok(())
}

fn brackets(s: &str) -> Result<&str> {
    s.split_once('[')
        .and_then(|(_, arg)| arg.split_once(']'))
        .filter(|(arg, suffix)| {
            // Some generators append _RGBA or _RGB and a layer name.
            // These are image hints. Do not treat them as playback or
            // routing parameters, or let them hide another directive.
            let hint = suffix.strip_prefix('_').and_then(|s| s.split('_').next());
            !arg.is_empty()
                && !arg.contains('[')
                && (suffix.is_empty()
                    || (hint.is_some_and(|s| {
                        s.eq_ignore_ascii_case("rgba") || s.eq_ignore_ascii_case("rgb")
                    }) && !suffix.contains(['[', ']'])))
        })
        .map(|(arg, _)| arg)
        .with_context(|| format!("控件名 {s:?} 缺少有效的 [...] 参数"))
}

fn decode_target(value: &str) -> Result<String> {
    let mut rest = value.as_bytes();
    let mut out = Vec::new();
    while let Some((&b, tail)) = rest.split_first() {
        if b == b'%' {
            ensure!(
                tail.len() >= 2 && tail[..2].iter().all(u8::is_ascii_hexdigit),
                "app 入口 {value:?} 中的百分号编码无效"
            );
            out.push(u8::from_str_radix(std::str::from_utf8(&tail[..2])?, 16)?);
            rest = &tail[2..];
        } else {
            out.push(b);
            rest = tail;
        }
    }
    resource(&String::from_utf8(out).context("app 入口不是 UTF-8")?)
}

/// The cache pattern is a closed decimal interval. Newer watch profiles
/// use the same file order for the corresponding atlas or animation.
pub(super) fn cache_pattern(pattern: &str) -> Result<Option<Vec<String>>> {
    // Skip the palette placeholder, which is expanded after the frame
    // sequence. Explicit lists may contain it in every individual name.
    let mut fields = pattern
        .match_indices('{')
        .filter(|(i, _)| !pattern[*i..].starts_with("{color}"));
    let Some((begin, _)) = fields.next() else {
        ensure!(
            !pattern.replace("{color}", "").contains('}'),
            "缓存图片序列缺少左花括号"
        );
        return Ok(None);
    };
    let prefix = &pattern[..begin];
    let (span, suffix) = pattern[begin + 1..]
        .split_once('}')
        .context("缓存图片序列缺少右花括号")?;
    ensure!(
        fields.next().is_none()
            && !pattern.contains(['|', ':'])
            && !prefix.replace("{color}", "").contains('}')
            && !suffix.replace("{color}", "").contains('}')
            && prefix.len() + suffix.len() <= 1024,
        "缓存图片需要单个文件名模式"
    );
    let (a, b) = span
        .split_once(',')
        .context("缓存图片序列需要起点和终点，例如 run{0,7}.png")?;
    let a = a.trim();
    let pad = if a.starts_with('0') { a.len() } else { 0 };
    ensure!(pad <= 10, "缓存图片序号过长");
    let start = parse::<u32>(a, "缓存图片起点")?;
    let end = parse::<u32>(b.trim(), "缓存图片终点")?;
    ensure!(
        end >= start && end - start < 255,
        "缓存图片序列应为递增的 1..255 帧"
    );
    Ok(Some(
        (start..=end)
            .map(|n| format!("{prefix}{n:0pad$}{suffix}"))
            .collect(),
    ))
}

// The firmware tests the no-value flag before doing any signed range
// comparisons. A keyed table reserves its last slot for this case.
fn finish_mapping(
    items: &mut Vec<String>,
    values: &mut Vec<i32>,
    missing: Option<String>,
) -> Result<()> {
    ensure!(
        !values.contains(&i32::MAX),
        "索引 2147483647 已保留给 v:missing"
    );
    if let Some(fallback) = missing {
        ensure!(items.len() < 255, "保留 v:missing 后最多 254 个常规状态");

        items.push(fallback);
        values.push(i32::MAX);
    }
    ensure!(
        values.windows(2).all(|pair| pair[0] < pair[1]),
        "图集索引应从小到大排列且不能重复"
    );
    Ok(())
}

fn angle(name: &str) -> Result<i16> {
    let Some(start) = name.find("_angle[") else {
        return Ok(0);
    };
    let angle = parse(brackets(&name[start..])?, "_angle")?;
    ensure!(
        (-3600..=3600).contains(&angle),
        "_angle 使用十分之一度，范围是 -3600..3600"
    );
    Ok(angle)
}

fn list_widget(n: Node<'_, '_>, shape: u16, name: &str, page: &mut Page) -> Result<Kind> {
    let animated = name.starts_with("anim_")
        || ["animation", "repeat", "interval-ms", "play"]
            .iter()
            .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
    let missing = n.attribute((THEME_NAMESPACE, "missing"));
    ensure!(
        !animated || !n.has_attribute((THEME_NAMESPACE, "refresh-ms")),
        "动画使用 v:interval-ms 控制帧间隔"
    );
    ensure!(!animated || missing.is_none(), "动画不支持 v:missing");
    ensure!(
        !animated || (!name.contains("_angle[") && !n.has_attribute((THEME_NAMESPACE, "pivot"))),
        "动画不能使用图集的 _angle 或 v:pivot"
    );
    if n.has_attribute((THEME_NAMESPACE, "animation")) {
        ensure!(
            !n.has_attribute("BitmapList") && !n.has_attribute("DefaultIndex"),
            "v:animation 不能和 BitmapList、DefaultIndex 同时使用"
        );
        return animation::parse_widget(n, name, page, Vec::new());
    }
    let mut files = vec![];
    let mut values = vec![];
    let mut keyed = None;
    let mut grouped = false;
    let align = num(n, "Alignment", 0u8)?;
    ensure!(align <= 2, "Alignment={align} 应为 0、1 或 2");
    let spacing = num(n, "Spacing", 0i8)?;
    let blanking = num(n, "Blanking", 0u8)?;
    ensure!(blanking <= 1, "Blanking 应为 0 或 1");
    let mut digits = if shape == 32 {
        parse::<u8>(required(n, "Digits")?, "Digits")?
    } else {
        0
    };
    let mut decimals = match n.attribute((THEME_NAMESPACE, "decimals")) {
        None => 0,
        Some("1") => 1,
        Some("2") => 2,
        _ => bail!("v:decimals 应为 1 或 2"),
    };
    // Older editors pack the precision into the high nibble. The
    // alignment anchor must still be computed in visible cells.
    let numeric = if shape == 32 {
        let code = source(required(n, "Value_Src")?, "Value_Src")?;
        let kind = crate::sources::value_type(code);
        if digits >= 16 && kind == Some(crate::ValueType::Decimal) {
            ensure!(decimals == 0, "Digits 已编码小数位，不能再指定 v:decimals");
            decimals = digits >> 4;
            digits &= 15;
        }
        ensure!((1..=15).contains(&digits), "Digits 必须大于 0 且不超过 15");
        if decimals != 0 {
            ensure!(
                kind != Some(crate::ValueType::Integer),
                "整数数据源不能指定 v:decimals"
            );
            ensure!(
                decimals <= 2 && (decimals + 2..=15).contains(&digits),
                "小数只能保留 1 或 2 位，Digits 应包含整数位、小数点和小数位且不超过 15"
            );
        }
        Some(code)
    } else {
        None
    };
    let font = n.attribute((THEME_NAMESPACE, "font"));
    let size = n.attribute((THEME_NAMESPACE, "size"));
    let color = n.attribute((THEME_NAMESPACE, "color"));
    let list = if let Some(path) = font {
        ensure!(
            !n.has_attribute("BitmapList"),
            "v:font 与 BitmapList 只能指定一项"
        );
        files = page.font_digits(
            &resource(path)?,
            parse(size.context("v:font 缺少 v:size")?, "v:size")?,
            color.unwrap_or("ffffff"),
            decimals != 0,
        )?;
        None
    } else {
        ensure!(
            size.is_none() && color.is_none(),
            "v:size、v:color 需要配合 v:font"
        );
        Some(required(n, "BitmapList")?)
    };
    let expanded = if shape == 41 {
        cache_pattern(list.context("缓存图集缺少 BitmapList")?)?.map(|items| items.join("|"))
    } else {
        None
    };
    let list = expanded.as_deref().or(list);
    for (i, item) in list.into_iter().flat_map(|s| s.split('|')).enumerate() {
        let limit = 255;
        ensure!(files.len() < limit, "BitmapList 最多 {limit} 帧");
        let item = item.trim();
        ensure!(!item.is_empty(), "BitmapList 第 {} 帧为空", i + 1);
        let path = if shape != 32 {
            let pair = item.split_once(':');
            ensure!(
                *keyed.get_or_insert(pair.is_some()) == pair.is_some(),
                "BitmapList 不能混用带索引与不带索引的帧"
            );
            let (value, path) = if let Some((v, path)) = pair {
                let v = v.trim();
                let parenthesized = v.starts_with('(');
                let v = if parenthesized {
                    v.strip_prefix('(')
                        .and_then(|s| s.strip_suffix(')'))
                        .context("图集索引括号不配对")?
                } else {
                    v
                };
                if parenthesized && v.contains([',', '/']) {
                    ensure!(
                        matches!(shape, 31 | 1000 | 1001) && !animated,
                        "分组索引仅支持按数值选择的普通图集和图标"
                    );
                    grouped = true;
                    let file = resource(path.trim())
                        .with_context(|| format!("BitmapList 第 {} 组", i + 1))?;
                    ensure!(file.len() <= 1024, "图集分组的文件路径过长");
                    let keys = group_keys(v, limit - files.len())
                        .with_context(|| format!("BitmapList 第 {} 组，最多 {limit} 帧", i + 1))?;
                    files.extend(std::iter::repeat_n(file, keys.len()));
                    values.extend(keys);
                    continue;
                }
                (parse::<i32>(v, "图集索引")?, path.trim())
            } else {
                (i as i32, item)
            };
            values.push(value);
            path
        } else {
            item
        };
        files.push(resource(path).with_context(|| format!("BitmapList 第 {} 帧", i + 1))?);
    }
    if grouped {
        // An author can group all codes for a single weather icon even
        // when they are not adjacent. Restore ascending threshold order
        // only for this syntax; explicit lists retain their original order.
        let mut pairs = values.into_iter().zip(files).collect::<Vec<_>>();
        pairs.sort_by_key(|p| p.0);
        for adjacent in pairs.windows(2) {
            ensure!(
                adjacent[0].0 != adjacent[1].0,
                "分组图集索引 {} 重复",
                adjacent[0].0
            );
        }
        (values, files) = pairs.into_iter().unzip();
    }
    let index = num(n, "DefaultIndex", 0i32)?;
    // Many editors put a sample value here. It may be inside a step of
    // an ordered mapping (e.g. pulse 100 between thresholds 95 and 102).
    // The binary stores the thresholds; never insert a synthetic frame.
    let inside_step = shape == 31
        && keyed == Some(true)
        && !animated
        && values.windows(2).all(|p| p[0] < p[1])
        && values.windows(2).any(|p| p[0] < index && index < p[1]);
    ensure!(
        (0..files.len() as i32).contains(&index) || values.contains(&index) || inside_step,
        "DefaultIndex={index} 不在图集映射范围或 {} 个帧序号内",
        files.len()
    );
    if let Some(source) = numeric {
        ensure!(
            decimals == 0 || files.len() == 12,
            "小数图集需要 12 帧，依次为 0..9、减号和小数点"
        );
        let angle = angle(name)?;
        let trailing_zero = binding::bit(n, "trailing-zero", decimals != 0)?;
        ensure!(!trailing_zero || decimals != 0, "只有小数可以补末尾的零");
        return Ok(Kind::Digits {
            files,
            trailing_zero,
            source: Binding::project(n, source)?,
            digits,
            decimals,
            suffix: n
                .attribute((THEME_NAMESPACE, "suffix"))
                .map(resource)
                .transpose()?,
            align,
            spacing,
            blanking: blanking != 0,
            angle,
            origin: NumberOrigin::LeftEdge,
        });
    }
    if animated {
        ensure!(
            values.iter().copied().eq(0..files.len() as i32),
            "动画应按播放顺序提供连续的帧，从 0 开始"
        );
        return animation::parse_widget(n, name, page, files);
    }
    // On Shape 31 these three fields are editor metadata. Changing all
    // three independently produced identical records and element anchors.
    // Several exporters write Value_Src="0" together with the real
    // Index_Src. Accept the placeholder, but never hide conflicting sources.
    let fixed = match shape {
        1000 => Some("3031"),
        1001 => {
            ensure!(
                values.len() == 7 && values.iter().copied().eq(0..7),
                "星期图标需要周日到周六的 7 帧，索引应为 0..6"
            );
            Some("2012")
        }
        _ => None,
    };
    let mut src = fixed.map(|v| source(v, "Index_Src")).transpose()?;
    for key in ["Index_Src", "Value_Src"] {
        if let Some(v) = n.attribute(key) {
            let code = source(v, key)?;
            if code != [0, 0] {
                ensure!(
                    src.is_none_or(|p| p == [0, 0] || p == code),
                    "Index_Src 和 Value_Src 或固定图标数据源冲突"
                );
                src = Some(code);
            } else if src.is_none() {
                src = Some(code);
            }
        }
    }
    finish_mapping(&mut files, &mut values, missing.map(resource).transpose()?)?;
    let source = src.context("缺少图集数据源 Index_Src")?;
    Ok(Kind::Atlas {
        files,
        source: Binding::project(n, source)?,
        rotation: motion::Rotation::atlas(n, angle(name)?, source)?,
        values,
        explicit_keys: keyed == Some(true) || missing.is_some(),
    })
}

/// Expand inclusive signed intervals only after checking the total number
/// of generated keys. A range spanning i32::MIN..=i32::MAX must not wrap.
fn group_keys(expression: &str, room: usize) -> Result<Vec<i32>> {
    let mut keys = Vec::new();
    for part in expression.split(',') {
        let (low, high) = part.split_once('/').unwrap_or((part, part));
        let begin = parse::<i32>(low.trim(), "索引起点")?;
        let end = parse::<i32>(high.trim(), "索引终点")?;
        ensure!(begin <= end, "图集区间 {part:?} 方向错误");
        let width = i64::from(end) - i64::from(begin) + 1;
        ensure!(width <= (room - keys.len()) as i64, "展开后图集帧数超限");
        keys.extend(begin..=end);
    }
    Ok(keys)
}
