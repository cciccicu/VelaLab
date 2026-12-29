//! One integer can drive both the branch and the images inside it.
//! Intersect their ranges, then collect the visible frames at each
//! position. Selectors for one layer are mutually exclusive.
mod digits;

use super::{
    Arm, Comparison, FrameMap, ImageRef, Kind, MissingFrame, Operator, Page, Rotation, Rule, Widget,
};
use crate::{
    engine::assets::Inputs,
    sources::{digits, last_index},
};
use anyhow::{Context, Result, bail, ensure};
use indexmap::IndexMap;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

impl Comparison {
    // Each comparison is constant between these integer boundaries.
    fn boundaries(self) -> impl Iterator<Item = i32> {
        use Operator::*;
        let at = matches!(self.op, Equal | Less | AtLeast).then_some(self.value);
        let after = matches!(self.op, Equal | Greater | AtMost)
            .then(|| self.value.checked_add(1))
            .flatten();
        at.into_iter().chain(after).filter(|&x| x < i32::MAX)
    }
}

// Only bounded, two-digit fields can be expanded to a table of whole
// samples. A steps column is usable on its own, never as a steps table.
fn whole(code: [u8; 2]) -> [u8; 2] {
    let [field, kind] = code;
    let base = [field & !7, kind];
    if field & 7 <= 2 && digits(base) == Some(2) && last_index(base).is_some() {
        base
    } else {
        code
    }
}

fn column(input: [u8; 2], field: [u8; 2]) -> u8 {
    if input == field { 0 } else { field[0] & 7 }
}

fn project(value: i32, column: u8) -> i32 {
    match column {
        1 => value % 10,
        2 => value / 10,
        _ => value,
    }
}

fn frame_source(w: &Widget) -> Option<[u8; 2]> {
    match &w.kind {
        Kind::Atlas { source, .. } if source.rule == Rule::Always => Some(source.code),
        Kind::Digits(run) if run.can_select_glyphs() => Some(run.source.code),
        _ => None,
    }
}

pub(super) struct Selectors<'a> {
    source: [u8; 2],
    domain: Range<i32>,
    ranges: Vec<Vec<Range<i32>>>,
    global_tint: bool,
    inputs: &'a Inputs,
}

impl<'a> Selectors<'a> {
    pub fn new(arms: &[Arm<'_>], inputs: &'a Inputs, global_tint: bool) -> Result<Self> {
        let tests = || {
            arms.iter()
                .filter_map(|arm| arm.test)
                .flat_map(|t| t.comparisons())
        };
        let mut comparisons = tests();
        let first = comparisons.next().context("缺少判断条件")?.source;
        let base = whole(first);
        let mut mixed = false;
        for cmp in comparisons {
            if cmp.source != first {
                ensure!(whole(cmp.source) == base, "不能比较多个数据源");
                mixed = true;
            }
        }
        let mut frames = arms
            .iter()
            .flat_map(|arm| arm.panels)
            .filter_map(|panel| panel.kind.branch())
            .flat_map(|(_, children)| children)
            .filter_map(frame_source);

        // Only crossing between columns requires splitting at every
        // possible value. A ones digit repeats at each decade.
        let (source, domain, cuts) =
            if mixed || frames.any(|code| code != first && whole(code) == base) {
                let last = last_index(base).context("数据源没有有限的数字范围")?;
                let domain = 0..i32::from(last) + 1;
                let cuts = domain.clone().collect();
                (base, domain, cuts)
            } else {
                let mut cuts = BTreeSet::from([i32::MIN]);
                for cmp in tests() {
                    cuts.extend(cmp.boundaries());
                    ensure!(cuts.len() <= 254, "条件拆分后超过 254 个数值区间");
                }
                (first, i32::MIN..i32::MAX, cuts)
            };
        let mut ranges = vec![vec![]; arms.len()];
        let mut cuts = cuts.into_iter().peekable();
        while let Some(value) = cuts.next() {
            let i = arms
                .iter()
                .position(|arm| {
                    arm.test.is_none_or(|test| {
                        test.matches(|field| project(value, column(source, field)))
                    })
                })
                .context("缺少默认分支")?;
            ranges[i].push(value..cuts.peek().copied().unwrap_or(domain.end));
        }
        for (i, arm) in arms.iter().enumerate().filter(|(_, c)| c.test.is_some()) {
            ensure!(
                !ranges[i].is_empty(),
                "{} 分支不会匹配任何数值，请检查条件顺序",
                arm.panels[0].location
            );
        }
        Ok(Self {
            source,
            domain,
            ranges,
            inputs,
            global_tint,
        })
    }

    pub fn accepts(&self, w: &Widget) -> bool {
        matches!(w.kind, Kind::Static { button: None, .. })
            || frame_source(w).is_some_and(|code| code == self.source || whole(code) == self.source)
    }

    // Consume at most one item per branch. A shorter branch simply
    // contributes no image to this layer. The next layer paints above it.
    pub fn layer(
        &self,
        page: &mut Page,
        slot: &Widget,
        items: &[Option<Widget>],
        out: &mut Vec<Widget>,
    ) -> Result<()> {
        let mut tracks = IndexMap::new();
        let mut digits = false;
        for (i, item) in items.iter().enumerate() {
            let Some(w) = item else { continue };
            let mut part = Part {
                owner: w,
                ranges: &self.ranges[i],
                column: frame_source(w).map_or(0, |field| column(self.source, field)),
                otherwise: i + 1 == items.len(),
                tracks: &mut tracks,
                global_tint: self.global_tint,
            };
            let dimensions = |file: &ImageRef| page.dimensions(file, Some(self.inputs));
            let result = match &w.kind {
                Kind::Static { file, button: None } => dimensions(file).map(|size| {
                    let place = Placement::new(w, size);
                    part.paint(place, Some(i32::MIN..i32::MAX), file);
                    part.paint(place, None, file);
                }),
                Kind::Digits(run) => {
                    digits = true;
                    part.digits(run, dimensions)
                }
                Kind::Atlas {
                    files,
                    source,
                    mapping,
                    rotation,
                } => part.atlas(files, mapping, *rotation, source.interval, dimensions),
                _ => bail!("{} 不支持的条件图层", w.location),
            };
            result.with_context(|| w.location.clone())?;
        }
        // When a centered run grows, its leftmost cell can be added
        // after the rightmost one. Keep their native overlap order.
        if digits {
            tracks.sort_by_key(|(place, _), _| place.x);
        }
        for ((place, _), track) in tracks {
            if track.changes.is_empty() && track.missing.is_none() {
                continue;
            }
            let widget = track
                .emit(page, slot, self, place)
                .with_context(|| track.owner.location.clone())?;
            out.push(widget);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Placement {
    x: i16,
    y: i16,
    size: (u16, u16),
    rotation: Option<Rotation>,
    interval: u16,
}
impl Placement {
    fn new(w: &Widget, size: (u16, u16)) -> Self {
        Self {
            x: w.x,
            y: w.y,
            size,
            rotation: None,
            interval: 0,
        }
    }
}

struct Part<'a, 'b> {
    owner: &'a Widget,
    ranges: &'b [Range<i32>],
    column: u8,
    otherwise: bool,
    tracks: &'b mut IndexMap<(Placement, bool), Track<'a>>,
    global_tint: bool,
}

impl<'a> Part<'a, '_> {
    fn atlas(
        &mut self,
        files: &'a [ImageRef],
        mapping: &FrameMap,
        rotation: Option<Rotation>,
        interval: u16,
        dimensions: impl Fn(&ImageRef) -> Result<(u16, u16)>,
    ) -> Result<()> {
        let size = sheet(files, dimensions)?;
        let (count, missing) = match mapping {
            FrameMap::Thresholds {
                missing: MissingFrame::Explicit | MissingFrame::Hidden,
                ..
            } => (files.len() - 1, files.last()),
            _ => (files.len(), files.first()),
        };
        // Values below the first threshold select the first frame.
        let place = Placement {
            rotation,
            interval,
            ..Placement::new(self.owner, size)
        };
        let mut start = i32::MIN;
        for (i, file) in files[..count].iter().enumerate() {
            let end = if i + 1 == count {
                i32::MAX
            } else {
                match mapping {
                    FrameMap::Ordinal => (i + 1) as i32,
                    FrameMap::Thresholds { starts, .. } => starts[i + 1].key(),
                }
            };
            self.paint(place, Some(start..end), file);
            start = end;
        }
        if let Some(file) = missing {
            self.paint(place, None, file);
        }
        Ok(())
    }

    // An absent sample has its own frame, contributed by the default
    // branch only. A palette applied to an entire texture must never
    // recolor a fixed warning glyph in another interval.
    fn paint(&mut self, place: Placement, span: Option<Range<i32>>, file: &'a ImageRef) {
        if span.is_none() && !self.otherwise {
            return;
        }
        let key = (place, self.global_tint && file.varies());
        let track = self.tracks.entry(key).or_insert_with(|| Track {
            owner: self.owner,
            changes: BTreeMap::new(),
            missing: None,
        });
        let Some(span) = span else {
            track.missing = Some(file);
            return;
        };
        for range in self.ranges {
            if let Some(Range { start, end }) = intersect(self.column, range, &span) {
                track.changes.insert(start, Some(file));
                // A neighboring interval may already own the next frame.
                if end < i32::MAX {
                    track.changes.entry(end).or_insert(None);
                }
            }
        }
    }
}

fn intersect(column: u8, range: &Range<i32>, span: &Range<i32>) -> Option<Range<i32>> {
    if column != 0 {
        debug_assert_eq!(range.end, range.start + 1);
        return span
            .contains(&project(range.start, column))
            .then(|| range.clone());
    }
    let common = range.start.max(span.start)..range.end.min(span.end);
    (!common.is_empty()).then_some(common)
}

fn sheet(
    files: &[ImageRef],
    dimensions: impl Fn(&ImageRef) -> Result<(u16, u16)>,
) -> Result<(u16, u16)> {
    let size = dimensions(files.first().context("图集为空")?)?;
    for file in &files[1..] {
        ensure!(dimensions(file)? == size, "图集的每帧必须等大");
    }
    Ok(size)
}

struct Track<'a> {
    owner: &'a Widget,
    changes: BTreeMap<i32, Option<&'a ImageRef>>,
    missing: Option<&'a ImageRef>,
}

impl Track<'_> {
    fn emit(
        &self,
        page: &mut Page,
        slot: &Widget,
        plan: &Selectors<'_>,
        p: Placement,
    ) -> Result<Widget> {
        let mut empty: Option<ImageRef> = None;
        let mut resolve = |image: Option<&ImageRef>| -> Result<ImageRef> {
            if let Some(file) = image {
                return Ok(file.clone());
            }
            if let Some(file) = &empty {
                return Ok(file.clone());
            }
            let file = page.empty_frame(p.size)?;
            empty = Some(file.clone());
            Ok(file)
        };
        let mut files = vec![];
        let mut starts = vec![];
        if !self.changes.contains_key(&plan.domain.start) {
            files.push(resolve(None)?);
            starts.push(plan.domain.start);
        }
        for (&value, &file) in self.changes.range(plan.domain.clone()) {
            let file = resolve(file)?;
            if files.last() != Some(&file) {
                files.push(file);
                starts.push(value);
            }
        }
        let mapping = FrameMap::build(&mut files, starts, Some(resolve(self.missing)?))?;
        Ok(Widget {
            location: self.owner.location.clone(),
            name: self.owner.name.clone(),
            x: slot.x.checked_add(p.x).context("条件组叠加后 X 溢出")?,
            y: slot.y.checked_add(p.y).context("条件组叠加后 Y 溢出")?,
            size: p.size,
            kind: Kind::Atlas {
                source: super::Binding {
                    interval: p.interval,
                    ..plan.source.into()
                },
                files,
                mapping,
                rotation: p.rotation,
            },
        })
    }
}
