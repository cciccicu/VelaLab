use anyhow::{Context, Result, bail, ensure};
use encoding_rs::{GB18030, GBK, UTF_8, UTF_16BE, UTF_16LE};
use roxmltree::{Document, ParsingOptions};

/// EasyFace normally writes a BOM. Editors may instead emit plain UTF-8, or
/// XML's two-byte '<' signature without a BOM. Do not replace malformed text.
pub fn decode(input: &[u8]) -> Result<String> {
    let (enc, bytes) = if let Some(bytes) = input.strip_prefix(&[0xff, 0xfe]) {
        (UTF_16LE, bytes)
    } else if let Some(bytes) = input.strip_prefix(&[0xfe, 0xff]) {
        (UTF_16BE, bytes)
    } else if let Some(bytes) = input.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        (UTF_8, bytes)
    } else if input.get(1) == Some(&0) && input.first() != Some(&0) {
        (UTF_16LE, input)
    } else if input.first() == Some(&0) && input.get(1) != Some(&0) {
        (UTF_16BE, input)
    } else {
        let declaration = input
            .strip_prefix(b"<?xml")
            .and_then(|b| b.iter().position(|c| *c == b'>').map(|n| &b[..n]))
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let label = declaration
            .split_once("encoding")
            .and_then(|(_, s)| s.trim_start().strip_prefix('='))
            .and_then(|s| s.split(['"', '\'']).nth(1));
        let enc = match label {
            None | Some("utf-8" | "utf8" | "us-ascii") => UTF_8,
            // Distributed EasyFace examples retain the editor declaration
            // after saving as UTF-8. A literal ASCII '<?xml' byte sequence
            // cannot begin either UTF-16 byte order. Still decode strictly.
            Some("utf-16") if input.starts_with(b"<?xml") => UTF_8,
            Some("gb18030") => GB18030,
            Some("gbk" | "gb2312") => GBK,
            Some(other) => bail!("XML 编码 {other} 与文件字节不符或尚不支持"),
        };
        (enc, input)
    };
    let text = enc
        .decode_without_bom_handling_and_without_replacement(bytes)
        .with_context(|| format!("{} 字节序列无效或截断", enc.name()))?;
    ensure!(!text.contains('\0'), "XML 含 NUL 字符或编码不正确");
    Ok(text.into_owned())
}

pub fn parse(text: &str) -> Result<Document<'_>> {
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 65_536,
            ..ParsingOptions::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("XML 第 {} 行第 {} 列：{e}", e.pos().row, e.pos().col))
}
