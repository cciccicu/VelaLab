use crate::{catalog, compile::Compiled, package, sdk};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs, path::Path};
use velalab_toolchain::{ToolchainStatus, paths::publish};

#[derive(Debug)]
pub struct Artifact {
    pub path: std::path::PathBuf,
    pub target: Option<String>,
}

/// Compile a chosen SDK target into a validated, published module package.
pub async fn compile(
    request: sdk::Request<'_>,
    selection: &str,
    out: &Path,
    status: &ToolchainStatus,
) -> Result<Artifact> {
    ensure!(status.ready, "Canopus 工具链未就绪");
    let tools = status
        .canopus
        .clone()
        .context("缺少 Canopus 工具检测结果")?;
    let plan = sdk::plan(request).await?;
    ensure!(
        status.path.as_ref() == Some(&plan.sdk) && tools.sdk_commit == plan.commit,
        "检查后 SDK 路径或提交已改变，请重新构建"
    );
    let packs = plan.selection(selection)?;
    let target = (packs.len() == 1).then(|| packs[0].target_id.clone());
    let stage = tempfile::Builder::new().prefix("velalab-").tempdir()?;
    let catalog = catalog::read(&plan.project.root)?;
    let mut outputs = BTreeMap::<String, Compiled>::new();
    for (index, pack) in packs.into_iter().enumerate() {
        let id = &pack.target_id;
        // A portable archive has one shared ELF, but its firmware receipts
        // and selected resources still belong to individual targets.
        if plan.manifest.is_portable()
            && let Some((_, compiled)) = outputs.first_key_value()
        {
            ensure!(
                compiled.assets.is_empty(),
                "分目标生成主题的多目标模块请使用 kind = \"target\""
            );
            outputs.insert(id.clone(), compiled.clone());
            continue;
        }
        let dir = stage.path().join(index.to_string());
        fs::create_dir(&dir)?;
        let compiled = plan
            .compile(&tools, pack, &dir, catalog.as_ref())
            .await
            .with_context(|| format!("编译模块 {}，目标 {id}", plan.manifest.module.id))?;
        outputs.insert(id.clone(), compiled);
    }
    let selection = selection.to_owned();
    let out = out.to_owned();
    tokio::task::spawn_blocking(move || {
        ensure!(
            catalog::read(&plan.project.root)? == catalog,
            "构建时翻译资源发生变化，请重新构建"
        );
        let file = package::write(&plan, &tools, &outputs, stage.path(), catalog.as_ref())
            .with_context(|| {
                format!(
                    "校验与打包模块 {}，目标 {selection}",
                    plan.manifest.module.id
                )
            })?;
        Ok(Artifact {
            path: publish(&file, &out)?,
            target,
        })
    })
    .await?
}
