//! Some GMF groups have no editable child elements. Decode their local
//! references into normal widgets, leaving resource IDs to the output layout.
use super::{
    Action, Control, Element, GroupStyle, Kind, NumberOrigin, Page, Panel, Resources, Widget,
    assets,
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Extra {
    idx: u32,
    raw: String,
}

pub(super) struct Tables<'a> {
    props: BTreeMap<u32, &'a str>,
    images: Option<&'a [u32]>,
    lists: Option<&'a [u32]>,
}

fn bytes(text: &str, length: usize) -> Result<Vec<u8>> {
    ensure!(
        text.len() == length * 2 && text.bytes().all(|b| b.is_ascii_hexdigit()),
        "需要 {length} 字节的十六进制记录"
    );
    (0..text.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&text[i..i + 2], 16)?))
        .collect()
}

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn reference(data: &[u8], at: usize, table: u8) -> Result<u32> {
    ensure!(data[at + 3] == table, "需要第 {table} 表的引用");
    Ok(u32::from_le_bytes([
        data[at],
        data[at + 1],
        data[at + 2],
        0,
    ]))
}

fn layout(word: u32) -> Result<u32> {
    let (main, cross, items) = ((word >> 2) & 7, (word >> 5) & 7, (word >> 8) & 7);
    let gap = ((word >> 11) & 511) as i16;
    let gap = if word & (1 << 20) != 0 { -gap } else { gap };
    let encoded = super::super::groups::flex(word & 1 != 0, main, cross, items, gap)?;
    ensure!(
        main <= 2 && cross <= 2 && items <= 2 && encoded == word,
        "分组布局无效"
    );
    Ok(encoded)
}

// Bits 4..11 select a system destination. Route 255 needs a separate
// application-name record, which is not present in a plain shortcut.
fn shortcut(route: u16) -> Result<Action> {
    ensure!(
        route & 15 == 3 && (0x13..0xff3).contains(&route),
        "不支持的系统跳转 {route:04X}"
    );
    Ok(Action::Shortcut(route))
}

impl<'a> Tables<'a> {
    pub(super) fn new(
        extra: &'a [Extra],
        images: Option<&'a [u32]>,
        lists: Option<&'a [u32]>,
    ) -> Result<Self> {
        let mut props = BTreeMap::new();
        for entry in extra {
            ensure!(
                props.insert(entry.idx, entry.raw.as_str()).is_none(),
                "重复的 extraProp7 索引 {}",
                entry.idx
            );
        }
        Ok(Self {
            props,
            images,
            lists,
        })
    }

    fn image(&self, index: u32) -> Result<String> {
        ensure!(
            self.images.is_none_or(|ids| ids.contains(&index)),
            "imageDefs 缺少图片 {index}"
        );
        Ok(format!("image_{index:04}"))
    }

    // Resolve only referenced entries. Deleted widgets can leave unused
    // extraProp7 rows and artwork from earlier edits in the project.
    fn digits(&self, index: u32, res: &mut Resources<'_>, dir: &str) -> Result<Kind> {
        let raw = self
            .props
            .get(&index)
            .with_context(|| format!("缺少 extraProp7[{index}]"))?;
        let data = bytes(raw, 20).with_context(|| format!("extraProp7[{index}]"))?;
        let flags = data[3];
        ensure!(
            flags >> 4 == 1 && word(&data, 4) == 0,
            "仅支持常显数字 extraProp7[{index}]"
        );
        let interval = word(&data, 6);
        ensure!(
            interval == 0 || (16..=1000).contains(&interval),
            "数字刷新间隔无效"
        );
        let atlas = reference(&data, 8, 3)?;
        ensure!(
            self.lists.is_none_or(|ids| ids.contains(&atlas)),
            "imageListDefs 缺少图集 {atlas}"
        );
        let mut frames = vec![];
        for i in 0..=12 {
            let name = format!("imagelist_{atlas:04}_{i:04}");
            if assets::resolve_optional(res.root, &format!("{dir}/{name}.png"))?.is_some() {
                ensure!(frames.len() == i, "数字图集 {atlas} 帧号不连续");
                frames.push(name);
            }
        }
        let suffix = if data[16..] == [0; 4] {
            None
        } else {
            Some(self.image(reference(&data, 16, 2)?)?)
        };
        let mut kind = Control::Number {
            data_src: format!("{:02X}{:02X}{:02X}", data[0], data[1], data[2]),
            image_list: frames,
            image: suffix,
            show_count: None,
            show_zero: flags & 4 != 0,
            align: Some(flags & 3),
            spacing: i16::from(data[13] as i8),
        }
        .lower(res, dir)?;
        if let Kind::Digits {
            source,
            origin,
            angle,
            trailing_zero,
            decimals,
            ..
        } = &mut kind
        {
            ensure!(
                *decimals > 0 || (data[12] == 0 && flags & 8 == 0),
                "整数控件带有小数格式"
            );
            source.interval = interval;
            *origin = NumberOrigin::Anchor {
                point_spacing: data[12] as i8,
            };
            *angle = word(&data, 14) as i16;
            *trailing_zero = flags & 8 != 0;
        }
        Ok(kind)
    }

    pub(super) fn group(
        &self,
        el: &Element,
        res: &mut Resources<'_>,
        dir: &str,
        location: String,
        page: &mut Page,
    ) -> Result<Widget> {
        let length = el.prop9_length.context("jumpRaw 缺少 prop9Length")?;
        ensure!(
            (52..=44 + 255 * 8 + 8).contains(&length),
            "prop9Length 无效"
        );
        let data =
            bytes(el.jump_raw.as_deref().context("缺少 jumpRaw")?, length).context("jumpRaw")?;
        let code = bytes(el.jump_code.as_deref().context("jumpRaw 缺少 jumpCode")?, 4)
            .context("jumpCode")?;
        ensure!(
            el.jump_name.as_deref().is_none_or(str::is_empty),
            "jumpRaw 与 jumpName 不能同时指定"
        );
        // An overlay exported as a touch area has its shortcut at byte 34
        // and width first. Its placeholder image isn't a project asset.
        if length == 56 && el.prop9_index.is_none() && data[34..38] == code {
            let flags = word(&code, 2);
            ensure!(
                code[0] == 1
                    && matches!(code[1], 0 | 12)
                    && flags & 0xe000 == 0
                    && data[40] == 1
                    && data[44..48] == [0; 4]
                    && data[51] == 2,
                "不支持的 jumpRaw 触摸区域"
            );
            let size = (word(&data, 52), word(&data, 54));
            ensure!(size.0 > 0 && size.1 > 0, "点击区域尺寸无效");
            return Ok(Widget {
                location,
                x: el.x,
                y: el.y,
                name: String::new(),
                size,
                kind: Kind::Static {
                    file: page.solid_box(4, 4, "000000", 0)?,
                    button: Some(shortcut(flags & 0x0ff3)?),
                },
            });
        }
        ensure!(
            data[36..40] == [0; 4] && data[40..44] == code && code[0] > 0 && code[1] == 0,
            "jumpRaw 分组头与 jumpCode 不符"
        );
        let bits = word(&code, 2);
        let flags = bits & 0xf000;
        let action = match bits & 0x0fff {
            0 => None,
            route => Some(shortcut(route)?),
        };
        ensure!(
            matches!(flags, 0 | 0x1000 | 0x5000),
            "不支持的 jumpRaw 分组标志 {flags:04X}"
        );
        let end = 44 + usize::from(code[0]) * 8;
        ensure!(
            length == end + flags.count_ones() as usize * 4,
            "prop9Length 与成员数量不符"
        );
        let size = if flags & 0x1000 != 0 {
            let size = (word(&data, end + 2), word(&data, end));
            ensure!(size.0 > 0 && size.1 > 0, "分组尺寸无效");
            size
        } else {
            (0, 0)
        };
        let layout = if flags & 0x4000 != 0 {
            Some(layout(u32::from_le_bytes(data[end + 4..].try_into()?))?)
        } else {
            None
        };
        let name = std::str::from_utf8(&data[..36])?.trim_end_matches('\0');
        ensure!(!name.contains('\0'), "分组名中含空字符");
        let mut children = Vec::new();
        for (i, child) in data[44..end].chunks_exact(8).enumerate() {
            let kind = match child[7] {
                2 => Kind::Static {
                    file: res.image(dir, &self.image(reference(child, 4, 2)?)?)?,
                    button: None,
                },
                7 => self.digits(reference(child, 4, 7)?, res, dir)?,
                table => bail!("不支持 jumpRaw 成员表 {table}"),
            };
            children.push(Widget {
                location: format!("{location} 第 {} 个成员", i + 1),
                name: String::new(),
                x: word(child, 0) as i16,
                y: word(child, 2) as i16,
                size: (0, 0),
                kind,
            });
        }
        Ok(Widget {
            location,
            name: name.to_owned(),
            x: el.x,
            y: el.y,
            size,
            kind: Kind::Group {
                style: GroupStyle::Panel(Panel {
                    choice: None,
                    branch: None,
                    layout,
                    action,
                }),
                children,
            },
        })
    }
}
