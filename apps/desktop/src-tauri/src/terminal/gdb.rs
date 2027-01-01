//! Keep GDB in control of the target. MI lets us interrupt a running target
//! from a window without a Windows console or process-group signals.
use super::{Commands, Output};
use anyhow::{Context, Result, bail, ensure};
use emulator::{DebugService, Session};
use std::{io::Write, process::Stdio};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn console(command: &str) -> Result<String> {
    Ok(format!(
        "-interpreter-exec console {}\n",
        serde_json::to_string(command)?
    ))
}

// MI string records are C-quoted. Keep the original record visible when
// GDB uses non-JSON escapes (e.g. octal bytes in non-text target output).
fn message(record: &str) -> String {
    match serde_json::Deserializer::from_str(record)
        .into_iter::<String>()
        .next()
    {
        Some(Ok(text)) => text,
        _ => format!("{record}\n"),
    }
}

pub(super) async fn run(
    session: &Session,
    port: u16,
    mut rx: Commands,
    output: Output,
) -> Result<()> {
    let mut script;
    let attach = if session.device().config()?.debug_service == DebugService::Enabled {
        script = tempfile::Builder::new().suffix(".gdb").tempfile()?;
        script.write_all(session.gdb_script()?.as_bytes())?;
        let path = script
            .path()
            .to_str()
            .context("GDB 命令文件路径不是 UTF-8")?;
        format!("source {}", path.replace('\\', "/"))
    } else {
        format!("target remote 127.0.0.1:{port}")
    };

    let debugger = if cfg!(target_os = "macos") {
        "arm-none-eabi-gdb"
    } else {
        "gdb-multiarch"
    };
    let mut cmd = tokio::process::Command::new(debugger);
    cmd.args(["-nx", "-q", "--interpreter=mi2"]);
    for init in [
        "set confirm off",
        "set pagination off",
        "set style enabled off",
        "set mi-async on",
    ] {
        cmd.args(["-iex", init]);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let mut child = cmd
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("无法启动 {debugger}，请将其所在目录加入 PATH"))?;
    let mut input = child.stdin.take().unwrap();
    let mut records = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut errors = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut attached = false;
    let mut closing = false;
    let mut stderr_open = true;
    input
        .write_all(format!("1{}", console(&attach)?).as_bytes())
        .await?;
    loop {
        tokio::select! {
            line = records.next_line() => {
                let Some(line) = line? else { break };
                if let Some(text) = line.strip_prefix("1^error,msg=") {
                    bail!("GDB 连接失败，{}", message(text));
                } else if line.starts_with("1^done") || line.starts_with("1^connected") {
                    attached = true;
                    output.ready()?;
                    output.write(format!("GDB 已连接 127.0.0.1:{port}\n(gdb) "))?;
                } else if let Some(text) = line.strip_prefix("^error,msg=") {
                    output.write(format!("{}\n(gdb) ", message(text)))?;
                } else if let Some(text) = line.strip_prefix(['~', '@', '&']) {
                    output.write(message(text))?;
                } else if attached && (line.starts_with("^done") || line.starts_with("*stopped")) {
                    output.write("(gdb) ")?;
                } else if line.starts_with("^running") {
                    output.write("目标运行中，Ctrl+C 暂停\n")?;
                } else if line.starts_with("^exit") {
                    closing = true;
                }
            }
            err = errors.next_line(), if stderr_open => match err? {
                Some(text) => output.write(format!("{text}\n"))?,
                None => stderr_open = false,
            },
            command = rx.recv(), if attached && !closing => {
                let request = match command {
                    Some(line) => {
                        match line.trim() {
                            "c" | "continue" => "-exec-continue\n".into(),
                            "interrupt" | "\x03" => "-exec-interrupt\n".into(),
                            _ => console(&line)?,
                        }
                    }
                    None => {
                        closing = true;
                        "-gdb-exit\n".into()
                    }
                };
                input.write_all(request.as_bytes()).await?;
            }
        }
    }
    let status = child.wait().await?;
    ensure!(status.success(), "GDB 异常退出，{status}");
    Ok(())
}
