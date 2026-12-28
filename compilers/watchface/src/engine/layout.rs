//! Two-pass layout. Page directories precede all payloads; payload order is
//! deliberately different from the directory order. Offsets are file-relative.
use super::{files, project::Project};
use anyhow::{Result, ensure};

pub const ELEMENT: usize = 0;
pub const IMAGE: usize = 2;
pub const LIST: usize = 3;
pub const ANIM: usize = 4;
pub const APP: usize = 5;
pub const TEXT: usize = 6;
pub const WIDGET: usize = 7;
pub const OPTIONS: usize = 8;
pub const ACTION: usize = 9;
pub const CONDITION: usize = 10;
pub const MAX_TABLES: usize = 12;
const ORDER: [usize; 7] = [ELEMENT, WIDGET, IMAGE, LIST, ANIM, APP, ACTION];
const HEADER: usize = 0xa8;
const DIRECTORY: usize = 0x58;
const RECORD: usize = 16;

#[derive(Default)]
pub struct Layout {
    sections: [Vec<Vec<u8>>; MAX_TABLES],
    pub preview: Option<Vec<u8>>,
    pub shared_app: Option<usize>,
    bases: [u32; MAX_TABLES],
    indexed: bool,
    // Alternate color IDs keep the base ID's low 19 bits. A constant
    // texture needs more table rows but no extra pixel storage.
    variants: Vec<(u32, Option<Vec<u8>>)>,
    length: usize,
}

impl Layout {
    pub fn indexed(previous: Option<&Self>, colors: bool) -> Self {
        let mut page = Self {
            indexed: true,
            ..Self::default()
        };
        // Firmware keeps loaded resources by ID while changing styles.
        // Reusing a number for another texture or slot leaves the previous
        // picture or position on screen. Only paint order is page-local.
        if let Some(previous) = previous {
            for kind in IMAGE..MAX_TABLES {
                page.bases[kind] = previous.bases[kind] + previous.slots(kind) as u32;
            }
        } else {
            page.bases[TEXT] = 1; // Slot zero belongs to the title.
        }
        if colors {
            page.bases[IMAGE] = page.bases[IMAGE].max(1);
        }
        page
    }
    pub fn bytes(&self) -> usize {
        self.length
    }
    pub fn next_page(&self) -> Self {
        let mut next = Self::default();
        for kind in [IMAGE, LIST, WIDGET] {
            next.bases[kind] = (self.bases[kind] + self.sections[kind].len() as u32) & 0xff;
        }
        next
    }
    fn mask(indexed: bool, kind: usize) -> u32 {
        if indexed || kind == APP { 0xffff } else { 0xff }
    }
    fn id(bases: &[u32; MAX_TABLES], indexed: bool, kind: usize, index: usize) -> u32 {
        ((kind as u32) << 24) | ((bases[kind] + index as u32) & Self::mask(indexed, kind))
    }
    fn allocate(&mut self, n: usize) -> Result<()> {
        self.length += n.next_multiple_of(4) + RECORD;
        ensure!(
            self.length <= files::MAX_FACE,
            "单屏数据超过 {} 字节",
            files::MAX_FACE
        );
        Ok(())
    }
    pub fn variant(&mut self, base: u32, number: usize, data: Option<Vec<u8>>) -> Result<()> {
        self.allocate(data.as_deref().map_or(0, <[u8]>::len))?;
        ensure!(self.variants.len() < 65535, "单屏配色资源超过 65535 条");
        self.variants.push((base | (number as u32) << 19, data));
        Ok(())
    }
    pub fn push(&mut self, kind: usize, data: Vec<u8>) -> Result<u32> {
        self.allocate(data.len())?;
        let index = self.sections[kind].len();
        let limit = if self.indexed || kind == APP {
            65535
        } else {
            256
        };
        ensure!(
            index < limit,
            "单屏第 {kind} 表超过 {limit} 条，资源编号将重复"
        );
        ensure!(
            !self.indexed || self.bases[kind] + index as u32 <= 0xffff,
            "第 {kind} 表跨样式资源编号超出 16 位范围"
        );
        let id = Self::id(&self.bases, self.indexed, kind, index);
        self.sections[kind].push(data);
        Ok(id)
    }
    /// A unit image is part of the number. Only the standard layout
    /// retains the reference compiler's empty element at the end.
    pub fn attach(&mut self, widget: u32, image: u32) -> Result<()> {
        let index = widget.wrapping_sub(self.bases[WIDGET]) & Self::mask(self.indexed, WIDGET);
        let target = &mut self.sections[WIDGET][index as usize];
        ensure!(
            target.len() == 20 && target[16..20] == [0; 4],
            "同一数字控件重复绑定 _ref 或 v:suffix 图片"
        );
        put32(target, 16, image);
        if !self.indexed {
            self.push(ELEMENT, vec![0; 16])?;
        }
        Ok(())
    }
    pub fn records(self) -> impl Iterator<Item = (u32, Option<Vec<u8>>)> {
        self.sections
            .into_iter()
            .enumerate()
            .flat_map(move |(kind, section)| {
                section.into_iter().enumerate().map(move |(index, data)| {
                    (Self::id(&self.bases, self.indexed, kind, index), Some(data))
                })
            })
            .chain(self.variants)
    }

    fn slots(&self, kind: usize) -> usize {
        self.sections[kind].len()
    }
}

pub fn name_ref(field: &mut [u8], id: u32) {
    field.fill(0);
    put32(field, 0, u32::MAX);
    put32(field, 4, id);
}

pub fn put16(out: &mut [u8], at: usize, value: u16) {
    out[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
pub fn put32(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn append(out: &mut Vec<u8>, payload: &[u8]) {
    out.extend_from_slice(payload);
    out.resize(out.len().next_multiple_of(4), 0);
}

pub fn header(out: &mut [u8], project: &Project, id: &str) {
    put32(out, 0, 0x1234a55a);
    put32(out, 4, project.version);
    put32(out, 16, 0x800);
    put16(out, 28, project.pages.len() as u16);
    let styles =
        project.pages.len() > 1 + usize::from(project.has_aod) || !project.colors.is_empty();
    put16(
        out,
        30,
        (u16::from(project.has_aod) << 2) | (u16::from(styles) << 1),
    );
    out[40..40 + id.len()].copy_from_slice(id.as_bytes());
    out[104..104 + project.title.len()].copy_from_slice(project.title.as_bytes());
}

pub fn assemble(project: &Project, id: &str, pages: &[Layout], preview: &[u8]) -> Result<Vec<u8>> {
    let header_end = HEADER + DIRECTORY * pages.len();
    let total = header_end
        + preview.len().next_multiple_of(4)
        + pages.iter().map(Layout::bytes).sum::<usize>()
        + pages
            .iter()
            .filter_map(|p| p.shared_app)
            .map(|owner| pages[owner].slots(APP) * RECORD)
            .sum::<usize>();
    ensure!(
        total <= files::MAX_FACE,
        "表盘数据超过 {} 字节",
        files::MAX_FACE
    );
    let mut out = Vec::with_capacity(total);
    out.resize(header_end, 0);
    header(&mut out, project, id);

    // Allocate all definition tables, including empty-section cursors.
    let mut tables = vec![[0usize; 10]; pages.len()];
    for (i, p) in pages.iter().enumerate() {
        let dir = HEADER + DIRECTORY * i;
        if i > 0 {
            put32(&mut out, dir + 4, u32::MAX);
        }
        for (kind, start) in tables[i].iter_mut().enumerate() {
            *start = out.len();
            let field = dir + 8 + kind * 8;
            let slots = if kind == APP
                && let Some(owner) = p.shared_app
            {
                pages[owner].slots(kind)
            } else {
                p.slots(kind)
            };
            put32(&mut out, field, slots as u32);
            put32(&mut out, field + 4, *start as u32);
            out.resize(*start + slots * RECORD, 0);
        }
    }
    for (i, page) in pages.iter().enumerate() {
        for kind in ORDER {
            if kind == APP
                && let Some(owner) = page.shared_app
            {
                let start = tables[owner][kind];
                out.copy_within(
                    start..start + pages[owner].slots(kind) * RECORD,
                    tables[i][kind],
                );
                continue;
            }
            for (index, bytes) in page.sections[kind].iter().enumerate() {
                let def = tables[i][kind] + index * RECORD;
                let offset = out.len() as u32;
                put32(&mut out, def, Layout::id(&page.bases, false, kind, index));
                put32(&mut out, def + 8, offset);
                put32(&mut out, def + 12, bytes.len() as u32);
                append(&mut out, bytes);
            }
        }
    }
    let preview_at = out.len() as u32;
    put32(&mut out, 0x20, preview_at);
    put32(&mut out, HEADER + 4, preview_at);
    append(&mut out, preview);
    ensure!(out.len() == total, "内部错误：表盘长度计算不一致");
    Ok(out)
}
