//! Render nested reports using the same field names as the compiler or device.
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::io::Write;

pub fn show(json: bool, report: &impl Serialize) -> Result<()> {
    if json {
        return crate::json(report);
    }
    text(&serde_json::to_value(report)?)
}

pub fn text(value: &Value) -> Result<()> {
    fields(&mut std::io::stdout().lock(), "", value, 0)
}

fn fields(out: &mut impl Write, name: &str, value: &Value, depth: usize) -> Result<()> {
    let indent = "  ".repeat(depth);
    if !name.is_empty() {
        write!(out, "{indent}{name}")?;
    }
    let next = if name.is_empty() { depth } else { depth + 1 };
    match value {
        Value::Object(map) if !map.is_empty() => {
            if !name.is_empty() {
                writeln!(out)?;
            }
            for (key, item) in map {
                fields(out, key, item, next)?;
            }
        }
        Value::Array(items) if items.iter().any(Value::is_object) => {
            if !name.is_empty() {
                writeln!(out)?;
            }
            for (i, item) in items.iter().enumerate() {
                fields(out, &format!("[{}]", i + 1), item, next)?;
            }
        }
        Value::String(s) => writeln!(out, "  {s}")?,
        Value::Null => writeln!(out, "  —")?,
        _ => writeln!(out, "  {value}")?,
    }
    Ok(())
}

pub fn rows<T: Serialize>(
    json: bool,
    headers: &[&str],
    records: Vec<T>,
    columns: impl Fn(T) -> Vec<String>,
) -> Result<()> {
    if json {
        return crate::json(&records);
    }
    crate::table(headers, records.into_iter().map(columns).collect())
}
