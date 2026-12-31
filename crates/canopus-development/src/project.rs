//! Device-aware project selection lives above the ordinary project builder.
//! A configured or explicit target is never silently changed.
use crate::target::Target;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::path::PathBuf;
use velalab_emulator::Session;
use velalab_project::{
    ProjectKind, SelectionError,
    build::{self, BuildOptions, BuildRequest},
    toolchain::{
        self, CanopusTarget,
        manage::{self, Operation, Report},
    },
};

#[derive(serde::Deserialize, clap::Args, Default)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Project {
    pub path: PathBuf,
    /// 完整目标 ID，多个用逗号分隔，必须包含当前实例
    #[arg(long)]
    pub target: Option<String>,
    #[arg(long)]
    pub output: Option<PathBuf>,
    #[arg(long)]
    pub tool_version: Option<String>,
    #[arg(long)]
    pub tool_path: Option<PathBuf>,
}

#[derive(Serialize)]
pub(super) struct Built {
    session: String,
    supervisor: velalab_emulator::CanopusInfo,
    selection: Option<String>,
    pub instance_target: CanopusTarget,
    pub artifacts: Vec<build::Artifact>,
}

fn check_report(target: &Target, reported: Option<&str>) -> Result<()> {
    let id = reported.context("Supervisor 未报告 target_id，无法按实例选择构建目标")?;
    ensure!(
        id == target.target_id,
        "Supervisor 目标 {id} 与实例 {} 不符",
        target.target_id
    );
    Ok(())
}

fn check_selection(ids: &str, target: &Target) -> Result<()> {
    ensure!(
        ids.split(',')
            .map(str::trim)
            .any(|id| id == target.target_id),
        "所选目标 {ids} 不含实例目标 {}，未修改工程选择",
        target.target_id
    );
    Ok(())
}

impl Project {
    /// Resolve the project's own SDK selection. Never run the update operation.
    pub(super) async fn tools(&self, target: &Target, install: bool) -> Result<Report> {
        if let Some(ids) = self.target.as_deref() {
            check_selection(ids, target)?;
        }
        let operation = if install {
            Operation::Install
        } else {
            Operation::Check
        };
        manage::run(
            operation,
            Some(self.path.clone()),
            Some("canopus"),
            self.tool_version.as_deref(),
            self.tool_path.as_deref(),
            None,
        )
        .await
    }

    fn options(&self, target: Option<String>) -> BuildOptions {
        BuildOptions {
            target,
            output_dir: self.output.clone(),
            tool_version: self.tool_version.clone(),
            tool_path: self.tool_path.clone(),
            ..Default::default()
        }
    }

    pub(super) async fn resolve(&self, target: &Target) -> Result<(BuildRequest, CanopusTarget)> {
        // Let BuildOptions honor velalab.json (including its SDK) first.
        // A MultipleTargets result is precisely the unresolved choice an
        // instance can supply. Never override a single configured choice.
        let request = match self
            .options(self.target.clone())
            .resolve(self.path.clone())
            .await
        {
            Ok(request) => request,
            Err(e) => match e.downcast_ref::<SelectionError>() {
                Some(SelectionError::MultipleTargets(ids)) if self.target.is_none() => {
                    ensure!(
                        ids.contains(&target.target_id),
                        "当前 SDK 与工程不支持 {}，可选 {ids:?}",
                        target.target_id
                    );
                    self.options(Some(target.target_id.clone()))
                        .resolve(self.path.clone())
                        .await?
                }
                _ => return Err(e),
            },
        };
        ensure!(
            request.toolchain.project.kind == ProjectKind::Canopus,
            "请选择 Canopus 工程"
        );
        let ids = request.target.as_deref().context("缺少 Canopus 构建目标")?;
        check_selection(ids, target)?;
        let matched = toolchain::canopus_targets(&request.toolchain)
            .await?
            .into_iter()
            .find(|row| row.target_id == target.target_id)
            .with_context(|| format!("所选 SDK 与工程不支持 {}", target.target_id))?;
        ensure!(
            matched.firmware_sha256 == target.firmware_sha256,
            "SDK 中 {} 的固件 SHA-256 与实例不符",
            target.target_id
        );
        Ok((request, matched))
    }

    pub(super) async fn build(&self, session: &Session, target: &Target) -> Result<Built> {
        let supervisor = session.canopus_info().await?;
        check_report(target, supervisor.target_id.as_deref())?;
        let (request, matched) = self.resolve(target).await?;
        let files = build::build(&request).await?;
        Ok(Built {
            session: session.id().to_owned(),
            supervisor,
            selection: request.target,
            instance_target: matched,
            artifacts: files,
        })
    }
}

// The builder takes an exclusive project lock. Each integration test uses
// its own sources so it can run alongside another test or a live instance.
#[cfg(test)]
pub(super) fn sample_copy(name: &str) -> Result<tempfile::TempDir> {
    use std::{fs, path::Path};

    fn copy(source: &Path, dest: &Path) -> Result<()> {
        let kind = source.symlink_metadata()?.file_type();
        if kind.is_dir() {
            fs::create_dir(dest)?;
            for entry in fs::read_dir(source)? {
                let entry = entry?;
                copy(&entry.path(), &dest.join(entry.file_name()))?;
            }
        } else {
            ensure!(kind.is_file(), "示例应只包含普通文件");
            fs::copy(source, dest)?;
        }
        Ok(())
    }

    let temp = tempfile::tempdir()?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/canopus")
        .join(name);
    // Local output folders and project-specific tool selections stay out.
    for entry in [
        "Canopus.toml",
        "Canopus.pro.toml",
        "src",
        "assets",
        "include files",
        "i18n",
    ] {
        let path = source.join(entry);
        if path.try_exists()? {
            copy(&path, &temp.path().join(entry))?;
        }
    }
    Ok(temp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use velalab_emulator::Model;

    #[test]
    fn live_target_is_required_even_when_ap_matches() -> Result<()> {
        let target = Target::select(Model::find("q66")?, "4.100.179")?;
        check_report(&target, Some("xiaomi-band-11-4.100.179"))?;
        for other in [None, Some("4.100.179"), Some("xiaomi-band-11-4.100.211")] {
            assert!(check_report(&target, other).is_err());
        }
        Ok(())
    }

    #[tokio::test]
    async fn configured_target_conflict_stops_before_sdk_lookup() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let target = Target::select(Model::find("q66")?, "4.100.211")?;
        fs::write(
            temp.path().join("Canopus.toml"),
            include_str!("../../../examples/canopus/meter/Canopus.toml"),
        )?;
        let config = temp.path().join("velalab.json");
        let text = r#"{"type":"canopus","target":"xiaomi-band-11-4.100.179","sdkPath":"missing"}"#;
        fs::write(&config, text)?;
        let project = Project {
            path: temp.path().into(),
            ..Default::default()
        };
        let error = project.resolve(&target).await.unwrap_err().to_string();
        assert!(
            error.contains("4.100.179") && error.contains("4.100.211"),
            "{error}"
        );
        let explicit = Project {
            target: Some("xiaomi-band-11-4.100.179".into()),
            ..project
        };
        let error = explicit
            .tools(&target, true)
            .await
            .err()
            .context("未拦截冲突目标")?;
        assert!(error.to_string().contains("4.100.179"));
        assert_eq!(fs::read_to_string(config)?, text);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "installs the selected SDK in the test home, then builds the pinned developer Manager"]
    async fn managed_first_run() -> Result<()> {
        let target = Target::select(Model::find("q66")?, "4.100.211")?;
        let source = sample_copy("hydration")?;
        let project = Project {
            path: source.path().into(),
            tool_version: Some("0.2.1+cc4eb43".into()),
            ..Default::default()
        };
        let tools = project.tools(&target, true).await?;
        tools.require_ready()?;
        project.tools(&target, false).await?.require_ready()?;
        let (_, plan) = project.resolve(&target).await?;
        assert_eq!(plan.target_id, target.target_id);
        let face = crate::developer::prepare(&target, None, Some(tools)).await?;
        ensure!(face.source_revision.is_some(), "测试需要源码构建的开发版");
        assert_eq!(crate::developer::load(&target)?.sha256, face.sha256);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires the pinned cc4eb43 SDK and C toolchain"]
    async fn cross_family_packages_keep_each_firmware_receipt() -> Result<()> {
        use crate::target::TARGETS;
        use std::collections::HashSet;

        let temp = tempfile::tempdir()?;
        let selected = Target::select(Model::find("n67")?, "3.1.190")?;
        for (sample, portable, count) in [("meter", true, 9), ("hydration", false, 11)] {
            // The pinned SDK does not list either Band 10 Pro for portable code.
            // This is a build assertion, independent of live Manager support.
            let ids: Vec<_> = TARGETS
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| !portable || !id.starts_with("xiaomi-band-10-pro-"))
                .collect();
            assert_eq!(ids.len(), count);
            let source = sample_copy(sample)?;
            let project = Project {
                path: source.path().into(),
                output: Some(temp.path().join(sample)),
                target: Some(ids.join(",")),
                tool_version: Some("0.2.1+cc4eb43".into()),
                ..Default::default()
            };
            let (request, chosen) = project.resolve(&selected).await?;
            assert_eq!(chosen.portable, portable);
            let files = build::build(&request).await?;
            let [file] = files.as_slice() else {
                anyhow::bail!("预期唯一的跨机型构建包")
            };
            let bytes = artifacts::read_file(&file.path)?;
            let info = artifacts::native(&bytes, None)?;
            assert_eq!(info.artifacts.len(), count);
            let mut paths = HashSet::new();
            let mut digests = HashSet::new();
            let mut receipts = HashSet::new();
            for id in ids {
                let artifact = info
                    .artifacts
                    .iter()
                    .find(|row| row.target_id == id)
                    .with_context(|| format!("构建包缺少 {id}"))?;
                assert!(TARGETS.contains(&(id, artifact.firmware_sha256.as_str())));
                paths.insert(&artifact.path);
                digests.insert(&artifact.sha256);
                assert!(receipts.insert(&artifact.receipt_sha256));
                let resources = artifact
                    .resources
                    .as_ref()
                    .context("缺少已验证的资源清单")?;
                assert_eq!(resources.is_empty(), portable);
            }
            assert_eq!(paths.len(), if portable { 1 } else { count });
            assert_eq!(digests.len(), paths.len());
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires the Canopus SDK and C toolchain"]
    async fn same_project_two_firmwares_and_one_multi_target_package() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let a = Target::select(Model::find("q66")?, "4.100.179")?;
        let b = Target::select(Model::find("q66")?, "4.100.211")?;
        let pro = Target::select(Model::find("p67")?, "3.101.043")?;
        for sample in ["hydration", "meter"] {
            let source = sample_copy(sample)?;
            let mut project = Project {
                path: source.path().into(),
                output: Some(temp.path().join(sample)),
                ..Default::default()
            };
            let (first, _) = project.resolve(&a).await?;
            let (second, _) = project.resolve(&b).await?;
            assert_eq!(first.target.as_ref(), Some(&a.target_id));
            assert_eq!(second.target.as_ref(), Some(&b.target_id));
            assert_eq!(project.resolve(&pro).await.is_ok(), sample == "hydration");
            project.target = Some(a.target_id.clone());
            assert!(project.resolve(&b).await.is_err());
            project.target = Some(format!("{},{}", a.target_id, b.target_id));
            let (request, row) = project.resolve(&b).await?;
            let result = build::build(&request).await?;
            let bytes = fs::read(&result[0].path)?;
            let info = artifacts::native(&bytes, None)?;
            let [x, y] = info.artifacts.as_slice() else {
                anyhow::bail!("多目标包不完整")
            };
            assert_eq!(x.path == y.path, row.portable);
            assert_ne!(x.receipt_sha256, y.receipt_sha256);
            assert_eq!(row.portable, sample == "meter");
            assert_eq!(x.firmware_sha256, a.firmware_sha256);
            assert_eq!(y.firmware_sha256, b.firmware_sha256);
        }
        Ok(())
    }
}
