//! VelaLab, EasyFace, Vela XML and GMF JSON project metadata, compilation and artifact inspection.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod artifacts;
pub mod catalog;
mod engine;
mod files;
mod geometry;
mod glyphs;
mod locales;
use velalab_images::{lvgl, picture, rle};
use velalab_watchface_format::{package, xml};
mod profiles;
mod raster_font;
mod runtime;
mod scale;
mod sources;
mod typography;
mod workouts;

pub use artifacts::{compile_pair, inspect_details, inspect_summary, unpack};
pub use engine::{
    EntryFormat, compile, compile_for_target, fprj_directory_entry, inspect, is_aod_page,
    project_device_type, project_header, project_targets, validate_project,
};
pub use glyphs::{GlyphSheet, render_glyphs};
pub use profiles::{
    AppRoute, Encoding, IndexedLayout, Profile, ScreenShape, TargetCapabilities, TargetSummary,
    profile, resolve_target, target_capabilities, targets, validate_target,
};
pub use runtime::validate_id;
pub use sources::{DATA_SOURCES, DataSource, ValueType};
pub use workouts::{WORKOUTS, Workout};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompileRequest {
    /// Absolute path to a .vwf, .fprj, manifest.xml or wfDef.json. Do not modify its directory.
    pub project: PathBuf,
    /// Exact destination file name (including .face or resource.bin).
    pub output: PathBuf,
    /// Decimal watchface identity. Preserve leading zeros.
    pub watchface_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompileArtifact {
    pub path: PathBuf,
    pub watchface_id: String,
    /// Source DeviceType. XML/JSON manifests do not have an EasyFace number.
    pub device_type: Option<u32>,
    /// Explicit AstroBox target. A shared authoring profile does not imply a particular device.
    pub target: Option<String>,
    pub version_code: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceInfo {
    pub version_code: u32,
    pub watchface_id: String,
    pub title: Option<String>,
    pub device_type: Option<u32>,
    pub bytes: u64,
}
