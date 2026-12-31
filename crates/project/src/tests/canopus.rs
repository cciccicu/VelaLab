use crate::{
    self as project,
    build::{BuildRequest, build},
    detect_projects, select_project,
    toolchain::{self, ToolchainRequest},
};
use anyhow::Result;
use std::{fs, io, path::Path};
const METER: &str = include_str!("../../../../examples/canopus/meter/Canopus.toml");
const BAND11: &str = "xiaomi-band-11-4.100.179";
const PRO: &str = "xiaomi-band-10-pro-3.101.043";

#[test]
fn named_manifests_do_not_steal_the_default_or_another_root() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path();
    fs::write(p.join("Canopus.toml"), METER)?;
    let variant = p.join("Canopus.redmi-watch-6.toml");
    fs::write(&variant, METER)?;
    assert_eq!(detect_projects(p)?.len(), 2);
    assert!(select_project(p)?.entry.ends_with("Canopus.toml"));
    assert!(
        select_project(&variant)?
            .entry
            .ends_with("Canopus.redmi-watch-6.toml")
    );
    fs::create_dir(p.join("other"))?;
    fs::write(p.join("other/Canopus.toml"), METER)?;
    assert!(select_project(p)?.entry.ends_with("Canopus.toml"));
    Ok(())
}

fn copy_example(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for item in fs::read_dir(from)? {
        let item = item?;
        let dst = to.join(item.file_name());
        if item.file_type()?.is_file() {
            fs::copy(item.path(), dst)?;
        } else if item.file_type()?.is_dir() && !project::excluded_dir(&item.path()) {
            copy_example(&item.path(), &dst)?;
        }
    }
    Ok(())
}

/// Explicit opt-in. No installation, device, Git checkout or external CLI.
#[tokio::test]
#[ignore = "requires an installed SDK, Clang/LLD, llvm-ar and Rust thumbv8m.main-none-eabi"]
async fn real_build_and_preflight() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("工作区 with spaces");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/canopus");
    for (sample, file, target, id) in [
        ("meter", "Canopus.toml", BAND11, "lab_meter"),
        ("hydration", "Canopus.toml", BAND11, "lab_water"),
        ("rally", "Canopus.toml", BAND11, "lab_rally"),
        ("rally", "Canopus.mixed.toml", PRO, "lab_rally"),
    ] {
        let dir = root.join(sample);
        copy_example(&examples.join(sample), &dir)?;
        let project = select_project(&dir.join(file))?;
        let source = fs::read(&project.entry)?;
        let tools = ToolchainRequest {
            project: project.clone(),
            provider: toolchain::Provider::Canopus,
            path: None,
            version: None,
        };
        assert!(
            toolchain::canopus_targets(&tools)
                .await?
                .iter()
                .any(|row| row.target_id == target)
        );
        let report = toolchain::check(&tools).await?;
        assert!(report.status.ready, "{:?}", report.status.missing);
        let ids = &report.canopus.as_ref().unwrap().sdk_target_ids;
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(ids.iter().any(|id| id == target));
        assert!(ids.iter().any(|id| id == PRO));
        let req = BuildRequest {
            toolchain: tools,
            profile: "release".into(),
            target: Some(target.into()),
            output_dir: Some(root.join("输出 results")),
            watchface_id: None,
        };
        let built = build(&req).await?;
        assert_eq!(built.len(), 1);
        let path = &built[0].path;
        let data = fs::read(path)?;
        let info = artifacts::native(&data, None)?;
        assert_eq!(info.module_id, id);
        assert_eq!(info.artifacts.len(), 1);
        let artifact = &info.artifacts[0];
        assert_eq!(artifact.target_id, target);
        let elf = artifact.elf.as_ref().unwrap();
        assert_eq!(elf.descriptor.as_ref().unwrap().abi_major, 2);
        assert!(elf.registration_warning.is_none());
        assert!(elf.constructors > 0 && elf.resident_bytes > 0);
        assert!(artifacts::prepare_native(&data, "xiaomi-band-11-4.100.178").is_err());
        assert_eq!(
            artifacts::prepare_native(&data, target)?,
            (id.to_owned(), 1)
        );
        assert_eq!(fs::read(&project.entry)?, source);
        if sample == "meter" || sample == "hydration" {
            let mut multi = req.clone();
            let other = if sample == "meter" {
                "xiaomi-band-10-3.1.33"
            } else {
                PRO
            };
            multi.target = Some(format!("{BAND11},{other}"));
            let bundle = build(&multi).await?;
            assert!(bundle[0].target.is_none());
            let before = fs::read(&bundle[0].path)?;
            let inspection = artifacts::native(&before, None)?;
            let [a, b] = &inspection.artifacts[..] else {
                anyhow::bail!("未生成两个目标")
            };
            assert_eq!(a.target_id, other);
            assert_eq!(b.target_id, BAND11);
            assert_ne!(a.receipt_sha256, b.receipt_sha256);
            if sample == "meter" {
                assert_eq!(a.path, b.path);
                assert_eq!(a.sha256, b.sha256);
            } else {
                assert_ne!(a.path, b.path);
                for (item, src) in [(a, "pro"), (b, "band11")] {
                    let list = item.resources.as_ref().unwrap();
                    let goal = list.iter().find(|r| r.name == "goal.txt").unwrap();
                    assert_eq!(
                        goal.sha256,
                        canopus_package::hex_sha256(&fs::read(
                            dir.join("assets").join(src).join("goal.txt")
                        )?)
                    );
                }
            }
            multi.target = Some(format!("{other}, {BAND11}"));
            let reordered = build(&multi).await?;
            assert_eq!(reordered[0].path, bundle[0].path);
            assert_eq!(fs::read(&bundle[0].path)?, before);
            if sample == "hydration" {
                let source = dir.join("assets/pro/goal.txt");
                let saved = fs::read(&source)?;
                fs::remove_file(&source)?;
                assert!(build(&multi).await.is_err());
                assert_eq!(fs::read(&bundle[0].path)?, before);
                fs::write(source, saved)?;
            }
        }
        if sample != "meter" {
            let resources = artifact.resources.as_ref().unwrap();
            assert!(resources.iter().any(|r| r.catalog.is_some()));
            if sample == "hydration" {
                let goal = resources.iter().find(|r| r.name == "goal.txt").unwrap();
                let expected = fs::read(dir.join("assets/band11/goal.txt"))?;
                assert_eq!(goal.sha256, canopus_package::hex_sha256(&expected));
                let src = dir.join("src/page.c");
                let text = fs::read_to_string(&src)?;
                let prefix = text
                    .split_once("static const struct canopus_module_descriptor_v1 descriptor")
                    .unwrap()
                    .0;
                fs::write(&src, format!("{prefix}{}", include_str!("runtime.c")))?;
                let runtime = build(&req).await?;
                let checked = artifacts::native(&fs::read(&runtime[0].path)?, Some(target))?;
                let elf = checked.artifacts[0].elf.as_ref().unwrap();
                assert!(elf.descriptor.is_none());
                assert!(elf.registration_warning.is_some());
                let json = serde_json::to_value(elf)?;
                assert!(json.get("target_id").is_none());
                assert!(json.get("abi_major").is_none());
            }
        }
        // A stale output or unrelated cache entry is not success. A failed
        // build cannot replace this user's existing, verified package.
        if sample == "meter" {
            let src = dir.join("src/meter.c");
            // A real-world update can change the manifest display version
            // without editing the descriptor string. CMI2 is authoritative.
            fs::write(
                &project.entry,
                METER
                    .replace("1.0.0", "1.0.1")
                    .replace("version_code = 1", "version_code = 2"),
            )?;
            let updated = build(&req).await?;
            let check = artifacts::native(&fs::read(&updated[0].path)?, Some(target))?;
            assert_eq!(check.version_code, Some(2));
            let elf = check.artifacts[0]
                .elf
                .as_ref()
                .unwrap()
                .descriptor
                .as_ref()
                .unwrap();
            assert_eq!(elf.module_version, "1.0.0");
            assert!(elf.version_warning.as_deref().unwrap().contains("1.0.1"));
            fs::write(&project.entry, source)?;
            for wrong in [
                "#error intentional",
                "__attribute__((constructor)) void f(void) {}",
                "char canopus_module_descriptor[152]; __attribute__((constructor)) void f(void) {}",
            ] {
                fs::write(&src, wrong)?;
                assert!(build(&req).await.is_err());
                assert_eq!(fs::read(path)?, data);
            }
        }
        if sample == "rally" && file == "Canopus.toml" {
            // A member may inherit pinned SDK dependencies from outside the
            // Canopus source tree. Neither manifest should be rewritten.
            let member = dir.join("Cargo.toml");
            let original = fs::read_to_string(&member)?;
            let parent = root.join("Cargo.toml");
            let inherited = format!(
                "[workspace]\nmembers=['rally']\nresolver='3'\n[workspace.dependencies]\n{}",
                original
                    .split_once("[dependencies]")
                    .unwrap()
                    .1
                    .replace("[workspace]", "")
            );
            fs::write(&parent, &inherited)?;
            let contents = original
                .replace("[workspace]", "")
                .replace(" = \"=0.2.1\"", ".workspace = true");
            fs::write(&member, &contents)?;
            // The previous standalone build left a member Cargo.lock. Cargo
            // uses the parent lock from now on, including in offline mode.
            let cargo = report.canopus.as_ref().unwrap().tool("CARGO")?;
            let located =
                velalab_toolchain::cargo::workspace_manifest(cargo, &dir, &member).await?;
            assert_eq!(dunce::canonicalize(located)?, dunce::canonicalize(&parent)?);
            let package = build(&req).await?;
            assert_eq!(
                artifacts::native(&fs::read(&package[0].path)?, Some(target))?.module_id,
                id
            );
            assert_eq!(fs::read_to_string(&member)?, contents);
            assert_eq!(fs::read_to_string(&parent)?, inherited);
            fs::write(&parent, inherited.replace("=0.2.1", "=0.2.0"))?;
            let status = toolchain::check(&req.toolchain).await?.status;
            assert!(!status.ready);
            assert!(status.missing.iter().any(|s| s.contains("=0.2.1")));
            fs::remove_file(parent)?;
        }
        if file == "Canopus.mixed.toml" {
            // SDK bindings may be conditional, renamed and inherited. The
            // SDK build script requires exactly one firmware per Cargo run.
            let member = dir.join("Cargo.toml");
            let original = fs::read_to_string(&member)?;
            let parent = root.join("Cargo.toml");
            fs::write(
                &parent,
                r#"[workspace]
members = ["rally"]
resolver = "3"
[workspace.dependencies]
bindings = { package = "canopus-target-generated", version = "=0.2.1", default-features = false }
"#,
            )?;
            let conditional = original
                .replace("device = []", "device = ['dep:bindings']")
                .replace("[workspace]", "[target.'cfg(target_arch = \"arm\")'.dependencies]\nbindings = { workspace = true, optional = true }");
            fs::write(&member, &conditional)?;
            let mut multi = req.clone();
            multi.target = Some(format!("{BAND11},{PRO}"));
            let built = build(&multi).await?;
            let check = artifacts::native(&fs::read(&built[0].path)?, None)?;
            assert_eq!(check.artifacts.len(), 2);
            assert_eq!(fs::read_to_string(&member)?, conditional);
        }
        for marker in [b"\x7fELF".as_slice(), b"CMI2", b"CI18"] {
            if let Some(i) = data.windows(marker.len()).position(|w| w == marker) {
                let mut corrupt = data.clone();
                corrupt[i] ^= 1;
                assert!(artifacts::native(&corrupt, Some(target)).is_err());
            }
        }
    }
    Ok(())
}
