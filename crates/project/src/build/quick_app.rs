use super::{Artifact, BuildRequest, ProjectKind, publish};
use crate::{Project, config::CustomBuild};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hasher},
    path::{Path, PathBuf},
    time::SystemTime,
};
use velalab_quickapp as aiot;
use velalab_toolchain::{paths, process};

pub(super) async fn build(request: &BuildRequest) -> Result<Artifact> {
    let project = &request.toolchain.project;
    let commands = project.config.as_ref().map(|c| &c.build);
    let custom = match request.profile.as_str() {
        "debug" => commands.and_then(|c| c.debug.as_ref()),
        "release" => commands.and_then(|c| c.release.as_ref()),
        _ => bail!("快应用 profile 应为 debug 或 release"),
    };
    let out = request.output_dir.as_deref();
    let path = match custom {
        Some(spec) => {
            ensure!(
                request.toolchain.path.is_none() && request.toolchain.version.is_none(),
                "build.{} 已指定自定义命令，不能同时指定工具路径或版本",
                request.profile
            );
            let file = run_custom(project, spec).await?;
            check_package(&project.entry, &file)?;
            match out {
                Some(dir) => publish(&file, dir)?,
                None => file,
            }
        }
        None => {
            let (version, path) = request.toolchain.tools();
            let package = aiot::build(
                &project.root,
                &project.entry,
                &request.profile,
                version.as_deref(),
                path.as_deref(),
            )
            .await?;
            check_package(&project.entry, &package.path)?;
            publish(&package.path, out.unwrap_or(&project.root.join("dist")))?
        }
    };
    Ok(Artifact {
        path,
        kind: ProjectKind::QuickApp,
        target: None,
    })
}

fn check_package(entry: &Path, file: &Path) -> Result<()> {
    let expected = aiot::json(entry)?;
    let actual = artifacts::rpk_manifest(file)?;
    ensure!(
        artifacts::rpk_identity(&actual)? == artifacts::rpk_identity(&expected)?,
        "{} 的包名或 versionCode 与 {} 不符",
        file.display(),
        entry.display()
    );
    Ok(())
}

async fn run_custom(project: &Project, spec: &CustomBuild) -> Result<PathBuf> {
    let root = &project.root;
    let (script, artifact) = match spec {
        CustomBuild::Command(command) => (command, None),
        CustomBuild::WithOutput { command, artifact } => (command, Some(root.join(artifact))),
    };
    ensure!(!script.trim().is_empty(), "自定义构建命令不能为空");
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = process::command(Path::new("cmd.exe"), root);
        cmd.args(["/d", "/s", "/c"])
            .raw_arg(format!("\"{script}\""));
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = process::command(Path::new("/bin/sh"), root);
        cmd.arg("-c").arg(script);
        cmd
    };

    cmd.env("VELALAB_ENTRY", &project.entry);
    let before = packages(root, artifact.as_deref())?;
    let output = process::run_build(cmd, "自定义构建", 900).await?;
    let mut changed = packages(root, artifact.as_deref())?
        .into_iter()
        .filter(|(path, stamp)| before.get(path) != Some(stamp));
    let (path, _) = changed.next().with_context(|| {
        format!(
            "自定义命令未生成新的 RPK，请检查 artifact 或 dist 目录\n{}",
            output.diagnostic()
        )
    })?;
    ensure!(
        changed.next().is_none(),
        "有多个新 RPK，请在构建配置中指定 artifact"
    );
    paths::absolute(&path)
}

// Only custom commands lack a builder success event. Observe their explicit
// file, or the top level of dist/ when no file has been specified.
fn packages(root: &Path, artifact: Option<&Path>) -> Result<BTreeMap<PathBuf, (SystemTime, u64)>> {
    let mut result = BTreeMap::new();
    let mut record = |path: &Path| -> Result<()> {
        // A cache restore can preserve mtime. A normal rebuild can write
        // identical bytes. Accept evidence of either kind of update.
        let modified = path.metadata()?.modified()?;
        let mut hash = DefaultHasher::new();
        hash.write(&fs::read(path).with_context(|| format!("无法读取 {}", path.display()))?);
        result.insert(path.to_owned(), (modified, hash.finish()));
        Ok(())
    };
    if let Some(file) = artifact {
        if file.try_exists()? {
            record(file)?;
        }
    } else {
        let dist = root.join("dist");
        if dist.try_exists()? {
            for item in fs::read_dir(dist)? {
                let item = item?;
                let name = item.file_name().to_string_lossy().to_ascii_lowercase();
                if name.ends_with(".rpk")
                    && !name.ends_with(".diff.rpk")
                    && item.file_type()?.is_file()
                {
                    record(&item.path())?;
                }
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn old_or_unreadable_output_cannot_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        fs::create_dir(&dist).unwrap();
        let path = dist.join("old.rpk");
        fs::write(&path, b"not a zip").unwrap();
        let command = CustomBuild::Command("echo unchanged".into());
        let project = crate::init::init(
            dir.path(),
            crate::init::InitOptions::QuickApp {
                package: Some("org.example.test".into()),
                toolkit_version: None,
                toolkit_path: None,
            },
        )
        .unwrap();
        let error = run_custom(&project, &command).await.unwrap_err();
        assert!(error.to_string().contains("未生成新的 RPK"));
        assert!(artifacts::rpk_manifest(&path).is_err());
    }
}
