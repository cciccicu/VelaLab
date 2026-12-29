//! Frontend utilities for the four project syntaxes. Source paths and
//! page ownership are settled here, before writing native resources.
use super::{files, model::*, profiles, runtime::validate_id, xml};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;
use std::{
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

mod actions;
mod condition;
mod fields;
pub(super) mod fprj;
pub(super) mod gmf;
mod localized;
pub(super) mod manifest;
mod scripts;
pub(super) mod source;

pub(super) const THEME_NAMESPACE: &str = "urn:velalab:watchface";

fn app_assets(
    root: Node<'_, '_>,
    selection: profiles::Selection,
    explicit_version: Option<u32>,
) -> Result<super::assets::AppAssets> {
    let app_version = match root.attribute((THEME_NAMESPACE, "app-paths")) {
        None => explicit_version,
        Some("fixed") => None,
        Some("versioned") => Some(explicit_version.context(
            "v:app-paths=versioned 需要 v:version 或 manifest 工程的 description.xml 版本",
        )?),
        Some(value) => bail!("v:app-paths={value:?} 无效，请使用 fixed 或 versioned"),
    };
    super::assets::AppAssets::parse(
        root.attribute((THEME_NAMESPACE, "lua-images")),
        selection,
        app_version,
    )
}

pub fn subdirectory(dir: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut found = None;
    for item in fs::read_dir(dir).with_context(|| format!("读取目录 {} 失败", dir.display()))?
    {
        let item = item?;
        if item.file_name().eq_ignore_ascii_case(name) {
            ensure!(
                item.file_type()?.is_dir(),
                "{} 应为目录且不能是符号链接",
                item.path().display()
            );
            ensure!(
                found.is_none(),
                "{} 下有多个仅大小写不同的 {name} 目录",
                dir.display()
            );
            found = Some(item.path());
        }
    }
    Ok(found)
}

pub(super) fn project_text(path: &Path) -> Result<String> {
    xml::decode(&files::read(path, 4 * 1024 * 1024)?)
}

pub(super) fn required<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str> {
    n.attribute(key)
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("缺少 {key}"))
}

pub(super) fn parse<T: FromStr>(s: &str, key: &str) -> Result<T> {
    s.trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("{key}={s:?} 不是有效整数或超出允许范围"))
}

pub(super) fn num<T: FromStr>(n: Node<'_, '_>, key: &str, default: T) -> Result<T> {
    n.attribute(key).map_or(Ok(default), |s| parse(s, key))
}

fn resource(name: &str) -> Result<String> {
    let name = name.replace('\\', "/");
    files::relative_name(&name)?;
    Ok(name)
}

fn source(value: &str, key: &str) -> Result<[u8; 2]> {
    let code = source_code(value, key)?;
    ensure!(
        crate::sources::value_type(code) != Some(crate::ValueType::Text),
        "{key}={value:?} 是文字数据源，请使用系统文字控件"
    );
    Ok(code)
}

fn source_code(value: &str, key: &str) -> Result<[u8; 2]> {
    // FPRJ and GMF extended source IDs combine two hex words, e.g. 1000911
    // selects 0A11, and 10951 selects 0952. The resulting two bytes are BE.
    let mut s = value.trim();
    if s.starts_with('@') {
        s = crate::DATA_SOURCES
            .iter()
            .find(|entry| entry.name == s)
            .with_context(|| format!("{key}={value:?} 数据源名称无效。用 sources 列出可用名称"))?
            .code;
    }
    ensure!(
        (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "{key}={value:?} 应为 1 至 8 位十六进制数据源编号"
    );
    let v = u32::from_str_radix(s, 16)?;
    let id = (v as u16)
        .checked_add((v >> 16) as u16)
        .with_context(|| format!("{key}={value} 数据源编号溢出"))?;
    Ok(id.to_be_bytes())
}
