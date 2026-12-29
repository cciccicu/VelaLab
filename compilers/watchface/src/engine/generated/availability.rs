//! Loss of a reading has its own atlas slot. Zero and negative values
//! remain ordinary data. Some weather fields also have valid numeric
//! indices that mean a forecast is unavailable.
use super::{FrameMap, ImageRef, Kind, Page, Picture, files};
use crate::{
    engine::model::{FrameStart, MissingFrame, Visibility},
    sources::unknown_weather,
};
use anyhow::{Result, bail, ensure};

impl Page {
    pub(in crate::engine) fn empty_frame(
        &mut self,
        (width, height): (u16, u16),
    ) -> Result<ImageRef> {
        let count = files::pixels(width.into(), height.into())?;
        self.add_picture(Picture {
            width,
            height,
            rgba: vec![0; count * 4],
        })
    }

    fn transparent(&mut self, file: &ImageRef) -> Result<ImageRef> {
        let size = self.dimensions(file, None)?;
        self.empty_frame(size)
    }

    /// One selector can drive fixed artwork or suppress a reading on its
    /// own missing event. Stacking unrelated selectors loses the first one.
    pub fn apply_visibility(&mut self, kind: &mut Kind, filter: Visibility) -> Result<()> {
        match (&*kind, filter) {
            (Kind::Static { file, button: None }, _) => {
                *kind = self.conditional(file.clone(), filter)?;
                Ok(())
            }
            (Kind::Digits(run), Visibility::Available(code)) if run.source.code == code => {
                self.hide_missing(kind)
            }
            (Kind::Atlas { source, .. }, Visibility::Available(code)) if source.code == code => {
                self.hide_missing(kind)
            }
            (
                Kind::Static {
                    button: Some(_), ..
                },
                _,
            ) => bail!("条件显隐不能与点击动作 action 同时使用，请用独立 tap 或实时条件"),
            _ => {
                bail!("显隐只支持静态图层、本地固定文字，或与 available 使用同一数据源的数字和图集")
            }
        }
    }

    pub fn conditional(&mut self, file: ImageRef, visibility: Visibility) -> Result<Kind> {
        let empty = self.transparent(&file)?;
        let (code, mut files, starts, missing) = match visibility {
            Visibility::On(code) => (code, vec![empty, file], vec![0, 1], None),
            Visibility::Off(code) => (code, vec![file, empty.clone()], vec![0, 1], Some(empty)),
            Visibility::Available(code) | Visibility::Unavailable(code) => {
                let (ok, absent) = if matches!(visibility, Visibility::Available(_)) {
                    (file, empty)
                } else {
                    (empty, file)
                };
                if let Some(range) = unknown_weather(code) {
                    (
                        code,
                        vec![ok.clone(), absent.clone(), ok],
                        vec![i32::MIN, range.start, range.end],
                        Some(absent),
                    )
                } else {
                    (code, vec![ok], vec![i32::MIN], Some(absent))
                }
            }
        };
        let mapping = FrameMap::build(&mut files, starts, missing)?;
        Ok(Kind::Atlas {
            files,
            mapping,
            source: code.into(),
            rotation: None,
        })
    }

    pub fn hide_missing(&mut self, kind: &mut Kind) -> Result<()> {
        match kind {
            Kind::Digits(run) => {
                ensure!(
                    unknown_weather(run.source.code).is_none(),
                    "未知天气有独立编号，请用 atlas 处理"
                );
                run.hide_missing = true;
                Ok(())
            }
            Kind::Atlas {
                files,
                mapping,
                source,
                ..
            } => self.mask_frames(files, mapping, source.code),
            _ => bail!("hide-missing 需要单个数字或状态图集"),
        }
    }

    fn mask_frames(
        &mut self,
        files: &mut Vec<ImageRef>,
        mapping: &mut FrameMap,
        code: [u8; 2],
    ) -> Result<()> {
        let mut starts = match mapping {
            FrameMap::Ordinal => (0..files.len() as i32).map(FrameStart::Value).collect(),
            FrameMap::Thresholds { starts, missing } => match missing {
                MissingFrame::Explicit => bail!("隐藏无数据的图集不能同时指定 missing 帧"),
                MissingFrame::Hidden => return Ok(()),
                MissingFrame::None => std::mem::take(starts),
            },
        };
        let empty = self.transparent(&files[0])?;
        if let Some(range) = unknown_weather(code) {
            // The renderer clamps values below the first threshold to
            // frame zero. Make that interval explicit before inserting
            // a transparent frame ahead of all authored thresholds.
            if starts[0].key() >= range.end {
                starts[0] = FrameStart::Value(i32::MIN);
            }
            let n = starts.partition_point(|x| x.key() < range.start);
            let end = starts.partition_point(|x| x.key() < range.end);
            for start in &starts[n..end] {
                if let FrameStart::Value(key) = start {
                    bail!("天气图集的 {key} 帧与隐藏未知天气的要求冲突");
                }
            }
            // Resume the original state at the first known code. For an
            // exact 37 this is the fallback at 38, not the image at 37.
            if starts.get(end).map(|s| s.key()) != Some(range.end) {
                starts.insert(end, FrameStart::Value(range.end));
                files.insert(end, files[end.saturating_sub(1)].clone());
            }
            starts.splice(n..end, [FrameStart::Value(range.start)]);
            files.splice(n..end, [empty.clone()]);
        }
        ensure!(files.len() < 255, "保留 missing 后最多 254 个常规状态");
        files.push(empty);
        *mapping = FrameMap::Thresholds {
            starts,
            missing: MissingFrame::Hidden,
        };
        Ok(())
    }
}
