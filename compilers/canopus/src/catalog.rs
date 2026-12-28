//! CI18 language resources, following Canopus e311190 cli/canopus/src/i18n.rs
//! (AGPL-3.0-only) and the loader's locale IDs in sdk/c/canopus_abi.h.
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

type Table = BTreeMap<String, String>;
const LOCALES: [&str; 4] = ["en-US", "zh-CN", "zh-TW", "ja-JP"];

#[derive(Debug, PartialEq)]
pub(crate) struct Catalog {
    pub c: String,
    pub rust: String,
    pub bytes: Vec<u8>,
}

pub(crate) fn read(root: &Path) -> Result<Option<Catalog>> {
    let dir = root.join("i18n");
    if !dir.try_exists()? {
        return Ok(None);
    }
    let mut tables = BTreeMap::new();
    for file in fs::read_dir(&dir).with_context(|| format!("读取 {}", dir.display()))? {
        let path = file?.path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let index = LOCALES
            .iter()
            .position(|locale| path.file_stem().is_some_and(|n| n == *locale))
            .with_context(|| format!("不支持的语言文件 {}，可用 {LOCALES:?}", path.display()))?;
        let s = fs::read_to_string(&path).with_context(|| format!("读取 {}", path.display()))?;
        let table: Table = toml::from_str(s.trim_start_matches('\u{feff}'))
            .with_context(|| format!("{} 必须为扁平 TOML 字符串表", path.display()))?;
        tables.insert(index, table);
    }
    compile(tables).map(Some)
}

fn compile(tables: BTreeMap<usize, Table>) -> Result<Catalog> {
    let en = tables.get(&0).context("i18n 目录缺少 en-US.toml")?;
    ensure!(
        (1..=4096).contains(&en.len()),
        "i18n/en-US.toml 需要 1 至 4096 个键"
    );
    let mut c = "#pragma once\n".to_owned();
    let mut rust = String::new();
    for (index, key) in en.keys().enumerate() {
        ensure!(
            key.starts_with(|ch: char| ch.is_ascii_uppercase())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'),
            "i18n/en-US.toml 的键 {key:?} 应为大写 ASCII 标识符"
        );
        writeln!(c, "#define STR_{key} {index}u")?;
        writeln!(rust, "pub const STR_{key}: u32 = {index};")?;
    }
    // Little-endian header followed by 12-byte (locale, offset, length)
    // records. English key order supplies IDs to both languages and all locales.
    let mut bytes = b"CI18".to_vec();
    bytes.extend((en.len() as u32).to_le_bytes());
    bytes.extend((tables.len() as u32).to_le_bytes());
    let mut data = Vec::new();
    let header = 12 + 12 * tables.len();
    for (&locale, strings) in &tables {
        let tag = LOCALES[locale];
        if let Some(key) = strings.keys().find(|&k| !en.contains_key(k)) {
            anyhow::bail!("i18n/{tag}.toml 的 {key} 不在英文键表中");
        }
        let start = data.len();
        for (key, fallback) in en {
            let value = strings.get(key).unwrap_or(fallback);
            ensure!(!value.contains('\0'), "i18n/{tag}.toml 的 {key} 包含 NUL");
            data.extend_from_slice(value.as_bytes());
            data.push(0);
            ensure!(
                data.len() - start <= 65535,
                "i18n/{tag}.toml 超过 65535 字节"
            );
        }
        for field in [locale + 1, header + start, data.len() - start] {
            bytes.extend((field as u32).to_le_bytes());
        }
    }
    bytes.extend(data);
    Ok(Catalog { c, rust, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorted_ids_partial_languages_and_limits() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let dir = root.join("i18n");
        assert!(read(root).unwrap().is_none());
        fs::create_dir(&dir).unwrap();
        assert!(read(root).is_err());
        fs::write(dir.join("en-US.toml"), "\u{feff}Z='last'\nA='a'").unwrap();
        fs::write(dir.join("ja-JP.toml"), "A='あ'").unwrap();
        let catalog = read(root).unwrap().unwrap();
        assert_eq!(
            catalog.c,
            "#pragma once\n#define STR_A 0u\n#define STR_Z 1u\n"
        );
        assert!(catalog.rust.ends_with("STR_Z: u32 = 1;\n"));
        assert_eq!(
            catalog.bytes[4..36],
            [2u32, 2, 1, 36, 7, 4, 43, 9]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>()
        );
        assert_eq!(&catalog.bytes[36..], "a\0last\0あ\0last\0".as_bytes());
        for s in [
            "UNKNOWN='x'".into(),
            "A=\"\\u0000\"".into(),
            format!("A='{}'", "x".repeat(65535)),
        ] {
            fs::write(dir.join("ja-JP.toml"), s).unwrap();
            assert!(read(root).is_err());
        }
    }
}
