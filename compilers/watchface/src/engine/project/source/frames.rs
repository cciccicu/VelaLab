//! Frame selectors share ordering, exact matches, thresholds and no-data
//! handling. Each consumer reads its own payload after media selection.
use super::{Node, Scene, check_attributes, fields::optional, location};
use crate::engine::model::FrameMap;
use anyhow::{Context, Result, bail, ensure};

impl Scene<'_> {
    pub(super) fn states<T: Clone>(
        &self,
        n: Node<'_>,
        source: [u8; 2],
        extra: &[&str],
        read: impl Fn(Node<'_>) -> Result<T>,
    ) -> Result<(Vec<T>, FrameMap)> {
        let mut frames = Frames {
            items: vec![],
            starts: vec![],
            exact: vec![],
            fallback: None,
            missing: None,
        };
        for child in self.children(n) {
            let payload = |keys: &[&str]| {
                check_attributes(child, keys, extra)?;
                self.no_children(child)?;
                read(child)
            };
            frames
                .add(child, payload)
                .with_context(|| location(child))?;
        }
        if let Some(period) = optional(n, "period")? {
            frames.repeat(source, period)?;
        }
        frames.finish()
    }
}

struct Frames<T> {
    items: Vec<T>,
    starts: Vec<i32>,
    exact: Vec<(i32, T)>,
    fallback: Option<T>,
    missing: Option<T>,
}

impl<T: Clone> Frames<T> {
    fn add(&mut self, n: Node<'_>, payload: impl FnOnce(&[&str]) -> Result<T>) -> Result<()> {
        match n.tag_name().name() {
            "missing" | "default" => {
                let slot = if n.has_tag_name("missing") {
                    &mut self.missing
                } else {
                    &mut self.fallback
                };
                ensure!(slot.is_none(), "{} 重复", n.tag_name().name());
                *slot = Some(payload(&["media"])?);
            }
            "frame" => {
                ensure!(self.items.len() + self.exact.len() < 255, "图集最多 255 帧");
                let item = payload(&["at", "value", "media"])?;
                match (optional::<i32>(n, "at")?, optional(n, "value")?) {
                    (Some(_), Some(_)) => bail!("同一帧不能同时指定 at 和 value"),
                    (None, Some(key)) => self.exact.push((key, item)),
                    (at, None) => {
                        self.items.push(item);
                        self.starts.extend(at);
                    }
                }
            }
            tag => bail!("状态列表不支持 <{tag}>，请用 frame、default 或 missing"),
        }
        Ok(())
    }

    // Materialize each change in a bounded domain, not a timer or a
    // repeated subscription. A missing reading is outside that domain.
    fn repeat(&mut self, source: [u8; 2], period: i32) -> Result<()> {
        let last = crate::sources::last_index(source)
            .map(i32::from)
            .context("period 需要已知上限的非负整数读数，如 minute 或 second_ones")?;
        ensure!(
            (2..=last + 1).contains(&period),
            "period 应在 2..{} 之间",
            last + 1
        );
        ensure!(
            self.exact.is_empty() && self.fallback.is_none(),
            "period 不接受 value 精确匹配或 default，请用 at"
        );
        let count = self.items.len() as i32;
        ensure!(
            (2..=period).contains(&count),
            "period={period} 需要 2..{period} 个常规帧"
        );
        if self.starts.is_empty() {
            // floor((value % period) * count / period) chooses the frame.
            self.starts
                .extend((0..count).map(|i| (i * period + count - 1) / count));
        } else {
            ensure!(
                self.starts.len() == self.items.len()
                    && self.starts[0] == 0
                    && self.starts.is_sorted_by(|a, b| a < b)
                    && self.starts.last().is_some_and(|&v| v < period),
                "period 的 at 必须逐帧指定，从 0 开始严格递增且小于 {period}"
            );
        }
        for base in (period..=last).step_by(period as usize) {
            for i in 0..count as usize {
                let start = base + self.starts[i];
                if start > last {
                    break;
                }
                self.starts.push(start);
                self.items.push(self.items[i].clone());
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(Vec<T>, FrameMap)> {
        if !self.exact.is_empty() || self.fallback.is_some() {
            ensure!(
                self.items.is_empty(),
                "精确匹配需要每帧指定 value，不能混用序号或 at"
            );
            return FrameMap::exact(
                self.exact,
                self.fallback.context("按 value 精确匹配需要 default 帧")?,
                self.missing,
            );
        }
        let mapping = FrameMap::build(&mut self.items, self.starts, self.missing)?;
        Ok((self.items, mapping))
    }
}
