//! Measure after viewBox scaling. Only the final visible segment is
//! split for each sample. Keep earlier curves, moves and joins intact.
use anyhow::{Result, ensure};
use kurbo::{CubicBez, Line, ParamCurve, ParamCurveArclen, PathSeg, Point, QuadBez};
use zeno::Command;

// Distances and the inverse length tolerance are both in device pixels.
const TOLERANCE: f64 = 0.01;

struct Piece {
    index: usize,
    segment: PathSeg,
    start: f64,
    end: f64,
}

pub(super) struct Trail<'a> {
    path: &'a [Command],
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

impl<'a> Trail<'a> {
    pub fn new(path: &'a [Command]) -> Result<Self> {
        let mut pieces = Vec::new();
        let mut length = 0.;
        let mut pen = Point::ZERO;
        let mut origin = pen;
        for (index, &command) in path.iter().enumerate() {
            let segment = match command {
                Command::MoveTo(p) => {
                    pen = point(p);
                    origin = pen;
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
            let end = length + segment.arclen(TOLERANCE);
            if end > length {
                pieces.push(Piece {
                    index,
                    segment,
                    start: length,
                    end,
                });
                length = end;
            }
        }
        ensure!(!pieces.is_empty(), "进度路径的长度必须大于零");
        Ok(Self {
            path,
            pieces,
            length,
        })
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
                piece.index + 1
            };
            out.extend_from_slice(&self.path[..end]);
            1.
        } else {
            let t = segment.inv_arclen(distance - piece.start, TOLERANCE);
            out.extend_from_slice(&self.path[..piece.index]);
            out.push(match segment.subsegment(0.0..t) {
                PathSeg::Line(l) => Command::LineTo(pixel(l.p1)),
                PathSeg::Quad(q) => Command::QuadTo(pixel(q.p1), pixel(q.p2)),
                PathSeg::Cubic(c) => Command::CurveTo(pixel(c.p1), pixel(c.p2), pixel(c.p3)),
            });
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
