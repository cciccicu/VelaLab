use super::*;

const METER: &str = include_str!("../../../examples/canopus/meter/Canopus.toml");
const BAND11: &str = "xiaomi-band-11-4.100.179";
const PRO: &str = "xiaomi-band-10-pro-3.101.043";

fn target(sdk: &Path, id: &str, loader: &str, status: &str) -> PathBuf {
    let folder = sdk.join("targets").join(id);
    fs::create_dir_all(folder.join("generated")).unwrap();
    fs::write(folder.join("generated/canopus_target_config.h"), []).unwrap();
    let file = folder.join("target.json");
    fs::write(
        &file,
        serde_json::to_vec(&serde_json::json!({
            "schema":1, "target_id":id, "status":status, "device_family":"test",
            "device_model":"board", "os_family":"test", "architecture":"armv8-m.main",
            "cpu":"cortex-m33", "instruction_set":"thumb2", "endianness":"little",
            "float_abi":"soft", "loader":loader, "firmware_sha256":"a".repeat(64),
            "firmware_version":"1.2.3", "firmware_build":"build", "module_abi":1,
            "relocation_profile":"profile", "revision":9,
        }))
        .unwrap(),
    )
    .unwrap();
    file
}

#[test]
fn exact_plan_excludes_frozen_and_incompatible_loaders_and_fails_on_drift() -> Result<()> {
    let t = tempfile::tempdir()?;
    let root = t.path();
    let entry = root.join("Canopus.toml");
    fs::write(&entry, METER)?;
    let project = Module::from_entry(&entry)?;
    let load = || Plan::load(project.clone(), root.to_owned(), None);
    let file = target(root, BAND11, "custom", "active");
    target(
        root,
        PRO,
        canopus_core::model::STOCK_MODLIB_LOADER,
        "active",
    );
    target(root, "board-3.0", "custom", "frozen");
    let plan = load()?;
    assert_eq!(plan.targets.len(), 1);
    let row = &plan.targets[0];
    assert_eq!(row.target_id, BAND11);
    assert_eq!(row.target_pack_revision, 9);
    assert_eq!(row.module_abi, 1);
    assert_eq!(row.canopus_abi, "2");
    for wrong in [
        "xiaomi-band-11",
        "xiaomi-band-11-4.100.178",
        PRO,
        "board-3.0",
    ] {
        assert!(plan.select(wrong).is_err());
    }
    let original = fs::read_to_string(&file)?;
    for (old, new) in [
        ("\"module_abi\":1", "\"module_abi\":2"),
        ("\"soft\"", "\"hard\""),
        ("\"cortex-m33\"", "\"cortex-m4\""),
        ("\"revision\":9", "\"revision\":0"),
        (BAND11, "other-board"),
    ] {
        fs::write(&file, original.replace(old, new))?;
        assert!(load().is_err(), "{old}");
    }
    fs::write(file, original)?;
    // Only the descriptor has a 16-byte field. The manifest is display
    // metadata. Both can describe the same integer package generation.
    fs::write(&entry, METER.replace("1.0.0", "123456789.123.1234"))?;
    assert_eq!(load()?.targets[0].module_version_code, 1);
    for text in [
        METER.replace("canopus_abi = \"2\"", "canopus_abi = \"1\""),
        METER.replace("language = \"c\"", "language = \"rust\""),
        METER.replace("version_code = 1", "version_code = 0"),
        format!("{METER}\n[resources.targets]\nunknown=['x']"),
    ] {
        fs::write(&entry, text)?;
        assert!(load().is_err());
    }
    Ok(())
}

#[test]
fn selection_requires_a_set_of_exact_available_targets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let entry = root.join("Canopus.toml");
    fs::write(&entry, METER)?;
    target(root, BAND11, "custom", "active");
    target(root, "board-2.0", "custom", "active");
    target(
        root,
        PRO,
        canopus_core::model::STOCK_MODLIB_LOADER,
        "active",
    );
    let plan = Plan::load(Module::from_entry(&entry)?, root.to_owned(), None)?;
    let ids = plan.selection(&format!("{BAND11}, board-2.0"))?;
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0].target_id, "board-2.0");
    assert_eq!(ids[1].target_id, BAND11);
    for ids in [
        "",
        "x,y",
        "board-2.0,",
        ",board-2.0",
        "board-2.0, board-2.0",
    ] {
        assert!(plan.selection(ids).is_err());
    }
    assert!(plan.selection(&format!("{BAND11},{PRO}")).is_err());
    Ok(())
}

fn template_sdk(root: &Path) -> Result<PathBuf> {
    let sdk = root.join("测试 SDK");
    target(&sdk, BAND11, "custom", "active");
    target(
        &sdk,
        PRO,
        canopus_core::model::STOCK_MODLIB_LOADER,
        "active",
    );
    for dir in [
        "sdk/c",
        "sdk/rust/c_shim",
        "sdk/rust/canopus-abi/src",
        "templates/c/src",
    ] {
        fs::create_dir_all(sdk.join(dir))?;
    }
    fs::write(sdk.join("sdk/sdk.toml"), "min_cli = \"0.2.1\"")?;
    fs::write(
        sdk.join("sdk/c/canopus_abi.h"),
        "#define CANOPUS_ABI_MAJOR 2u\n#define CANOPUS_ABI_MINOR 0u\n",
    )?;
    for input in [
        "sdk/c/canopus_aeabi_mem.c",
        "sdk/c/canopus_module_entry.h",
        "sdk/c/canopus_services.h",
        "sdk/rust/c_shim/module.ld",
        "sdk/rust/c_shim/canopus_ctor.c",
        "sdk/rust/canopus-abi/src/lib.rs",
    ] {
        fs::write(sdk.join(input), [])?;
    }
    fs::write(
        sdk.join("templates/c/template.toml"),
        "language = 'c'\nsources = ['src/{{id}}.c']",
    )?;
    fs::write(
        sdk.join("templates/c/src/{{id}}.c"),
        "{{id}} {{descriptor_target}}",
    )?;
    Ok(sdk)
}

#[test]
fn sdk_templates_create_independent_portable_and_exact_projects() -> Result<()> {
    let t = tempfile::tempdir()?;
    let sdk = template_sdk(t.path())?;
    let ids = format!("{BAND11}, {PRO}");
    for (id, targets, descriptor) in [
        ("p0", None, "\"portable-thumbv8m\""),
        ("p1", Some(ids.as_str()), "CANOPUS_TARGET_ID"),
    ] {
        let dest = t.path().join(format!("{id} 我的工程"));
        let p = create(id, &dest, "c", targets, None, Some(&sdk))?;
        assert_eq!(p.entry, paths::absolute(&dest.join("Canopus.toml"))?);
        assert_eq!(
            fs::read_to_string(dest.join(format!("src/{id}.c")))?,
            format!("{id} {descriptor}")
        );
        assert!(!dest.join(".velalab").exists());
        let plan = Plan::load(p, sdk.clone(), None)?;
        assert_eq!(plan.targets.len(), if targets.is_none() { 1 } else { 2 });
        assert_eq!(plan.manifest.is_portable(), targets.is_none());
        assert!(create("changed", &dest, "c", None, None, Some(&sdk)).is_err());
        assert_eq!(manifest(&dest.join("Canopus.toml"))?.module.id, id);
    }
    Ok(())
}

#[test]
fn failed_creation_cleans_up_and_never_replaces_a_directory() -> Result<()> {
    let t = tempfile::tempdir()?;
    let sdk = template_sdk(t.path())?;
    let dest = t.path().join("existing");
    let try_create = |id, template, target| create(id, &dest, template, target, None, Some(&sdk));
    for (id, template, target) in [
        ("0", "c", None),
        ("a_b_c_d_e_f_g_h_i", "c", None),
        ("con", "c", None),
        ("x", "..", None),
        ("x", "rust-ui", None),
        ("x", "c", Some("179")),
        ("x", "c", Some("xiaomi-band-11-4.100.179,")),
        (
            "x",
            "c",
            Some("xiaomi-band-11-4.100.179,xiaomi-band-11-4.100.179"),
        ),
    ] {
        assert!(try_create(id, template, target).is_err());
        assert_eq!(fs::read_dir(t.path())?.count(), 1);
    }
    fs::create_dir(&dest)?;
    assert!(try_create("a", "c", None).is_err());
    assert_eq!(fs::read_dir(&dest)?.count(), 0);
    fs::write(sdk.join("templates/c/Canopus.toml"), "collision")?;
    assert!(create("a", &t.path().join("blocked"), "c", None, None, Some(&sdk)).is_err());
    assert_eq!(fs::read_dir(t.path())?.count(), 2);
    Ok(())
}

#[test]
fn rust_template_has_no_absolute_sdk_dependency_and_validates_optional_catalog() -> Result<()> {
    let t = tempfile::tempdir()?;
    let sdk = template_sdk(t.path())?;
    let dest = t.path().join("Rust UI");
    let dir = sdk.join("templates/rust-ui");
    fs::create_dir_all(dir.join("src"))?;
    fs::write(
        sdk.join("sdk/rust/canopus-abi/Cargo.toml"),
        "[package]\nversion = '0.2.1'",
    )?;
    fs::write(
        dir.join("template.toml"),
        "language = 'rust'\nsources = ['Cargo.toml']",
    )?;
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = '{{id}}'\nversion = '0.1.0'\n[lib]\ncrate-type = ['staticlib']\n[dependencies]\ncanopus-abi = { path = '{{sdk}}/canopus-abi', default-features = false }\n[workspace]",
    )?;
    let try_create = || create("counter", &dest, "rust-ui", Some(PRO), None, Some(&sdk));
    assert!(try_create().is_err());
    fs::write(dir.join("src/lib.rs"), "// {{id}}")?;
    create(
        "early",
        &t.path().join("legacy"),
        "rust-ui",
        Some(PRO),
        None,
        Some(&sdk),
    )?;
    fs::create_dir_all(sdk.join("sdk/rust/canopus-runtime/src"))?;
    fs::write(sdk.join("sdk/rust/canopus-runtime/src/i18n.rs"), "")?;
    fs::write(
        sdk.join("sdk/c/canopus_abi.h"),
        "#define CANOPUS_ABI_MAJOR 2u\n#define CANOPUS_ABI_MINOR 0u\n#define CANOPUS_LOCALE_EN_US 1u\n",
    )?;
    fs::create_dir(dir.join("i18n"))?;
    assert!(try_create().is_err());
    assert!(!dest.exists());
    fs::write(dir.join("i18n/en-US.toml"), "LABEL = 'Hello'")?;
    let p = try_create()?;
    let cargo: toml::Value = fs::read_to_string(p.root.join("Cargo.toml"))?.parse()?;
    assert_eq!(cargo["package"]["name"].as_str(), Some("counter"));
    let abi = &cargo["dependencies"]["canopus-abi"];
    assert!(abi.get("path").is_none());
    assert_eq!(abi["version"].as_str(), Some("=0.2.1"));
    assert_eq!(abi["default-features"].as_bool(), Some(false));
    Ok(())
}

#[test]
fn git_sdk_source_is_scoped_to_locked_packages_at_the_selected_commit() -> Result<()> {
    let t = tempfile::tempdir()?;
    let sdk = t.path().join("受管 SDK");
    let dir = sdk.join("sdk/rust/canopus-abi");
    fs::create_dir_all(dir.join("src"))?;
    fs::write(dir.join("Cargo.toml"), "[package]\nname='canopus-abi'")?;
    fs::write(dir.join("src/lib.rs"), "pub const TEST: u8 = 1;")?;
    let commit = "1".repeat(40);
    let other = "2".repeat(40);
    let repo = "https://github.com/AstralSightStudios/Canopus.git";
    let lock = t.path().join("Cargo.lock");
    let manifest = t.path().join("Cargo.toml");
    let args = |commit: &str| -> Result<Vec<String>> {
        let mut cmd = tokio::process::Command::new("cargo");
        source::configure(&mut cmd, &sdk, commit, &manifest)?;
        Ok(cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect())
    };
    let valid =
        format!("[[package]]\nname='canopus-abi'\nsource='git+{repo}?rev={commit}#{commit}'\n");
    fs::write(&lock, &valid)?;
    assert!(args(&commit)?.is_empty()); // unindexed user checkout
    assert!(!source::indexed(&sdk));
    source::index(&sdk)?;
    assert!(source::indexed(&sdk));
    let sums: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(".cargo-checksum.json"))?)?;
    assert_eq!(
        sums["files"]["src/lib.rs"],
        canopus_package::hex_sha256(b"pub const TEST: u8 = 1;")
    );
    assert_eq!(sums["files"].as_object().unwrap().len(), 2);
    assert_eq!(sums["package"], serde_json::Value::Null);
    let configured = args(&commit)?;
    assert!(configured.iter().any(|s| s.contains("replace-with")));
    assert!(configured.iter().any(|s| s.contains(&commit)));
    assert_eq!(fs::read_to_string(&lock)?, valid);
    assert!(args(&other)?.is_empty());
    for invalid in [
        valid.replace(&format!("#{commit}"), &format!("#{other}")),
        valid.replace("AstralSightStudios", "another-owner"),
        valid.replace("Canopus.git", "Canopus.git.git"),
        format!("{}{}", valid, valid.replace("canopus-abi", "canopus-cli")),
    ] {
        fs::write(&lock, invalid)?;
        assert!(args(&commit)?.is_empty());
    }
    fs::remove_file(lock)?;
    assert!(args(&commit)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sdk_probe_without_project_and_pre_ci18_diagnostic() -> Result<()> {
    let t = tempfile::tempdir()?;
    let sdk = template_sdk(t.path())?;
    assert!(
        sdk::check_canopus_sdk("other", None, Some(&sdk))
            .await
            .is_err()
    );
    let status = sdk::check_canopus_sdk("c", None, Some(&sdk)).await?;
    let details = status.canopus.unwrap();
    assert_eq!(details.sdk_target_ids, [PRO, BAND11]);
    assert!(details.sdk_versions.iter().any(|s| s == "0.2.1+b12b70d"));
    assert_eq!(fs::read_dir(t.path())?.count(), 1);
    let dir = t.path().join("outside");
    let p = create("app", &dir, "c", None, None, Some(&sdk))?;
    fs::create_dir(dir.join("i18n"))?;
    fs::write(dir.join("i18n/en-US.toml"), "LABEL='Go'")?;
    let plan = Plan::load(p, sdk.clone(), None)?;
    assert!(
        plan.check_sources()
            .unwrap_err()
            .to_string()
            .contains("CI18")
    );
    fs::write(
        sdk.join("sdk/c/canopus_abi.h"),
        "#define CANOPUS_ABI_MAJOR 2u\n#define CANOPUS_ABI_MINOR 0u\n#define CANOPUS_LOCALE_EN_US 1u\n",
    )?;
    plan.check_sources()?;
    Ok(())
}
