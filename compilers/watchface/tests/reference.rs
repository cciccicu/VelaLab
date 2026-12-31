//! Opt-in conformance test. The external corpus is never read by production code.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
use velalab_images::picture::Picture;
use velalab_watchface::{CompileRequest, compile, inspect, unpack};

#[derive(Deserialize)]
struct Case {
    case: String,
    input: PathBuf,
    id: String,
    target: String,
    title: String,
    raw_header_id: String,
}

// Enumerate both the source tree to stage and the files unpacked by the reader.
fn read_tree(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = PathBuf::from(entry.file_name());
        if entry.file_type()?.is_dir() {
            for (path, data) in read_tree(&entry.path())? {
                files.insert(name.join(path), data);
            }
        } else {
            files.insert(name, fs::read(entry.path())?);
        }
    }
    Ok(files)
}

// Strip only physical layout metadata. Keep all page, control, frame and
// script references, including order, dimensions and native pixel format.
fn logical_manifest(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(logical_manifest),
        Value::Object(fields) => {
            for key in ["bytes", "offset", "preview_offset", "compression"] {
                fields.remove(key);
            }
            fields.values_mut().for_each(logical_manifest);
        }
        _ => {}
    }
}

fn decoded_output(face: &Path, dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    unpack(face, dir, false)?;
    let mut contents = read_tree(dir)?;
    for (path, data) in &mut contents {
        if path == Path::new("manifest.json") {
            let mut manifest = serde_json::from_slice(data)?;
            logical_manifest(&mut manifest);
            *data = serde_json::to_vec(&manifest)?;
        } else if !path.starts_with("app") {
            *data = Picture::decode(data)?.rgba;
        }
    }
    Ok(contents)
}

// The original Band 10 exports use raw BGRA. Build that format explicitly
// for the byte oracle, and exercise automatic compression on the untouched input.
fn raw_reference(default: &CompileRequest) -> Result<Vec<u8>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("source");
    for (path, data) in read_tree(default.project.parent().context("缺少工程目录")?)? {
        let copy = source.join(path);
        fs::create_dir_all(copy.parent().unwrap())?;
        fs::write(copy, data)?;
    }
    let project = source.join(default.project.file_name().context("缺少工程文件名")?);
    let bytes = fs::read(&project)?;
    let xml = encoding_rs::UTF_16LE
        .decode_without_bom_handling_and_without_replacement(&bytes)
        .context("预期 UTF-16LE 工程")?;
    let patched = xml.replacen(
        "<FaceProject ",
        r#"<FaceProject xmlns:v="urn:velalab:watchface" v:format="truecolor-raw" "#,
        1,
    );
    ensure!(patched != xml, "未找到 FaceProject 根节点");
    let patched: Vec<_> = patched.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(&project, patched)?;
    let raw = compile(&CompileRequest {
        project,
        output: temp.path().join("raw.face"),
        watchface_id: default.watchface_id.clone(),
    })?;
    let expected = decoded_output(&raw.path, &temp.path().join("raw"))?;
    let actual = decoded_output(&default.output, &temp.path().join("default"))?;
    ensure!(
        expected.keys().eq(actual.keys()),
        "默认输出解包文件列表不同"
    );
    for (path, bytes) in &expected {
        ensure!(
            actual[path] == *bytes,
            "默认输出解码后 {} 不一致",
            path.display()
        );
    }
    ensure!(
        default.output.metadata()?.len() < raw.bytes,
        "默认压缩未减小文件"
    );
    Ok(fs::read(raw.path)?)
}

// The arc fixture reserves a zero row for f0.png and loses its pixels.
// Restore that exact asset from the independent static fixture. Compare all
// bytes, including the new link, offsets and padding. No compiler code here.
fn restore_arc_background(face: &mut Vec<u8>, still: &[u8]) -> Result<()> {
    fn word(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }
    let empty = word(face, 196) + 16;
    let properties = word(face, word(face, 236) + 8);
    let preview = word(face, 32);
    ensure!(face[empty..empty + 16] == [0; 16] && word(face, properties + 12) == 0);
    let row = word(still, 196);
    let data = word(still, row + 8);
    let len = word(still, row + 12);
    let end = data + len.next_multiple_of(4);
    face.splice(preview..preview, still[data..end].iter().copied());
    let id = 0x02000001;
    let next = preview + end - data;
    for (at, value) in [
        (32, next),
        (172, next),
        (properties + 12, id),
        (empty, id),
        (empty + 8, preview),
        (empty + 12, len),
    ] {
        face[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    Ok(())
}

#[test]
#[ignore = "set VELALAB_FACE_FIXTURES to the external comparison corpus"]
fn compare_native_and_release() -> Result<()> {
    let fixtures = PathBuf::from(env::var_os("VELALAB_FACE_FIXTURES").context("未指定对照目录")?)
        .canonicalize()?;
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(fixtures.join("index.json"))?)?;
    ensure!(!cases.is_empty(), "对照目录为空");
    let outputs = tempfile::tempdir()?;
    let mut failed = vec![];
    for case in &cases {
        let verify = || -> Result<()> {
            let dir = fixtures.join("pairs").join(&case.case);
            let raw = dir.join("expected/Lab.face");
            let info = inspect(&raw)?;
            ensure!(
                info.watchface_id == case.raw_header_id && info.title.as_ref() == Some(&case.title)
            );
            let mut expected = fs::read(&raw)?;
            ensure!(info.bytes == expected.len() as u64);
            let req = CompileRequest {
                project: dir.join(&case.input),
                output: outputs.path().join(format!("{}.face", case.case)),
                watchface_id: case.id.clone(),
            };
            let result = compile(&req)?;
            let mut actual = fs::read(&req.output)?;
            let info = inspect(&req.output)?;
            ensure!(
                result.path == req.output
                    && result
                        .device_type
                        .context("missing DeviceType")?
                        .to_string()
                        == case.target
            );
            ensure!(info.bytes == result.bytes && result.bytes == actual.len() as u64);
            ensure!(info.watchface_id == case.id && info.title.as_ref() == Some(&case.title));
            if case.target == "466" {
                actual = raw_reference(&req)?;
                println!("{} default={} bytes decoded=equal", case.case, result.bytes);
            }
            let raw_diffs: Vec<_> = actual
                .iter()
                .zip(&expected)
                .enumerate()
                .filter_map(|(p, (a, b))| (a != b).then_some(p))
                .collect();
            // Apply only the documented release operation to the oracle. Compare
            // the entire output, including padding and the leading-zero ID.
            expected[5] = 10;
            expected[40..50].fill(0);
            expected[40..40 + case.id.len()].copy_from_slice(case.id.as_bytes());
            if case.case == "arc" {
                let still = fs::read(fixtures.join("pairs/static/expected/Lab.face"))?;
                restore_arc_background(&mut expected, &still)?;
                ensure!(actual == expected, "圆弧背景修正后与独立图片对照不符");
                println!("arc {} bytes release=restored-background", actual.len());
                return Ok(());
            }
            if actual != expected {
                let byte = actual.iter().zip(&expected).position(|(a, b)| a != b);
                anyhow::bail!("首差 {byte:?}，长度 {} / {}", actual.len(), expected.len());
            }
            if case.case == "helper" {
                for name in ["JSLab Helper.face", "resource.bin"] {
                    ensure!(
                        fs::read(fixtures.join("helper-release").join(name))? == actual,
                        "发布文件 {name} 不匹配"
                    );
                }
            }
            println!(
                "{} {} bytes release=equal raw_diff={raw_diffs:?}",
                case.case,
                actual.len()
            );
            Ok(())
        };
        if let Err(e) = verify() {
            failed.push(format!("{}: {e:#}", case.case));
        }
    }
    ensure!(failed.is_empty(), "{}", failed.join("\n"));
    println!("{} cases passed", cases.len());
    Ok(())
}

/// Only the project, script, preview and source PNGs are available to the build.
/// The precompiled frames and published files are consulted after compilation.
#[test]
#[ignore = "set VELALAB_FACE_FIXTURES to the external comparison corpus"]
fn rebuild_helper_from_source_pngs() -> Result<()> {
    let fixtures = PathBuf::from(env::var_os("VELALAB_FACE_FIXTURES").context("未指定对照目录")?)
        .canonicalize()?;
    let source = fixtures.join("pairs/helper/source/fprj");
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    for name in [
        "JSLab Helper.fprj",
        "images/preview.png",
        "app/lua/main.lua",
    ] {
        let dst = dir.join(name);
        fs::create_dir_all(dst.parent().unwrap())?;
        fs::copy(source.join(name), dst)?;
    }
    let run = |args: &[&str]| -> Result<serde_json::Value> {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_velalab-watchface"))
            .current_dir(dir)
            .args(args)
            .output()?;
        ensure!(
            output.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    fs::create_dir(dir.join("original"))?;
    for entry in fs::read_dir(source.join("assets/helper-animation-source"))? {
        let entry = entry?;
        ensure!(entry.path().extension().is_some_and(|e| e == "png"));
        fs::copy(entry.path(), dir.join("original").join(entry.file_name()))?;
    }
    let bins = "app/images/helper-animation-bin";
    let enc = run(&[
        "lvgl",
        "encode",
        "original",
        "-o",
        bins,
        "-f",
        "i8",
        "--details",
    ])?;
    ensure!(enc["images"].as_array().context("没有图片")?.len() == 16);
    run(&[
        "compile",
        "-p",
        "JSLab Helper.fprj",
        "--id",
        "511360537",
        "--output-dir",
        "pair",
    ])?;
    run(&["unpack", "pair/resource.bin", "-o", "extracted"])?;
    for i in 1..=16 {
        let name = format!("{bins}/frame-{i:02}.bin");
        let rebuilt = fs::read(dir.join(&name))?;
        ensure!(
            rebuilt == fs::read(source.join(&name))?,
            "第 {i} 帧与预制文件不同"
        );
        ensure!(
            rebuilt == fs::read(dir.join("extracted").join(&name))?,
            "解包后第 {i} 帧不符"
        );
    }
    ensure!(
        fs::read(dir.join("extracted/app/lua/main.lua"))?
            == fs::read(source.join("app/lua/main.lua"))?
    );
    for name in ["JSLab Helper.face", "resource.bin"] {
        ensure!(
            fs::read(dir.join("pair").join(name))?
                == fs::read(fixtures.join("helper-release").join(name))?,
            "发布文件 {name} 不匹配"
        );
    }
    println!(
        "16 source PNGs -> 16 identical LVGL I8 files -> two identical release files; app round-trip OK"
    );
    Ok(())
}
