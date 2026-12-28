//! Indexed pages, with or without alternate colors. A theme keeps a directory
//! per screen but shares the payload with the other screens. The five bits
//! below the section byte select the image variant within a color family.
use super::{
    files,
    layout::{self, APP, CONDITION, ELEMENT, IMAGE, LIST, Layout, MAX_TABLES, TEXT, put32},
    project::Project,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

#[derive(Default)]
struct Catalog {
    // A shared block is identified by its kind and full contents. Offsets
    // are assigned in insertion order, never by iterating a hash table.
    by_payload: [HashMap<Rc<[u8]>, usize>; MAX_TABLES],
    data: Vec<Rc<[u8]>>,
    by_kind: [Vec<usize>; MAX_TABLES],
    allocated: usize,
    entries: usize,
}

impl Catalog {
    fn block(&mut self, kind: usize, bytes: Vec<u8>) -> Result<usize> {
        // Firmware walks element payloads linearly after the first row.
        // Keep paint operations contiguous even when two pages refer to
        // exactly the same resource at the same position.
        if kind != ELEMENT
            && let Some(&id) = self.by_payload[kind].get(bytes.as_slice())
        {
            return Ok(id);
        }
        self.allocated += bytes.len();
        ensure!(self.allocated <= files::MAX_FACE, "多配色负载过大");
        let id = self.data.len();
        let bytes = Rc::<[u8]>::from(bytes);
        if kind != ELEMENT {
            self.by_payload[kind].insert(bytes.clone(), id);
        }
        self.by_kind[kind].push(id);
        self.data.push(bytes);
        Ok(id)
    }
}

#[derive(Default)]
struct Directory {
    entries: [BTreeMap<u32, usize>; MAX_TABLES],
    preview: Option<usize>,
    colors: Vec<u32>,
}

impl Directory {
    // Page-local ordinals keep texture generation independent of other
    // styles. The directory encodes global palette slots, in menu order.
    fn select_colors(&mut self, local: &[u32], global: &[u32]) -> Result<()> {
        for color in local {
            let index = global
                .iter()
                .position(|c| c == color)
                .context("样式颜色未注册")?;
            self.colors.push(index as u32);
        }
        if self.colors.iter().copied().eq(0..self.colors.len() as u32) {
            return Ok(());
        }
        for kind in [IMAGE, LIST] {
            let rows = &self.entries[kind];
            // Each colored family has at least two rows, even for
            // identical pixels. Fixed editor icons have just slot zero.
            self.entries[kind] = rows
                .iter()
                .map(|(&id, &part)| {
                    let base = id & !0xf80000;
                    let slot = ((id >> 19) & 31) as usize;
                    let key = if slot == 0 && !rows.contains_key(&(base | 1 << 19)) {
                        id
                    } else {
                        base | self.colors[slot] << 19
                    };
                    (key, part)
                })
                .collect();
        }
        Ok(())
    }
}

// Bit 31 tells the firmware to read the full directory. In particular
// +152 is an optional overlay ID. Using an 88-byte directory here lets
// element rows masquerade as overlays, obscuring all live content.
pub(super) fn indexed(
    project: &Project,
    id: &str,
    pages: Vec<Layout>,
    wide_groups: bool,
) -> Result<Vec<u8>> {
    let mut catalog = Catalog::default();
    let title = project
        .localized_title
        .as_ref()
        .map(|data| catalog.block(TEXT, data.clone()))
        .transpose()?;
    let mut dirs: Vec<Directory> = Vec::with_capacity(pages.len());
    for (mut page, source) in pages.into_iter().zip(&project.pages) {
        let mut dir = Directory::default();
        if let Some(owner) = page.shared_app {
            dir.entries[APP].clone_from(&dirs[owner].entries[APP]);
            catalog.entries += dir.entries[APP].len();
        }
        if let Some(preview) = page.preview.take() {
            dir.preview = Some(catalog.block(IMAGE, preview)?);
        }
        for (key, data) in page.records() {
            let kind = (key >> 24) as usize;
            let part = match data {
                Some(data) => catalog.block(kind, data)?,
                None => *dir.entries[kind]
                    .get(&(key & !0xf80000))
                    .context("缺少配色基础图片")?,
            };
            catalog.entries += 1;
            ensure!(
                dir.entries[kind].insert(key, part).is_none(),
                "配色资源 0x{key:08x} 重复"
            );
        }
        ensure!(catalog.entries <= 65535, "索引目录超过 65535 项");
        let theme = source.theme.as_ref().context("未指定配色名称")?;
        dir.select_colors(&theme.colors, &project.colors)?;
        dirs.push(dir);
    }
    assemble(project, id, catalog, &dirs, title, wide_groups)
}

fn assemble(
    project: &Project,
    id: &str,
    catalog: Catalog,
    dirs: &[Directory],
    title: Option<usize>,
    wide_groups: bool,
) -> Result<Vec<u8>> {
    let colors = project.colors.len();
    let start = 168 + 4 * colors;
    let tables = if wide_groups { MAX_TABLES } else { 10 };
    let name = 8 + tables * 8;
    let indices = name + 72;
    let mut cursor = start
        + dirs
            .iter()
            .map(|d| indices + 4 * d.colors.len())
            .sum::<usize>();
    let base = cursor + 16 * catalog.entries;
    ensure!(
        base + catalog.allocated <= files::MAX_FACE,
        "多配色文件超过大小限制"
    );
    let mut out = vec![0; base];
    layout::header(&mut out, project, id);
    if wide_groups {
        put32(&mut out, 16, 0x900);
    }
    // A condition switch shares table 8 with choices. The editor is
    // only meaningful for an actual user-selectable component.
    if dirs.iter().any(|dir| {
        dir.entries[layout::OPTIONS]
            .values()
            .any(|&block| matches!(catalog.data[block][2], 0 | 1))
    }) {
        out[30] |= 2; // Enable the firmware editor for a single style, too.
    }
    if let Some(editable) = project.declared.as_ref().and_then(|d| d.editable) {
        out[30] = (out[30] & !2) | u8::from(editable) << 1;
    }
    put32(&mut out, 20, 0x10000);
    put32(&mut out, 24, colors as u32);
    for (i, color) in project.colors.iter().enumerate() {
        put32(&mut out, 168 + i * 4, *color);
    }
    let mut offsets = vec![0; catalog.data.len()];
    out.reserve(catalog.allocated);
    for kind in [0, IMAGE, 3, 4, 5, TEXT, 7, 9, 8, CONDITION] {
        for &part in &catalog.by_kind[kind] {
            offsets[part] = out.len() as u32;
            out.extend_from_slice(&catalog.data[part]);
        }
    }
    if let Some(index) = title {
        layout::name_ref(&mut out[104..168], (TEXT as u32) << 24);
        put32(&mut out, 116, offsets[index]);
        put32(&mut out, 120, catalog.data[index].len() as u32);
    }
    let mut pos = start;
    for (i, (dir, page)) in dirs.iter().zip(&project.pages).enumerate() {
        let theme = page.theme.as_ref().context("未指定配色名称")?;
        put32(&mut out, pos, 0x80000000);
        if let Some(at) = dir.preview {
            put32(&mut out, pos + 4, offsets[at]);
            if i == 0 {
                put32(&mut out, 32, offsets[at]);
            }
        }
        out[pos + name..pos + name + theme.name.len()].copy_from_slice(theme.name.as_bytes());
        put32(
            &mut out,
            pos + indices - 4,
            (dir.colors.len() as u32 * 4) | u32::from(theme.aod),
        );
        for (c, index) in dir.colors.iter().enumerate() {
            put32(&mut out, pos + indices + 4 * c, *index);
        }
        for (kind, rows) in dir.entries[..tables].iter().enumerate() {
            let table = pos + 8 + kind * 8;
            put32(&mut out, table, rows.len() as u32);
            put32(&mut out, table + 4, cursor as u32);
            for (&key, &part) in rows {
                put32(&mut out, cursor, key);
                put32(&mut out, cursor + 8, offsets[part]);
                put32(&mut out, cursor + 12, catalog.data[part].len() as u32);
                cursor += 16;
            }
        }
        pos += indices + 4 * dir.colors.len();
    }
    ensure!(
        out.len() == base + catalog.allocated && cursor == base,
        "多配色目录或负载长度错误"
    );
    Ok(out)
}
