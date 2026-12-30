//! Measure the original segments after viewBox scaling. Split the stroke
//! at fixed parameters so extending one long curve cannot change the
//! rasterizer's approximation of its entire visible prefix.
use anyhow::{Result, ensure};
use kurbo::{CubicBez, Line, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, QuadBez};
use zeno::Command;

// Distances and the inverse length tolerance are both in device pixels.
const TOLERANCE: f64 = 0.01;

struct Piece {
    index: usize,
    count: usize,
    segment: PathSeg,
    start: f64,
    end: f64,
}

pub(super) struct Trail {
    path: Vec<Command>,
    pieces: Vec<Piece>,
    length: f64,
}

pub(super) struct Tip {
    pub center: (f64, f64),
    pub angle: f64,
}

fn point(p: zeno::Point) -> Point {
    Point::new(f64::from(p.x), f64::from(p.y))
}

fn pixel(p: Point) -> zeno::Point {
    zeno::Point::new(p.x as f32, p.y as f32)
}

// Dashing changes only the visible stroke. In particular the marker must
// keep travelling across the gaps at the speed of the undashed curve.
pub(super) struct Pattern {
    lengths: Vec<f64>,
    offset: f64,
}

impl Pattern {
    pub fn new(style: &super::PathStyle, (w, h): (u16, u16)) -> Result<Self> {
        // SVG percentages use the normalized diagonal of the viewport.
        let axis = f64::from(w).hypot(f64::from(h)) * std::f64::consts::FRAC_1_SQRT_2;
        let mut lengths: Vec<_> = style.dashes.iter().map(|v| v.of(axis)).collect();
        let total = lengths.iter().sum::<f64>();
        ensure!(
            lengths.iter().all(|&n| n >= 0.) && (2. * total).is_finite(),
            "stroke-dasharray 需要有限的非负长度"
        );
        if total == 0. {
            lengths.clear();
        }
        let offset = style.dash_offset.of(axis);
        ensure!(offset.is_finite(), "stroke-dashoffset 需要有限的长度");
        Ok(Self { lengths, offset })
    }

    pub fn solid(&self) -> bool {
        self.lengths.is_empty()
    }

    pub fn check(&self, path: &[Command]) -> Result<()> {
        // Bound expansion once on the whole stroke before sampling its
        // prefixes. Even a very short pattern must not allocate unboundedly.
        ensure!(
            self.solid() || self.apply(path).nth(16384).is_none(),
            "虚线展开超过 16384 条绘制指令，请加长虚线或间隔"
        );
        Ok(())
    }

    pub fn apply<'a>(&'a self, path: &'a [Command]) -> impl Iterator<Item = Command> + 'a {
        use Command::*;
        let elements = path.iter().map(|&cmd| match cmd {
            MoveTo(p) => PathEl::MoveTo(point(p)),
            LineTo(p) => PathEl::LineTo(point(p)),
            QuadTo(a, p) => PathEl::QuadTo(point(a), point(p)),
            CurveTo(a, b, p) => PathEl::CurveTo(point(a), point(b), point(p)),
            Close => PathEl::ClosePath,
        });
        let mut start = None;
        kurbo::dash(elements, self.offset, &self.lengths).map(move |el| {
            let origin = start.take();
            match el {
                PathEl::MoveTo(p) => {
                    start = Some(p);
                    MoveTo(pixel(p))
                }
                // Kurbo emits M p L p for a dot. Zeno drops repeated
                // points but preserves the caps of an empty closed contour.
                PathEl::LineTo(p) if origin == Some(p) => Close,
                PathEl::LineTo(p) => LineTo(pixel(p)),
                PathEl::QuadTo(a, p) => QuadTo(pixel(a), pixel(p)),
                PathEl::CurveTo(a, b, p) => CurveTo(pixel(a), pixel(b), pixel(p)),
                PathEl::ClosePath => Close,
            }
        })
    }
}

fn command(segment: PathSeg) -> Command {
    match segment {
        PathSeg::Line(l) => Command::LineTo(pixel(l.p1)),
        PathSeg::Quad(q) => Command::QuadTo(pixel(q.p1), pixel(q.p2)),
        PathSeg::Cubic(c) => Command::CurveTo(pixel(c.p1), pixel(c.p2), pixel(c.p3)),
    }
}

/// Reverse both the contours and their segments. In particular a closed
/// contour starts at its original seam and walks the closing edge first.
/// Reversing percentages alone would still expose the forward stroke.
pub(super) fn reverse(commands: &[Command]) -> Vec<Command> {
    use Command::*;
    let mut out = Vec::with_capacity(commands.len());
    let mut pen = zeno::Point::default();
    let mut origin = pen;
    let mut start = 0;
    for &cmd in commands {
        match cmd {
            MoveTo(p) => {
                if start < out.len() {
                    out.push(MoveTo(pen));
                }
                start = out.len();
                origin = p;
                pen = p;
            }
            LineTo(p) => {
                out.push(LineTo(pen));
                pen = p;
            }
            QuadTo(a, p) => {
                out.push(QuadTo(a, pen));
                pen = p;
            }
            CurveTo(a, b, p) => {
                out.push(CurveTo(b, a, pen));
                pen = p;
            }
            Close if start < out.len() => {
                if pen != origin {
                    out.push(LineTo(pen));
                }
                // A straight first edge can become the new closing edge.
                // Keep a curved one intact, followed by a zero-length close.
                if matches!(out[start], LineTo(_)) {
                    out[start] = Close;
                } else {
                    out.insert(start, Close);
                }
                out.push(MoveTo(origin));
                start = out.len();
                pen = origin;
            }
            Close => (),
        }
    }
    if start < out.len() {
        out.push(MoveTo(pen));
    }
    out.reverse();
    out
}

impl Trail {
    pub fn new(commands: &[Command]) -> Result<Self> {
        let trail = Self::prepare(commands, true);
        ensure!(!trail.pieces.is_empty(), "进度路径的长度必须大于零");
        Ok(trail)
    }

    // A static stroke must still match the 100% pose, even if no motion
    // was requested. Zero-length strokes are valid in a static drawing.
    pub fn stroke(commands: &[Command]) -> Vec<Command> {
        Self::prepare(commands, false).path
    }

    fn prepare(commands: &[Command], measure: bool) -> Self {
        let mut path = Vec::with_capacity(commands.len());
        let mut pieces = Vec::new();
        // Limit extra subdivisions even for a large, off-screen drawing.
        let mut extra = 8192;
        let mut length = 0.;
        let mut pen = Point::ZERO;
        let mut origin = pen;
        for &cmd in commands {
            let segment = match cmd {
                Command::MoveTo(p) => {
                    pen = point(p);
                    origin = pen;
                    path.push(cmd);
                    continue;
                }
                Command::LineTo(p) => PathSeg::Line(Line::new(pen, point(p))),
                Command::QuadTo(a, p) => PathSeg::Quad(QuadBez::new(pen, point(a), point(p))),
                Command::CurveTo(a, b, p) => {
                    PathSeg::Cubic(CubicBez::new(pen, point(a), point(b), point(p)))
                }
                Command::Close => PathSeg::Line(Line::new(pen, origin)),
            };
            pen = segment.end();
            let len = segment.arclen(TOLERANCE);
            let end = length + len;
            let index = path.len();
            // Use exact Bezier subcurves, not line approximations. Aim
            // for 16 px of stroke per piece. Only the tip piece changes.
            let count = match segment {
                PathSeg::Line(_) => 1,
                _ => ((len / 16.).ceil() as usize).clamp(1, 1 + extra),
            };
            if count == 1 {
                path.push(cmd);
            } else {
                extra -= count - 1;
                for i in 0..count {
                    let range = i as f64 / count as f64..(i + 1) as f64 / count as f64;
                    path.push(command(segment.subsegment(range)));
                }
            }
            if measure && end > length {
                pieces.push(Piece {
                    index,
                    count,
                    segment,
                    start: length,
                    end,
                });
                length = end;
            }
        }
        Self {
            path,
            pieces,
            length,
        }
    }

    pub fn path(&self) -> &[Command] {
        &self.path
    }

    /// At an exact boundary the tip still belongs to the previous segment.
    /// A move to the next contour costs no distance.
    pub fn trace(&self, fraction: f64, out: &mut Vec<Command>) -> Tip {
        let distance = fraction * self.length;
        let piece = &self.pieces[self.pieces.partition_point(|p| p.end < distance)];
        let segment = piece.segment;
        out.clear();
        let t = if fraction <= 0. {
            0.
        } else if distance >= piece.end {
            let end = if fraction == 1. {
                self.path.len()
            } else {
                piece.index + piece.count
            };
            out.extend_from_slice(&self.path[..end]);
            1.
        } else {
            let t = segment.inv_arclen(distance - piece.start, TOLERANCE);
            let n = piece.count as f64;
            let done = ((t * n) as usize).min(piece.count);
            out.extend_from_slice(&self.path[..piece.index + done]);
            let start = done as f64 / n;
            if t > start {
                out.push(command(segment.subsegment(start..t)));
            }
            t
        };
        let center = segment.eval(t);
        // Sample either side of t so a repeated Bezier handle at an end
        // point does not leave the marker with a zero derivative.
        let tangent = segment.eval((t + 0.0001).min(1.)) - segment.eval((t - 0.0001).max(0.));
        Tip {
            center: (center.x, center.y),
            angle: tangent.atan2().to_degrees(),
        }
    }
}
