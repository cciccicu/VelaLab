//! The only Canopus path allowed to provision tools. Per-user, pinned,
//! no symlink privileges, no changes to PATH or rustup's default toolchain.
use super::{Details, LLVM, Snapshot, TRIPLE, executable, managed, process, tool_dir};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

async fn fetch(root: &Path, name: &str, url: &str, sha: &str) -> Result<PathBuf> {
    let file = root.join(name);
    if let Some(cache) = env::var_os("VELALAB_CANOPUS_ARCHIVES") {
        let source = PathBuf::from(cache).join(name);
        let dest = file.clone();
        tokio::task::spawn_blocking(move || {
            fs::copy(&source, dest)
                .with_context(|| format!("读取离线归档 {}，未改用网络", source.display()))
        })
        .await??;
    } else {
        let curl = process::find(executable("curl"))
            .context("显式安装需要 curl 或 VELALAB_CANOPUS_ARCHIVES 离线归档")?;
        let mut cmd = process::command(&curl, root);
        cmd.args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--connect-timeout",
            "30",
            "--max-time",
            "1800",
            "--output",
        ])
        // The child already runs in the staging directory. Some Windows
        // curl builds fail to open a Unicode absolute --output path (23).
        // All pinned archive names are plain ASCII basenames.
        .arg(name)
        .arg(url);
        process::run(cmd, &format!("下载 {name}"), 1810).await?;
    }
    let path = file.clone();
    let actual = tokio::task::spawn_blocking(move || -> Result<String> {
        let mut digest = Sha256::new();
        io::copy(&mut fs::File::open(path)?, &mut digest)?;
        Ok(format!("{:x}", digest.finalize()))
    })
    .await??;
    ensure!(
        actual == sha,
        "{name} SHA-256 不符，期望 {sha}，实际 {actual}，未解包"
    );
    Ok(file)
}

pub(super) fn write_error(path: &Path, error: io::Error) -> anyhow::Error {
    let denied = matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    );
    let error = velalab_toolchain::paths::write_error(path, error);
    if denied {
        return error.context(
            "请允许写入 Canopus 工具链目录，或将 VELALAB_HOME 设为可写的绝对路径。更换数据目录也会切换设备列表",
        );
    }
    error
}

fn stage(dest: &Path) -> Result<tempfile::TempDir> {
    ensure!(
        !dest.try_exists()?,
        "{} 已存在，请检查已有安装，未覆盖",
        dest.display()
    );
    let parent = dest.parent().context("缺少安装父目录")?;
    fs::create_dir_all(parent).map_err(|e| write_error(parent, e))?;
    tempfile::Builder::new()
        .prefix(".stage-")
        .tempdir_in(parent)
        .map_err(|e| write_error(parent, e))
}

pub(super) async fn sdk(version: Option<&str>, snap: &'static Snapshot) -> Result<()> {
    let dest = managed(version)?;
    let temp = stage(&dest)?;
    let _version = velalab_toolchain::paths::version_writer(&dest)?;
    let name = format!("Canopus-{}", snap.commit);
    let archive = fetch(
        temp.path(),
        &format!("{name}.tar.gz"),
        &format!(
            "https://codeload.github.com/AstralSightStudios/Canopus/tar.gz/{}",
            snap.commit
        ),
        snap.sha256,
    )
    .await?;
    let dir = temp.path().join(&name);
    let root = temp.path().to_owned();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?));
        for entry in tar.entries()? {
            let mut entry = entry?;
            let ty = entry.header().entry_type();
            if ty.is_dir() || ty.is_pax_global_extensions() {
                continue;
            }
            let path = entry.path()?;
            let rel = path
                .strip_prefix(&name)
                .with_context(|| format!("SDK 归档前缀错误 {}", path.display()))?;
            // Only build inputs and licences. Do not install Supervisor,
            // installers, tests or firmware research data with the SDK.
            if ![
                "sdk",
                "templates",
                "runtime",
                "targets",
                "Cargo.toml",
                "Cargo.lock",
                "LICENSE",
            ]
            .iter()
            .any(|p| rel.starts_with(p))
                || rel.components().any(|c| c.as_os_str() == "evidence")
            {
                continue;
            }
            ensure!(
                entry.header().entry_type().is_file() && entry.unpack_in(&root)?,
                "SDK 归档路径无效"
            );
        }
        crate::source::index(&root.join(name)).context("索引 SDK Rust 依赖")
    })
    .await??;
    fs::write(dir.join(".canopus-commit"), format!("{}\n", snap.commit))?;
    super::validate_sdk(version, &dir, Some(snap.commit))?;
    ensure!(dir.join("targets").is_dir(), "下载的 SDK 缺少 targets");
    fs::rename(&dir, &dest).with_context(|| {
        format!("保存 SDK {} -> {}", dir.display(), dest.display())
    })
}

#[cfg(windows)]
async fn unpack_llvm(archive: &Path, dir: &Path, prefix: &str) -> Result<()> {
    let archive = archive.to_owned();
    let dest = dir.to_owned();
    let prefix = prefix.to_owned();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
        for i in 0..zip.len() {
            let mut item = zip.by_index(i)?;
            if item.is_dir() {
                continue;
            }
            let rel = item
                .enclosed_name()
                .context("工具链归档路径无效")?
                .strip_prefix(&prefix)?;
            if ![
                "bin/clang.exe",
                "bin/ld.lld.exe",
                "bin/llvm-ar.exe",
                "bin/LTO.dll",
                "lib/clang/23/include",
                "lib/clang-runtimes/arm-none-eabi/include",
                "lib/clang-runtimes/multilib.yaml",
                "LICENSE.txt",
                "THIRD-PARTY-LICENSES.txt",
                "third-party-licenses",
                "VERSION.txt",
            ]
            .iter()
            .any(|p| rel.starts_with(p))
            {
                continue;
            }
            let out = dest.join(rel);
            fs::create_dir_all(out.parent().context("工具链缺少父目录")?)?;
            let n = io::copy(&mut item, &mut fs::File::create_new(out)?)?;
            ensure!(n == item.size(), "工具链文件被截断");
        }
        Ok(())
    })
    .await?
}

#[cfg(not(windows))]
async fn unpack_llvm(archive: &Path, dir: &Path, prefix: &str) -> Result<()> {
    let tar = process::find("tar").context("Linux 安装 ATfE 需要 tar 与 xz")?;
    let mut cmd = process::command(&tar, dir);
    cmd.arg("-xJf").arg(archive).arg("--strip-components=1");
    for member in [
        "bin/clang",
        "bin/clang-23",
        "bin/ld.lld",
        "bin/lld",
        "bin/llvm-ar",
        "lib/clang/23/include",
        "lib/clang-runtimes/arm-none-eabi/include",
        "lib/clang-runtimes/multilib.yaml",
        "LICENSE.txt",
        "THIRD-PARTY-LICENSES.txt",
        "third-party-licenses",
        "VERSION.txt",
    ] {
        cmd.arg(format!("{prefix}/{member}"));
    }
    process::run(cmd, "解包 Arm Toolchain for Embedded", 600).await?;
    Ok(())
}

async fn llvm() -> Result<()> {
    let (platform, suffix, hash) = if cfg!(all(windows, target_arch = "x86_64")) {
        (
            "Windows",
            "zip",
            "f1aec4fd8ae5c74186c00f620a8c1eea9d03d4d51db2eba5bcd4e707b4c19fe7",
        )
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        (
            "Linux",
            "tar.xz",
            "a7be511613af15151c93961ad39c8cf9ae6889a453c8b547f42f4051a416dc8e",
        )
    } else {
        anyhow::bail!("此宿主请自行提供支持 ARM 的 clang、ld.lld 和 llvm-ar")
    };
    let dest = tool_dir("llvm", LLVM)?;
    let temp = stage(&dest)?;
    let prefix = format!("ATfE-{LLVM}-{platform}-x86_64");
    let name = format!("{prefix}.{suffix}");
    let url = format!(
        "https://github.com/arm/arm-toolchain/releases/download/release-{LLVM}-ATfE/{name}"
    );
    let archive = fetch(temp.path(), &name, &url, hash).await?;
    let dir = temp.path().join("tools");
    fs::create_dir(&dir)?;
    unpack_llvm(&archive, &dir, &prefix).await?;
    // Executing a binary in the staging directory can prevent Windows from
    // renaming it. Publish the verified archive first, then probe in place.
    fs::rename(&dir, &dest).with_context(|| {
        format!("保存工具链 {} -> {}", dir.display(), dest.display())
    })?;
    for tool in ["clang", "ld.lld", "llvm-ar"] {
        let file = dest.join("bin").join(executable(tool));
        let version = process::probe(&file, &dest, &["--version"]).await?;
        ensure!(version.contains(LLVM), "下载的 {tool} 不是 {LLVM}");
    }
    Ok(())
}

pub(super) async fn host(cwd: &Path, rust: bool) -> Result<()> {
    let mut details = Details::default();
    let mut missing = Vec::new();
    super::host(cwd, rust, &mut details, &mut missing).await;
    let absent = |key: &str| !details.tools.contains_key(key);
    let mut install_llvm = false;
    for key in ["CC", "LD", "AR"] {
        if (rust || key != "AR") && absent(key) {
            ensure!(
                env::var_os(key).is_none(),
                "请修正显式指定的 {key}，不会替换外部工具。{}",
                missing.join("；")
            );
            install_llvm = true;
        }
    }
    if install_llvm {
        llvm().await?;
    }
    // PATH may contain a partial Rust installation (a lone Cargo or a
    // compiler without thumb std). Keep the existing toolchain intact,
    // including in offline mode. Never mix or supersede explicit overrides.
    #[cfg(all(windows, target_arch = "x86_64"))]
    if rust
        && (absent("CARGO") || absent("RUSTC") || details.rust_target.is_none())
        && env::var_os("CARGO").is_none()
        && env::var_os("RUSTC").is_none()
    {
        return windows_rust().await;
    }
    if rust && details.rust_target.is_none() && !absent("RUSTC") {
        ensure!(
            env::var_os("RUSTC").is_none() && !tool_dir("rust", super::RUST)?.exists(),
            "请为指定的 RUSTC 准备 {TRIPLE}，不会修改其他 rustup 工具链"
        );
        ensure!(
            env::var_os("VELALAB_CANOPUS_ARCHIVES").is_none(),
            "离线模式不会联网运行 rustup，请先为现有 Rust 安装 {TRIPLE} 目标库"
        );
        let rustup = process::find(executable("rustup"))
            .context("缺少 rustup，请自行准备 Rust 嵌入式目标库")?;
        let mut cmd = process::command(&rustup, cwd);
        cmd.args(["target", "add", TRIPLE]);
        process::run(cmd, &format!("安装当前 Rust 工具链的 {TRIPLE} 目标库"), 600).await?;
    }
    Ok(())
}

// Official dist manifest 2026-07-16, SHA-256 of .tar.gz (not .xz).
#[cfg(all(windows, target_arch = "x86_64"))]
async fn windows_rust() -> Result<()> {
    use super::RUST;
    const HOST: &str = "x86_64-pc-windows-gnu";
    let dest = tool_dir("rust", RUST)?;
    let temp = stage(&dest)?;
    let root = temp.path().join("toolchain");
    fs::create_dir(&root)?;
    for (pkg, platform, sha) in [
        (
            "rustc",
            HOST,
            "3e8e2ad10430ef7886cf7ba4049a69299acc353bea1336c69ede6efdc80ff147",
        ),
        (
            "cargo",
            HOST,
            "432c7327b8da4f827fc163a3857dd341cfd76ac0b2e51b90f06aa33da4b6e06e",
        ),
        (
            "rust-std",
            HOST,
            "0e240192a91dace872d72fd2a5ad21b4be5d278b0d0281d58013e11f908fb5b6",
        ),
        (
            "rust-mingw",
            HOST,
            "9fd5e76c2d1bd4896c690b1501112b91b2117dd444ea7dc58d6674fdf452c557",
        ),
        (
            "rust-std",
            TRIPLE,
            "da36ba7caab766cb400b3b2a33b7d473fd14b0ad4dde3eb1e535e244cc2070f1",
        ),
    ] {
        let base = format!("{pkg}-{RUST}-{platform}");
        let name = format!("{base}.tar.gz");
        let url = format!("https://static.rust-lang.org/dist/2026-07-16/{name}");
        let file = fetch(temp.path(), &name, &url, sha).await?;
        let prefix = if pkg == "rust-std" {
            format!("rust-std-{platform}")
        } else {
            pkg.to_owned()
        };
        let dest = root.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(file)?));
            for entry in tar.entries()? {
                let mut entry = entry?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let path = entry.path()?;
                let rel = path.strip_prefix(&base)?;
                ensure!(
                    rel.components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                    "Rust 组件归档路径无效"
                );
                let out = if let Ok(p) = rel.strip_prefix(&prefix) {
                    if !p.starts_with("bin") && !p.starts_with("lib") {
                        continue;
                    }
                    dest.join(p)
                } else if matches!(
                    rel.to_str(),
                    Some("COPYRIGHT" | "LICENSE-APACHE" | "LICENSE-MIT" | "LICENSE-THIRD-PARTY")
                ) {
                    dest.join("licenses").join(&prefix).join(rel)
                } else {
                    continue;
                };
                fs::create_dir_all(out.parent().context("Rust 组件缺少父目录")?)?;
                let written = io::copy(
                    &mut entry,
                    &mut fs::File::create_new(&out)
                        .with_context(|| format!("安装 Rust 组件 {}", out.display()))?,
                )?;
                ensure!(written == entry.size(), "Rust 组件被截断");
            }
            Ok(())
        })
        .await??;
    }
    fs::rename(&root, &dest).with_context(|| {
        format!("保存 Rust {} -> {}", root.display(), dest.display())
    })?;
    for tool in ["cargo", "rustc"] {
        let path = dest.join("bin").join(executable(tool));
        let version = process::probe(&path, &dest, &["--version"]).await?;
        ensure!(
            version.split_whitespace().nth(1) == Some(RUST),
            "下载的 {tool} 不是 {RUST}"
        );
        if tool == "rustc" {
            ensure!(
                super::rust_target(&path, &dest).await?,
                "下载的 Rust 缺少 {TRIPLE} 核心库"
            );
        }
    }
    Ok(())
}
