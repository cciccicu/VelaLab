//! The Lua tap dialect repeats two tables on every page. Detect it
//! from the first payload, page shape and preview, never from the title.
//! Ordinary pages keep their strict disjoint-range and local reachability
//! checks. Shared tables must match every offset, length and ID on page 0.
use super::{Detail, Directory, i16_at, text, u16_at, u32_at};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub(super) fn detect(data: &[u8], count: usize, preview: usize) -> bool {
    if u32_at(data, 16) != 0x800
        || u32_at(data, 20) != 0
        || u16_at(data, 30) != if count > 1 { 2 } else { 0 }
        || u32_at(data, preview) != 0x406
        || !matches!(
            (u16_at(data, preview + 4), u16_at(data, preview + 6)),
            (212, 520) | (134, 328)
        )
        || u32_at(data, 176 + 5 * 8) == 0
        || u32_at(data, 176 + 9 * 8) == 0
    {
        return false;
    }
    // The first app file starts at the end of the last directory.
    // EasyFace puts element zero there instead.
    let last = 168 + 88 * (count - 1);
    let Some(page) = data.get(last..last + 88) else {
        return false;
    };
    let first_app = u32_at(data, 180 + 5 * 8) as usize;
    let end = u32_at(page, 84) as usize + 16 * u32_at(page, 80) as usize;
    data.get(first_app..first_app + 16)
        .is_some_and(|row| u32_at(row, 0) == 0x05000000 && u32_at(row, 8) as usize == end)
}

pub(super) fn validate(pages: &[Directory<'_>]) -> Result<()> {
    let mut used = HashSet::new();
    for (i, page) in pages.iter().enumerate() {
        ensure!(
            page.holes == 0 && page.counts[9] > 0 && page.counts[0] == 1 + page.counts[9],
            "第 {} 页应为单个 Lua 入口及对应的点击区域",
            i + 1
        );
        let entry = page.target(0, &[0])?;
        ensure!(
            entry.len() == 16 && entry[3] == 5 && entry[4..] == [0; 12],
            "第 {} 页缺少位于原点的 Lua 入口",
            i + 1
        );
        for j in 0..page.counts[9] {
            let el = page.target(1 + j as u32, &[0])?;
            let id = 0x09000000 + j as u32;
            let tap = page.target(id, &[9])?;
            ensure!(
                el.len() == 16 && u32_at(el, 0) == id && tap.len() == 56,
                "第 {} 页点击区域 {} 记录或引用错位",
                i + 1,
                j + 1
            );
            let x = i16_at(el, 4);
            let y = i16_at(el, 6);
            ensure!(
                x >= 0
                    && y >= 0
                    && i32::from(x) + i32::from(u16_at(tap, 52)) <= 212
                    && i32::from(y) + i32::from(u16_at(tap, 54)) <= 520,
                "第 {} 页第 {} 个点击区域超出画布",
                i + 1,
                j + 1
            );
            let image = u32_at(tap, 48);
            page.target(image, &[2])?;
            used.insert(image);
        }
    }
    ensure!(used.len() == pages[0].counts[2], "共享图片存在未引用的记录");
    for id in used {
        let image = pages[0].target(id, &[2])?;
        let width = u16_at(image, 4);
        let height = u16_at(image, 6);
        ensure!(
            u32_at(image, 0) == 0x406 && (1..=212).contains(&width) && (1..=520).contains(&height),
            "点击图片 0x{id:08x} 格式或尺寸无效"
        );
        let mut pixels = Vec::new();
        crate::rle::expand_frame(
            &image[12..],
            3,
            usize::from(width) * usize::from(height),
            Some(&mut pixels),
        )
        .with_context(|| format!("检查点击图片 0x{id:08x}"))?;
        ensure!(
            pixels.chunks_exact(3).all(|p| p[2] == 0),
            "共享点击图片 0x{id:08x} 含非透明像素"
        );
    }
    Ok(())
}

pub(super) fn action(page: &Directory<'_>, data: &[u8]) -> Result<Detail> {
    ensure!(data.len() == 56, "Lua 点击记录长度应为 56");
    let key = text(&data[..40])?;
    ensure!(
        (1..40).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic()),
        "Lua 点击区域名称无效"
    );
    let kind = u16_at(data, 40);
    let route = u16_at(data, 42);
    ensure!(
        kind == 1 && u32_at(data, 44) == 0 && route & 0xf003 == 0x1003,
        "未知的 Lua 点击类型或目标 0x{kind:04x}/0x{route:04x}"
    );
    let image = u32_at(data, 48);
    let raw = page.target(image, &[2])?;
    let width = u16_at(data, 52);
    let height = u16_at(data, 54);
    ensure!(
        (width, height) == (u16_at(raw, 4), u16_at(raw, 6)),
        "Lua 点击图片与区域宽高不符"
    );
    Ok(Detail::Button {
        key: key.to_owned(),
        kind,
        route,
        image,
        width,
        height,
    })
}
