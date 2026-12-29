//! Sections 8 and 9 can also arrive as standalone GMF records. Resolve
//! cross-table references only in the context that owns the directory.
use super::{i16_at, text, u16_at, u32_at};
use anyhow::{Result, bail, ensure};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct Options {
    pub mode: u16,
    pub targets: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<(u16, u16)>,
}
#[derive(Debug, Serialize)]
pub(crate) struct Group {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_ref: Option<u32>,
    pub image: Option<u32>,
    pub flags: u16,
    pub focus: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternate_image: Option<u32>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub children: Vec<Child>,
    pub category: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_ref: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    pub layout: Option<u32>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Child {
    pub target: u32,
    pub x: i16,
    pub y: i16,
}

impl Options {
    pub fn read(b: &[u8], wide: bool) -> Result<Self> {
        ensure!(b.len() >= 4, "选项头被截断");
        let n = usize::from(u16_at(b, 0));
        let mode = u16_at(b, 2);
        ensure!((1..=256).contains(&n), "选项数目不符");
        let end = 4 + n * 4;
        let mut positions = vec![];
        let metadata = match mode {
            0 if b.len() == end => None,
            _ if (b[2] == 1 || (b[2] == 0x61 && n == 1)) && b[3] != 0 => {
                ensure!(b.len() == end + usize::from(b[3]) * 4, "位置表长度不符");
                for entry in b[end..].chunks_exact(4) {
                    let xy = u32_at(entry, 0);
                    ensure!(xy >> 20 == 0, "位置坐标保留位异常");
                    positions.push(((xy & 1023) as u16, (xy >> 10) as u16));
                }
                None
            }
            0x60 if n == 1 && (b.len() == end || (wide && b.get(end..) == Some(&[0; 4]))) => None,
            2 if wide && b.len() == end + 8 => Some([u32_at(b, end), u32_at(b, end + 4)]),
            _ => bail!("选项数目或模式 0x{mode:04x} 不符"),
        };
        let mut targets = Vec::with_capacity(n);
        for child in b[4..end].chunks_exact(4) {
            let id = u32_at(child, 0);
            ensure!(id >> 24 == 9, "选项需引用第 9 表");
            targets.push(id);
        }
        // Current wide option records end in a length followed by a
        // padded ASCII digit identifying the slot across styles and AOD.
        let (link, metadata) = match metadata {
            Some([4, key @ 49..=57]) => (Some(key as u8 - b'0'), None),
            other => (None, other),
        };
        Ok(Self {
            mode,
            targets,
            link,
            metadata,
            positions,
        })
    }
}

impl Group {
    pub fn read(b: &[u8], wide: bool) -> Result<Self> {
        ensure!(b.len() >= 44, "分组头被截断");
        let (name, name_ref) = if u32_at(b, 0) == u32::MAX {
            let id = u32_at(b, 4);
            ensure!(b[8..36] == [0; 28], "多语言分组名称保留位无效");
            (String::new(), Some(id))
        } else {
            (text(&b[..36])?.to_owned(), None)
        };
        let thumb = u32_at(b, 36);

        let n = b[40] as usize;
        let flags = u16_at(b, 42);
        let stride = if wide { 12 } else { 8 };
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
        let alternate_image = field(8)?;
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

        let mut children = Vec::with_capacity(n);
        for item in b[44..end].chunks_exact(stride) {
            ensure!(stride == 8 || u32_at(item, 8) == 0, "分组子项保留字段异常");
            let target = u32_at(item, 4);
            ensure!(
                matches!(target >> 24, 2 | 4 | 7 | 9),
                "不支持的分组成员引用 0x{target:08x}"
            );
            children.push(Child {
                target,
                x: i16_at(item, 0),
                y: i16_at(item, 2),
            });
        }
        Ok(Self {
            name,
            name_ref,
            image: (thumb != 0).then_some(thumb),
            flags,
            focus,
            alternate_image,
            width: dimensions.map(|d| (d >> 16) as u16),
            height: dimensions.map(|d| d as u16),
            children,
            category: b[41],
            parameter,
            extra,
            text_ref,
            app_name,
            layout,
        })
    }
}
