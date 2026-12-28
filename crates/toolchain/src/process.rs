//! Never inherit the caller's pipes. Drain both streams concurrently, keeping a
//! bounded tail so a verbose build does not need to fit in memory.
use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::timeout,
};

pub fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    true
}

pub fn find(name: impl AsRef<OsStr>) -> Option<PathBuf> {
    let name = Path::new(name.as_ref());
    if name.components().count() > 1 {
        return executable(name)
            .then(|| std::path::absolute(name).ok())
            .flatten();
    }
    for dir in env::split_paths(&env::var_os("PATH")?) {
        if !dir.is_absolute() {
            continue;
        }
        let base = dir.join(name);
        #[cfg(windows)]
        if base.extension().is_none() {
            for ext in ["exe", "cmd", "bat"] {
                let file = base.with_extension(ext);
                if executable(&file) {
                    return Some(file);
                }
            }
            continue;
        }
        if executable(&base) {
            return Some(base);
        }
    }
    None
}

pub fn command(path: &Path, cwd: &Path) -> Command {
    let mut child = Command::new(path);
    child
        .current_dir(cwd)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("npm_config_update_notifier", "false")
        .env("npm_config_global", "false")
        .env("RUSTUP_AUTO_INSTALL", "0");
    child
}

// Inspect overlapping windows before dropping any bytes. This keeps a
// diagnostic or a JSON record split at the discard boundary observable.
// Continue draining after the first diagnostic so the child can finish.
async fn drain<T: Default>(
    mut reader: impl AsyncRead + Unpin,
    inspect: &impl Fn(&str, &mut T) -> Result<()>,
) -> Result<(String, Result<T>)> {
    const LIMIT: usize = 512 * 1024;
    // Both pipe readers live across await points. Keep their buffers out
    // of the nested build / install futures on the Windows main stack.
    let mut buf = vec![0; 8192];
    let mut bytes = Vec::new();
    let mut observed = Ok(T::default());
    let mut visit = |text: &str| {
        if let Ok(state) = &mut observed
            && let Err(error) = inspect(text, state)
        {
            observed = Err(error);
        }
    };
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if bytes.len() > 2 * LIMIT {
            visit(&String::from_utf8_lossy(&bytes));
            bytes.drain(..LIMIT);
        }
    }
    let tail = String::from_utf8_lossy(&bytes).into_owned();
    visit(&tail);
    Ok((tail, observed))
}

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn diagnostic(&self) -> String {
        fn tail(s: &str) -> &str {
            s[s.ceil_char_boundary(s.len().saturating_sub(4096))..].trim()
        }
        format!("{}\n{}", tail(&self.stdout), tail(&self.stderr))
            .trim()
            .to_string()
    }
}

pub async fn run(command: Command, stage: &str, seconds: u64) -> Result<Output> {
    Ok(
        run_inspected(command, stage, seconds, |_, _: &mut ()| Ok(()))
            .await?
            .0,
    )
}

pub async fn run_inspected<T: Default>(
    mut command: Command,
    stage: &str,
    seconds: u64,
    inspect: impl Fn(&str, &mut T) -> Result<()> + Sync,
) -> Result<(Output, [T; 2])> {
    let path = command
        .as_std()
        .get_program()
        .to_string_lossy()
        .into_owned();
    let mut child = command
        .spawn()
        .with_context(|| format!("{stage} 无法启动 {path}"))?;
    // A caller can redirect machine-readable stdout to a staging file,
    // preserving complete large JSON documents outside the diagnostic tail.
    let stdout = child.stdout.take();
    let mut stderr = child.stderr.take().context("没有工具 stderr")?;
    let task = async {
        let (status, (out, first), (err, second)) = tokio::try_join!(
            async { Ok::<_, anyhow::Error>(child.wait().await?) },
            async {
                match stdout {
                    Some(pipe) => drain(pipe, &inspect).await,
                    None => Ok((String::new(), Ok(T::default()))),
                }
            },
            drain(&mut stderr, &inspect)
        )?;
        let output = Output {
            stdout: out,
            stderr: err,
        };
        ensure!(
            status.success(),
            "{stage} 失败（{path}，{status}）\n{}",
            output.diagnostic()
        );
        Ok((output, [first?, second?]))
    };
    match timeout(Duration::from_secs(seconds), task).await {
        Ok(result) => result,
        Err(_) => {
            let _ = child.kill().await;
            bail!("{stage} 超时（{seconds} 秒，{path}）");
        }
    }
}

pub async fn probe(path: &Path, cwd: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = command(path, cwd);
    cmd.args(args);
    let output = run(cmd, "只读检查", 15).await?;
    Ok(output.stdout.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn preserve_early_diagnostics_and_partial_records_while_bounding_memory() {
        let mut input = "x".repeat(512 * 1024 - 3);
        input.push_str("early error\n");
        input.push_str(&"z".repeat(2 * 1024 * 1024));
        let (tail, checked) = drain(input.as_bytes(), &|part: &str, _: &mut ()| {
            ensure!(!part.contains("early error"), "diagnostic");
            Ok(())
        })
        .await
        .unwrap();
        assert!(tail.len() <= 1024 * 1024 && !tail.contains("early error"));
        assert_eq!(checked.unwrap_err().to_string(), "diagnostic");
        let (_, state) = drain(input.as_bytes(), &|part: &str, found: &mut bool| {
            *found |= part.contains("early error");
            Ok(())
        })
        .await
        .unwrap();
        assert!(state.unwrap());
    }
}
