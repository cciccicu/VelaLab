//! Reader for indexed pages with a style name, preview and optional colors.
//! Both the page stride and the meaning of sections 8 and 9 differ from the
//! standard EasyFace layout. Keep its validation separate. These files
//! share image ranges between pages and do not pad payloads to four bytes.
use super::{
    Detail, Directory, Entry, Extractor, Graphic, Manifest, Record, bitmap, i16_at, text, u16_at,
    u32_at,
};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Serialize)]
pub(super) struct Extras {
    colors: Vec<u32>,
    page_flags: u16,
    unlisted_images: Vec<Unlisted>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    duplicate_apps: Vec<Duplicate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unused_conditions: Vec<UnusedCondition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    localized_title: Vec<Translation>,
}

#[derive(Debug, Serialize)]
struct UnusedCondition {
    offset: usize,
    bytes: usize,
    condition: Detail,
}

#[derive(Debug, Serialize)]
struct Duplicate {
    offset: usize,
    original: usize,
    bytes: usize,
}

#[derive(Debug, Serialize)]
struct Unlisted {
    offset: usize,
    bytes: usize,
    image: Graphic,
}

#[derive(Debug, Serialize)]
pub(super) struct Theme {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    background_image: Option<u32>,
    flags: u32,
    color_indices: Vec<u32>,
    preview_offset: Option<usize>,
    preview: Option<Graphic>,
}

#[derive(Debug, Serialize)]
pub(super) struct Child {
    pub(super) target: u32,
    x: i16,
    y: i16,
}

type Ranges = BTreeMap<usize, (usize, usize)>;
type Images = HashMap<usize, Graphic>;

#[derive(Clone, Copy)]
pub(super) struct Index<'a> {
    pub images: &'a Images,
    pub preview: Option<usize>,
    pub background: Option<u32>,
    pub inherited_app: bool,
    pub s3_lua: bool,
}

fn register(ranges: &mut Ranges, at: usize, len: usize, kind: usize) -> Result<()> {
    if let Some(previous) = ranges.insert(at, (len, kind)) {
        ensure!(
            previous == (len, kind),
            "偏移 0x{at:x} 处共享块的类型或大小不一致"
        );
    }
    Ok(())
}

fn single_size(data: &[u8], at: usize) -> Result<usize> {
    let head = data
        .get(at..at + 12)
        .with_context(|| format!("0x{at:x} 处图片头越界"))?;
    ensure!(
        matches!(
            head[..4],
            [0 | 0x10, 0 | 4, 0, 0] | [0x10, 5, 0, 0] | [6, 4, 0, 0]
        ),
        "0x{at:x} 处不是支持的单张图片"
    );
    let size = 12 + u32_at(head, 8) as usize;
    ensure!(at + size <= data.len(), "偏移 0x{at:x} 处图片越界");
    Ok(size)
}

#[derive(Debug, Serialize)]
pub(super) struct Translation {
    slot: usize,
    language: &'static str,
    value: String,
}

pub(super) fn translations(data: &[u8]) -> Result<Vec<Translation>> {
    ensure!(data.len() >= 8, "多语言记录头被截断");
    // S3 tables can reserve an empty text slot. References that require
    // an actual title still go through preferred().
    let mask = u32_at(data, 0);
    let mut start = 8 + mask.count_ones() as usize * 4;
    ensure!(
        mask >> 31 == 0 && u32_at(data, 4) == 0 && start <= data.len(),
        "多语言标志或长度表无效"
    );
    let mut result = vec![];
    for (slot, &language) in crate::locales::LANGUAGES.iter().enumerate() {
        if mask & (1 << slot) == 0 {
            continue;
        }
        let len = u32_at(data, 8 + 4 * result.len()) as usize;
        ensure!(
            len <= 256 && start + len <= data.len(),
            "多语言 {language} 长度越界"
        );
        let value =
            std::str::from_utf8(&data[start..start + len]).context("多语言文本不是 UTF-8")?;
        ensure!(!value.contains('\0'), "多语言文本带 NUL");
        result.push(Translation {
            slot,
            language,
            value: value.to_owned(),
        });
        start += len;
    }
    ensure!(start == data.len(), "多语言记录尾有多余数据");
    Ok(result)
}

fn preferred(values: &[Translation]) -> Result<&str> {
    values
        .iter()
        .map(|s| s.value.as_str())
        .find(|s| !s.is_empty())
        .context("所有语言的名称均为空")
}

pub(super) fn parse(data: &[u8], emit: &mut Option<&mut Extractor<'_>>) -> Result<Manifest> {
    let count = usize::from(data[28]);
    let flags = u16_at(data, 30);
    let layout = u32_at(data, 20);
    let choices = if flags & 1 == 0 {
        ensure!(data[29] == 0, "页面数超过 255");
        u32_at(data, 24) as usize
    } else {
        // Album pages keep the palette length in the upper count byte.
        ensure!(
            data[29] != 0 && u32_at(data, 24) == 0 && layout == 0x10000,
            "相册配色字段无效"
        );
        usize::from(data[29])
    };
    let legacy = u32_at(data, 12) == 0x800;
    let preview_offset = u32_at(data, 32) as usize;
    ensure!(
        (1..=255).contains(&count) && choices <= 32,
        "页面数 {count} 或配色数 {choices} 无效"
    );
    ensure!(
        u32_at(data, 8) == 0
            && matches!(u32_at(data, 12), 0 | 0x800)
            && u32_at(data, 36) == 0
            && flags & !0x167 == 0,
        "未知的扩展页面标志"
    );
    let watchface_id = text(&data[40..104])?;
    super::validate_id(watchface_id)?;
    let mut ranges = Ranges::new();
    let mut localized_title = vec![];
    let title = if u32_at(data, 104) == u32::MAX {
        ensure!(
            u32_at(data, 108) == 0x06000000 && u32_at(data, 112) == 0 && data[124..168] == [0; 44],
            "多语言标题引用无效"
        );
        let at = u32_at(data, 116) as usize;
        let len = u32_at(data, 120) as usize;
        let block = data.get(at..at + len).context("多语言标题越界")?;
        register(&mut ranges, at, len, 6)?;
        localized_title = translations(block)?;
        preferred(&localized_title)?
    } else {
        text(&data[104..168])?
    };
    let start = 168 + choices * 4;
    let kinds = if u32_at(data, 16) >= 0x900 { 12 } else { 10 };
    let name = 8 + kinds * 8;
    let compact = layout == 0x20102
        && kinds == 10
        && choices == 0
        && count == 1
        && flags == 0
        && u32_at(data, 168) == 0
        && u32_at(data, 180) == 256;
    let indices = if compact { name } else { name + 72 };
    // The first section follows the final page header. Its offset is
    // authoritative: each page can list a different selection of colors.
    ensure!(
        start + indices * count <= data.len(),
        "配色或扩展页面头被截断"
    );
    let tables = u32_at(data, start + 12) as usize;
    ensure!(
        (start + indices * count..=data.len()).contains(&tables),
        "页面目录起点越界"
    );
    let mut headers = &data[start..tables];
    let colors = (0..choices).map(|i| u32_at(data, 168 + 4 * i)).collect();
    let mut cursor = tables;
    let mut dirs = Vec::<(Directory<'_>, Theme)>::new();
    let mut frame_count = 0;
    for i in 0..count {
        let header = headers
            .get(..indices)
            .with_context(|| format!("主题页 {} 的页面头被截断", i + 1))?;
        let flags = if compact {
            0
        } else {
            u32_at(header, name + 68)
        };
        let slots = (flags >> 2) as usize;
        ensure!(
            flags & 2 == 0 && slots <= choices,
            "主题页 {} 配色数或标志无效",
            i + 1
        );
        let (page, rest) = headers
            .split_at_checked(indices + 4 * slots)
            .context("主题配色索引被截断")?;
        headers = rest;
        let mut parse_page = || -> Result<(Directory<'_>, Theme)> {
            ensure!(
                compact
                    || (matches!(page[3], 0x80 | 0x82)
                        && (page[3] != 0x80 || u32_at(page, 0) == 0x80000000)
                        && u32_at(page, name + 64) == 0),
                "未知扩展页面布局"
            );
            let at = u32_at(page, 4) as usize;
            let background_image = (page[3] == 0x82).then(|| u32_at(page, 0) & 0x7fff_ffff);
            ensure!(
                if flags & 1 != 0 {
                    at == 0
                } else {
                    at != 0 || background_image.is_some()
                },
                "主题标志和预览指针不符"
            );
            ensure!(
                i != 0 || (at == preview_offset && at != 0),
                "首页与总预览指针不符"
            );
            let color_indices: Vec<_> = (0..slots).map(|i| u32_at(page, indices + 4 * i)).collect();
            ensure!(
                color_indices.iter().all(|&n| (n as usize) < choices),
                "配色表索引越界"
            );
            let mut mask = 0u32;
            for &index in &color_indices {
                ensure!(mask & (1 << index) == 0, "配色表索引 {index} 重复");
                mask |= 1 << index;
            }
            let primary_color = color_indices.first().copied().unwrap_or(0);
            let theme = Theme {
                background_image,
                name: if compact {
                    String::new()
                } else {
                    text(&page[name..name + 64])?.into()
                },
                flags,
                color_indices,
                preview_offset: (at != 0).then_some(at),
                preview: None,
            };
            let mut dir = Directory {
                primary_color,
                format_version: u32_at(data, 16),
                lua_taps: false,
                entries: BTreeMap::new(),
                counts: vec![0; kinds],
                holes: 0,
            };
            for kind in 0..kinds {
                let n = u32_at(page, 8 + kind * 8) as usize;
                let offset = u32_at(page, 12 + kind * 8) as usize;
                ensure!(
                    // Older S3 directories leave unused table pointers null.
                    (offset == cursor || (n == 0 && offset == 0 && legacy))
                        && n <= 65535
                        && cursor + 16 * n <= data.len()
                        && (cursor - tables) / 16 + n <= 65535,
                    "第 {kind} 表偏移或条目数异常"
                );
                ensure!(n == 0 || matches!(kind, 0 | 2..=10), "不支持第 {kind} 表");
                dir.counts[kind] = n;
                for row in data[cursor..cursor + 16 * n].chunks_exact(16) {
                    let id = u32_at(row, 0);
                    let at = u32_at(row, 8) as usize;
                    let len = u32_at(row, 12) as usize;
                    ensure!(
                        (id >> 24) as usize == kind && u32_at(row, 4) == 0,
                        "第 {kind} 表编号或标记无效"
                    );
                    ensure!(len >= 4 && at + len <= data.len(), "0x{id:08x} 记录越界");
                    let block = &data[at..at + len];
                    if matches!(kind, 2 | 3) {
                        ensure!(
                            len >= 12 && matches!(block[0], 0 | 6 | 16),
                            "0x{id:08x} 图片格式不支持"
                        );
                        frame_count += if kind == 3 { block[1] as usize } else { 1 };
                        ensure!(frame_count <= 131072, "扩展页面引用的总帧数过多");
                    }
                    register(&mut ranges, at, len, kind)?;
                    ensure!(
                        dir.entries.insert(id, Entry { at, data: block }).is_none(),
                        "重复记录 0x{id:08x}"
                    );
                }
                cursor += 16 * n;
            }
            if choices != 0 {
                verify_colors(&dir, choices, mask)?;
            }
            if let Some(id) = background_image {
                dir.target(id, &[2])?;
            }
            Ok((dir, theme))
        };
        dirs.push(parse_page().with_context(|| format!("主题页 {}", i + 1))?);
    }
    ensure!(headers.is_empty(), "样式目录前有未声明的额外数据");
    for (_, theme) in &dirs {
        if let Some(at) = theme.preview_offset {
            let size = single_size(data, at)?;
            // S3 Lua faces also index their preview as a normal image, with
            // a four-byte trailer included in the directory length.
            if !legacy || ranges.get(&at) != Some(&(size + 4, 2)) {
                register(&mut ranges, at, size, 2)?;
            }
        }
    }
    let mut images = Images::new();
    let mut unlisted_images = vec![];
    let mut duplicate_apps = vec![];
    let mut unused_conditions = Vec::new();
    let mut apps = HashMap::new();
    let mut previous = None;
    for (&at, &(len, kind)) in &ranges {
        ensure!(at >= cursor, "0x{at:x} 处扩展记录发生重叠");
        // Stock themes sometimes repeat the same script outside a table.
        // Only accept exact copies of listed records. Never extract the
        // unlisted copy or treat its path as another entry point.
        while cursor < at {
            ensure!(
                unlisted_images.len() + duplicate_apps.len() + unused_conditions.len() < 4096,
                "未列出的资源过多"
            );
            // Some v9 files keep a final unused expression directly after
            // the condition table. It must account for the entire gap.
            if previous == Some(10)
                && let Ok(condition) = super::condition::read(&data[cursor..at])
            {
                unused_conditions.push(UnusedCondition {
                    offset: cursor,
                    bytes: at - cursor,
                    condition,
                });
                break;
            }
            if at - cursor >= 20 && data[cursor + 3] != 0 {
                let bytes =
                    20 + data[cursor + 3] as usize + (u32_at(data, cursor) & 0xffffff) as usize;
                if cursor + bytes <= at
                    && let Some(&original) = apps.get(&data[cursor..cursor + bytes])
                {
                    duplicate_apps.push(Duplicate {
                        offset: cursor,
                        original,
                        bytes,
                    });
                    cursor += bytes;
                    continue;
                }
            }
            let size = single_size(data, cursor)?;
            ensure!(cursor + size <= at, "未列出的图片与目录记录重叠");
            let path = format!("unlisted/{cursor:08x}");
            let image = bitmap::read(
                &data[cursor..cursor + size],
                &path,
                bitmap::Block::Image,
                emit,
            )?;
            unlisted_images.push(Unlisted {
                offset: cursor,
                bytes: size,
                image,
            });
            cursor += size;
        }
        if kind == 5 {
            apps.insert(&data[at..at + len], at);
        }
        if matches!(kind, 2 | 3) {
            let stem = if at == preview_offset {
                "preview".to_string()
            } else {
                format!("media/{at:08x}")
            };
            let mut block = &data[at..at + len];
            if legacy && kind == 2 && single_size(data, at)? + 4 == len {
                ensure!(block[len - 4..] == [0; 4], "图片尾部的保留位非零");
                block = &block[..len - 4];
            }
            let encoding = match (kind, legacy) {
                (3, true) => bitmap::Block::AlignedAtlas,
                (3, false) => bitmap::Block::Atlas,
                _ => bitmap::Block::Image,
            };
            let image = bitmap::read(block, &stem, encoding, emit)
                .with_context(|| format!("解析扩展图片 0x{at:x}"))?;
            images.insert(at, image);
        }
        previous = Some(kind);
        cursor = at + len;
    }
    ensure!(cursor == data.len(), "扩展文件尾有未引用数据");
    let mut pages = vec![];
    let mut shared_app = Vec::new();
    for (index, (dir, mut theme)) in dirs.into_iter().enumerate() {
        if let Some(at) = theme.preview_offset {
            theme.preview = Some(images.get(&at).context("主题预览图缺失")?.clone());
        }
        let mode = if theme.flags & 1 != 0 {
            "aod"
        } else {
            "normal"
        };
        let path = match (index, mode) {
            (0, _) | (1, "aod") => mode.to_owned(),
            _ => format!("theme-{index:02}"),
        };
        // Only accept an entry-less app directory when this S3 AOD
        // points at exactly the same script table as its normal page.
        let mut inherited_app = false;
        if legacy {
            let app = dir
                .entries
                .iter()
                .filter(|(id, _)| *id >> 24 == 5)
                .map(|(&id, e)| (id, e.at, e.data.len()))
                .collect::<Vec<_>>();
            if mode == "normal" {
                shared_app = app;
            } else {
                inherited_app = !app.is_empty() && app == shared_app;
            }
        }
        let context = Index {
            images: &images,
            preview: theme.preview_offset,
            background: theme.background_image,
            inherited_app,
            s3_lua: legacy,
        };
        let mut page = dir
            .read(&path, false, Some(context), emit)
            .with_context(|| format!("样式 {:?} 第 {} 页", theme.name, index + 1))?;
        check_groups(&page.records)?;
        page.mode = mode.to_owned();
        page.theme = Some(theme);
        pages.push(page);
    }
    let preview = images
        .remove(&preview_offset)
        .context("扩展文件缺少预览图")?;
    let preview_size_candidates = super::PROFILES
        .iter()
        .filter(|p| p.preview_sizes.contains(&(preview.width, preview.height)))
        .map(|p| p.device_type)
        .collect();
    Ok(Manifest {
        watchface_id: watchface_id.into(),
        device_type: None,
        title: (!title.is_empty()).then(|| title.to_owned()),
        bytes: data.len(),
        version: u32_at(data, 4),
        format_version: u32_at(data, 16),
        page_flags: flags,
        preview_offset: Some(preview_offset),
        preview: Some(preview),
        preview_size_candidates,
        pages,
        extended: Some(Extras {
            colors,
            page_flags: flags,
            unlisted_images,
            duplicate_apps,
            unused_conditions,
            localized_title,
        }),
    })
}

// Fixed thumbnails may have only the base entry. If any alternate exists
// the selected image or atlas must be addressable in every color.
fn verify_colors(dir: &Directory<'_>, choices: usize, selected: u32) -> Result<()> {
    let mut families = HashMap::<u32, u32>::new();
    for (&id, entry) in &dir.entries {
        if !matches!(id >> 24, 2 | 3) {
            continue;
        }
        let variant = (id >> 19) & 31;
        let base = id & !0x00f8_0000;
        ensure!((variant as usize) < choices, "0x{id:08x} 配色编号越界");
        let primary = dir
            .entries
            .get(&base)
            .or_else(|| dir.entries.get(&(base | dir.primary_color << 19)))
            .with_context(|| format!("缺少基本配色 0x{base:08x}"))?;
        ensure!(
            // Imported themes can change the glyph bearings and frame
            // bounds between colors. Validate the frame mapping here.
            id >> 24 != 3 || primary.data[1] == entry.data[1],
            "0x{id:08x} 的配色帧数不一致"
        );
        *families.entry(base).or_default() |= 1 << variant;
    }
    for (base, mask) in families {
        ensure!(
            mask == 1 || mask == selected || (selected == 0 && mask & 1 != 0),
            "0x{base:08x} 配色图像不齐全"
        );
    }
    Ok(())
}

pub(super) fn group(dir: &Directory<'_>, id: u32, b: &[u8]) -> Result<Detail> {
    Ok(match id >> 24 {
        8 => {
            let n = u16_at(b, 0) as usize;
            let mode = u16_at(b, 2);
            if mode == 0x30 && n == 0 {
                ensure!(
                    b.len() == 12 && u32_at(b, 8) == 0,
                    "页面控制项被截断或保留字段异常"
                );
                return Ok(Detail::PageControl { code: u32_at(b, 4) });
            }
            ensure!((1..=256).contains(&n), "选项数目不符");
            if mode == 0x70 && dir.format_version >= 0x900 {
                return super::condition::switch(dir, n, b);
            }
            let end = 4 + n * 4;
            let mut positions = vec![];
            let metadata = match mode {
                0 if b.len() == end => None,
                _ if b[2] == 1 && b[3] != 0 => {
                    ensure!(b.len() == end + usize::from(b[3]) * 4, "位置表长度不符");
                    for entry in b[end..].chunks_exact(4) {
                        let xy = u32_at(entry, 0);
                        ensure!(xy >> 20 == 0, "位置坐标保留位异常");
                        positions.push(((xy & 1023) as u16, (xy >> 10) as u16));
                    }
                    None
                }
                0x60 if n == 1 && b.len() == end => None,
                2 if dir.format_version >= 0x900 && b.len() == end + 8 => {
                    Some([u32_at(b, end), u32_at(b, end + 4)])
                }
                _ => bail!("选项数目或模式 0x{mode:04x} 不符"),
            };
            let mut targets = Vec::with_capacity(n);
            for child in b[4..end].chunks_exact(4) {
                let id = u32_at(child, 0);
                dir.target(id, &[9])?;
                targets.push(id);
            }
            Detail::Options {
                mode,
                targets,
                metadata,
                positions,
            }
        }
        9 => {
            ensure!(b.len() >= 44, "分组头被截断");
            let (name, name_ref) = if u32_at(b, 0) == u32::MAX {
                let id = u32_at(b, 4);
                ensure!(b[8..36] == [0; 28], "多语言分组名称保留位无效");
                (
                    preferred(&translations(dir.target(id, &[6])?)?)?.to_owned(),
                    Some(id),
                )
            } else {
                (text(&b[..36])?.to_owned(), None)
            };
            let thumb = u32_at(b, 36);
            if thumb != 0 {
                dir.target(thumb, &[2])?;
            }
            let n = b[40] as usize;
            let flags = u16_at(b, 42);
            let stride = if dir.format_version >= 0x900 { 12 } else { 8 };
            let end = 44 + stride * n;
            let mut next = end;
            ensure!(end <= b.len(), "分组子元素数不符");
            let mut field = |mask| -> Result<Option<u32>> {
                if flags & mask == 0 {
                    return Ok(None);
                }
                ensure!(next + 4 <= b.len(), "分组标志 0x{mask:04x} 的字段被截断");
                let v = u32_at(b, next);
                next += 4;
                Ok(Some(v))
            };
            let focus = field(4)?;
            let dimensions = field(0x1000)?;
            // A dedicated hit rectangle may omit all painted children.
            ensure!(
                n > 0
                    || (flags == 0 && name_ref.is_some() && thumb == 0)
                    || (flags & 0xf00f == 0x1003
                        && dimensions.is_some_and(|d| d >> 16 != 0 && d & 0xffff != 0)),
                "空分组没有有效点击区域"
            );
            let parameter = field(0x2000)?;
            let layout = field(0x4000)?;
            let extra = field(0x8000)?;
            let text_ref = if extra == Some(1) && b.len() == next + 4 {
                let id = u32_at(b, next);
                dir.target(id, &[6])?;
                next += 4;
                Some(id)
            } else {
                None
            };
            // Route 255 uses a padded application name, not a system shortcut.
            let app_name = if flags & 0x0ff3 == 0x0ff3 {
                ensure!(next + 4 <= b.len(), "分组应用名称长度缺失");
                let len = u32_at(b, next) as usize;
                next += 4;
                ensure!(
                    (1..=256).contains(&len) && next + len == b.len(),
                    "分组应用名称越界"
                );
                let value = text(&b[next..])?;
                ensure!(!value.is_empty(), "分组应用名称为空");
                next += len;
                Some(value.to_owned())
            } else {
                None
            };
            ensure!(
                next == b.len() && focus.is_some() == (thumb != 0),
                "分组标志 0x{flags:04x} 与记录长度或缩略图不符"
            );
            if let Some(id) = focus {
                dir.target(id, &[2])?;
            }
            let mut children = Vec::with_capacity(n);
            for item in b[44..end].chunks_exact(stride) {
                ensure!(stride == 8 || u32_at(item, 8) == 0, "分组子项保留字段异常");
                let target = u32_at(item, 4);
                dir.target(target, &[2, 4, 7, 9])?;
                children.push(Child {
                    target,
                    x: i16_at(item, 0),
                    y: i16_at(item, 2),
                });
            }
            Detail::Group {
                name,
                name_ref,
                image: (thumb != 0).then_some(thumb),
                flags,
                focus,
                width: dimensions.map(|d| (d >> 16) as u16),
                height: dimensions.map(|d| d as u16),
                children,
                category: b[41],
                parameter,
                extra,
                text_ref,
                app_name,
                layout,
            }
        }
        k => bail!("不支持的扩展表 {k}"),
    })
}

fn check_groups(records: &[Record]) -> Result<()> {
    let groups: HashMap<u32, &[Child]> = records
        .iter()
        .filter_map(|record| match &record.detail {
            Detail::Group { children, .. } => Some((record.id, children.as_slice())),
            _ => None,
        })
        .collect();
    fn visit(
        id: u32,
        groups: &HashMap<u32, &[Child]>,
        path: &mut HashSet<u32>,
        seen: &mut HashSet<u32>,
    ) -> Result<()> {
        if seen.contains(&id) {
            return Ok(());
        }
        ensure!(
            path.len() < 64 && path.insert(id),
            "分组 0x{id:08x} 有环或层级过深"
        );
        for c in groups
            .get(&id)
            .context("分组引用不存在")?
            .iter()
            .filter(|c| groups.contains_key(&c.target))
        {
            visit(c.target, groups, path, seen)?;
        }
        path.remove(&id);
        seen.insert(id);
        Ok(())
    }
    let mut path = HashSet::new();
    let mut seen = HashSet::new();
    for &id in groups.keys() {
        visit(id, &groups, &mut path, &mut seen)?;
    }
    Ok(())
}
