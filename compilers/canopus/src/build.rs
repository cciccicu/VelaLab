use crate::{compile::Compiled, package, sdk};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs, path::Path};
use velalab_toolchain::paths::publish;

#[derive(Debug)]
pub struct Artifact {
    pub path: std::path::PathBuf,
    pub target: Option<String>,
}

/// Compile a chosen SDK target into a validated, published module package.
pub async fn compile(request: sdk::Request<'_>, selection: &str, out: &Path) -> Result<Artifact> {
    let (plan, sources, tools) = sdk::prepare(request, selection).await?;
    let packs = plan.selection(selection)?;
    let target = (packs.len() == 1).then(|| packs[0].target_id.clone());
    let stage = tempfile::Builder::new().prefix("velalab-").tempdir()?;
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
            .compile(&tools, pack, &dir, &sources)
            .await
            .with_context(|| format!("编译模块 {}，目标 {id}", plan.manifest.module.id))?;
        outputs.insert(id.clone(), compiled);
    }
    let selection = selection.to_owned();
    let (_stage, file) = tokio::task::spawn_blocking(move || {
        package::write(&plan, &tools, &outputs, stage.path(), &sources)
            .with_context(|| {
                format!(
                    "校验与打包模块 {}，目标 {selection}",
                    plan.manifest.module.id
                )
            })
            .map(|file| (stage, file))
    })
    .await??;
    // Only publish while the caller still holds the project writer lock.
    Ok(Artifact {
        path: publish(&file, out)?,
        target,
    })
}
