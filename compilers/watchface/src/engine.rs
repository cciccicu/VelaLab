//! Device-specific compilation and binary inspection.
use crate::{
    CompileArtifact, CompileRequest, FaceInfo, files, picture, profiles, raster_font, runtime, xml,
};
use anyhow::{Context, Result, ensure};
use std::path::Path;

mod assets;
mod generated;
mod images;
mod layout;
mod project;
mod themes;
mod widgets;

pub use project::is_aod_page;

/// Read the EasyFace DeviceType without loading resources or compiling widgets.
pub fn project_device_type(path: &Path) -> Result<u32> {
    let text = project::project_text(path)?;
    let doc = xml::parse(&text)?;
    project::device_type(doc.root_element())
}

/// Check only declared layout and product constraints, without loading artwork.
pub fn project_targets(path: &Path) -> Result<Vec<profiles::TargetCapabilities>> {
    let name = path.file_name().context("工程路径缺少文件名")?;
    let mut matching = profiles::targets()?;
    let product = if name.eq_ignore_ascii_case("wfDef.json") {
        project::gmf::device_type(path)?
    } else {
        let text = project::project_text(path)?;
        let doc = xml::parse(&text)?;
        let root = doc.root_element();
        if name.eq_ignore_ascii_case("manifest.xml") {
            project::manifest::check(root)?;
            let info = project::manifest::info(path, root)?;
            if let Some(canvas) = info.canvas {
                matching.retain(|t| t.profile.canvas == canvas);
            }
            info.device_type
        } else {
            let source = profiles::profile(project::device_type(root)?)?;
            let canvas = project::canvas(root)?;
            matching.retain(|t| profiles::target_layout(source, canvas, t).is_ok());
            None
        }
    };
    if let Some(code) = product {
        let variants = profiles::product_targets(&code)?;
        matching.retain(|t| variants.contains(&t.id));
    }
    ensure!(
        !matching.is_empty(),
        "当前表盘尺寸和设备类型没有匹配的编译目标"
    );
    Ok(matching)
}

/// Validate a candidate entry without reading images or requiring a device.
/// A directory scan must not claim an unrelated manifest.
pub fn validate_project(path: &Path) -> Result<()> {
    let name = path.file_name().context("工程路径缺少文件名")?;
    if name.eq_ignore_ascii_case("wfDef.json") {
        project::gmf::device_type(path).map(|_| ())
    } else if name.eq_ignore_ascii_case("manifest.xml") {
        let text = project::project_text(path)?;
        project::manifest::check(xml::parse(&text)?.root_element())
    } else {
        project_device_type(path).map(|_| ())
    }
}

fn load_project(
    path: &Path,
    target: Option<&crate::catalog::Target>,
) -> Result<(project::Project, profiles::Selection, Option<u32>)> {
    let name = path.file_name().context("工程路径缺少文件名")?;
    if name.eq_ignore_ascii_case("wfDef.json") {
        let target = target.context("wfDef.json 需要用 --target 明确指定资源目标")?;
        let selection = profiles::for_target(target)?;
        let project = project::gmf::load(path, selection).context("读取表盘 wfDef.json")?;
        return Ok((project, selection, None));
    }
    let manifest = name.eq_ignore_ascii_case("manifest.xml");
    ensure!(
        manifest
            || path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("fprj")),
        "工程路径应指向 .fprj、表盘 manifest.xml 或 wfDef.json"
    );
    let text = project::project_text(path)?;
    let doc = xml::parse(&text)?;
    let root = doc.root_element();
    if manifest {
        project::manifest::check(root)?;
        let t =
            target.context("manifest.xml 没有工程 DeviceType，请用 --target 明确指定资源目标")?;
        let selection = profiles::for_target(t)?;
        let project =
            project::manifest::load(path, root, selection).context("读取表盘 manifest.xml")?;
        Ok((project, selection, None))
    } else {
        let dev = project::device_type(root)?;
        let selection = profiles::select(dev, project::canvas(root)?, target)?;
        Ok((
            project::Project::load(path, root, selection)?,
            selection,
            Some(dev),
        ))
    }
}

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
    let (mut project, selection, device_type) = load_project(path, target)?;
    if let Some(input) = &project.declared {
        input.check_output(dest)?;
    }
    project.link_positions()?;
    let features = project.features();
    let weights = selection.check(&features)?;
    ensure!(
        !features.quick_app || project.format.extended(),
        "从表盘打开快应用需要 v:format=auto、i8-rle 或 i8-raw"
    );
    let data = widgets::build(
        &project,
        &request.watchface_id,
        features.conditions || features.quick_app,
        weights,
    )
    .with_context(|| match device_type {
        Some(number) => format!("编译资源与控件，DeviceType={number}"),
        None => "编译表盘资源与控件".to_owned(),
    })?;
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
