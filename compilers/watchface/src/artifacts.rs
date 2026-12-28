//! Directory publication and package-aware artifact inspection.
use crate::{
    CompileArtifact, CompileRequest, compile, compile_for_target, files, package,
    picture::png_bytes, runtime,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

/// Publish the compiled .face and an identical resource.bin together in a new directory.
pub fn compile_pair(
    project: &Path,
    watchface_id: &str,
    directory: &Path,
    target: Option<&crate::catalog::Target>,
) -> Result<CompileArtifact> {
    files::check_destination(project, directory)?;
    let face = project.with_extension("face");
    let filename = face.file_name().context("工程名无效")?;
    files::new_directory(directory, |stage| {
        let request = CompileRequest {
            project: project.to_owned(),
            watchface_id: watchface_id.to_owned(),
            output: stage.join(filename),
        };
        let mut artifact = match target {
            Some(t) => compile_for_target(&request, t)?,
            None => compile(&request)?,
        };
        // On Windows fs::copy can report zero when the platform skipped
        // its progress callback. Count bytes from the actual stream.
        let mut input = fs::File::open(&artifact.path)?;
        let mut output = fs::File::create_new(stage.join("resource.bin"))?;
        let copied = std::io::copy(&mut input, &mut output).context("复制 resource.bin")?;
        ensure!(
            copied == artifact.bytes,
            "resource.bin 写入不完整，应为 {} 字节，实际 {copied} 字节",
            artifact.bytes
        );
        output.sync_all().context("保存 resource.bin")?;
        artifact.path = directory.join(filename);
        Ok(artifact)
    })
}

/// Read the complete runtime manifest, optionally inside a distribution package.
pub fn inspect_details(path: &Path, package: bool) -> Result<Value> {
    describe(path, package, None)
}

/// Extract all media and scripts alongside manifest.json.
pub fn unpack(path: &Path, directory: &Path, package: bool) -> Result<()> {
    files::new_directory(directory, |stage| {
        let manifest = describe(path, package, Some(stage))?;
        fs::write(
            stage.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(())
    })
}

fn describe(path: &Path, bundle: bool, stage: Option<&Path>) -> Result<Value> {
    let data = files::read(path, files::MAX_FACE)?;
    let (runtime, meta) = if bundle {
        let (bytes, meta) =
            package::load(&data).with_context(|| format!("读取分发包 {}", path.display()))?;
        (bytes, Some(meta))
    } else {
        (data, None)
    };
    let mut total = 0usize;
    let mut output = |name: &str, dimensions: Option<(u16, u16)>, content: &[u8]| -> Result<()> {
        total += content.len();
        ensure!(total <= 1024 * 1024 * 1024, "解包数据超过 1 GiB");
        files::relative_name(name)?;
        let dest = stage.context("解包目录不存在")?.join(name);
        fs::create_dir_all(files::parent(&dest))?;
        let mut file = fs::File::create_new(&dest).with_context(|| format!("无法创建 {name}"))?;
        if let Some((w, h)) = dimensions {
            file.write_all(&png_bytes(w, h, content)?)?;
        } else {
            file.write_all(content)?;
        }
        Ok(())
    };
    let sink = stage.map(|_| &mut output as &mut runtime::Extractor<'_>);
    let manifest =
        runtime::parse(&runtime, sink).with_context(|| format!("检查 {}", path.display()))?;
    if let Some(meta) = meta {
        meta.check_id(&manifest.watchface_id)?;
        if let Some(stage) = stage {
            fs::write(stage.join("resource.bin"), &runtime)?;
        }
        Ok(json!({"kind":"distribution","package":meta,"runtime":manifest}))
    } else {
        let mut value = serde_json::to_value(manifest)?;
        value["kind"] = "runtime".into();
        Ok(value)
    }
}
