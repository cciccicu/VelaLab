//! Tracks use the same geometric terms in source lowering and
//! inspection. Only the marker image changes from a reference to an ID.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) enum Align {
    #[serde(rename = "left")]
    Start,
    #[serde(rename = "center")]
    Center,
    #[serde(rename = "right")]
    End,
}

impl Align {
    pub fn offset(self, available: i32) -> i32 {
        match self {
            Self::Start => 0,
            Self::Center => available / 2,
            Self::End => available,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LineMarker<I> {
    pub image: I,
    pub offset: (i16, i16),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ArcMarker<I> {
    pub image: I,
    pub radius: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Geometry<I> {
    Line {
        start: (i16, i16),
        end: (i16, i16),
        marker: Option<LineMarker<I>>,
    },
    Arc {
        center: (i16, i16),
        radius: u16,
        start_tenths: i16,
        sweep_tenths: i16,
        marker: Option<ArcMarker<I>>,
    },
}

impl<I> Geometry<I> {
    pub fn marker(&self) -> Option<&I> {
        match self {
            Self::Line { marker, .. } => marker.as_ref().map(|m| &m.image),
            Self::Arc { marker, .. } => marker.as_ref().map(|m| &m.image),
        }
    }
}

impl<I> Geometry<I> {
    pub fn resolve<T, E>(self, lookup: impl FnOnce(I) -> Result<T, E>) -> Result<Geometry<T>, E> {
        Ok(match self {
            Self::Arc {
                center,
                radius,
                start_tenths,
                sweep_tenths,
                marker,
            } => Geometry::Arc {
                center,
                radius,
                start_tenths,
                sweep_tenths,
                marker: marker
                    .map(|m| {
                        lookup(m.image).map(|image| ArcMarker {
                            image,
                            radius: m.radius,
                        })
                    })
                    .transpose()?,
            },
            Self::Line { start, end, marker } => Geometry::Line {
                start,
                end,
                marker: marker
                    .map(|m| {
                        lookup(m.image).map(|image| LineMarker {
                            image,
                            offset: m.offset,
                        })
                    })
                    .transpose()?,
            },
        })
    }
}
