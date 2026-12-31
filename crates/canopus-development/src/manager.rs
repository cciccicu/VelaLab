//! Install only through the bound session's normal paired watchface service.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use velalab_emulator::{
    ScreenState, Session, Watchface, WidgetNode, WidgetProperty, WidgetTree, install::ResourceKind,
};

// Independent resume observes the current boot. Multi-step operations
// pin it at their first observation, including through a Manager install.
pub(super) fn require_boot(actual: u64, expected: Option<u64>) -> Result<()> {
    if let Some(expected) = expected {
        ensure!(
            actual == expected,
            "本次操作要求开机代次 {expected}，当前为 {actual}，已停止本次操作"
        );
    }
    Ok(())
}

pub(super) async fn boot_generation(session: &Session) -> Result<u64> {
    session
        .status()
        .await?
        .boot_generation
        .context("无法确认当前开机代次")
}

pub(super) async fn check_boot(session: &Session, boot: u64) -> Result<()> {
    require_boot(boot_generation(session).await?, Some(boot))
}

/// Stage a checked in-memory snapshot. A concurrent cache replacement must
/// not change the bytes sent to the device after the local checks.
pub(super) async fn install_bytes(
    session: &Session,
    kind: ResourceKind,
    bytes: &[u8],
    expected_boot: Option<u64>,
) -> Result<velalab_emulator::install::Installation> {
    let name = match kind {
        ResourceKind::Watchface => "manager.face",
        ResourceKind::Canopus => "module.canopus",
        ResourceKind::QuickApp => anyhow::bail!("此示例只发送表盘或模块"),
    };
    let temp = tempfile::tempdir()?;
    let path = temp.path().join(name);
    fs::write(&path, bytes)?;
    if let Some(boot) = expected_boot {
        check_boot(session, boot)
            .await
            .context("发送前检查失败，未发送")?;
    }
    Ok(session.install_resource(kind, &path, false).await?)
}

pub(super) fn check_channel(faces: &[Watchface], id: &str) -> Result<()> {
    use super::{developer, release};
    ensure!(
        !faces.iter().any(|face| {
            face.id != id && matches!(face.id.as_str(), release::FACE_ID | developer::FACE_ID)
        }),
        "实例含有另一来源的 Manager，请分开验证"
    );
    Ok(())
}

async fn listed(session: &Session, id: &str) -> Result<Watchface> {
    let faces = session.watchfaces().await?;
    check_channel(&faces, id)?;
    faces
        .into_iter()
        .find(|f| f.id == id)
        .with_context(|| format!("未安装所选 Manager 表盘 {id}"))
}

async fn installed_digest(session: &Session, id: &str) -> Result<String> {
    let temp = tempfile::tempdir()?;
    let file = temp.path().join("resource.bin");
    session
        .files()
        .get(
            &format!("/data/app/watchface/market/{id}/resource.bin"),
            &file,
        )
        .await
        .context("需要 Guest Tools 核对设备中的 Manager，请手动检查表盘")?;
    Ok(hex::encode(Sha256::digest(fs::read(file)?)))
}

fn compare(actual: &str, expected: &str) -> Result<()> {
    ensure!(
        actual == expected,
        "同 ID 表盘与所选 Manager 内容不符，已停止"
    );
    Ok(())
}

/// Match the actual installed file, not just its ID or revision. Recheck
/// before sending any module: a face can be replaced on the same boot.
pub(super) async fn verified(session: &Session, id: &str, sha256: &str) -> Result<Watchface> {
    let face = listed(session, id).await?;
    compare(&installed_digest(session, id).await?, sha256)?;
    Ok(face)
}

/// The Manager uses a clickable row containing the label directly or
/// through a container. A clickable outer screen alone does not identify
/// an action. Do not move a clipped label's tap to another visible pixel.
pub(super) fn action_point(tree: &WidgetTree, row: &WidgetNode) -> Result<[u16; 2]> {
    let screen = [
        0,
        0,
        i32::from(tree.screen[0]) - 1,
        i32::from(tree.screen[1]) - 1,
    ];
    let original = row.unclipped_bounds.unwrap_or(row.bounds);
    let center = [
        original[0].midpoint(original[2]),
        original[1].midpoint(original[3]),
    ];
    let contains =
        |bounds: [i32; 4]| (0..2).all(|i| bounds[i] <= center[i] && center[i] <= bounds[i + 2]);
    ensure!(
        (0..2).all(|i| row.bounds[i] >= 0 && row.bounds[i + 2] <= screen[i + 2]),
        "操作标签越出屏幕，未点击"
    );
    ensure!(contains(row.bounds), "操作标签中心已被裁切，未点击");

    // A full tree is in preorder. Walking backwards visits every
    // ancestor at most once and also detects a missing parent.
    let mut parent = Some(row.id);
    let mut clickable = false;
    let mut depth = 0;
    for node in tree.nodes.iter().rev() {
        if Some(node.id) != parent {
            continue;
        }
        ensure!(
            node.visible != Some(false) && !node.properties.contains(&WidgetProperty::Disabled),
            "目标控件或上级不可用，未点击"
        );
        if depth <= 2
            && node.properties.contains(&WidgetProperty::Clickable)
            && node.bounds != screen
            && contains(node.bounds)
        {
            clickable = true;
        }
        depth += 1;
        parent = node.parent;
    }
    ensure!(parent.is_none(), "控件层级不完整，未点击");
    ensure!(clickable, "标签中心没有可靠的可点击操作行，请手动确认");
    Ok(center.map(|v| v as u16))
}

/// Recheck the same boot and an awake panel immediately before a
/// Manager action. A previous widget snapshot need not still be current.
pub(super) async fn before_tap(session: &Session, boot: u64) -> Result<()> {
    let status = session.status().await?;
    ensure!(status.boot_generation == Some(boot), "固件已复位，未点击");
    ensure!(
        status
            .probe
            .is_some_and(|p| p.screen_state() == ScreenState::Awake),
        "屏幕已熄灭，未点击"
    );
    Ok(())
}

/// Independent evidence for an ambiguous installation receipt. A missing
/// file, disabled Guest Tools or a reset must not erase the earlier listing.
pub(super) async fn check(
    session: &Session,
    id: &str,
    expected: &str,
) -> Result<Value, crate::Failure> {
    let mut result = json!({
        "session": session.id(), "id": id, "expected_sha256": expected,
        "verified": false
    });
    let checked = async {
        let boot = boot_generation(session).await?;
        result["boot_generation"] = json!(boot);
        result["watchface"] = json!(listed(session, id).await?);
        let actual = installed_digest(session, id).await?;
        result["installed_sha256"] = json!(actual);
        check_boot(session, boot)
            .await
            .context("核对后检查开机代次失败")?;
        compare(&actual, expected)
    }
    .await;
    match checked {
        Ok(()) => result["verified"] = json!(true),
        Err(e) => return Err(crate::Failure::at(result, e)),
    }
    Ok(result)
}

pub(super) async fn install(
    session: &Session,
    bytes: &[u8],
    expected_boot: Option<u64>,
) -> Result<Value> {
    let expected = artifacts::watchface(bytes)?;
    let faces = session.watchfaces().await?;
    check_channel(&faces, &expected.id)?;
    if let Some(existing) = faces.iter().find(|face| face.id == expected.id) {
        // A listing does not prove that this particular Manager is present.
        // Never replace an existing watchface, even if its version is unknown.
        return Ok(json!({
            "session": session.id(), "expected": expected,
            "existing": existing, "installation": null,
            "note": "同 ID 表盘已存在，未覆盖，未核对设备文件内容"
        }));
    }
    let installation =
        install_bytes(session, ResourceKind::Watchface, bytes, expected_boot).await?;
    Ok(json!({
        "session": session.id(), "expected": expected,
        "existing": null, "installation": installation,
        "note": "请在本次开机的 Manager 中启用 Canopus 并查询 Supervisor"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{developer, release};

    #[test]
    fn explicit_resume_accepts_a_new_boot_but_a_continuation_must_match() -> Result<()> {
        require_boot(2, None)?;
        require_boot(2, Some(2))?;
        for stale in [0, 1, 3] {
            assert!(require_boot(2, Some(stale)).is_err());
        }
        Ok(())
    }

    #[test]
    fn public_check_uses_the_pinned_manifest_even_offline() -> Result<()> {
        let target =
            crate::target::Target::select(velalab_emulator::Model::find("q66")?, "4.100.139")?;
        let (id, expected) = crate::activate::Channel::Community.expected(&target)?;
        assert_eq!(id, release::FACE_ID);
        compare(release::digest(&target)?, &expected)?;
        assert!(compare(&"0".repeat(64), &expected).is_err());
        Ok(())
    }

    #[test]
    fn do_not_mix_community_and_developer_launches() -> Result<()> {
        let face = |id: &str| Watchface {
            id: id.into(),
            current: None,
            title: None,
            version_code: None,
        };
        let installed = [face("120917417165"), face(developer::FACE_ID)];
        check_channel(&installed, developer::FACE_ID)?;
        assert!(check_channel(&installed, release::FACE_ID).is_err());
        let mixed = [face(release::FACE_ID), face(developer::FACE_ID)];
        for id in [release::FACE_ID, developer::FACE_ID] {
            assert!(check_channel(&mixed, id).is_err());
        }
        Ok(())
    }
}
