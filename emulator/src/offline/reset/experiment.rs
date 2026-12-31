//! Same-board test fixtures only. Rebuild code and peripheral images
//! from the target OTA and validate each tested layout separately.
mod app;
mod band;
mod watch;

use super::{owned_files, replace_set};
use crate::{
    Model, Session,
    offline::{Offline, check_companion, live, regular},
    provision,
    settings::{Commit, ScreenTimeout, Setting, SettingKey},
    write_json,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
};

const TIMEOUT: Setting = Setting::ScreenTimeout(ScreenTimeout::Milliseconds(10_000));
async fn check_saved_setting(session: &Session) -> Result<()> {
    let reading = session.settings().read(SettingKey::ScreenTimeout).await?;
    eprintln!("after switch: {reading:?}");
    ensure!(reading.matches(TIMEOUT), "无法确认已保存的息屏时长");
    Ok(())
}

fn transfer(old: &Path, new: &Path, name: &str, range: Range<u64>) -> Result<()> {
    let mut source = regular(&old.join(name))?;
    let mut target = File::options().write(true).open(new.join(name))?;
    ensure!(
        source.metadata()?.len() == target.metadata()?.len()
            && range.start < range.end
            && range.end <= target.metadata()?.len(),
        "测试机型的镜像容量发生变化"
    );
    source.seek(SeekFrom::Start(range.start))?;
    target.seek(SeekFrom::Start(range.start))?;
    let len = range.end - range.start;
    ensure!(std::io::copy(&mut source.take(len), &mut target)? == len);
    target.sync_all()?;
    Ok(())
}

fn switch(gate: Offline, board: &str, from: &str, to: &str) -> Result<()> {
    let copy: fn(&Offline, &mut Offline) -> Result<()> = match (board, from, to) {
        ("q66" | "q66nfc", "4.100.179", "4.100.211")
        | ("q66" | "q66nfc", "4.100.211", "4.100.230") => band::copy_partitions,
        ("o62", "3.101.47", "3.201.79") => watch::copy_partitions,
        _ => anyhow::bail!("本试验未列出该机型与版本组合"),
    };
    let old = &gate.device;
    ensure!(old.model.board == board && old.firmware.version == from);
    let target = Model::select(board, Some(to))?;
    let name = target.firmware.filename();
    let ota = velalab_paths::firmware_cache()?.join(name);
    ensure!(ota.is_file(), "请预先缓存 {board}@{to} 全量 OTA");
    let stage = tempfile::Builder::new()
        .prefix(".switch-test-")
        .tempdir_in(&old.path)?;
    let new = stage.path().join("new");
    fs::create_dir(&new)?;
    let mut config = {
        let _source = crate::firmware::cache::hold(&ota, false)?;
        provision::from_ota(&new, &ota, target, &mut |_| {})?
    };
    check_companion(&old.path)?;
    for name in ["companion/companion.json", "companion/link-keys"] {
        let mut source = regular(&old.path.join(name))?;
        let mut destination = File::create(new.join(name))?;
        std::io::copy(&mut source, &mut destination)?;
        destination.sync_all()?;
    }
    config.instance_id = old.config.instance_id;
    config.identity.mac.clone_from(&old.identity().mac);
    config
        .identity
        .display_name
        .clone_from(&old.identity().display_name);
    let staged = crate::Device {
        firmware: target.firmware,
        model: target.model,
        path: new.clone(),
        config,
        ..old.clone()
    };
    // Require an already-paired guest. Do not authorize a fresh confirmation.
    let mut guest = old.read_guest_settings()?.context("需要 Guest Tools")?;
    guest.setup = None;
    guest.validate(board, to)?;
    staged.stage_guest(Some(guest))?;
    write_json(&new.join("device.json"), &staged.config)?;
    // Run layout checks on the staged device before publication. The
    // temporary device and its offline guard are dropped before replacement.
    let mut host = old.host.clone();
    host.instances = stage.path().to_owned();
    copy(&gate, &mut host.device("new")?.offline()?)?;
    if let Some(e) = replace_set(&old.path, stage, owned_files(old.model))? {
        return Err(e);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "needs cached q66 4.100.179 + 4.100.211 OTAs, worker, QEMU and Guest Tools"]
async fn same_board_q66_data_retention_experiment() -> Result<()> {
    retention("q66", "4.100.179", "4.100.211", ScreenTimeout::Automatic).await
}

#[tokio::test]
#[ignore = "needs cached q66nfc 4.100.179 + 4.100.211 OTAs, worker, QEMU and Guest Tools"]
async fn same_board_q66nfc_data_retention_experiment() -> Result<()> {
    retention("q66nfc", "4.100.179", "4.100.211", ScreenTimeout::Automatic).await
}

#[tokio::test]
#[ignore = "needs cached q66 4.100.211 + 4.100.230 OTAs, worker, QEMU and Guest Tools"]
async fn same_board_q66_211_to_230() -> Result<()> {
    retention("q66", "4.100.211", "4.100.230", ScreenTimeout::Automatic).await
}

#[tokio::test]
#[ignore = "needs cached q66nfc 4.100.211 + 4.100.230 OTAs, worker, QEMU and Guest Tools"]
async fn same_board_q66nfc_211_to_230() -> Result<()> {
    retention("q66nfc", "4.100.211", "4.100.230", ScreenTimeout::Automatic).await
}

const MARKER: &str = "/retained.bin";
async fn retention(board: &str, from: &str, to: &str, baseline: ScreenTimeout) -> Result<()> {
    let file = format!("/data{MARKER}");
    let lab = live::Lab::create(board, from).await?;
    let old = &lab.device;
    // Published property reads require a debug session in both versions.
    live::with_session(old, true, async |session| {
        // Verify the stock companion and the source pairing before making
        // a persistent change, separately from the property publication.
        live::companion(&session).await?;
        let guest = session.guest_info(7).await?;
        ensure!(guest.target == format!("{board}@{from}"));
        let original = session.settings().read(SettingKey::ScreenTimeout).await?;
        ensure!(
            original.live == Ok(Some(Setting::ScreenTimeout(baseline))),
            "意外的初始设置 {original:?}"
        );
        let outcome = session.settings().write_and_save(TIMEOUT).await;
        eprintln!(
            "source before={guest:?} after={:?}",
            session.guest_info(8).await
        );
        let (published, commit) = match outcome {
            Ok(receipt) => receipt,
            Err(error) => {
                if let Some(report) = error.downcast_ref::<crate::settings::PublicationError>() {
                    eprintln!("before switch: {original:?} -> {:?}", report.last);
                }
                return Err(error);
            }
        };
        eprintln!("before switch: {original:?} -> {published:?}, {commit:?}");
        ensure!(published.matches(TIMEOUT) && commit == Some(Commit::Confirmed));
        live::put(&session, &file, b"before update", false).await
    })
    .await?;
    let before = old.offline()?.factory_info()?;
    switch(old.offline()?, board, from, to)?;
    ensure!(
        matches!(old.offline(), Err(e)
            if crate::OperationError::classify(&e).code == crate::ErrorCode::InstanceReplaced),
        "旧固件句柄仍能访问换版后的卷，或返回了错误的故障类型"
    );
    let new = old.host.device(&old.name)?;
    ensure!(
        new.config.instance_id == old.config.instance_id
            && new.firmware.version == to
            && new.identity().board == board
            && new.identity().mac == old.identity().mac
    );
    ensure!(new.offline()?.factory_info()? == before);
    live::with_session(&new, true, async |session| {
        ensure!(session.guest_info(8).await?.target == format!("{board}@{to}"));
        check_saved_setting(&session).await?;
        live::check(&session, &file, b"before update").await?;
        live::put(&session, &file, b"after update", true).await?;
        live::companion(&session).await
    })
    .await?;
    live::with_session(&new, true, async |session| {
        check_saved_setting(&session).await?;
        live::check(&session, &file, b"after update").await?;
        live::companion(&session).await
    })
    .await?;
    lab.finish()
}
