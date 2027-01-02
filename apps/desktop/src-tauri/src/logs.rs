use crate::{device, message, session};
use emulator::{LogSource, guest::GuestLogCursor};
use serde_json::{Value, json};
use std::io::{Read, Seek, SeekFrom};

#[tauri::command]
pub async fn read_log(
    instance: String,
    token: String,
    source: LogSource,
    cursor: Option<GuestLogCursor>,
) -> Result<Value, String> {
    let batch = if token.is_empty() {
        device(&instance)?.read_log(source, 500, false, None).await
    } else {
        session(&token)?
            .read_log(source, 500, false, cursor.as_ref())
            .await
    }
    .map_err(message)?;
    let mut reply = serde_json::to_value(&batch).map_err(message)?;
    for (index, entry) in batch.entries.iter().enumerate() {
        reply["entries"][index]["error"] = json!(entry.is_error());
    }
    Ok(reply)
}

#[tauri::command]
pub async fn host_logs(
    instance: String,
    source: String,
    offset: Option<u64>,
    run: Option<String>,
) -> Result<Value, String> {
    let d = device(&instance)?;
    let Some((session, dir)) = d.host_log_dir().map_err(message)? else {
        return Ok(Value::Null);
    };
    let name = match source.as_str() {
        "qemu" | "companion" => format!("{source}.log"),
        "uart" => format!("uart{}.log", d.model().uart),
        _ => return Err("未知日志来源".into()),
    };
    let path = dir.join(name);
    let mut file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(e) => return Err(message(e)),
    };
    let reset = run.as_ref() != Some(&session)
        || offset.unwrap_or_default() > file.metadata().map_err(message)?.len();
    let (text, next, skipped) =
        read_chunk(&mut file, if reset { None } else { offset }).map_err(message)?;
    Ok(json!({"run":session,"path":path,"text":text,"offset":next,"reset":reset,"skipped":skipped}))
}

fn read_chunk(
    file: &mut (impl Read + Seek),
    offset: Option<u64>,
) -> std::io::Result<(String, u64, bool)> {
    let end = file.seek(SeekFrom::End(0))?;
    let start = offset
        .unwrap_or_else(|| end.saturating_sub(128 * 1024))
        .min(end);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take((end - start).min(128 * 1024))
        .read_to_end(&mut bytes)?;
    // Leave an incomplete UTF-8 suffix for the next append.
    let mut consumed = 0;
    for chunk in bytes.utf8_chunks() {
        consumed += chunk.valid().len();
        if std::str::from_utf8(chunk.invalid()).is_err_and(|e| e.error_len().is_none())
            && consumed + chunk.invalid().len() == bytes.len()
        {
            break;
        }
        consumed += chunk.invalid().len();
    }
    Ok((
        String::from_utf8_lossy(&bytes[..consumed]).into_owned(),
        start + consumed as u64,
        offset.is_none() && start > 0,
    ))
}

#[test]
fn tail_keeps_split_characters_and_advances_over_invalid_bytes() {
    let mut file = std::io::Cursor::new(vec![0xff, b'A', 0xe4, 0xb8]);
    assert_eq!(
        read_chunk(&mut file, None).unwrap(),
        ("�A".into(), 2, false)
    );
    file.get_mut().push(0xad);
    assert_eq!(
        read_chunk(&mut file, Some(2)).unwrap(),
        ("中".into(), 5, false)
    );
}

#[tauri::command]
pub async fn export_log(window: tauri::Window, text: String) -> Result<Option<String>, String> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("日志文件", &["log", "txt"])
        .set_file_name("velalab.log")
        .save_file()
        .await;
    let Some(file) = file else { return Ok(None) };
    std::fs::write(file.path(), text).map_err(message)?;
    Ok(Some(file.path().display().to_string()))
}
