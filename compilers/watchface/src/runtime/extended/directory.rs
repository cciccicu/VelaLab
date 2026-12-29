//! Build the global payload map before following any references. Even a
//! table on a later page can alias a block declared by an earlier style.
use super::{
    Directory, Entry, Ranges, Tables, Theme, headers::Headers, register, single_size, u32_at,
    verify_colors,
};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

pub(super) struct Payloads {
    pub ranges: Ranges,
    pub start: usize,
    pub unindexed_limit: usize,
}

pub(super) struct Book<'a> {
    pub dirs: Vec<(Directory<'a>, Theme)>,
    pub colors: Vec<u32>,
    pub payloads: Payloads,
}

pub(super) fn read<'a>(data: &'a [u8], form: Tables, ranges: Ranges) -> Result<Book<'a>> {
    let Headers {
        tables,
        colors,
        pages,
    } = super::headers::read(data, form)?;
    let legacy = u32_at(data, 12) == 0x800;
    let mut reader = Reader {
        data,
        form,
        legacy,
        ranges,
        cursor: tables,
        frames: 0,
        entry_count: 0,
        shared_bytes: 0,
        shared_draws: false,
    };
    let mut dirs = Vec::with_capacity(pages.len());
    for (i, (table_header, theme)) in pages.into_iter().enumerate() {
        let dir = reader
            .page(i, table_header, &theme, colors.len())
            .with_context(|| format!("主题页 {}", i + 1))?;
        dirs.push((dir, theme));
    }
    if form == Tables::Split {
        reader.cursor = tables + dirs[0].0.counts.iter().sum::<usize>() * 16;
    }
    for (_, theme) in &dirs {
        if let Some(at) = theme.preview_offset {
            let size = single_size(data, at)?;
            // S3 Lua faces also index their preview as a normal image, with
            // a four-byte trailer included in the directory length.
            if !legacy || reader.ranges.get(&at) != Some(&(size + 4, 2)) {
                register(&mut reader.ranges, at, size, 2)?;
            }
        }
    }

    Ok(Book {
        dirs,
        colors,
        payloads: Payloads {
            ranges: reader.ranges,
            start: reader.cursor,
            unindexed_limit: if reader.shared_draws {
                reader.shared_bytes
            } else {
                0
            },
        },
    })
}

struct Reader<'a> {
    data: &'a [u8],
    form: Tables,
    legacy: bool,
    ranges: Ranges,
    cursor: usize,
    frames: usize,
    entry_count: usize,
    shared_bytes: usize,
    shared_draws: bool,
}

impl<'a> Reader<'a> {
    fn page(
        &mut self,
        i: usize,
        table_header: &[u8],
        theme: &Theme,
        choices: usize,
    ) -> Result<Directory<'a>> {
        let data = self.data;
        let mut mask = 0u32;
        for &index in &theme.color_indices {
            ensure!((index as usize) < choices, "配色表索引越界");
            ensure!(mask & (1 << index) == 0, "配色表索引 {index} 重复");
            mask |= 1 << index;
        }
        let primary_color = theme.color_indices.first().copied().unwrap_or(0);
        let kinds = table_header.len() / 8;
        let mut dir = Directory {
            primary_color,
            format_version: u32_at(data, 16),
            lua_taps: false,
            entries: BTreeMap::new(),
            counts: vec![0; kinds],
            holes: 0,
        };
        for (kind, table) in table_header.chunks_exact(8).enumerate() {
            let n = u32_at(table, 0) as usize;
            let offset = u32_at(table, 4) as usize;
            let split = i != 0 && self.form == Tables::Split;
            if split && kind == 0 {
                ensure!(offset >= self.cursor, "分段页面表重叠");
                self.cursor = offset;
            }
            ensure!(
                (offset == self.cursor || (n == 0 && offset == 0 && self.legacy))
                    && n <= 65535
                    && self.cursor + 16 * n <= data.len()
                    && self.entry_count + n <= 65535,
                "第 {kind} 表偏移或条目数异常"
            );
            if split && n > 0 {
                register(&mut self.ranges, self.cursor, 16 * n, usize::MAX)?;
            }
            self.entry_count += n;
            ensure!(n == 0 || matches!(kind, 0 | 2..=10), "不支持第 {kind} 表");
            dir.counts[kind] = n;
            for row in data[self.cursor..self.cursor + 16 * n].chunks_exact(16) {
                self.record(kind, row, &mut dir)?;
            }
            self.cursor += 16 * n;
        }
        if choices != 0 {
            verify_colors(&dir, choices, mask)?;
        }
        if let Some(id) = theme.background_image {
            dir.target(id, &[2])?;
        }

        Ok(dir)
    }

    fn record(&mut self, kind: usize, row: &[u8], dir: &mut Directory<'a>) -> Result<()> {
        let data = self.data;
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
            ensure!(len >= 12, "0x{id:08x} 图片头被截断");
            self.frames += if kind == 3 { block[1] as usize } else { 1 };
            ensure!(self.frames <= 131072, "扩展页面引用的总帧数过多");
        }
        if self.form == Tables::Short && self.ranges.contains_key(&at) {
            self.shared_bytes = self.shared_bytes.saturating_add(len);
            self.shared_draws |= kind == 0;
        }
        register(&mut self.ranges, at, len, kind)?;
        ensure!(
            dir.entries.insert(id, Entry { at, data: block }).is_none(),
            "重复记录 0x{id:08x}"
        );

        Ok(())
    }
}
