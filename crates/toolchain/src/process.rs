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
    process::{Child, Command},
    time::timeout,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Diagnostic {
    pub file: Option<PathBuf>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
    pub error: bool,
}

tokio::task_local! {
    static DIAGNOSTIC: Box<dyn Fn(Diagnostic) + Send>;
    static VERBOSE: bool;
    static REPORT: Box<dyn Fn(&str, &str, &str) + Send>;
}

/// Compiler-provided diagnostics are independent of the raw output streams.
pub async fn with_diagnostics<T>(
    report: impl Fn(Diagnostic) + Send + 'static,
    operation: impl Future<Output = T>,
) -> T {
    DIAGNOSTIC.scope(Box::new(report), operation).await
}

pub fn diagnostic(item: Diagnostic) {
    let _ = DIAGNOSTIC.try_with(|report| report(item));
}

pub fn verbose() -> bool {
    VERBOSE.try_with(|v| *v).unwrap_or(false)
}

/// Report tool output for this future only. The callback receives the stage,
/// "stdout" or "stderr", and text chunks with their original line endings.
/// It must enqueue promptly so both child pipes can continue to drain.
pub async fn with_output<T>(
    verbose: bool,
    report: impl Fn(&str, &str, &str) + Send + 'static,
    operation: impl Future<Output = T>,
) -> T {
    VERBOSE
        .scope(verbose, REPORT.scope(Box::new(report), operation))
        .await
}

pub fn output_enabled() -> bool {
    REPORT.try_with(|_| ()).is_ok()
}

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

async fn drain(
    mut reader: impl AsyncRead + Unpin,
    stage: Option<&str>,
    stream: &str,
) -> std::io::Result<String> {
    const LIMIT: usize = 512 * 1024;
    // Both pipe readers live across await points. Keep their buffers out
    // of the nested build / install futures on the Windows main stack.
    let mut buf = vec![0; 8192];
    let mut bytes = Vec::new();
    let mut pending = 0;
    loop {
        let n = reader.read(&mut buf).await?;
        let start = bytes.len() - pending;
        bytes.extend_from_slice(&buf[..n]);
        if let Some(stage) = stage {
            // A read may split a UTF-8 character. Keep its trailing bytes in
            // the existing diagnostic buffer until the next read or EOF.
            let data = &bytes[start..];
            pending = if n == 0 {
                0
            } else {
                data.utf8_chunks()
                    .last()
                    .map_or(0, |part| part.invalid().len())
            };
            if pending < data.len() {
                let text = String::from_utf8_lossy(&data[..data.len() - pending]);
                REPORT.with(|report| report(stage, stream, &text));
            }
        }
        if n == 0 {
            break;
        }
        if bytes.len() > 2 * LIMIT {
            bytes.drain(..LIMIT);
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn diagnostic(&self) -> String {
        fn excerpt(s: &str) -> String {
            let s = s.trim();
            if s.len() <= 8192 {
                return s.to_owned();
            }
            format!(
                "{}\n… 中间输出已省略 …\n{}",
                &s[..s.floor_char_boundary(4096)],
                &s[s.ceil_char_boundary(s.len() - 4096)..]
            )
        }
        format!("{}\n{}", excerpt(&self.stdout), excerpt(&self.stderr))
            .trim()
            .to_string()
    }
}

fn spawn(mut command: Command, stage: &str) -> Result<(Child, String)> {
    let path = command
        .as_std()
        .get_program()
        .to_string_lossy()
        .into_owned();
    let child = command
        .spawn()
        .with_context(|| format!("{stage} 无法启动 {path}"))?;
    Ok((child, path))
}

pub async fn run(command: Command, stage: &str, seconds: u64) -> Result<Output> {
    let (child, path) = spawn(command, stage)?;
    wait(child, &path, stage, seconds, output_enabled()).await
}

/// Read machine output (versions, paths, etc.) without relaying it as a build log.
pub async fn query(command: Command, stage: &str, seconds: u64) -> Result<String> {
    let (child, path) = spawn(command, stage)?;
    Ok(wait(child, &path, stage, seconds, false).await?.stdout)
}

#[cfg(unix)]
struct BuildGroup(rustix::process::Pid);

#[cfg(unix)]
impl Drop for BuildGroup {
    fn drop(&mut self) {
        use rustix::process::{Signal, kill_process_group};
        let _ = kill_process_group(self.0, Signal::KILL);
    }
}

/// A build shell or Node can spawn additional writers. Keep them in the
/// build's lifetime, even if the caller drops the future while draining pipes.
pub async fn run_build(command: Command, stage: &str, seconds: u64) -> Result<Output> {
    #[cfg(unix)]
    let command = {
        let mut cmd = command;
        cmd.process_group(0);
        cmd
    };
    #[cfg(windows)]
    let job = super::windows::BuildJob::new().context("创建构建作业")?;
    let (child, path) = spawn(command, stage)?;
    #[cfg(windows)]
    job.attach(&child).context("将构建进程加入作业")?;
    #[cfg(unix)]
    let _group = BuildGroup(rustix::process::Pid::from_raw(child.id().unwrap() as i32).unwrap());
    wait(child, &path, stage, seconds, output_enabled()).await
}

async fn wait(
    mut child: Child,
    path: &str,
    stage: &str,
    seconds: u64,
    live: bool,
) -> Result<Output> {
    // A caller can redirect machine-readable stdout to a staging file,
    // preserving complete large JSON documents outside the diagnostic tail.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take().context("没有工具 stderr")?;
    let report = live.then_some(stage);
    let task = async {
        let (status, stdout, stderr) = tokio::try_join!(
            child.wait(),
            async {
                match stdout {
                    Some(pipe) => drain(pipe, report, "stdout").await,
                    None => Ok(String::new()),
                }
            },
            drain(stderr, report, "stderr")
        )?;
        let output = Output { stdout, stderr };
        ensure!(
            status.success(),
            "{stage} 失败（{path}，{status}）\n{}",
            if live {
                String::new()
            } else {
                output.diagnostic()
            }
        );
        Ok(output)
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
    let output = query(cmd, "只读检查", 15).await?;
    Ok(output.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn bounded_tail_keeps_latest_diagnostics() {
        let mut input = String::from("early output\n");
        input.push_str(&"z".repeat(2 * 1024 * 1024));
        input.push_str("latest error\n");
        let tail = drain(input.as_bytes(), None, "stdout").await.unwrap();
        assert!(tail.len() <= 1024 * 1024);
        assert!(!tail.contains("early output"));
        assert!(tail.ends_with("latest error\n"));
    }
}
