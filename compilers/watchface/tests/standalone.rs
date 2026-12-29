//! Entirely new inputs, built in an empty directory without an SDK or corpus.
//! The tests also read selected fields directly rather than asking the writer
//! for its own interpretation of every byte.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;
use velalab_watchface::{CompileRequest, compile, inspect};

#[path = "cases/animation.rs"]
mod animation;
#[path = "cases/codec.rs"]
mod codec;
#[path = "cases/controls.rs"]
mod controls;
#[path = "cases/extended.rs"]
mod extended;
#[path = "cases/gmf.rs"]
mod gmf;
#[path = "cases/invalid.rs"]
mod invalid;
#[path = "cases/lua.rs"]
mod lua;
#[path = "cases/manifest.rs"]
mod manifest;
#[path = "cases/modern.rs"]
mod modern;
#[path = "cases/pages.rs"]
mod pages;
#[path = "cases/source.rs"]
mod source;

const PROJECT: &str = "src/辰.fprj";
const ID: &str = "0000317902";
const STATIC: &str = r#"<Widget Shape="30" Name="logo" Bitmap="图.png" X="-14" Y="91"/>"#;
const LUA: &str = r#"<Widget Name="app_lua%2fmain.lua" Shape="34" X="12" Y="-8"/>"#;
const BG: [u8; 4] = [21, 74, 139, 255];
const FG: [u8; 4] = [128, 11, 42, 135];

struct Lab(TempDir);

impl Lab {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let lab = Self(dir);
        lab.set_preview(326, 326);
        lab.frame("图.png", 5, 7, FG);
        lab.frame("alt.png", 5, 7, [4, 202, 12, 0]);
        lab.project(362, "新月", STATIC);
        lab
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.path(name)).unwrap()
    }

    fn set_preview(&self, w: u32, h: u32) {
        self.frame("p.png", w, h, BG)
    }

    fn frame(&self, f: &str, w: u32, h: u32, c: [u8; 4]) {
        self.write(
            &format!("src/images/{f}"),
            png(w, h, &c.repeat((w * h) as usize)),
        );
    }

    fn project(&self, device: u32, title: &str, body: &str) {
        self.write(PROJECT, xml(device, title, body));
    }

    fn request(&self) -> CompileRequest {
        CompileRequest {
            project: self.path(PROJECT),
            output: self.path("out/moon.face"),
            watchface_id: ID.into(),
        }
    }

    fn named(&self, id: &str) -> CompileRequest {
        CompileRequest {
            watchface_id: id.into(),
            ..self.request()
        }
    }

    fn rejected(&self, id: &str, reason: &str) {
        let error = compile(&self.named(id)).unwrap_err().to_string();
        assert!(error.contains(reason), "期望 {reason:?}，实际 {error:?}");
    }

    fn build(&self) -> Vec<u8> {
        let req = self.request();
        let result = compile(&req).unwrap();
        let bytes = fs::read(&result.path).unwrap();
        assert_eq!(result.bytes, bytes.len() as u64);
        assert_eq!(result.path, req.output);
        assert_eq!(result.watchface_id, ID);
        let info = inspect(&req.output).unwrap();
        assert_eq!(info.watchface_id, ID);
        assert_eq!(info.device_type, None);
        assert_eq!(info.bytes, result.bytes);
        bytes
    }

    fn invoke(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_velalab-watchface"))
            .current_dir(self.0.path())
            .args(args)
            .output()
            .unwrap()
    }

    fn cmd(&self, args: &[&str]) -> Value {
        let out = self.invoke(args);
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty());
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn err(&self, args: &[&str]) -> String {
        let out = self.invoke(args);
        assert_eq!(out.status.code(), Some(1), "unexpected status {args:?}");
        assert!(out.stdout.is_empty());
        let value: Value = serde_json::from_slice(&out.stderr).unwrap();
        value["error"].as_str().unwrap().to_owned()
    }

    fn details(&self) -> Value {
        self.cmd(&["inspect", "out/moon.face", "--details"])
    }
}

fn xml(device: u32, title: &str, body: &str) -> String {
    format!(
        r#"<FaceProject DeviceType="{device}" Id="0317">
<Screen Bitmap="P.PNG" Title="{title}">
{body}
</Screen></FaceProject>"#
    )
}

fn extended_xml(device: u32, ext: &str, body: &str) -> String {
    xml(device, "望月", body).replace(
        "<FaceProject ",
        &format!(r#"<FaceProject xmlns:v="urn:velalab:watchface" {ext} "#),
    )
}

fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

fn decoded(path: &Path) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width, info.height, buf)
}

fn u32_field(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}
fn row(bytes: &[u8], kind: usize, index: usize) -> usize {
    let section = 0xb0 + 8 * kind;
    assert!(index < u32_field(bytes, section));
    u32_field(bytes, section + 4) + 16 * index
}
fn pos(bytes: &[u8], kind: usize, index: usize) -> usize {
    u32_field(bytes, row(bytes, kind, index) + 8)
}
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|i| a[*i] != b[*i]).collect()
}
