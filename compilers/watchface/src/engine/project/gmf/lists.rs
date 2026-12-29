//! Exported indices only contain the low word of each threshold.
//! Recover the original signed value when that word hasn't been edited.
use super::{controls::binding, *};
use crate::{engine::model::Rotation, runtime::property::Property};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Number {
    data_src: String,
    image_list: Vec<String>,
    image: Option<String>,
    show_count: Option<u8>,
    #[serde(default)]
    show_zero: bool,
    align: Option<u8>,
    #[serde(default)]
    // Some editors export the signed spacing as its storage byte.
    spacing: i16,
}

impl Number {
    pub fn lower(&self, el: &Element, dir: &str, res: &mut Resources<'_>) -> Result<Kind> {
        let Self {
            data_src,
            image_list,
            image,
            show_count,
            show_zero,
            align,
            spacing,
        } = self;
        // Six-digit GMF IDs include the format byte. In particular,
        // 082105 is a five-place step count even in editors showing 2.
        let (mut source, format) =
            if data_src.len() == 6 && data_src.bytes().all(|c| c.is_ascii_hexdigit()) {
                (
                    binding(&data_src[..4])?,
                    u8::from_str_radix(&data_src[4..], 16)?,
                )
            } else {
                let n = show_count.context("四位 dataSrc 需要 showCount")?;
                ensure!(n <= 15, "showCount 最多 15 位");
                (binding(data_src)?, n)
            };
        let (digits, decimals) = (format & 15, format >> 4);
        ensure!((-128..=255).contains(spacing), "spacing 超出单字节范围");
        DigitRun::check_sheet(source.code, digits, decimals, image_list.len())
            .context("dataSrc 或 showCount")?;
        let align = match align.unwrap_or(1) {
            0 => Align::End,
            1 => Align::Start,
            2 => Align::Center,
            _ => bail!("align 应为右 0、左 1 或居中 2"),
        };
        let mut point_spacing = 0;
        let mut trailing_zero = false;
        let mut angle = 0;
        if let Some(Property::Digits {
            point_spacing: point,
            match_unit,
            interval_ms,
            angle: degrees,
            trailing_zero: pad,
            ..
        }) = el.cached(image_list.len())
        {
            source = records::live(
                source.code,
                interval_ms,
                match_unit && Binding::is_temperature(source.code),
            )?;
            angle = degrees;
            if decimals > 0 {
                point_spacing = point;
                trailing_zero = pad;
            }
        }
        Ok(Kind::Digits(DigitRun {
            hide_missing: false,
            files: res.frames(dir, image_list)?,
            source,
            digits,
            decimals,
            align,
            spacing: *spacing as i8,
            suffix: image
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|n| res.image(dir, n))
                .transpose()?,
            blanking: !*show_zero,
            trailing_zero,
            angle,
            origin: NumberOrigin::Anchor,
            point_spacing,
        }))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct List {
    data_src: String,
    image_list: Vec<String>,
    #[serde(default)]
    image_index_list: Vec<i32>,
}

impl List {
    pub fn lower(&self, el: &Element, dir: &str, res: &mut Resources<'_>) -> Result<Kind> {
        let files = res.frames(dir, &self.image_list)?;
        let mut source = binding(&self.data_src)?;
        let mut keys = self.image_index_list.clone();
        let mut missing = false;
        let mut angle = 0;
        if let Some(Property::Selection {
            values,
            interval_ms,
            angle_degrees,
            missing_frame,
            ..
        }) = el.cached(files.len())
        {
            source.interval = interval_ms;
            // Legacy, non-indexed GMF rewrites the whole mapping tag
            // (including the low angle byte) when a list is supplied.
            // Only indexed exports carry the original rotation reliably.
            if el.prop7_index.is_some() || keys.is_empty() {
                angle = angle_degrees;
            }
            if values.len() == keys.len() {
                for (edited, original) in keys.iter_mut().zip(values) {
                    if *edited == i32::from(original as u16) {
                        *edited = original;
                    }
                }
                missing = missing_frame.is_some() && keys.last().is_none_or(|&v| v == i32::MAX);
            }
        }
        if keys.len() == files.len() && Binding::is_temperature(source.code) {
            for value in &mut keys {
                if let Ok(unsigned) = u16::try_from(*value) {
                    *value = i32::from(unsigned as i16);
                }
            }
        }
        selection(source, files, keys, angle, missing)
    }
}

// A per-frame table lists thresholds. A longer GMF table instead
// maps consecutive readings (starting at zero) to frame indices.
// Emit one threshold per change so a full-screen background is not
// duplicated for every hour.
pub(super) fn selection(
    source: Binding,
    mut files: Vec<ImageRef>,
    mut keys: Vec<i32>,
    angle: i16,
    has_missing: bool,
) -> Result<Kind> {
    if keys.len() > files.len() {
        let original = std::mem::take(&mut files);
        for (value, index) in std::mem::take(&mut keys).into_iter().enumerate() {
            let frame = original
                .get(index as usize)
                .with_context(|| format!("imageIndexList[{value}] 的帧号 {index} 超出图集范围"))?;
            if files.last() != Some(frame) {
                ensure!(files.len() < 255, "imageIndexList 变化区间超过 255 个");
                files.push(frame.clone());
                keys.push(value.try_into()?);
            }
        }
    }
    ensure!(
        keys.is_empty() || keys.len() == files.len(),
        "imageIndexList 的阈值数量少于帧数"
    );
    let missing = if has_missing {
        if let Some(last) = keys.pop() {
            ensure!(last == i32::MAX, "缺失状态的阈值异常");
        }
        files.pop()
    } else {
        None
    };
    Ok(Kind::Atlas {
        mapping: FrameMap::build(&mut files, keys, missing)?,
        files,
        source,
        rotation: (angle != 0).then_some(Rotation {
            degrees: angle,
            pivot: Some((0, 0)),
        }),
    })
}
