use super::{Binding, ImageRef};
use crate::scale::Scale;

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Progress {
    pub source: Binding,
    pub foreground: ImageRef,
    pub background: Option<ImageRef>,
    pub scale: Scale,
    pub geometry: Geometry,
    pub thickness: u16,
    pub round: bool,
}

pub(in crate::engine) type Geometry = crate::geometry::Geometry<ImageRef>;
pub(in crate::engine) type ArcMarker = crate::geometry::ArcMarker<ImageRef>;
pub(in crate::engine) type LineMarker = crate::geometry::LineMarker<ImageRef>;
