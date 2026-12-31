//! Build a verified snapshot in a private work directory. Output here
//! is a resource directory consumed by the normal watchface packager.
use super::REVISION;
use crate::{
    download::{download, verified_cache},
    target::Target,
};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;
use velalab_project::toolchain::manage::Report;

const MAX_SOURCE_BYTES: u64 = 8 * 1024 * 1024;
const SOURCE_HASH: &str = "0f3ad33f1aba1f019ed04d6bbf4e0e77d7f87cda9ac346a158d006adb86fb524";

// Only Cargo output is reusable between targets. Always let Cargo check the
// exact, newly verified source tree and its lockfile before executing the tool.
fn build_cli(source: &Path, build: &Path) -> Result<()> {
    fs::create_dir_all(build)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(build.join("manager.lock"))?;
    // Keep a parallel build from replacing the executable between Cargo's
    // own lock release and the private copy used by the upstream script.
    lock.try_lock()
        .context("开发版工具正在构建或无法锁定构建缓存")?;
    checked(
        Command::new("cargo")
            .current_dir(source)
            .env("CARGO_TARGET_DIR", build)
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .args(["build", "--locked", "-p", "canopus-cli"]),
        "构建上游工具",
    )?;
    let program = Path::new("debug").join(format!("canopus{}", env::consts::EXE_SUFFIX));
    let executable = build.join(&program);
    ensure!(
        fs::symlink_metadata(&executable)?.is_file(),
        "上游工具构建输出不是普通文件"
    );
    fs::create_dir_all(source.join("target/debug"))?;
    fs::copy(executable, source.join("target").join(program))
        .context("复制上游工具到本次临时源码目录")?;
    Ok(())
}

fn checked_source(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "开发版 Manager 源码归档不是普通文件"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_SOURCE_BYTES,
        "开发版 Manager 源码归档过大，未解包"
    );
    ensure!(
        hex::encode(Sha256::digest(&bytes)) == SOURCE_HASH,
        "开发版 Manager 源码 SHA-256 不符，未解包"
    );
    Ok(bytes)
}

fn source_archive(root: &Path, archives: Option<&Path>) -> Result<Vec<u8>> {
    let name = format!("Canopus-{REVISION}.tar.gz");
    if let Some(dir) = archives {
        let path = dir.join(name);
        return checked_source(&path).with_context(|| format!("读取离线归档 {}", path.display()));
    }
    let path = root.join("source").join(name);
    let url = format!("https://codeload.github.com/AstralSightStudios/Canopus/tar.gz/{REVISION}");
    let (_, bytes) = verified_cache(
        &path,
        |tmp| download(tmp, &url, MAX_SOURCE_BYTES),
        checked_source,
    )
    .with_context(|| format!("获取开发版 Manager 源码 {}", path.display()))?;
    Ok(bytes)
}

// The upstream shell script expands $CC without quotes and looks up
// ld.lld in PATH. Use just the compiler name for a colocated LLVM suite:
// the verified tool directory already comes first in the child PATH.
// Keep a separately selected compiler path intact.
fn script_compiler<'a>(cc: &'a Path, linker_dir: &Path) -> &'a Path {
    if cc.parent() == Some(linker_dir)
        && let Some(file) = cc.file_name()
    {
        Path::new(file)
    } else {
        cc
    }
}

pub(super) fn build(
    work: &Path,
    target: &Target,
    tools: Option<&Report>,
    root: &Path,
) -> Result<PathBuf> {
    let archives = env::var_os("VELALAB_CANOPUS_ARCHIVES").map(PathBuf::from);
    let mut archive = NamedTempFile::new_in(work)?;
    // Extract exactly the validated snapshot, even if the cache changes later.
    archive.write_all(&source_archive(root, archives.as_deref())?)?;
    checked(
        Command::new("tar")
            .current_dir(work)
            .arg("-xzf")
            .arg(archive.path()),
        "解包源码",
    )?;
    let source = work.join(format!("Canopus-{REVISION}"));
    let build = root.join("build").join(REVISION).join(format!(
        "{}-{}",
        env::consts::OS,
        env::consts::ARCH
    ));
    build_cli(&source, &build)?;
    let mut script = Command::new("sh");
    if let Some(report) = tools {
        let tools = report.canopus.as_ref().context("未取得开发工具路径")?;
        let ld = tools.tool("LD")?;
        let ld_name = if cfg!(windows) {
            "ld.lld.exe"
        } else {
            "ld.lld"
        };
        ensure!(
            ld.ends_with(ld_name),
            "上游 Manager 需要命名为 {ld_name} 的链接器"
        );
        let dir = ld.parent().context("缺少链接器目录")?;
        let path = env::var_os("PATH").unwrap_or_default();
        // The upstream script uses CC and invokes ld.lld by name. Keep
        // these paths private to that subprocess, including for Rust builds.
        script
            .env("CC", script_compiler(tools.tool("CC")?, dir))
            .env(
                "PATH",
                env::join_paths(std::iter::once(dir.to_owned()).chain(env::split_paths(&path)))?,
            );
    }
    // The default -Os build exceeds the Watch 6 resident size limit
    // with LLVM 19. Select the upstream size option before the first
    // invocation. Keep the same verifier and limits on every target.
    if target.target_id == crate::target::WATCH_6_ID {
        script.env("CANOPUS_SUP_OPT", "-Oz");
    } else {
        script.env_remove("CANOPUS_SUP_OPT");
    }
    checked(
        script
            .current_dir(&source)
            .env("CARGO_TARGET_DIR", source.join("target"))
            .env("CANOPUS_TARGET", &target.target_id)
            .env_remove("CANOPUS_BAND11_OUTPUT_DIR")
            .env_remove("CANOPUS_SUP_EXTRA_DEFINES")
            .arg("scripts/build_canopus_supervisor.sh"),
        "构建开发版 Manager",
    )?;
    Ok(source
        .join("watchfaces/canopus-installer-prod")
        .join(target.family))
}

fn checked(cmd: &mut Command, stage: &str) -> Result<()> {
    let result = cmd
        .output()
        .with_context(|| format!("{stage}需要 {:?}", cmd.get_program()))?;
    ensure!(
        result.status.success(),
        "{stage}失败（{}）\n{}\n{}",
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_next_to_linker_uses_the_first_path_entry() {
        let dir = Path::new("LLVM 工具").join("bin");
        let name = format!("clang{}", env::consts::EXE_SUFFIX);
        let cc = dir.join(&name);
        assert_eq!(script_compiler(&cc, &dir), Path::new(&name));
        let external = Path::new("custom").join(&name);
        assert_eq!(script_compiler(&external, &dir), external);
    }

    #[test]
    fn corrupt_source_is_preserved_and_offline_overrides_cache() -> Result<()> {
        let root = tempfile::tempdir()?;
        let cached = root
            .path()
            .join("source")
            .join(format!("Canopus-{REVISION}.tar.gz"));
        fs::create_dir_all(cached.parent().unwrap())?;
        fs::write(&cached, b"truncated")?;
        let issue = source_archive(root.path(), None).unwrap_err();
        assert!(issue.root_cause().to_string().contains("SHA-256"));
        assert_eq!(fs::read(&cached)?, b"truncated");

        let offline = tempfile::tempdir()?;
        let issue = source_archive(root.path(), Some(offline.path())).unwrap_err();
        assert!(issue.to_string().contains("读取离线归档"));
        assert!(
            issue
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        );
        let local = offline.path().join(cached.file_name().unwrap());
        fs::File::create(local)?.set_len(MAX_SOURCE_BYTES + 1)?;
        let issue = source_archive(root.path(), Some(offline.path())).unwrap_err();
        assert!(issue.root_cause().to_string().contains("归档过大"));
        Ok(())
    }

    #[test]
    #[ignore = "downloads the pinned open-source Manager archive over HTTPS"]
    fn pinned_manager_source_is_cached_and_revalidated() -> Result<()> {
        let root = tempfile::tempdir()?;
        let bytes = source_archive(root.path(), None)?;
        let cached = root
            .path()
            .join("source")
            .join(format!("Canopus-{REVISION}.tar.gz"));
        assert_eq!(bytes, fs::read(&cached)?);
        assert_eq!(bytes, source_archive(root.path(), None)?);
        fs::write(&cached, b"corrupt")?;
        let issue = source_archive(root.path(), None).unwrap_err();
        assert!(issue.root_cause().to_string().contains("SHA-256"));
        assert_eq!(fs::read(&cached)?, b"corrupt");
        Ok(())
    }

    #[test]
    fn busy_compiler_cache_cannot_replace_a_build_in_progress() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let guard = fs::File::create(dir.path().join("manager.lock"))?;
        guard.try_lock()?;
        let source = dir.path().join("absent-source");
        let issue = build_cli(&source, dir.path()).unwrap_err();
        assert!(issue.to_string().contains("锁定构建缓存"));
        assert!(!source.exists());
        Ok(())
    }
}
