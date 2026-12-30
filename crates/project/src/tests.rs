mod canopus;
use super::*;
use crate::{
    build::{BuildRequest, build},
    toolchain::{Provider, ToolchainRequest, check},
};

fn file(root: &Path, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    path
}

fn quick(root: &Path) {
    file(
        root,
        "src/manifest.json",
        r#"{"package":"demo.test","deviceTypeList":["watch"]}"#,
    );
    file(root, "src/app.ux", "<script></script>");
    file(
        root,
        "package.json",
        r#"{"scripts":{"build":"aiot build --enable-jsc"},"devDependencies":{"aiot-toolkit":"^2.0.5"}}"#,
    );
}

const XML: &str = r#"<FaceProject DeviceType="466"><Screen Title="样本"/></FaceProject>"#;
const MODULE: &str =
    "schema = 1\n[module]\nid='example'\nversion='1.0.0'\n[build]\nsources=['demo.c']";

#[test]
fn workspace_keeps_siblings_and_nested_entries_and_deduplicates() {
    let t = tempfile::tempdir().unwrap();
    let root = absolute(t.path()).unwrap();
    quick(&root.join("a"));
    file(&root, "a/module/Canopus.toml", MODULE);
    file(&root, "a/test.fprj", XML);
    let selected = file(&root, "a/第二.FPRJ", XML);
    file(&root, "b/Canopus.toml", MODULE);
    let ws = file(
        &root,
        "test.code-workspace",
        r#"{
        // Also include an overlapping folder and the workspace itself
        "folders":[{"path":"a"},{"path":"b"},{"path":"a/module"},{"path":"test.code-workspace"},],
    }"#,
    );
    let projects = detect_projects_in(&[ws, root.join("a")]).unwrap();
    assert_eq!(projects.len(), 5);
    assert!(projects.windows(2).all(|p| p[0].entry < p[1].entry));
    let app = projects
        .iter()
        .find(|p| p.kind == ProjectKind::QuickApp)
        .unwrap();
    assert_eq!(app.root, root.join("a"));
    assert_eq!(app.entry, root.join("a/src/manifest.json"));
    assert_eq!(select_project(&selected).unwrap().entry, selected);
    let err = select_project(&root.join("a")).unwrap_err().to_string();
    assert!(err.contains("test.fprj") && err.contains("第二.FPRJ"));
}

#[test]
fn watchface_manifests_are_distinct_from_other_xml_manifests() {
    let dir = tempfile::tempdir().unwrap();
    let root = absolute(dir.path()).unwrap();
    let other = file(&root, "other/manifest.xml", "<manifest/>");
    file(&root, "bad/manifest.xml", "<Watchface/>");
    let face = file(
        &root,
        "face/resources/MANIFEST.xml",
        r#"<Watchface id="123" name="Transit"><Resources/><Theme type="normal"/></Watchface>"#,
    );
    let project = select_project(&root).unwrap();
    assert_eq!(project.kind, ProjectKind::Watchface);
    assert_eq!(project.entry, face);
    assert!(select_project(&other).is_err());

    let json = file(
        &root,
        "json/wfDef.json",
        r#"{"name":"Blue","id":"20","previewImg":"p","elementsNormal":[{"type":"element","x":0,"y":0,"image":"bg"}]}"#,
    );
    file(&root, "bad/wfDef.json", r#"{"name":"unrelated"}"#);
    assert_eq!(select_project(&root.join("json")).unwrap().entry, json);
    assert_eq!(detect_projects(&root).unwrap().len(), 2);
}

#[test]
fn skip_dependencies_outputs_non_vela_manifests_and_broken_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for dir in [
        "node_modules/aiot",
        "dist",
        "build",
        "output",
        "target/debug",
        ".velalab/canopus/sdk",
    ] {
        quick(&root.join(dir));
        file(&root.join(dir), "face.fprj", XML);
        file(&root.join(dir), "Canopus.toml", MODULE);
    }
    file(root, "script.lua", "print('test')");
    file(
        root,
        "data/manifest.json",
        r#"{"package":"test","name":"unrelated"}"#,
    );
    file(root, "package.json", r#"{"name":"regular-node"}"#);
    file(root, "android/src/app.ux", "test");
    file(
        root,
        "android/src/manifest.json",
        r#"{"package":"demo","deviceTypeList":["phone"]}"#,
    );
    file(root, "artifact/app.ux", "test");
    file(
        root,
        "artifact/manifest.json",
        r#"{"package":"d","deviceTypeList":["watch"],"packageInfo":{"toolkit":"2.0.5"}}"#,
    );
    file(root, "Canopus.toml", "[app]\nname='not_canopus'");
    file(
        root,
        "test.fprj",
        "<data>FaceProject DeviceType=\"466\"</data>",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(root, root.join("loop")).unwrap();
    assert!(detect_projects(root).unwrap().is_empty());
    assert!(select_project(&root.join("test.fprj")).is_err());
    assert!(select_project(&root.join("Canopus.toml")).is_err());
}

#[test]
fn xml_encodings_and_truncation() {
    let tmp = tempfile::tempdir().unwrap();
    for be in [false, true] {
        let bytes: Vec<u8> = std::iter::once(0xfeff)
            .chain(XML.encode_utf16())
            .flat_map(|c| if be { c.to_be_bytes() } else { c.to_le_bytes() })
            .collect();
        let path = file(tmp.path(), "test.fprj", &bytes);
        assert_eq!(device_type(&path).unwrap(), 466);
        fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(device_type(&path).is_err());
    }
}

#[tokio::test]
async fn check_and_build_do_not_provision_or_change_project() {
    let tmp = tempfile::tempdir().unwrap();
    quick(tmp.path());
    let pkg = tmp.path().join("package.json");
    let before = fs::read(&pkg).unwrap();
    let mut request = ToolchainRequest {
        project: select_project(tmp.path()).unwrap(),
        path: Some(tmp.path().join("no-toolkit")),
        provider: Provider::Aiot,
        version: None,
    };
    let status = check(&request).await.unwrap().status;
    assert!(!status.ready && !status.missing.is_empty());
    assert!(
        build(&BuildRequest {
            toolchain: request.clone(),
            profile: "debug".into(),
            output_dir: Some(tmp.path().join("out")),
            target: None,
            watchface_id: None
        })
        .await
        .is_err()
    );
    assert_eq!(before, fs::read(pkg).unwrap());
    for dir in ["node_modules", "out", "package-lock.json", ".velalab"] {
        assert!(!tmp.path().join(dir).exists());
    }
    request.provider = Provider::Rust;
    assert!(check(&request).await.is_err());
    request.provider = Provider::Aiot;
    request.project.root = tmp.path().join("src");
    assert!(check(&request).await.is_err());
}

#[tokio::test]
async fn no_implicit_face_provider_id_or_device_mapping() {
    let tmp = tempfile::tempdir().unwrap();
    let entry = file(tmp.path(), "face.fprj", XML);
    let mut req = BuildRequest {
        toolchain: ToolchainRequest {
            project: select_project(&entry).unwrap(),
            provider: Provider::Aiot,
            version: None,
            path: None,
        },
        profile: "release".into(),
        target: Some("466".into()),
        output_dir: Some(tmp.path().join("out")),
        watchface_id: None,
    };
    assert!(check(&req.toolchain).await.is_err());
    req.toolchain.provider = Provider::Rust;
    assert!(format!("{:#}", build(&req).await.unwrap_err()).contains("watchface_id"));
    req.watchface_id = Some("00001".into());
    for (resource, expected) in [("p67", "未知表盘资源目标"), ("xmb10p", "DeviceType=567")]
    {
        req.target = Some(resource.into());
        let error = format!("{:#}", build(&req).await.unwrap_err());
        assert!(error.contains(expected), "{error}");
    }
    assert!(!req.output_dir.unwrap().exists());
}

#[test]
fn an_aiot_dependency_does_not_own_arbitrary_manifest_files() {
    let tmp = tempfile::tempdir().unwrap();
    quick(tmp.path());
    quick(&tmp.path().join("node_modules/child"));
    file(
        tmp.path(),
        "data/manifest.json",
        r#"{"package":"docs.example","deviceTypeList":["watch"],"router":{}}"#,
    );
    let list = detect_projects(tmp.path()).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].entry.ends_with("src/manifest.json"));
    assert!(
        detect_projects(&tmp.path().join("node_modules/child"))
            .unwrap()
            .is_empty()
    );
    assert!(select_project(&tmp.path().join("node_modules/child/src/manifest.json")).is_err());
}

#[test]
fn flat_app_does_not_own_its_npm_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let root = absolute(tmp.path()).unwrap();
    file(&root, "package.json", r#"{"private":true}"#);
    file(&root, "demo/app.ux", "<script></script>");
    let entry = file(
        &root,
        "demo/manifest.json",
        r#"{"package":"demo.test","deviceTypeList":["band"]}"#,
    );
    assert_eq!(select_project(&entry).unwrap().root, root.join("demo"));
}

#[test]
fn missing_main_app_does_not_select_another_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    quick(root);
    quick(&root.join("sibling"));
    fs::remove_file(root.join("src/app.ux")).unwrap();
    let check = || {
        assert_eq!(detect_projects(root).unwrap().len(), 1);
        assert!(format!("{:#}", select_project(root).unwrap_err()).contains("app.ux"));
    };
    check();
    file(root, "velalab.json", r#"{"type":"quickapp"}"#);
    check();
}

#[test]
fn only_one_writer_per_project_and_no_lock_in_sources() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let lock = writer(first.path()).unwrap();
    assert!(writer(first.path()).is_err());
    assert!(writer(second.path()).is_ok());
    drop(lock);
    assert!(writer(first.path()).is_ok());
    assert_eq!(fs::read_dir(first.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn native_clock_template_builds_and_keeps_decimal_identity() {
    use crate::build::BuildOptions;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Mint & Slate");
    fs::create_dir(&root).unwrap();
    let created = init::init(
        &root,
        init::InitOptions::Watchface {
            id: Some("000039".into()),
            target: Some("xmb10".into()),
        },
    )
    .unwrap();
    assert_eq!(created.entry, root.join("main.vwf"));
    let targets = velalab_watchface::project_targets(&created.entry).unwrap();
    assert!(targets.iter().any(|t| t.id == "xmb10"));
    assert!(targets.iter().any(|t| t.id == "xmb11"));
    assert!(targets.iter().all(|t| t.profile.canvas == (212, 520)));
    assert_eq!(select_project(&root).unwrap().entry, created.entry);
    let mut req = BuildOptions::default().resolve(root.clone()).await.unwrap();
    let artifact = build(&req).await.unwrap().remove(0);
    assert_eq!(artifact.path, root.join("dist/main.face"));
    let info = velalab_watchface::inspect(&artifact.path).unwrap();
    assert_eq!(info.title.as_deref(), Some("Mint & Slate"));
    assert_eq!(info.watchface_id, "000039");
    assert_eq!(artifact.target.as_deref(), Some("xmb10"));
    // Adding a label to a flow panel must not inherit the clock's offset.
    let starter = fs::read_to_string(&created.entry).unwrap();
    let edited = starter.replace(
        "</screen>",
        r#"
        <panel style="height:40px;flex-direction:row"><text>{battery}%</text></panel>
      </screen>"#,
    );
    fs::write(&created.entry, edited).unwrap();
    build(&req).await.unwrap();
    req.toolchain.provider = Provider::EasyFace;
    assert!(format!("{:#}", build(&req).await.unwrap_err()).contains("只接受 .fprj"));
    let options = BuildOptions {
        watchface_id: Some("0007".into()),
        target: Some("xmb11".into()),
        output_dir: Some(root.join("assets")),
        ..Default::default()
    };
    let req = options.resolve(created.entry).await.unwrap();
    let artifact = build(&req).await.unwrap().remove(0);
    assert_eq!(artifact.path, root.join("assets/main.face"));
    assert_eq!(
        velalab_watchface::inspect(&artifact.path)
            .unwrap()
            .watchface_id,
        "0007"
    );
    assert_eq!(artifact.target.as_deref(), Some("xmb11"));
    let other = file(&root, "Blue.vwf", starter.replace("000039", "000040"));
    assert!(select_project(&root).unwrap_err().is::<SelectionError>());
    let blue = BuildOptions::default()
        .resolve(other.clone())
        .await
        .unwrap();
    assert_eq!(blue.watchface_id.as_deref(), Some("000040"));
    fs::remove_file(other).unwrap();
    fs::remove_file(root.join("velalab.json")).unwrap();
    let lone = BuildOptions::default().resolve(root.clone()).await.unwrap();
    assert_eq!(lone.watchface_id.as_deref(), Some("000039"));
    file(
        &root,
        "main.vwf",
        "<watchface name=\"oops\"><screan/></watchface>",
    );
    assert!(format!("{:#}", select_project(&root).unwrap_err()).contains("screen"));
}

#[tokio::test]
async fn vela_xml_owns_settings_above_resources_only_in_packaged_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let xml = "<Watchface><Resources/><Theme/></Watchface>";
    let nested = file(root, "resources/manifest.xml", xml);
    file(
        root,
        "velalab.json",
        r#"{"type":"watchface","target":"xmb11","id":"000007"}"#,
    );
    for path in [root.to_owned(), nested] {
        let req = build::BuildOptions::default().resolve(path).await.unwrap();
        assert_eq!(req.toolchain.project.root, root);
        assert_eq!(req.output_dir, None);
        assert_eq!(req.target.as_deref(), Some("xmb11"));
        assert_eq!(req.watchface_id.as_deref(), Some("000007"));
    }
    let flat = file(root, "other/manifest.xml", xml);
    assert_eq!(select_project(&flat).unwrap().root, root.join("other"));
}

#[test]
fn directory_selection_requires_one_complete_easyface_family() {
    let t = tempfile::tempdir().unwrap();
    let root = absolute(t.path()).unwrap();
    let other = file(&root, "Blue.fprj", XML);
    let main = file(&root, "amber.FPRJ", XML);
    file(&root, "aod/Night.fprj", XML);
    assert_eq!(detect_projects(&root).unwrap().len(), 2);
    assert_eq!(select_project(&other).unwrap().entry, other);
    assert_eq!(select_project(&root).unwrap().entry, main);
    file(&root, "Blue.fprj", XML.replace("样本", "其他"));
    assert!(select_project(&root).is_err());
    file(
        &root,
        "Blue.fprj",
        XML.replace(
            "<FaceProject ",
            r#"<FaceProject xmlns:v="urn:velalab:watchface" v:themes="amber.FPRJ" "#,
        ),
    );
    assert_eq!(select_project(&root).unwrap().entry, other);
    file(&root, "Other.fprj", XML.replace("466", "567"));
    assert!(select_project(&root).is_err());
}
