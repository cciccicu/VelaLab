use super::{Artifact, BuildRequest, ProjectKind, project, publish};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};
use velalab_toolchain as toolchain;
use velalab_watchface::CompileRequest;

pub(super) async fn build(
    request: &BuildRequest,
    out: &Path,
    compiler: Option<&Path>,
) -> Result<Artifact> {
    let source = &request.toolchain.project.entry;
    let id = request
        .watchface_id
        .as_deref()
        .context("表盘必须显式指定十进制 watchface_id")?;
    ensure!(
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
        "表盘 ID 必须是十进制字符串"
    );
    let target = request
        .target
        .as_deref()
        .map(velalab_watchface::resolve_target)
        .transpose()?;
    let name = Path::new(source.file_name().context("表盘入口路径无效")?).with_extension("face");
    let output = out.join(&name);
    let path = if request.toolchain.provider == "rust" {
        // The compiler validates the actual destination and publishes atomically.
        let input = CompileRequest {
            project: source.clone(),
            output,
            watchface_id: id.to_owned(),
        };
        tokio::task::spawn_blocking(move || match target {
            Some(t) => velalab_watchface::compile_for_target(&input, t),
            None => velalab_watchface::compile(&input),
        })
        .await
        .context("Rust 表盘编译任务异常")??
        .path
    } else {
        ensure!(
            source
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("fprj")),
            "EasyFace 只接受 .fprj，表盘 manifest.xml 和 wfDef.json 请使用 rust"
        );
        let device_type = project::device_type(source)?;
        velalab_watchface::profile(device_type)?;
        if let Some(t) = target {
            velalab_watchface::validate_target(device_type, t)?;
        }
        velalab_watchface::check_destination(source, &output)?;
        let staging = tempfile::tempdir()?;
        let file = project::absolute(staging.path())?.join(name);
        easyface(
            source,
            compiler.context("需要显式指定 Compiler.exe")?,
            &file,
            id,
        )
        .await?;
        publish(&file, out)?
    };
    Ok(Artifact {
        path,
        kind: ProjectKind::Watchface,
        target: target.map(|t| t.id.to_owned()),
    })
}

// EasyFace may ignore its ID argument. For this header layout the release
// marker is byte 5 and the decimal ID occupies the 10-byte slot at 0x28.
fn patch_id(data: &mut [u8], id: &str) -> Result<()> {
    ensure!(
        data.len() >= 58 && data.starts_with(&[0x5a, 0xa5, 0x34, 0x12]),
        "EasyFace 输出头无效"
    );
    ensure!(
        (1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()),
        "此 EasyFace 格式的 ID 需为 1 至 10 位十进制数字"
    );
    ensure!(
        data[40..50].iter().all(|b| b.is_ascii_digit() || *b == 0) && data[50] == 0,
        "不支持此 EasyFace 文件的 ID 布局"
    );
    data[5] = 10;
    data[40..50].fill(0);
    data[40..40 + id.len()].copy_from_slice(id.as_bytes());
    ensure!(
        artifacts::watchface(data)?.id == id,
        "EasyFace 输出 ID 未能正确读回"
    );
    Ok(())
}

fn copy_project(source: &Path, dest: &Path) -> Result<()> {
    let root = source.parent().context("表盘工程目录无效")?;
    ensure!(!dest.starts_with(root), "请将临时目录设在表盘工程之外");
    fs::create_dir_all(dest.join("output"))?;
    for item in walkdir::WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|item| {
            !(item.file_name().eq_ignore_ascii_case("adb.exe")
                || item.file_type().is_dir() && project::excluded_dir(item.path()))
        })
    {
        let item = item?;
        let path = item.path();
        ensure!(
            !item.file_type().is_symlink(),
            "不能隔离表盘工程中的符号链接 {}",
            path.display()
        );
        let to = dest.join(path.strip_prefix(root)?);
        if item.file_type().is_dir() {
            fs::create_dir_all(to)?;
        } else if item.file_type().is_file() {
            // Keep the selected project and its always-on page. Compiler.exe
            // also scans siblings, so omit other projects and prior outputs.
            if path != source
                && path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("face")
                        || e.eq_ignore_ascii_case("fprj") && project::aod_owner(path) != Some(root)
                })
            {
                continue;
            }
            fs::copy(path, to)?;
        }
    }
    Ok(())
}

async fn easyface(source: &Path, compiler: &Path, file: &Path, id: &str) -> Result<()> {
    ensure!(cfg!(windows), "EasyFace 只能在原生 Windows 上执行");
    ensure!(id.len() <= 10, "EasyFace ID 超过 10 位");
    let output = file.parent().context("缺少表盘输出目录")?;
    let dir = output.join("project");
    copy_project(source, &dir)?;
    let fprj = dir.join(source.file_name().context("缺少表盘工程文件名")?);
    toolchain::guard_easyface(compiler)?;
    let mut cmd = toolchain::process::command(compiler, &dir);
    // Resolve DLLs beside Compiler.exe and via Windows' system directories.
    // Do not expose a host's Android SDK platform-tools through PATH.
    cmd.env_remove("PATH")
        .arg("-b")
        .arg(fprj)
        .arg(output)
        .arg(file.file_name().context("缺少表盘产物文件名")?)
        .arg(id);
    toolchain::process::run(cmd, "EasyFace 编译", 300).await?;
    ensure!(
        file.symlink_metadata().is_ok_and(|m| m.is_file()),
        "EasyFace 未生成指定产物"
    );
    let mut data = fs::read(file)?;
    patch_id(&mut data, id)?;
    fs::write(file, data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_id_is_text_and_bad_headers_are_rejected() {
        let mut bytes = [0_u8; 100];
        assert!(patch_id(&mut bytes, "1").is_err());
        bytes[..4].copy_from_slice(&[0x5a, 0xa5, 0x34, 0x12]);
        bytes[40..49].copy_from_slice(b"167210065");
        patch_id(&mut bytes, "000276").unwrap();
        assert_eq!(&bytes[40..50], b"000276\0\0\0\0");
        assert_eq!(bytes[5], 10);
        assert!(patch_id(&mut bytes, "12345678901").is_err());
        assert!(patch_id(&mut bytes, "123x").is_err());
    }

    /// Optional black-box comparison. Supply a raw Compiler.exe output and a
    /// released file made from the same project, without bundling either one.
    #[test]
    #[ignore = "requires an external raw/released EasyFace pair"]
    fn compare_released_pair() -> Result<()> {
        let mut raw = fs::read(std::env::var_os("VELALAB_TEST_RAW_FACE").context("缺少原始表盘")?)?;
        let expected =
            fs::read(std::env::var_os("VELALAB_TEST_RELEASED_FACE").context("缺少成品表盘")?)?;
        let id = artifacts::watchface(&expected)?.id;
        ensure!(artifacts::watchface(&raw)?.id != id, "两个样本的 ID 已相同");
        patch_id(&mut raw, &id)?;
        ensure!(raw == expected, "修改 ID 后仍与参考表盘有字节差异");
        Ok(())
    }

    #[test]
    fn only_the_selected_face_and_its_sources_reach_the_compiler() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("工程");
        let dest = tmp.path().join("staged");
        fs::create_dir_all(root.join("output")).unwrap();
        for name in [
            "one.fprj",
            "two.FPRJ",
            "image.png",
            "ADb.Exe",
            "one.face",
            "output/one.face",
        ] {
            fs::write(root.join(name), b"source").unwrap();
        }
        let source = root.join("one.fprj");
        assert!(toolchain::guard_easyface(&root.join("Compiler.exe")).is_err());
        assert!(copy_project(&source, &root.join("inside")).is_err());
        copy_project(&source, &dest).unwrap();
        for name in ["one.fprj", "image.png", "output"] {
            assert!(dest.join(name).exists());
        }
        for name in ["two.FPRJ", "ADb.Exe", "one.face", "output/one.face"] {
            assert!(!dest.join(name).exists());
        }
    }
}
