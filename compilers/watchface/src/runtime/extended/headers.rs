//! Indexed resources predate named style directories. The 88-byte page
//! has no style name, local swatch list or dedicated AOD flag.
use super::{Theme, text, u16_at, u32_at};
use anyhow::{Context, Result, ensure};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::runtime) enum Tables {
    Named,
    /// Some v8 editors wrote a complete name and local flags but left
    /// the high bit of the page word clear.
    Unmarked,
    Short,
    Split,
}

impl Tables {
    pub(in crate::runtime) fn select(data: &[u8]) -> Option<Self> {
        let version = u32_at(data, 16);
        let layout = u32_at(data, 20);
        let count = data[28];
        if version == 0x800 && u32_at(data, 24) == 0 {
            let page_flags = u32_at(data, 168);
            let early = layout == 1 || u32_at(data, 12) == 0x800;
            let short = (early && page_flags >> 31 == 0)
                || (layout == 1 && data[29] != 0)
                || (layout == 0x20102 && count == 1 && page_flags == 0);
            if short {
                return Some(Self::Short);
            }
            let flags = u16_at(data, 30);
            let first = u32_at(data, 180);
            // Full v8 name slots occupy 160 bytes instead of 88, even
            // when an exporter omits the page marker.
            if page_flags == 0
                && data[29] == 0
                && matches!((layout, flags), (0, 1) | (0x10000, 6))
                && first == 168 + 160 * u32::from(count)
            {
                return Some(Self::Unmarked);
            }
            // Split directories start immediately before each page's
            // payload. AOD has a null preview instead of the standard -1.
            let preview = u32_at(data, 32);
            if u16_at(data, 28) == 2
                && first == 344
                && data.len() >= 344
                && u32_at(data, 260) == 0
                && u32_at(data, 268) > preview
                && matches!(
                    (layout, flags, data.get(preview as usize)),
                    (0, 4, Some(0x10)) | (0x10000, 1, Some(3))
                )
            {
                return Some(Self::Split);
            }
        }
        if version != 0x800
            || u32_at(data, 24) != 0
            || (layout == 0x20102 && count == 1)
            || (data[29] != 0 && data[30] & 1 != 0)
            || (u32_at(data, 168) >> 31 != 0 && u32_at(data, 180) != 256)
        {
            Some(Self::Named)
        } else {
            None
        }
    }
}

pub(super) struct Headers<'a> {
    pub tables: usize,
    pub colors: Vec<u32>,
    pub pages: Vec<(&'a [u8], Theme)>,
}

pub(super) fn read(data: &[u8], form: Tables) -> Result<Headers<'_>> {
    let count = usize::from(data[28]);
    let flags = u16_at(data, 30);
    let layout = u32_at(data, 20);
    let named = matches!(form, Tables::Named | Tables::Unmarked);
    let choices = if flags & 1 != 0 || !named {
        // Album and early firmware pages put the swatch count in byte 29.
        ensure!(
            u32_at(data, 24) == 0
                && (form != Tables::Named || (data[29] != 0 && layout == 0x10000)),
            "配色字段无效"
        );
        usize::from(data[29])
    } else {
        ensure!(data[29] == 0, "页面数超过 255");
        u32_at(data, 24) as usize
    };
    ensure!(
        (1..=255).contains(&count) && choices <= 32,
        "页面数 {count} 或配色数 {choices} 无效"
    );
    if !named {
        ensure!(
            (matches!(flags, 0 | 2 | 4 | 6) || (form == Tables::Split && flags == 1))
                && (flags & 4 == 0 || count >= 2)
                && (choices == 0 || layout == 1),
            "短页目录标志无效"
        );
        if layout == 0x20102 {
            ensure!(flags == 0 && count == 1, "紧凑页面头无效");
        }
    }
    let start = 168 + choices * 4;
    let name = if u32_at(data, 16) >= 0x900 { 104 } else { 88 };
    let indices = if named { name + 72 } else { name };
    ensure!(
        start + indices * count <= data.len(),
        "配色或扩展页面头被截断"
    );
    let tables = u32_at(data, start + 12) as usize;
    ensure!(
        (start + indices * count..=data.len()).contains(&tables),
        "页面目录起点越界"
    );
    let mut rest = &data[start..tables];
    let colors = (0..choices).map(|i| u32_at(data, 168 + i * 4)).collect();
    let mut pages = Vec::with_capacity(count);
    for i in 0..count {
        let page = rest
            .get(..indices)
            .with_context(|| format!("第 {} 页头被截断", i + 1))?;
        let (title, local) = if named {
            let marker = if form == Tables::Unmarked {
                u32_at(page, 0) == 0
            } else {
                page[3] == 0x82 || u32_at(page, 0) == 0x80000000
            };
            ensure!(marker && u32_at(page, name + 64) == 0, "未知扩展页面布局");
            (text(&page[name..name + 64])?, u32_at(page, name + 68))
        } else {
            ensure!(u32_at(page, 0) == 0 || page[3] == 2, "未知短页布局");
            (
                "",
                u32::from(i == 1 && (form == Tables::Split || flags & 4 != 0)),
            )
        };
        let slots = (local >> 2) as usize;
        ensure!(
            local & 2 == 0 && slots <= choices,
            "第 {} 页配色数或标志无效",
            i + 1
        );
        let (page, tail) = rest
            .split_at_checked(indices + 4 * slots)
            .context("主题配色索引被截断")?;
        rest = tail;
        let at = u32_at(page, 4) as usize;
        let background_image = (page[3] & 0x7f == 2).then(|| u32_at(page, 0) & 0x7fff_ffff);
        if local & 1 != 0 {
            ensure!(at == 0, "息屏不应指定主题预览");
        } else if named {
            ensure!(
                at != 0 || background_image.is_some(),
                "主题标志和预览指针不符"
            );
        }
        ensure!(
            i != 0 || (at == u32_at(data, 32) as usize && at != 0),
            "首页与总预览指针不符"
        );
        let color_indices: Vec<u32> = if named {
            (0..slots).map(|j| u32_at(page, indices + 4 * j)).collect()
        } else {
            (0..choices as u32).collect()
        };
        pages.push((
            &page[8..name],
            Theme {
                background_image,
                name: title.into(),
                flags: local,
                color_indices,
                recolor_images: vec![],
                preview_offset: (at != 0).then_some(at),
                preview: None,
            },
        ));
    }
    ensure!(rest.is_empty(), "样式目录前有未声明的额外数据");
    Ok(Headers {
        tables,
        colors,
        pages,
    })
}
