//! Target-aware ELF verification and deterministic SDK archives.
use super::{API_VERSION, Plan, catalog::Catalog, compile::Compiled, images::Images};
use anyhow::{Context, Result, ensure};
use canopus_core::{
    model::{
        PackageArtifact, PackageManifest, PackageNativeApp, PackageResource, Reproducibility,
        Symbol, TargetPack,
    },
    receipt,
};
use canopus_elf::Verifier;
use canopus_package::{build_archive_with_receipts, hex_sha256, verify_archive};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};
use velalab_toolchain::CanopusDetails;

fn hex(s: &str) -> Result<u64> {
    let s = s.trim();
    u64::from_str_radix(
        s.strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s),
        16,
    )
    .with_context(|| format!("无效的十六进制常量 {s:?}"))
}

fn verify(plan: &Plan, pack: &TargetPack, bytes: &[u8]) -> Result<()> {
    let mut target = pack.clone();
    let mut allowed = Vec::new();
    if plan.manifest.is_portable() {
        // The portable ELF must be independent of *every* SDK address space.
        let mut ranges: Vec<_> = plan
            .packs
            .iter()
            .flat_map(|p| p.firmware_address_ranges.iter().flatten().cloned())
            .collect();
        ranges.sort_by_key(|r| (r.base, r.size));
        ranges.dedup_by_key(|r| (r.base, r.size));
        target.firmware_address_ranges = Some(ranges);
    } else {
        let dir = plan
            .sdk
            .join("targets")
            .join(&pack.target_id)
            .join("symbols");
        if dir.try_exists()? {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                if path.extension().is_none_or(|ext| ext != "json") {
                    continue;
                }
                let sym: Symbol = serde_json::from_slice(&fs::read(&path)?)
                    .with_context(|| format!("读取目标符号 {}", path.display()))?;
                ensure!(
                    sym.target_id == pack.target_id,
                    "SDK 符号与目标不符 {}",
                    path.display()
                );
                for field in [sym.entry_address, sym.callable_address]
                    .into_iter()
                    .flatten()
                {
                    // SDK targets without a callable veneer sometimes encode
                    // an absent optional address as an empty string.
                    if !field.trim().is_empty() {
                        allowed.push(hex(&field)?);
                    }
                }
            }
        }
        for value in plan.manifest.build.allowed_constants.iter().flatten() {
            allowed.push(hex(value)?);
        }
        allowed.sort_unstable();
        allowed.dedup();
    }
    let report = Verifier {
        target: &target,
        allowed_addresses: &allowed,
    }
    .verify(bytes);
    ensure!(
        report.ok,
        "ELF 校验失败，目标 {}，{}",
        pack.target_id,
        report.errors.join("；")
    );
    ensure!(
        report.summary.constructor_count > 0,
        "ELF 无构造器，请注册 CANOPUS_MODULE_ENTRY"
    );
    Ok(())
}

fn native_app(plan: &Plan) -> Option<PackageNativeApp> {
    let app = plan.manifest.native_app.as_ref().filter(|a| a.enabled)?;
    Some(PackageNativeApp {
        app_id: Some(app.app_id.clone()),
        name: Some(app.name.clone()),
        entry: app.entry.clone(),
        role: app.role.clone(),
        icon: app.icon.clone(),
        pages: None,
        resource_hashes: None,
        resources: None,
    })
}

#[derive(Default)]
struct Resources {
    entries: Vec<PackageResource>,
    files: HashMap<String, PathBuf>,
}

impl Resources {
    fn add(&mut self, path: PathBuf, target: Option<&str>, reserve_catalog: bool) -> Result<()> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("资源文件名无效")?;
        artifacts::check_resource_name(name)?;
        ensure!(
            !reserve_catalog || name != "i18n.bin",
            "i18n.bin 已预留给生成的翻译表"
        );
        let archive = format!("resources/{}/{name}", target.unwrap_or("common"));
        ensure!(
            !self.files.contains_key(&archive),
            "同一层存在同名资源 {archive}"
        );
        let meta = fs::metadata(&path).with_context(|| format!("读取资源 {}", path.display()))?;
        ensure!(
            meta.is_file() && meta.len() <= artifacts::RESOURCE_MAX as u64,
            "资源需要为不超过 4 MiB 的文件 {}",
            path.display()
        );
        let bytes = fs::read(&path).with_context(|| format!("读取资源 {}", path.display()))?;
        self.entries.push(PackageResource {
            path: archive.clone(),
            sha256: hex_sha256(&bytes),
            media_type: "application/octet-stream".into(),
            target_backend: target.map(str::to_owned),
        });
        self.files.insert(archive, path);
        Ok(())
    }
}

fn resources(
    plan: &Plan,
    outputs: &BTreeMap<String, Compiled>,
    stage: &Path,
    catalog: Option<&Catalog>,
) -> Result<Resources> {
    let mut resources = Resources::default();
    let reserve = catalog.is_some();
    if let Some(res) = &plan.manifest.resources {
        let images = Images::read(&plan.project.root)?;
        for file in res.files.iter().flatten() {
            resources.add(
                images.resolve(plan, file, stage, resources.entries.len())?,
                None,
                reserve,
            )?;
        }
        for target in outputs.keys() {
            if let Some(files) = res.targets.as_ref().and_then(|r| r.get(target)) {
                for file in files {
                    resources.add(
                        images.resolve(plan, file, stage, resources.entries.len())?,
                        Some(target),
                        reserve,
                    )?;
                }
            }
        }
    }
    for (id, compiled) in outputs {
        // Theme bitmaps are generated for one exact display. Their basenames
        // can be identical even if their sizes and encodings are different.
        let target = (outputs.len() > 1).then_some(id.as_str());
        for asset in &compiled.assets {
            resources.add(asset.clone(), target, reserve)?;
        }
    }
    if let Some(catalog) = catalog {
        let path = stage.join("i18n.bin");
        fs::write(&path, &catalog.bytes)?;
        resources.add(path, None, false)?;
    }
    Ok(resources)
}

pub fn write(
    plan: &Plan,
    tools: &CanopusDetails,
    outputs: &BTreeMap<String, Compiled>,
    stage: &Path,
    catalog: Option<&Catalog>,
) -> Result<PathBuf> {
    let m = &plan.manifest.module;
    let lifecycle = receipt::lifecycle_code(&m.lifecycle)?;
    let mut artifacts = Vec::with_capacity(outputs.len());
    let mut files = HashMap::new();
    let mut receipts = HashMap::new();
    for (id, compiled) in outputs {
        let pack = plan.select(id)?;
        let data = fs::read(&compiled.elf)
            .with_context(|| format!("读取本次链接的模块 ELF，目标 {id}"))?;
        verify(plan, pack, &data)?;
        let receipt = receipt::build(
            &m.id,
            m.version_code,
            lifecycle,
            id,
            &pack.firmware_sha256,
            &data,
        )?;
        let dir = if plan.manifest.is_portable() {
            "abi-2-thumbv8m"
        } else {
            id
        };
        artifacts.push(PackageArtifact {
            target_id: id.clone(),
            target_pack_revision: pack.revision.into(),
            firmware_sha256: pack.firmware_sha256.clone(),
            path: format!("artifacts/{dir}/module.elf"),
            sha256: hex_sha256(&data),
            receipt_path: Some(format!("receipts/{id}.cmi")),
            receipt_sha256: Some(hex_sha256(&receipt)),
            symbols_used: None,
        });
        files.insert(id.clone(), compiled.elf.clone());
        receipts.insert(id.clone(), receipt);
    }
    let revision = artifacts
        .iter()
        .map(|a| a.target_pack_revision)
        .max()
        .context("未生成任何 Canopus 目标")?;
    let suffix = if let [one] = artifacts.as_slice() {
        one.target_id.clone()
    } else {
        let ids = outputs
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(",");
        format!("multi-{}", &hex_sha256(ids.as_bytes())[..12])
    };
    let resources = resources(plan, outputs, stage, catalog)?;
    let versions = tools
        .tools
        .values()
        .map(|t| t.version.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let manifest = PackageManifest {
        schema: 1,
        package_id: m.id.clone(),
        module_id: m.id.clone(),
        version: m.version.clone(),
        build_generation: m.version_code.into(),
        version_code: Some(m.version_code),
        canopus_abi: m.canopus_abi.clone(),
        lifecycle: m.lifecycle.clone(),
        artifacts,
        capabilities: plan.manifest.capabilities.clone(),
        native_app: native_app(plan),
        resources: (!resources.entries.is_empty()).then_some(resources.entries),
        update_semantics: Some("staged next generation; switch at next load".into()),
        remove_semantics: None,
        reboot_required: Some(true),
        target_pack_revision: revision,
        min_manager_version: "0.1.0".into(),
        sbom: None,
        reproducibility: Some(Reproducibility {
            build_environment: Some(format!(
                "VelaLab {}, canopus {}, sdk {}",
                env!("CARGO_PKG_VERSION"),
                API_VERSION,
                plan.commit.as_deref().unwrap_or("external")
            )),
            toolchain: Some(versions),
            clean_rebuild_identical: None,
        }),
    };
    let contents = build_archive_with_receipts(&manifest, &files, &resources.files, &receipts)?;
    verify_archive(&contents).context("Canopus 包结构或哈希校验失败")?;
    // The consumer enforces its own transfer limits, ABI, descriptor and
    // flattened resource rules. Do not publish an archive it would reject.
    artifacts::native(&contents, None).context("AstroBox 原生安装预检失败")?;
    let file = stage.join(format!("{}-{}-{suffix}.canopus", m.id, m.version));
    fs::write(&file, contents)?;
    Ok(file)
}
