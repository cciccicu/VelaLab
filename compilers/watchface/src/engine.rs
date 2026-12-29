//! Device-specific compilation and binary inspection.
use crate::{
    CompileArtifact, CompileRequest, FaceInfo, files, picture, profiles, raster_font, runtime, xml,
};
use anyhow::{Context, Result, ensure};
use std::path::Path;

mod animation;
mod assets;
mod entry;
mod generated;
mod images;
mod layout;
mod model;
mod project;
mod text;
mod themes;
mod widgets;

pub use entry::{EntryFormat, project_device_type, project_targets, validate_project};
pub use project::fprj::{fprj_directory_entry, is_aod_page};

pub fn compile(request: &CompileRequest) -> Result<CompileArtifact> {
    build(request, None)
        .map_err(|e| anyhow::anyhow!("编译 {} 失败：{e:#}", request.project.display()))
}

pub fn compile_for_target(
    request: &CompileRequest,
    target: &crate::catalog::Target,
) -> Result<CompileArtifact> {
    build(request, Some(target)).map_err(|e| {
        anyhow::anyhow!(
            "目标 {} 编译 {} 失败：{e:#}",
            target.id,
            request.project.display()
        )
    })
}

fn build(
    request: &CompileRequest,
    target: Option<&crate::catalog::Target>,
) -> Result<CompileArtifact> {
    runtime::validate_id(&request.watchface_id).context("调用参数 watchface_id 无效")?;
    ensure!(request.project.is_absolute(), "工程路径必须是绝对路径");
    let dest = &request.output;
    ensure!(
        dest.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("face"))
            || dest
                .file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("resource.bin")),
        "输出 {} 应为 .face 文件或 resource.bin",
        dest.display()
    );
    let path = &request.project;
    files::check_destination(path, dest).with_context(|| format!("检查输出 {}", dest.display()))?;
    let (mut project, selection, device_type) = entry::load(path, target)?;
    project.inputs.check_output(dest)?;
    project.prepare_groups(selection)?;
    let settings = project.check(selection)?;
    let data =
        widgets::build(&project, &request.watchface_id, settings).with_context(
            || match device_type {
                Some(number) => format!("编译资源与控件，DeviceType={number}"),
                None => "编译表盘资源与控件".to_owned(),
            },
        )?;
    let checked = runtime::parse(&data, None).context("产物结构回读失败")?;
    ensure!(
        checked.watchface_id == request.watchface_id
            && checked.version == project.version
            && checked.title.as_deref().unwrap_or_default() == project.title,
        "产物回读的 ID 或标题不符"
    );
    files::publish(dest, &data).with_context(|| format!("写入 {} 失败", dest.display()))?;
    Ok(CompileArtifact {
        version_code: checked.version,
        path: dest.clone(),
        target: target.map(|t| t.id.to_owned()),
        watchface_id: request.watchface_id.clone(),
        device_type,
        bytes: data.len() as u64,
    })
}

pub fn inspect(path: &Path) -> Result<FaceInfo> {
    let data = files::read(path, files::MAX_FACE)?;
    let report = runtime::parse(&data, None)
        .map_err(|e| anyhow::anyhow!("检查 {} 失败：{e:#}", path.display()))?;
    Ok(FaceInfo {
        version_code: report.version,
        watchface_id: report.watchface_id,
        title: report.title,
        device_type: report.device_type,
        bytes: data.len() as u64,
    })
}
