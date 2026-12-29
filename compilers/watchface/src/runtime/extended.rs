//! Reader for indexed pages with shared resources and optional style names.
//! Both the page stride and the meaning of sections 8 and 9 differ from the
//! standard EasyFace layout. Keep its validation separate. These files
//! share image ranges between pages and do not pad payloads to four bytes.
mod directory;
mod headers;
pub(super) use headers::Tables;

use super::{
    Detail, Directory, Entry, Extractor, Graphic, Manifest, Record, bitmap,
    groups::{Child, Group, Options},
    text, u16_at, u32_at,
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
    unindexed_ranges: Vec<Unindexed>,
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
struct Unindexed {
    offset: usize,
    bytes: usize,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recolor_images: Vec<u32>,
    preview_offset: Option<usize>,
    preview: Option<Graphic>,
}

type Ranges = BTreeMap<usize, (usize, usize)>;
type Images = HashMap<usize, Graphic>;

#[derive(Clone, Copy)]
pub(super) struct Index<'a> {
    pub images: &'a Images,
    pub preview: Option<usize>,
    pub background: Option<u32>,
    pub title: Option<usize>,
    pub inherited_app: bool,
    pub padded_lua: bool,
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
    // The record is decoded by bitmap::read, just like listed pictures.
    // Here we only need the range to check coverage and aliases.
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
    // Lua directories may include the final word's zero fill.
    ensure!(
        start == data.len()
            || (start.next_multiple_of(4) == data.len() && data[start..].iter().all(|&b| b == 0)),
        "多语言记录尾有多余数据"
    );
    Ok(result)
}

fn preferred(values: &[Translation]) -> Result<&str> {
    values
        .iter()
        .map(|s| s.value.as_str())
        .find(|s| !s.is_empty())
        .context("所有语言的名称均为空")
}

pub(super) fn parse(
    data: &[u8],
    form: Tables,
    emit: &mut Option<&mut Extractor<'_>>,
) -> Result<Manifest> {
    let flags = u16_at(data, 30);
    let legacy = u32_at(data, 12) == 0x800;
    let preview_offset = u32_at(data, 32) as usize;
    ensure!(
        u32_at(data, 8) == 0
            && matches!(u32_at(data, 12), 0 | 0x800)
            && u32_at(data, 36) == 0
            && flags & !0x167 == 0,
        "未知的扩展页面标志"
    );
    let watchface_id = super::header_id(data)?;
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
    let directory::Book {
        dirs,
        colors,
        payloads,
    } = directory::read(data, form, ranges)?;
    let title = (!title.is_empty()).then(|| title.to_owned());
    let mut extras = Extras {
        colors,
        page_flags: flags,
        unlisted_images: vec![],
        duplicate_apps: vec![],
        unindexed_ranges: vec![],
        unused_conditions: vec![],
        localized_title,
    };
    let mut images = read_media(data, payloads, &mut extras, emit)?;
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
        // Padded Lua files can have an AOD or a resource-only page
        // referencing exactly the same files as the preceding main page.
        let mut inherited_app = false;
        if legacy {
            let app = dir
                .entries
                .iter()
                .filter(|(id, _)| *id >> 24 == 5)
                .map(|(&id, e)| (id, e.at, e.data.len()))
                .collect::<Vec<_>>();
            if mode == "normal" && dir.counts[0] != 0 {
                shared_app = app;
            } else {
                inherited_app = !app.is_empty() && app == shared_app;
            }
        }
        let context = Index {
            images: &images,
            preview: theme.preview_offset,
            background: theme.background_image,
            title: (!extras.localized_title.is_empty()).then(|| u32_at(data, 116) as usize),
            inherited_app,
            padded_lua: legacy,
        };
        let mut page = dir
            .read(&path, false, Some(context), emit)
            .with_context(|| format!("样式 {:?} 第 {} 页", theme.name, index + 1))?;
        check_groups(&page.records)?;
        // Mode 5 alone also occurs on S3 without any swatches. Only
        // identify recolorable blocks when the file has a global table.
        if data[29] != 0 {
            for row in &page.records {
                if let Detail::Image { image } | Detail::Atlas { image } = &row.detail
                    && image.compression == 5
                {
                    theme.recolor_images.push(row.id);
                }
            }
        }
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
        title,
        bytes: data.len(),
        version: u32_at(data, 4),
        format_version: u32_at(data, 16),
        page_flags: flags,
        preview_offset: Some(preview_offset),
        preview: Some(preview),
        preview_size_candidates,
        pages,
        extended: Some(extras),
    })
}

fn read_media(
    data: &[u8],
    payloads: directory::Payloads,
    extras: &mut Extras,
    emit: &mut Option<&mut Extractor<'_>>,
) -> Result<Images> {
    let mut images = Images::new();
    let Extras {
        unlisted_images,
        duplicate_apps,
        unindexed_ranges,
        unused_conditions,
        ..
    } = extras;
    let directory::Payloads {
        ranges,
        start: mut cursor,
        unindexed_limit: mut shared_bytes,
    } = payloads;
    let legacy = u32_at(data, 12) == 0x800;
    let preview_offset = u32_at(data, 32) as usize;
    let mut apps = HashMap::new();
    // Word-aligned Vela exports exclude padding from record sizes,
    // including the last preview. Only accept the exact zero fill.
    let padding = |end: usize, next: usize| {
        extras.page_flags & 0x20 != 0
            && end.next_multiple_of(4) == next
            && data[end..next].iter().all(|&b| b == 0)
    };
    let mut previous = None;
    for (&at, &(len, kind)) in &ranges {
        ensure!(at >= cursor, "0x{at:x} 处扩展记录发生重叠");
        // Stock themes sometimes repeat the same script outside a table.
        // Only accept exact copies of listed records. Never extract the
        // unlisted copy or treat its path as another entry point.
        while cursor < at && !padding(cursor, at) {
            ensure!(
                unlisted_images.len()
                    + duplicate_apps.len()
                    + unindexed_ranges.len()
                    + unused_conditions.len()
                    < 4096,
                "未列出的资源过多"
            );
            // Old exporters sometimes point a later style back to the
            // original draw list, leaving its private copy and assets in
            // the file. Keep those spans opaque and never extract them.
            // Aliased blocks bound the amount of unused space.
            if at - cursor <= shared_bytes {
                let bytes = at - cursor;
                shared_bytes -= bytes;
                unindexed_ranges.push(Unindexed {
                    offset: cursor,
                    bytes,
                });
                break;
            }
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
    ensure!(
        cursor == data.len() || padding(cursor, data.len()),
        "扩展文件尾有未引用数据"
    );

    Ok(images)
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
            ensure!(b.len() >= 4, "选项头被截断");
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
            let slot = Options::read(b, dir.format_version >= 0x900)?;
            for &id in &slot.targets {
                dir.target(id, &[9])?;
            }
            Detail::Options(slot)
        }
        9 => {
            let mut group = Group::read(b, dir.format_version >= 0x900)?;
            if let Some(id) = group.name_ref {
                group.name = preferred(&translations(dir.target(id, &[6])?)?)?.to_owned();
            }
            if let Some(id) = group.text_ref {
                dir.target(id, &[6])?;
            }
            for image in group
                .image
                .into_iter()
                .chain(group.focus)
                .chain(group.alternate_image)
            {
                dir.target(image, &[2])?;
            }
            for child in &group.children {
                dir.target(child.target, &[2, 4, 7, 9])?;
            }
            Detail::Group(group)
        }
        k => bail!("不支持的扩展表 {k}"),
    })
}

fn check_groups(records: &[Record]) -> Result<()> {
    let groups: HashMap<u32, &[Child]> = records
        .iter()
        .filter_map(|record| match &record.detail {
            Detail::Group(group) => Some((record.id, group.children.as_slice())),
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
