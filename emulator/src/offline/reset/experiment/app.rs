//! Check the stock package catalogue and exported app files independently
//! of the general /data marker. Do not reinstall after switching firmware.
use super::*;
use crate::{
    guest::Program,
    install::{InstallDetails, InstallStatus, ResourceKind},
};
use std::io::Write;
use zip::{ZipArchive, ZipWriter, write::FileOptions};

const PACKAGE: &str = "org.velalab.pulsepad";
const BODY: &[u8] = b"test\0payload\n\xff";
const NAME: &str = "org.velalab.pulsepad/files/升级验证.bin";

async fn check_export(session: &Session, file: &Path) -> Result<()> {
    let summary = session.export_app_data(PACKAGE, file).await?;
    let mut zip = ZipArchive::new(File::open(file)?)?;
    let mut bytes = Vec::new();
    zip.by_name(NAME)?.read_to_end(&mut bytes)?;
    ensure!(bytes == BODY, "升级前后的应用数据不一致");
    eprintln!("PulsePad export: {summary:?}");
    Ok(())
}

#[tokio::test]
#[ignore = "needs q66 4.100.179 + 4.100.211, QEMU, Guest Tools and a built PulsePad debug RPK"]
async fn same_board_q66_pulsepad_retention_experiment() -> Result<()> {
    let rpk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/quickapp/pulsepad/dist/org.velalab.pulsepad.debug.1.0.rpk");
    ensure!(rpk.is_file(), "先构建仓库中的 PulsePad 调试包");
    let bytes = artifacts::read_file(&rpk)?;
    let artifact = artifacts::inspect_bytes(rpk.clone(), &bytes, None)?;
    let expected = Program::read(&artifact.contents, &bytes)?;
    ensure!(expected.id == PACKAGE && expected.count() > 0);
    let lab = live::Lab::create("q66", "4.100.179").await?;
    let root = lab.root.path();
    let input = root.join("data.zip");
    let mut zip = ZipWriter::new(File::create(&input)?);
    zip.add_directory(format!("{PACKAGE}/files"), FileOptions::default())?;
    zip.start_file(NAME, FileOptions::default())?;
    zip.write_all(BODY)?;
    zip.finish()?;
    drop(zip);

    let (version, program) = live::with_session(&lab.device, true, async |s| {
        live::companion(&s).await?;
        let installed = s
            .install_resource(ResourceKind::QuickApp, &rpk, false)
            .await?;
        let InstallDetails::QuickApp {
            observed: Some(app),
            ..
        } = installed.details
        else {
            anyhow::bail!("未读取到旧版本上的快应用登记");
        };
        ensure!(installed.status == InstallStatus::Confirmed && app.package == PACKAGE);
        ensure!(expected.difference(&s).await?.is_none());
        eprintln!("before: app={app:?}, matched files={}", expected.count());
        let summary = s.import_app_data(PACKAGE, &input).await?;
        ensure!(summary.files == 1 && summary.bytes == BODY.len() as u64);
        check_export(&s, &root.join("before.zip")).await?;
        Ok((app.version, s.app_data(PACKAGE).await?.program))
    })
    .await?;
    switch(lab.device.offline()?, "q66", "4.100.179", "4.100.211")?;
    let updated = lab.device.host.device(&lab.device.name)?;
    live::with_session(&updated, true, async |s| {
        ensure!(s.guest_info(83).await?.target == "q66@4.100.211");
        live::companion(&s).await?;
        ensure!(
            s.registered_apps()
                .await?
                .iter()
                .any(|a| a.package == PACKAGE && a.version == version)
        );
        ensure!(s.app_data(PACKAGE).await?.program == program);
        if let Some(path) = expected.difference(&s).await? {
            anyhow::bail!("升级后程序文件与原包不符 {path}");
        }
        eprintln!("after: matched files={}", expected.count());
        check_export(&s, &root.join("after.zip")).await?;
        let pid = s.restart_app(PACKAGE, None).await?;
        ensure!(
            s.quickapps(Some(PACKAGE))
                .await?
                .apps
                .iter()
                .any(|a| a.package == PACKAGE && a.pid == Some(pid))
        );
        eprintln!("after: verified {PACKAGE}, version {version}, pid {pid}");
        ensure!(s.stop_app(PACKAGE).await? == crate::StopOutcome::Stopped);
        Ok(())
    })
    .await?;
    lab.finish()
}
