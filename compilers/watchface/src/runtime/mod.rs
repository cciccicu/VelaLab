//! Independent, bounds-checked reader for raw .face and resource.bin files.
//! Does not look at a project, a filename, the writer's in-memory graph or .info.
pub(crate) mod bitmap;
mod condition;
pub(crate) use condition::slot_storage_len;
mod extended;
pub(crate) mod groups;
use groups::{Group, Options};
pub(crate) mod label;
pub(crate) mod property;
use property::{Property, Storage};
mod taps;

use super::{files, profiles::PROFILES};
use anyhow::{Context, Result, bail, ensure};
use bitmap::Graphic;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

pub type Extractor<'a> = dyn FnMut(&str, Option<(u16, u16)>, &[u8]) -> Result<()> + 'a;

#[derive(Debug, Serialize)]
pub struct Manifest {
    pub watchface_id: String,
    pub device_type: Option<u32>,
    pub title: Option<String>,
    pub bytes: usize,
    pub version: u32,
    pub format_version: u32,
    pub page_flags: u16,
    pub preview_offset: Option<usize>,
    pub preview: Option<Graphic>,
    pub preview_size_candidates: Vec<u32>,
    pub pages: Vec<PageInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extended: Option<extended::Extras>,
}

#[derive(Debug, Serialize)]
pub struct PageInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    background_color: Option<String>,
    mode: String,
    counts: Vec<usize>,
    records: Vec<Record>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<extended::Theme>,
}
#[derive(Debug, Serialize)]
pub struct Record {
    id: u32,
    offset: usize,
    bytes: usize,
    #[serde(flatten)]
    detail: Detail,
}

#[derive(Debug, Serialize)]
struct AnimationClip {
    atlas: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pause_frame: Option<u8>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Detail {
    SharedImage {
        page: usize,
    },
    ReservedElement,
    Element {
        target: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_index: Option<u32>,
        x: i16,
        y: i16,
    },
    Image {
        image: Graphic,
    },
    Atlas {
        image: Graphic,
    },
    Animation {
        clips: Vec<AnimationClip>,
        interval_ms: u16,
        repeat: u32,
    },
    AppFile {
        path: String,
        content_bytes: usize,
    },
    SystemText(label::Label),
    PageControl {
        code: u32,
    },
    Options(Options),
    Switch {
        cases: Vec<condition::Case>,
    },
    Condition {
        all: bool,
        terms: Vec<condition::Term>,
    },
    Translations {
        values: Vec<extended::Translation>,
    },
    Group(Group),
    Button {
        key: String,
        kind: u16,
        route: u16,
        image: u32,
        width: u16,
        height: u16,
    },
    #[serde(untagged)]
    Widget(Property),
}

// All fixed-field reads are relative to a slice whose minimum length was
// checked at the enclosing structure boundary.
fn u16_at(data: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([data[i], data[i + 1]])
}
fn i16_at(data: &[u8], i: usize) -> i16 {
    u16_at(data, i) as i16
}
fn u32_at(data: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]])
}

pub fn validate_id(s: &str) -> Result<()> {
    ensure!(
        (1..=12).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()),
        "表盘 ID 必须是 1 至 12 位十进制数字"
    );
    Ok(())
}

/// The stock Watch S5 stores decimal IDs as C strings. Its default
/// AOD has ASCII zero padding after the terminator in the 12-byte slot.
fn header_id(data: &[u8]) -> Result<&str> {
    let slot = &data[40..104];
    let end = slot.iter().position(|&b| b == 0).unwrap_or(slot.len());
    let id = std::str::from_utf8(&slot[..end]).context("表盘 ID 不是有效的 UTF-8")?;
    validate_id(id)?;
    ensure!(
        slot[end..12].iter().all(|&b| b == 0 || b == b'0') && slot[12..].iter().all(|&b| b == 0),
        "表盘 ID 填充无效"
    );
    Ok(id)
}

fn text(field: &[u8]) -> Result<&str> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    ensure!(field[end..].iter().all(|&v| v == 0), "文本槽中有内嵌 NUL");
    std::str::from_utf8(&field[..end]).context("文本不是有效的 UTF-8")
}

struct Entry<'a> {
    at: usize,
    data: &'a [u8],
}
struct Directory<'a> {
    primary_color: u32,
    format_version: u32,
    lua_taps: bool,
    entries: BTreeMap<u32, Entry<'a>>,
    counts: Vec<usize>,
    holes: usize,
}

pub fn parse(data: &[u8], mut emit: Option<&mut Extractor<'_>>) -> Result<Manifest> {
    ensure!(
        !data.starts_with(b"PK\x03\x04"),
        "这是 ZIP 分发容器，请先检查其中的 resource.bin"
    );
    ensure!(
        (256..=files::MAX_FACE).contains(&data.len()),
        "运行时文件的长度无效或文件头被截断"
    );
    ensure!(u32_at(data, 0) == 0x1234a55a, "表盘魔数应为 5A A5 34 12");
    let version = u32_at(data, 4);
    let format_version = u32_at(data, 16);
    ensure!(
        matches!(format_version, 0x800 | 0x900 | 0x903),
        "不支持格式版本 0x{format_version:x}"
    );
    let count = u16_at(data, 28) as usize;
    let layout = u32_at(data, 20);
    if let Some(form) = extended::Tables::select(data) {
        ensure!(
            matches!(
                layout,
                0 | 1 | 0x10000 | 0x10001 | 0x20000 | 0x20006 | 0x20100 | 0x20102
            ),
            "未知样式布局 0x{layout:x}"
        );
        return extended::parse(data, form, &mut emit).context("检查扩展样式页面");
    }
    ensure!((1..=255).contains(&count), "不支持的页面数 {count}");
    let preview_offset = u32_at(data, 32) as usize;
    // Unpadded one-page Band 10 Pro files use both the indexed header and
    // bit 31 of the page word. Do not relax normal alignment checks.
    let compact = count == 1
        && format_version == 0x800
        && u32_at(data, 20) == 0x10000
        && u32_at(data, 168) == 0x80000000;
    ensure!(
        (compact || preview_offset.is_multiple_of(4)) && preview_offset + 12 <= data.len(),
        "预览图偏移 0x{preview_offset:x} 越界或未对齐"
    );
    ensure!(
        data[8..16] == [0; 8]
            && matches!(u32_at(data, 20), 0 | 0x10000)
            && data[24..28] == [0; 4]
            && data[36..40] == [0; 4],
        "不支持此扩展文件头或保留位异常"
    );
    let page_flags = u16_at(data, 30);
    ensure!(
        matches!(
            (count, page_flags),
            (1, 0) | (2, 0 | 2 | 4 | 6) | (3..=255, 0 | 2 | 6)
        ),
        "页面标志和屏幕数不匹配"
    );
    let watchface_id = header_id(data)?.to_owned();
    let name = text(&data[104..168]).context("标题")?;
    let title = (!name.is_empty()).then(|| name.to_owned());
    let lua_taps = taps::detect(data, count, preview_offset);
    let (directories, mut ranges) = directories(data, count, preview_offset, compact, lua_taps)?;
    if lua_taps {
        taps::validate(&directories).context("检查多样式 Lua 点击区域")?;
    }
    let raw = &data[preview_offset..];
    let length = 12 + u32_at(raw, 8) as usize;
    let preview_data = raw.get(..length).context("预览图数据被截断")?;
    ranges.push((preview_offset, preview_offset + length));
    check_layout(data, ranges, compact)?;
    let preview = bitmap::read(preview_data, "preview", bitmap::Block::Image, &mut emit)
        .context("检查预览图")?;
    ensure!(
        if compact {
            preview.format == 0x10
        } else {
            u32_at(data, 20) == 0
        },
        "预览图格式与文件头不符"
    );
    let preview_size_candidates = PROFILES
        .iter()
        .filter(|p| p.preview_sizes.contains(&(preview.width, preview.height)))
        .map(|p| p.device_type)
        .collect();
    let mut pages = Vec::new();
    for (i, dir) in directories.iter().enumerate() {
        let mode = match i {
            0 => String::from("normal"),
            1 if page_flags & 4 != 0 => String::from("aod"),
            // Legacy headers with zero flags do not distinguish a second
            // normal page from AOD. Do not invent this missing information.
            _ if page_flags == 0 => format!("page-{i:02}"),
            _ => format!("theme-{i:02}"),
        };
        let page = dir
            .read(&mode, compact, None, &mut emit)
            .with_context(|| format!("第 {} 屏 {mode}", i + 1))?;
        pages.push(page);
    }
    Ok(Manifest {
        watchface_id,
        device_type: None,
        title,
        bytes: data.len(),
        version,
        format_version,
        page_flags,
        preview_offset: Some(preview_offset),
        preview: Some(preview),
        preview_size_candidates,
        pages,
        extended: None,
    })
}

// Some Lua packers place a page's tables after another page's payload,
// or leave the unused table cursors at zero. Prove complete coverage by
// accounting for each occupied table and payload independently.
type Ranges = Vec<(usize, usize)>;
fn directories(
    data: &[u8],
    count: usize,
    preview: usize,
    compact: bool,
    lua_taps: bool,
) -> Result<(Vec<Directory<'_>>, Ranges)> {
    let header = 168 + 88 * count;
    ensure!(header <= data.len(), "页面头被截断");
    let mut result: Vec<Directory<'_>> = vec![];
    let mut ranges = vec![(0, header)];
    let mut total = 0;
    let mut next_id = [0usize; 10];
    let mut frames = 0;
    for i in 0..count {
        let page = &data[168 + i * 88..][..88];
        ensure!(
            compact || matches!(u32_at(page, 0), 0 | 0x02000000),
            "第 {} 屏标志未知",
            i + 1
        );
        let expected = if i == 0 {
            preview as u32
        } else if lua_taps {
            0
        } else {
            u32::MAX
        };
        ensure!(u32_at(page, 4) == expected, "第 {} 屏预览图引用无效", i + 1);
        let mut entries = BTreeMap::new();
        let mut counts = vec![0usize; 10];
        let mut holes = 0;
        let first_table = u32_at(page, 12) as usize;
        let mut cursor = first_table;
        for kind in 0..10 {
            let n = u32_at(page, 8 + kind * 8) as usize;
            let offset = u32_at(page, 12 + kind * 8) as usize;
            if n == 0 {
                ensure!(
                    offset == 0 || offset == first_table || offset == cursor,
                    "第 {} 屏第 {kind} 空表游标无效",
                    i + 1
                );
                continue;
            }
            total += n;
            ensure!(
                matches!(kind, 0 | 2 | 3 | 4 | 5 | 7 | 9),
                "第 {} 屏含未识别的非空表 {kind}",
                i + 1
            );
            ensure!(
                n <= 65535
                    && total <= 262144
                    && offset >= header
                    && offset.is_multiple_of(4)
                    && offset + 16 * n <= data.len(),
                "第 {kind} 表记录数 {n} 或偏移 0x{offset:x} 越界"
            );
            cursor = offset;
            ranges.push((offset, offset + 16 * n));
            counts[kind] = n;
            // A project may first enter Lua on a later style or its
            // AOD. Match the earlier directory by first payload, then
            // verify every shared ID, offset and length below.
            let shared = if lua_taps && i != 0 && matches!(kind, 2 | 5) {
                Some(&result[0])
            } else if kind == 5 {
                let first = u32_at(data, offset + 8) as usize;
                result.iter().find(|d| {
                    d.counts[kind] == n
                        && d.entries.get(&0x0500_0000).is_some_and(|r| r.at == first)
                })
            } else {
                None
            };
            if lua_taps {
                ensure!(
                    n <= 256 && (n == 0 || matches!(kind, 0 | 2 | 5 | 9)),
                    "lua-taps 表类型或条目数异常"
                );
                ensure!(
                    shared.is_none_or(|dir| dir.counts[kind] == n),
                    "共享目录长度与第一页不一致"
                );
            }
            let mut base = 0;
            for index in 0..n {
                let row = &data[cursor..cursor + 16];
                cursor += 16;
                if kind == 2 && row.iter().all(|&b| b == 0) {
                    holes += 1;
                    continue;
                }
                ensure!(kind != 2 || holes == 0, "图片表的保留槽必须位于末尾");
                let id = u32_at(row, 0);
                let number = (id & 0xffffff) as usize;
                let wide = kind == 5 && n > 256;
                if shared.is_none()
                    && i > 0
                    && index == 0
                    && matches!(kind, 2 | 3 | 5 | 7)
                    && number == next_id[kind]
                {
                    base = number;
                }
                ensure!(
                    (id >> 24) as usize == kind
                        && (if wide {
                            number == index
                        } else {
                            index < 256 && number == (index + base) & 0xff
                        })
                        && u32_at(row, 4) == 0,
                    "第 {kind} 表第 {index} 条记录 ID 或保留字段异常 0x{id:08x}"
                );
                let at = u32_at(row, 8) as usize;
                let len = u32_at(row, 12) as usize;
                ensure!(
                    len > 0 && (compact || at.is_multiple_of(4)) && at + len <= data.len(),
                    "记录 0x{id:08x} 越界或未对齐，偏移 0x{at:x}，长度 {len}"
                );
                if matches!(kind, 2 | 3) {
                    ensure!(len >= 12, "0x{id:08x} 图像头被截断");
                    ensure!(!compact || data[at] == 0x10, "0x{id:08x} 应为 I8 图块");
                    frames += if kind == 2 { 1 } else { data[at + 1] as usize };
                    ensure!(frames <= 131072, "图片帧数总计超过 131072");
                }
                entries.insert(
                    id,
                    Entry {
                        at,
                        data: &data[at..at + len],
                    },
                );
                if let Some(owner) = shared {
                    let first = owner.entries.get(&id).context("共享资源编号不存在")?;
                    ensure!(
                        first.at == at && first.data.len() == len,
                        "第 {} 页共享记录 0x{id:08x} 偏移或长度与原引用不一致",
                        i + 1
                    );
                } else {
                    ranges.push((at, at + len));
                }
            }
            if shared.is_none() {
                next_id[kind] = (next_id[kind] + n - if kind == 2 { holes } else { 0 }) & 0xff;
            }
        }
        // The early single-script exporter reserved a second element
        // after the Lua entry, without adding it to the element table.
        if count == 1
            && !compact
            && u32_at(data, 4) == 0
            && counts[0] == 1
            && total == 1 + counts[5]
            && let Some(element) = entries.get(&0)
            && element.data.len() == 16
            && element.data[3] == 5
            && element.data[4..] == [0; 12]
            && let Some(app) = entries.get(&0x0500_0000)
            && app.at == element.at + 32
            && data[element.at + 16..app.at] == [0; 16]
        {
            ranges.push((element.at + 16, app.at));
        }
        result.push(Directory {
            primary_color: 0,
            format_version: 0x800,
            lua_taps,
            entries,
            counts,
            holes,
        });
    }
    Ok((result, ranges))
}

fn check_layout(data: &[u8], mut ranges: Ranges, compact: bool) -> Result<()> {
    ranges.sort_unstable();
    let mut cursor = 0;
    for (start, end) in ranges {
        ensure!(
            start == cursor,
            "偏移 0x{start:x} 发生重叠或有未定义的间隙，期望 0x{cursor:x}"
        );
        cursor = if compact {
            end
        } else {
            end.next_multiple_of(4)
        };
        ensure!(
            cursor <= data.len() && data[end..cursor].iter().all(|&v| v == 0),
            "偏移 0x{end:x} 处的四字节补齐无效或不完整"
        );
    }
    ensure!(
        cursor == data.len(),
        "文件尾含 {} 个未引用字节",
        data.len() - cursor
    );
    Ok(())
}

impl Directory<'_> {
    fn target(&self, id: u32, kinds: &[u32]) -> Result<&[u8]> {
        ensure!(
            kinds.contains(&(id >> 24)),
            "引用 0x{id:08x} 的目标类型错误"
        );
        self.entries
            .get(&id)
            .or_else(|| {
                // A style may expose only a subset of the face palette.
                // Controls still refer to the uncolored slot.
                if self.primary_color != 0 && matches!(id >> 24, 2 | 3) && id & 0xf80000 == 0 {
                    self.entries.get(&(id | self.primary_color << 19))
                } else {
                    None
                }
            })
            .map(|e| e.data)
            .with_context(|| format!("引用 0x{id:08x} 不存在"))
    }

    fn read(
        &self,
        mode: &str,
        compact: bool,
        indexed: Option<extended::Index<'_>>,
        emit: &mut Option<&mut Extractor<'_>>,
    ) -> Result<PageInfo> {
        let mut records = Vec::new();
        let mut paths = HashSet::new();
        let mut arcs = 0;
        let mut reserved = 0;
        let mut attachments = HashSet::new();
        let mut referenced = HashSet::new();
        if let Some(index) = indexed {
            referenced.extend(index.background);
            if let Some(title) = index.title
                && self.entries.get(&0x06000000).is_some_and(|e| e.at == title)
            {
                referenced.insert(0x06000000);
            }
            if let Some(preview) = index.preview {
                referenced.extend(
                    self.entries
                        .iter()
                        .filter_map(|(&id, e)| (id >> 24 == 2 && e.at == preview).then_some(id)),
                );
            }
        }
        let mut app_targets = HashSet::new();
        let mut scripts = HashSet::new();
        for (&id, e) in &self.entries {
            let slot = id & 0xffffff;
            let data = e.data;
            let mut read_one = || -> Result<Detail> {
                Ok(match id >> 24 {
                    0 => {
                        ensure!(data.len() == 16, "基础元素应为 16 字节");
                        let target = u32_at(data, 0);
                        let mut default_index = None;
                        if compact && target >> 24 == 2 {
                            let block = self.entries.get(&target).context("静态图引用不存在")?;
                            ensure!(
                                u32_at(data, 8) as usize == block.at
                                    && u32_at(data, 12) as usize == block.data.len(),
                                "静态图的直接偏移或长度与目录不符"
                            );
                        } else if indexed.is_some() && target >> 24 == 8 {
                            let options = self.target(target, &[8])?;
                            let index = u32_at(data, 8);
                            if matches!(u16_at(options, 2), 0 | 2) || options[2] == 1 {
                                ensure!(
                                    index < u32::from(u16_at(options, 0)),
                                    "默认选项 {index} 越界"
                                );
                                default_index = Some(index);
                            } else {
                                ensure!(index == 0, "非选项控件不能设置默认选项");
                            }
                            ensure!(u32_at(data, 12) == 0, "选项元素保留字段应为零");
                        } else {
                            ensure!(data[8..] == [0; 8], "基础元素保留字段应为零");
                        }
                        if data == [0; 16] {
                            reserved += 1;
                            return Ok(Detail::ReservedElement);
                        }
                        ensure!(reserved == 0, "保留元素必须位于元素表末尾");
                        self.target(target, &[2, 4, 5, 7, 8, 9])?;
                        if target >> 24 == 5 {
                            app_targets.insert(target);
                        }
                        Detail::Element {
                            target,
                            default_index,
                            x: i16_at(data, 4),
                            y: i16_at(data, 6),
                        }
                    }
                    2 | 3 if indexed.is_some() => {
                        let image = indexed
                            .and_then(|index| index.images.get(&e.at))
                            .context("目录中的图像未解析")?
                            .clone();
                        if id >> 24 == 2 {
                            Detail::Image { image }
                        } else {
                            Detail::Atlas { image }
                        }
                    }
                    2 if self.lua_taps && mode != "normal" => Detail::SharedImage { page: 0 },
                    2 => Detail::Image {
                        image: bitmap::read(
                            data,
                            &format!("{mode}/images/{slot:04}"),
                            bitmap::Block::Image,
                            emit,
                        )?,
                    },
                    3 => Detail::Atlas {
                        image: bitmap::read(
                            data,
                            &format!("{mode}/atlases/{slot:04}"),
                            bitmap::Block::Atlas,
                            emit,
                        )?,
                    },
                    4 => self.animation(data)?,
                    5 => {
                        ensure!(data.len() >= 20, "app 资源头被截断");
                        let content_bytes = (u32_at(data, 0) & 0xffffff) as usize;
                        let start = 20 + data[3] as usize;
                        ensure!(
                            data.len() == start + content_bytes && data[4..20] == [0; 16],
                            "app 路径长度、内容长度或保留位不符"
                        );
                        let path =
                            std::str::from_utf8(&data[20..start]).context("app 路径应为 UTF-8")?;
                        files::relative_name(path)?;
                        ensure!(paths.insert(path.to_lowercase()), "app 路径重复：{path}");
                        // The directory is sorted: top-level entries first,
                        // then files, then Lua shortcuts in tap groups.
                        if path.to_ascii_lowercase().ends_with(".lua") {
                            scripts.insert(id);
                        } else if app_targets.contains(&id) {
                            ensure!(
                                path.ends_with(".riv")
                                    && data.len() >= start + 12
                                    && matches!(
                                        &data[start..],
                                        [b'R', b'I', b'V', b'E', 7, 0 | 1, ..]
                                    ),
                                "app/{path} 入口需要 .lua 脚本或 RIVE 7.0、7.1 格式的 .riv 文件"
                            );
                        }
                        let prefix = if mode == "normal" {
                            "app".to_string()
                        } else {
                            format!("{mode}/app")
                        };
                        if (!self.lua_taps || mode == "normal")
                            && let Some(write) = emit.as_mut()
                        {
                            write(&format!("{prefix}/{path}"), None, &data[start..])?;
                        }
                        Detail::AppFile {
                            path: path.into(),
                            content_bytes,
                        }
                    }
                    6 if indexed.is_some() => Detail::Translations {
                        values: extended::translations(data)?,
                    },
                    7 => {
                        let result = self.widget(data, indexed, compact)?;
                        if let Detail::Widget(Property::Digits {
                            attachment: Some(image),
                            ..
                        }) = &result
                        {
                            ensure!(
                                attachments.insert(*image) || indexed.is_some(),
                                "常规布局多个数字控件绑定同一图片记录"
                            );
                        }
                        if matches!(result, Detail::Widget(Property::Progress { .. })) {
                            arcs += 1;
                        }
                        result
                    }
                    8 if indexed.is_some() => extended::group(self, id, data)?,
                    9 if indexed.is_some()
                        && (self.format_version >= 0x900
                            || data.len() != 56
                            || u32_at(data, 36) != 0
                            || u16_at(data, 42) >= 0x1000) =>
                    {
                        extended::group(self, id, data)?
                    }
                    // Even in an 88-byte directory a modern tap group can
                    // carry a workout number or a Lua file ID.
                    9 if !self.lua_taps
                        && data.len() == 60
                        && matches!(u16_at(data, 42), 0x30f3 | 0x3383) =>
                    {
                        extended::group(self, id, data)?
                    }
                    9 => self.action(data)?,
                    10 if self.format_version >= 0x900 => condition::read(data)?,
                    other => bail!("未知记录类型 {other}"),
                })
            };
            let detail =
                read_one().with_context(|| format!("记录 0x{id:08x}（偏移 0x{:x}）", e.at))?;
            // Type and bounds checks alone do not catch a redirected element
            // pointing at another valid image and leaving its own one orphaned.
            match &detail {
                Detail::Options(slot) => referenced.extend(&slot.targets),
                Detail::Switch { cases } => {
                    for item in cases {
                        referenced.extend(item.condition);
                        referenced.extend(&item.groups);
                    }
                }
                Detail::Group(Group {
                    text_ref,
                    name_ref,
                    image,
                    focus,
                    alternate_image,
                    children,
                    flags,
                    parameter,
                    ..
                }) => {
                    if flags & 0x0ff3 == 0x0383 {
                        let script = parameter.context("Lua 跳转缺少入口参数")?;
                        ensure!(
                            scripts.contains(&script),
                            "点击组 0x{id:08x} 的目标 0x{script:08x} 必须是同页的 .lua 文件"
                        );
                        app_targets.insert(script);
                    }
                    referenced.extend(image);
                    referenced.extend(focus);
                    referenced.extend(alternate_image);
                    referenced.extend(name_ref);
                    referenced.extend(text_ref);
                    referenced.extend(children.iter().map(|child| child.target));
                }
                Detail::Element { target, .. } => {
                    referenced.insert(*target);
                }
                Detail::Widget(record) => {
                    referenced.extend(record.atlas());
                    referenced.extend(record.images());
                }
                Detail::Animation { clips, .. } => {
                    referenced.extend(clips.iter().map(|clip| clip.atlas));
                }
                Detail::Button { image, .. } => {
                    referenced.insert(*image);
                }
                _ => {}
            }
            records.push(Record {
                id,
                offset: e.at,
                bytes: data.len(),
                detail,
            });
        }
        ensure!(self.holes <= arcs, "图片表有无法解释的空槽");
        ensure!(
            reserved == attachments.len() || (indexed.is_some() && reserved == 0),
            "保留元素数与数字图片引用数不匹配"
        );
        ensure!(
            self.counts[5] == 0
                || !app_targets.is_empty()
                || indexed.is_some_and(|index| index.inherited_app),
            "app 资源表缺少入口"
        );
        for &id in self.entries.keys() {
            ensure!(
                matches!(id >> 24, 0 | 5)
                    || referenced.contains(&id)
                    || (indexed.is_some()
                        && matches!(id >> 24, 2 | 3)
                        && referenced.contains(&(id & !0xf80000)))
                    || (self.lua_taps && id >> 24 == 2),
                "记录 0x{id:08x} 没有被同屏元素或控件引用"
            );
        }
        Ok(PageInfo {
            background_color: None,
            mode: mode.to_owned(),
            counts: self.counts.clone(),
            records,
            theme: None,
        })
    }

    // In v9.3 the count is a number of clips, not frames. A tap
    // advances to the next clip. The pause event uses its own frame.
    fn animation(&self, data: &[u8]) -> Result<Detail> {
        let (clips, interval_ms, repeat) = if self.format_version == 0x903 {
            ensure!(
                data.len() >= 16 && data[1] == 1 && data.len() == 8 + 8 * usize::from(data[0]),
                "0x903 动画记录的长度或类型无效"
            );
            let mut clips = Vec::with_capacity(usize::from(data[0]));
            for (i, part) in data[8..].chunks_exact(8).enumerate() {
                let atlas = u32_at(part, 0);
                let list = self.target(atlas, &[3])?;
                let frame = u32_at(part, 4);
                ensure!(
                    list.get(1).is_some_and(|&n| frame < u32::from(n)),
                    "动画第 {} 段暂停帧 {frame} 超出图集范围",
                    i + 1
                );
                clips.push(AnimationClip {
                    atlas,
                    pause_frame: Some(frame as u8),
                });
            }
            (clips, u16_at(data, 2), u32_at(data, 4))
        } else {
            ensure!(
                data.len() == 12 && u16_at(data, 10) == 0,
                "动画记录应为 12 字节且保留字段为零"
            );
            let atlas = u32_at(data, 0);
            let count = u16_at(data, 4);
            let list = self.target(atlas, &[3])?;
            ensure!(
                count == 0 || list.get(1).is_some_and(|&n| count == u16::from(n)),
                "动画声明的帧数 {count} 与图集不符"
            );
            (
                vec![AnimationClip {
                    atlas,
                    pause_frame: None,
                }],
                u16_at(data, 6),
                u32::from(u16_at(data, 8)),
            )
        };
        ensure!(interval_ms > 0, "动画帧间隔为零");
        Ok(Detail::Animation {
            clips,
            interval_ms,
            repeat,
        })
    }

    fn action(&self, data: &[u8]) -> Result<Detail> {
        if self.lua_taps {
            return taps::action(self, data);
        }
        ensure!(
            data.len() == 56 && u32_at(data, 36) == 0,
            "未知点击记录长度 {}",
            data.len()
        );
        let key = text(&data[..36])?.to_owned();
        let kind = u16_at(data, 40);
        let route = u16_at(data, 42);
        let image = u32_at(data, 48);
        self.target(image, &[2])?;
        let (first, second) = (u16_at(data, 52), u16_at(data, 54));
        let (width, height) = if route & 0xf000 == 0x1000 {
            ensure!(
                !key.is_empty() && kind == 1 && route & 3 == 3,
                "无效的点击分组"
            );
            (second, first)
        } else {
            ensure!(
                (!key.is_empty() && key.bytes().all(|c| c.is_ascii_digit()))
                    || (key == "5:" && kind == 1 && route == 0x13),
                "点击目标编号无效"
            );
            (first, second)
        };
        ensure!(
            width > 0 && height > 0 && u32_at(data, 44) == 0,
            "点击区域或保留位无效"
        );
        Ok(Detail::Button {
            key,
            kind,
            route,
            image,
            width,
            height,
        })
    }

    fn widget(
        &self,
        data: &[u8],
        indexed: Option<extended::Index<'_>>,
        compact: bool,
    ) -> Result<Detail> {
        if data.get(3) == Some(&0) {
            return Ok(Detail::SystemText(label::read(data)?));
        }
        let storage = match indexed {
            Some(i) if i.padded_lua => Storage::PaddedLua,
            Some(_) => Storage::Indexed,
            None if compact => Storage::Compact,
            None => Storage::Standard,
        };
        let record = property::decode(data, storage, |id| {
            let atlas = self.target(id, &[3])?;
            ensure!(atlas.len() >= 12, "图集记录不完整");
            Ok(atlas[1])
        })?;
        for image in record.images() {
            self.target(image, &[2])?;
        }
        Ok(Detail::Widget(record))
    }
}
