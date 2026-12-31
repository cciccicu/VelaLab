//! Shared guest path and entry semantics. These strings never become host
//! paths. A mutation list is applied to a single unpublished image copy.
use crate::ErrorCode;
use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Kind {
    Directory,
    File,
    Link,
    Special,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
}

#[derive(Debug, Clone, Copy)]
pub enum Edit<'a> {
    Mkdir(&'a str),
    Put {
        path: &'a str,
        data: &'a [u8],
        replace: bool,
    },
    Rename {
        from: &'a str,
        to: &'a str,
    },
    Remove(&'a str),
}

pub(super) fn components(path: &str) -> Result<impl Iterator<Item = &str>> {
    let rest = path
        .strip_prefix('/')
        .with_context(|| ErrorCode::InvalidArgument.with_message("分区内路径须以 / 开头"))?;
    ensure!(
        path.len() <= 4096
            && !path.chars().any(char::is_control)
            && !path.contains('\\')
            && (rest.is_empty() || rest.split('/').all(|p| !matches!(p, "" | "." | ".."))),
        ErrorCode::InvalidArgument.with_message("无效的分区内路径")
    );
    Ok(rest.split('/').filter(|p| !p.is_empty()))
}

pub(super) fn split(path: &str) -> Result<(&str, &str)> {
    let _ = components(path)?;
    let (parent, name) = path.rsplit_once('/').context("分区内路径缺少 /")?;
    ensure!(
        !name.is_empty(),
        ErrorCode::InvalidArgument.with_message("不能修改卷根目录")
    );
    Ok((if parent.is_empty() { "/" } else { parent }, name))
}

pub(super) fn missing(path: &str) -> crate::OperationError {
    ErrorCode::PathNotFound.with_message(format!("卷内路径不存在 {path}"))
}

pub(super) fn conflict(path: &str) -> crate::OperationError {
    ErrorCode::PathAlreadyExists.with_message(format!("卷内路径已存在 {path}"))
}

pub(super) fn read_at(file: &mut File, offset: u64, data: &mut [u8]) -> Result<()> {
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(data)?;
    Ok(())
}

pub(super) fn write_at(file: &mut File, offset: u64, data: &[u8]) -> Result<()> {
    file.seek(SeekFrom::Start(offset))?;
    file.write_all(data)?;
    Ok(())
}

// Applied only to fixed-size fields of a checked sector, record or page.
pub(super) fn half(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap())
}

pub(super) fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

pub(super) fn wide(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_paths_are_absolute_and_cannot_escape_or_alias() -> Result<()> {
        for bad in [
            "", ".", "./file", "//", "/.", "/..", "/a/../b", "/a//b", "/a/", "/a\0b", "/a\\b",
            "/a\nb",
        ] {
            assert!(components(bad).is_err());
            assert!(split(bad).is_err());
        }
        assert_eq!(components("/")?.count(), 0);
        assert!(split("/").is_err());
        assert_eq!(split("/中文")?, ("/", "中文"));
        assert_eq!(split("/app/data 1")?, ("/app", "data 1"));
        Ok(())
    }
}
