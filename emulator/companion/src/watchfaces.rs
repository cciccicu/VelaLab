// SPDX-License-Identifier: AGPL-3.0-only
use crate::{InstallSystem, MassDataType, ResourceSystem, device, ecs, receipt::Progress};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::Duration};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Watchface {
    pub id: String,
    pub title: Option<String>,
    pub current: Option<bool>,
    pub version_code: Option<u64>,
}

fn normalize(faces: &mut [Watchface]) -> Result<()> {
    let mut seen = HashSet::new();
    let mut current = 0;
    for face in faces.iter() {
        ensure!(
            !face.id.is_empty() && seen.insert(&face.id),
            "表盘列表中有空或重复 ID"
        );
        current += usize::from(face.current == Some(true));
    }
    // Older or incomplete reports may have no unique current item. List order
    // does not convey this information.
    if current != 1 {
        for face in faces {
            face.current = None;
        }
    }
    Ok(())
}

pub(super) async fn list(addr: &str) -> Result<Vec<Watchface>> {
    let addr = addr.to_owned();
    let rx = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&addr, |world, entity| {
            world
                .get_mut::<ResourceSystem>(entity)
                .map(|mut sys| sys.request_watchface_list())
        })
        .flatten()
    })
    .await
    .context("设备不支持表盘列表")?;
    // Do not hold the ECS runtime while waiting for its own packet dispatcher.
    let items = tokio::time::timeout(Duration::from_secs(15), rx)
        .await
        .context("等待读取设备表盘列表超时")?
        .context("表盘列表响应通道已关闭")??;
    let mut faces: Vec<_> = items
        .into_iter()
        .map(|face| Watchface {
            id: face.id,
            title: (!face.name.is_empty()).then_some(face.name),
            current: Some(face.is_current),
            version_code: face.version_code,
        })
        .collect();
    normalize(&mut faces)?;
    Ok(faces)
}

fn verify_install(faces: Vec<Watchface>, id: &str, version: Option<u32>) -> Result<Watchface> {
    let face = faces
        .into_iter()
        .find(|face| face.id == id)
        .with_context(|| format!("设备接受安装，但未读回表盘 {id}"))?;
    if let (Some(expected), Some(actual)) = (version, face.version_code) {
        ensure!(
            u64::from(expected) == actual,
            "设备接受安装，但表盘 {id} 版本读回为 {actual}，预期 {expected}"
        );
    }
    Ok(face)
}

pub(super) async fn install(
    addr: &str,
    path: PathBuf,
    progress: &mut Progress,
) -> Result<Watchface> {
    let (data, inspected) = tokio::task::spawn_blocking(move || {
        let data = artifacts::read_file(&path)?;
        let face = artifacts::watchface(&data)
            .with_context(|| format!("无效的表盘 {}", path.display()))?;
        Ok::<_, anyhow::Error>((data, face))
    })
    .await??;
    // Use the device's own resource layout, exactly as InstallSystem does.
    // Passing a replacement ID would rewrite the caller's package.
    let id = device::watchface::resolve_xiaomi_watchface_id(addr.to_owned(), data.clone())
        .await?
        .context("设备资源配置无法识别这个表盘 ID")?;
    ensure!(
        id == inspected.id,
        "设备资源配置解析出表盘 ID {id}，与产物中的 {} 不符，未传输",
        inspected.id
    );
    let owner = addr.to_owned();
    let request = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&owner, |world, entity| {
            world
                .get_mut::<InstallSystem>(entity)
                .context("没有表盘安装服务")?
                .send_install_request(MassDataType::Watchface, data, None)
        })
    })
    .await
    .context("虚拟蓝牙设备不存在")??;
    request
        .await
        .with_context(|| format!("表盘 {id} 安装未获成功回执"))?;
    progress.accepted(&id, None);
    let faces = list(addr).await.context("读回表盘列表失败")?;
    verify_install(faces, &id, inspected.version_code)
}

fn verify_change(faces: &[Watchface], id: &str, select: bool) -> Result<()> {
    let matched = faces.iter().find(|face| face.id == id);
    if select {
        ensure!(
            matched.is_some_and(|face| face.current == Some(true)),
            "设备已接受切换，但未确认 {id} 为当前表盘"
        );
    } else {
        ensure!(matched.is_none(), "设备已接受卸载，但仍列有表盘 {id}");
    }
    Ok(())
}

pub(super) async fn change(
    addr: &str,
    id: &str,
    select: bool,
    progress: &mut Progress,
) -> Result<()> {
    ensure!(artifacts::valid_face_id(id), "表盘 ID 无效");
    if select {
        device::watchface::set_current(addr.to_owned(), id.to_owned())
            .await
            .with_context(|| format!("切换表盘 {id} 未获成功回执"))?;
    } else {
        device::watchface::uninstall(addr.to_owned(), id.to_owned())
            .await
            .with_context(|| format!("卸载表盘 {id} 未获成功回执"))?;
    }
    progress.accepted(id, None);
    let faces = list(addr).await.context("读回表盘列表失败")?;
    verify_change(&faces, id, select)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn face(id: &str, current: bool) -> Watchface {
        Watchface {
            id: id.into(),
            title: None,
            current: Some(current),
            version_code: Some(4),
        }
    }

    #[test]
    fn installation_needs_the_exact_id_and_observed_version() {
        assert!(verify_install(vec![face("123", true)], "00123", None).is_err());
        assert!(verify_install(vec![face("00123", true)], "00123", Some(3)).is_err());
        assert_eq!(
            verify_install(vec![face("00123", false)], "00123", Some(4))
                .unwrap()
                .current,
            Some(false)
        );
    }

    #[test]
    fn never_infer_selection_or_removal_from_ack() {
        let mut items = [face("123", false), face("456", false)];
        normalize(&mut items).unwrap();
        assert!(items.iter().all(|f| f.current.is_none()));
        assert!(verify_change(&items, "123", true).is_err());
        assert!(verify_change(&items, "123", false).is_err());
        assert!(verify_change(&items, "789", false).is_ok());
        items[1].current = Some(true);
        assert!(verify_change(&items, "456", true).is_ok());
        assert!(normalize(&mut [face("123", true), face("123", false)]).is_err());
    }
}
