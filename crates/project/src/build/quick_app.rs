use super::{Artifact, BuildRequest, ProjectKind, project, publish};
use crate::toolchain::ToolchainStatus;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use velalab_toolchain::{aiot, process};
use walkdir::WalkDir;

type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

fn packages(root: &Path) -> Result<Snapshot> {
    // quickapp.config.js can change releasePath. Do not evaluate project JS
    // during discovery, and do not assume the only output directory is dist.
    let mut result = BTreeMap::new();
    for item in WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !entry.file_type().is_dir()
                || (!matches!(
                    name.as_ref(),
                    "node_modules" | ".git" | ".velalab" | "target" | ".local" | ".pnpm"
                ) && !name.starts_with(".temp_"))
        })
    {
        let file = item?;
        if file.file_type().is_file()
            && file
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rpk"))
        {
            let meta = file.metadata()?;
            result.insert(file.into_path(), (meta.modified()?, meta.len()));
        }
    }
    Ok(result)
}

fn select(
    root: &Path,
    before: &Snapshot,
    manifest: &Value,
    version: &str,
    profile: &str,
    expected_jsc: Option<bool>,
) -> Result<PathBuf> {
    let mut valid = Vec::new();
    let mut issues = Vec::new();
    for (path, stamp) in packages(root)? {
        if before.get(&path) == Some(&stamp) {
            continue;
        }
        let checked = (|| -> Result<_> {
            let info = artifacts::rpk(&fs::read(&path)?)?;
            ensure!(
                Some(info.package.as_str()) == manifest["package"].as_str(),
                "包名不符"
            );
            ensure!(
                Some(info.version_code) == manifest["versionCode"].as_i64(),
                "versionCode 不符"
            );
            ensure!(
                info.version_name.as_deref() == manifest["versionName"].as_str(),
                "versionName 不符"
            );
            ensure!(
                info.toolkit.as_deref() == Some(version),
                "产物未标记所选 Toolkit 版本 {version}"
            );
            ensure!(info.certificate_present, "未发现 META-INF/CERT");
            ensure!(
                expected_jsc.is_none_or(|enabled| enabled == info.bytecode),
                "RPK 入口与本次构建的 enableJsc 选项不一致"
            );
            let wrong_mode = if profile == "release" {
                ".debug."
            } else {
                ".release."
            };
            ensure!(
                !path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .starts_with(&format!("{}{wrong_mode}", info.package)),
                "产物与构建 profile 不匹配"
            );
            Ok(())
        })();
        match checked {
            Ok(()) => valid.push(path),
            Err(e) => issues.push(format!("{} {e:#}", path.display())),
        }
    }
    ensure!(
        !valid.is_empty(),
        "未生成匹配本次构建的新 RPK。{}",
        issues.join("；")
    );
    ensure!(
        valid.len() == 1,
        "有多个匹配的 RPK，无法确定唯一产物 {valid:?}"
    );
    Ok(valid.remove(0))
}

fn validate_script(pkg: &Value, name: &str) -> Result<()> {
    // These are trusted local builds, not a sandbox for arbitrary package
    // scripts. Reject commands that explicitly ask for device interaction.
    for key in [format!("pre{name}"), name.to_owned(), format!("post{name}")] {
        if let Some(script) = pkg["scripts"][&key].as_str() {
            let text = script.to_ascii_lowercase();
            let words: Vec<_> = text
                .split(|c: char| c.is_whitespace() || "&|;\"'".contains(c))
                .filter(|w| !w.is_empty())
                .map(|w| w.rsplit(['/', '\\']).next().unwrap_or(w))
                .map(|w| w.strip_suffix(".cmd").unwrap_or(w))
                .collect();
            ensure!(
                !words
                    .iter()
                    .any(|word| matches!(*word, "adb" | "adb.exe" | "--watch"))
                    && !words.windows(2).any(|p| p[0] == "aiot"
                        && matches!(
                            p[1],
                            "start" | "dev" | "install" | "installdbgandmkp" | "debug" | "push"
                        ))
                    && !words
                        .windows(2)
                        .any(|p| matches!(p[0], "npm" | "pnpm" | "yarn")
                            && matches!(p[1], "ci" | "i" | "install" | "add" | "update")),
                "npm 脚本 {key} 包含安装、设备或持续运行操作，请选择独立构建脚本"
            );
        }
    }
    Ok(())
}

fn verify_log(output: &str) -> Result<()> {
    // aiot-toolkit 2.0.5 reports failed packaging on the console but can
    // exit zero. In particular, a failed release must not reuse an old RPK.
    for line in output.lines() {
        let text = line.to_ascii_lowercase();
        if text.contains("read quickapp.config.js error:") {
            bail!(
                "AIoT 未能加载 quickapp.config.js，已拒绝按默认配置生成的产物。{}",
                line.trim().chars().take(512).collect::<String>()
            );
        }
        if text.contains("[toolkit]: error:")
            || text.contains("build error:")
            || (text.contains('❌') && text.contains("[toolkit]:"))
        {
            if text.contains("problem with the certification path") {
                bail!("AIoT 发布签名路径无效，请检查工程 signRoot 下的 release 证书和私钥");
            }
            bail!(
                "AIoT Toolkit 报告构建失败，{}",
                line.trim().chars().take(512).collect::<String>()
            );
        }
    }
    Ok(())
}

/// 2.0.5 prints the merged npm/quickapp.config.js options as JSON. Verify
/// these when available, without separately evaluating the user's JS. In a
/// multi-entry package two manifests can even share a name and version.
fn effective_options(text: &str, entry: &Path, profile: &str) -> Result<Option<bool>> {
    let mut jsc = None;
    for part in text.split("[toolkit]: start build:").skip(1) {
        let Some(Ok(config)) = serde_json::Deserializer::from_str(part.trim_start())
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let options = &config["options"];
        if let (Some(path), Some(src)) = (
            config["projectPath"].as_str(),
            options["sourceRoot"].as_str(),
        ) {
            let actual = Path::new(path).join(src).join("manifest.json");
            ensure!(
                project::absolute(&actual)? == entry,
                "AIoT 实际编译的入口为 {}，与所选工程不符，请检查 npm 脚本和 sourceRoot",
                actual.display()
            );
        }
        if let Some(mode) = options["mode"].as_str() {
            let expected = if profile == "release" {
                "production"
            } else {
                "development"
            };
            ensure!(
                mode == expected,
                "AIoT 实际模式 {mode} 不符合 {profile} 构建要求"
            );
        }
        if let Some(enabled) = options["enableJsc"].as_bool() {
            ensure!(
                jsc.is_none_or(|old| old == enabled),
                "同一构建包含不同的 enableJsc 设置"
            );
            jsc = Some(enabled);
        }
    }
    Ok(jsc)
}

pub(super) async fn build(
    request: &BuildRequest,
    out: &Path,
    status: &ToolchainStatus,
) -> Result<Artifact> {
    let project = &request.toolchain.project;
    let root = &project.root;
    let manifest = project::json(&project.entry)?;
    if let Some(target) = &request.target {
        ensure!(
            manifest["deviceTypeList"]
                .as_array()
                .is_some_and(|types| types.iter().any(|t| t == target)),
            "目标 {target:?} 不在工程 deviceTypeList 中"
        );
    }
    let executable = status.path.as_deref().context("缺少 AIoT Toolkit 入口")?;
    let version = status
        .version
        .as_deref()
        .context("无法确认 AIoT Toolkit 版本")?;
    let action = if request.profile == "release" {
        "release"
    } else {
        "build"
    };
    let pkg = aiot::package(root)?;
    let mut cmd = if pkg["scripts"][action].is_string() {
        validate_script(&pkg, action)?;
        let npm = process::find("npm").context("项目脚本需要 npm")?;
        let mut cmd = process::command(&npm, root);
        cmd.args(["run", action]);
        let bin = aiot::toolkit_bin_dir(executable)?;
        let path = env::var_os("PATH").unwrap_or_default();
        cmd.env(
            "PATH",
            env::join_paths(std::iter::once(bin).chain(env::split_paths(&path)))?,
        );
        cmd
    } else {
        // No corresponding project script. Invoke the selected JS file
        // directly, never npx (which could install a missing dependency).
        let node = process::find("node").context("缺少 Node.js")?;
        let mut cmd = process::command(&node, root);
        cmd.arg(executable).arg(action);
        cmd
    };
    cmd.env("npm_config_offline", "true")
        .env("npm_config_yes", "false");
    let before = packages(root)?;
    let (result, [stdout_jsc, stderr_jsc]) = process::run_inspected(
        cmd,
        "AIoT Toolkit 构建",
        900,
        |text, jsc: &mut Option<bool>| {
            verify_log(text)?;
            if let Some(enabled) = effective_options(text, &project.entry, &request.profile)? {
                ensure!(
                    jsc.is_none_or(|old| old == enabled),
                    "同一构建包含不同的 enableJsc 设置"
                );
                *jsc = Some(enabled);
            }
            Ok(())
        },
    )
    .await?;
    ensure!(
        stdout_jsc.is_none() || stderr_jsc.is_none() || stdout_jsc == stderr_jsc,
        "工具报告的 enableJsc 设置互相冲突"
    );
    let jsc = stdout_jsc.or(stderr_jsc);
    let file = select(root, &before, &manifest, version, &request.profile, jsc)
        .with_context(|| format!("AIoT 未产生可交付文件\n{}", result.diagnostic()))?;
    Ok(Artifact {
        path: publish(&file, out)?,
        kind: ProjectKind::QuickApp,
        target: request.target.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_or_unreadable_output_cannot_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.rpk");
        fs::write(&path, b"not a zip").unwrap();
        let snap = packages(dir.path()).unwrap();
        assert!(select(dir.path(), &snap, &Value::Null, "2.0.5", "debug", None).is_err());
        assert!(
            select(
                dir.path(),
                &Default::default(),
                &Value::Null,
                "2.0.5",
                "debug",
                None
            )
            .is_err()
        );
    }
    #[test]
    fn install_commands_in_postbuild_are_not_build_steps() {
        let pkg = serde_json::json!({"scripts":{"build":"aiot build", "postbuild":"adb push a b"}});
        assert!(validate_script(&pkg, "build").is_err());
        for value in [
            "npm ci && aiot build",
            "npx aiot start",
            "bin/adb.exe push a b",
            "./node_modules/.bin/aiot.cmd install",
        ] {
            let pkg = serde_json::json!({"scripts":{"build":value}});
            assert!(validate_script(&pkg, "build").is_err(), "{value}");
        }
    }
    #[test]
    fn failed_signing_is_an_error_even_on_status_zero() {
        verify_log("[toolkit]: start build").unwrap();
        let signing = "[toolkit]: ERROR:  build error , Error: there is a problem with the certification path";
        assert!(
            verify_log(signing)
                .unwrap_err()
                .to_string()
                .contains("签名")
        );
        assert!(verify_log("Build Error: invalid CSS").is_err());
        let log = "[toolkit]: read quickapp.config.js error: Error: invalid config";
        assert!(
            verify_log(log)
                .unwrap_err()
                .to_string()
                .contains("quickapp.config.js")
        );
    }

    #[test]
    fn check_the_selected_source_even_with_identical_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = project::absolute(dir.path()).unwrap();
        for src in ["src", "example"] {
            fs::create_dir(root.join(src)).unwrap();
            fs::write(root.join(src).join("manifest.json"), "{}").unwrap();
        }
        let config = serde_json::json!({"projectPath":root,
            "options":{"sourceRoot":"src","mode":"development","enableJsc":true}});
        let out = format!("[toolkit]: start build:  {config}\nother output");
        let source = root.join("src/manifest.json");
        assert_eq!(
            effective_options(&out, &source, "debug").unwrap(),
            Some(true)
        );
        assert!(effective_options(&out, &source, "release").is_err());
        assert!(effective_options(&out, &root.join("example/manifest.json"), "debug").is_err());
    }
}
