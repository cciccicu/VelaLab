use super::{Info, Options, decode, info, transcode};
use crate::{files, picture::png_bytes};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct EncodedImage {
    pub file: PathBuf,
    pub image: Info,
}

pub fn inspect_file(input: &Path) -> Result<Info> {
    info(&files::read(input, files::MAX_PNG)?).with_context(|| format!("检查 {}", input.display()))
}

pub fn transcode_file(input: &Path, output: &Path) -> Result<Info> {
    ensure!(
        extension(output, "bin") || extension(output, "rle"),
        "目标应为 .bin 或 .rle"
    );
    let source = files::read(input, files::MAX_PNG)?;
    let bytes = transcode(&source, extension(output, "rle"))
        .with_context(|| format!("转换 {} 失败", input.display()))?;
    publish(output, &bytes)
}

pub fn decode_file(input: &Path, output: &Path) -> Result<Info> {
    ensure!(extension(output, "png"), "目标应为 .png");
    let bytes = files::read(input, files::MAX_PNG)?;
    let (metadata, pic) = decode(&bytes).with_context(|| format!("解码 {}", input.display()))?;
    files::publish(output, &png_bytes(pic.width, pic.height, &pic.rgba)?)?;
    Ok(metadata)
}

pub fn encode_file(input: &Path, output: &Path, options: Options) -> Result<Info> {
    let suffix = options.suffix();
    ensure!(extension(output, suffix), "目标应为 .{suffix}");
    let bytes = options
        .encode(input)
        .with_context(|| format!("转换 {} 失败", input.display()))?;
    publish(output, &bytes)
}

pub fn encode_directory(
    input: &Path,
    output: &Path,
    options: Options,
) -> Result<Vec<EncodedImage>> {
    let suffix = options.suffix();
    let mut paths = vec![];
    image_files(input, Path::new(""), &mut paths, 0)?;
    ensure!(
        !paths.is_empty(),
        "{} 下没有 PNG、JPEG 或 BMP",
        input.display()
    );
    paths.sort();
    files::new_directory(output, |stage| {
        let mut images = Vec::with_capacity(paths.len());
        let mut names = HashSet::new();
        for path in paths {
            let file = path.with_extension(suffix);
            ensure!(
                names.insert(file.to_string_lossy().to_lowercase()),
                "同名目标 {}",
                file.display()
            );
            let image = encode_file(&input.join(path), &stage.join(&file), options)?;
            images.push(EncodedImage { file, image });
        }
        Ok(images)
    })
}

fn publish(output: &Path, bytes: &[u8]) -> Result<Info> {
    let metadata = info(bytes)?;
    files::publish(output, bytes).with_context(|| format!("写入 {} 失败", output.display()))?;
    Ok(metadata)
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

fn image_files(dir: &Path, rel: &Path, result: &mut Vec<PathBuf>, depth: u8) -> Result<()> {
    ensure!(depth <= 32, "图片目录层级过深");
    for entry in fs::read_dir(dir.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        let ty = entry.file_type()?;
        ensure!(
            !ty.is_symlink(),
            "不跟随符号链接 {}",
            entry.path().display()
        );
        if ty.is_dir() {
            image_files(dir, &path, result, depth + 1)?;
        } else if ty.is_file() && crate::picture::is_image_path(&path) {
            result.push(path);
        }
    }
    Ok(())
}
