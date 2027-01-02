// SPDX-License-Identifier: AGPL-3.0-only
//! Quick app discovery, installation and readback within a connection.
use crate::{
    App, InstallSystem, MassDataType, Outcome, ResourceSystem, device, ecs, receipt::Progress,
};
use anyhow::{Context, Result, bail, ensure};
use corelib::device::xiaomi::components::resource::ResourceComponent;
use std::{path::PathBuf, time::Duration};
use tokio::time::timeout;

pub(super) async fn list(addr: String) -> Result<Vec<App>> {
    let rx = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&addr, |world, entity| {
            // Explicit refreshes and installation readbacks replace the SDK's
            // fingerprint list. A failed readback must not leave a stale entry.
            world
                .get_mut::<ResourceComponent>(entity)?
                .quick_apps
                .clear();
            world
                .get_mut::<ResourceSystem>(entity)
                .map(|mut sys| sys.request_quick_app_list())
        })
        .flatten()
    })
    .await
    .context("No app list service")?;
    let apps = rx.await.context("应用列表响应通道已关闭")??;
    let mut packages = std::collections::HashSet::new();
    for app in &apps {
        ensure!(
            packages.insert(&app.package_name),
            "设备列表中有多个同名应用 {}",
            app.package_name
        );
    }
    Ok(apps
        .iter()
        .map(|a| App {
            package: a.package_name.clone(),
            name: a.app_name.clone(),
            version: a.version_code.into(),
        })
        .collect())
}

// Radio bounds a standalone query. Keep the shorter substep budget for
// an action that also needs to send a command or verify an installation.
async fn action_list(addr: String) -> Result<Vec<App>> {
    timeout(Duration::from_secs(12), list(addr))
        .await
        .context("App list timeout")?
}

// The upstream component is scoped to this connection and is also the
// source of the fingerprint used by launch, status and message packets.
pub(super) async fn require_app(addr: &str, package: &str) -> Result<()> {
    let owner = addr.to_owned();
    let target = package.to_owned();
    let cached = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&owner, |world, entity| {
            world.get::<ResourceComponent>(entity).map(|c| {
                c.quick_apps
                    .iter()
                    .filter(|a| a.package_name == target)
                    .count()
            })
        })
        .flatten()
    })
    .await
    .context("没有快应用列表服务")?;
    ensure!(cached <= 1, "设备列表中有多个同名应用 {package}");
    if cached == 0 {
        ensure!(
            observed_app(action_list(addr.to_owned()).await?, package)?.is_some(),
            "未安装快应用 {package}"
        );
    }
    Ok(())
}

async fn install_app(addr: String, data: Vec<u8>, package: String) -> Result<()> {
    let report = crate::transfer_reporter();
    let request = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&addr, |world, entity| {
            world
                .get_mut::<InstallSystem>(entity)
                .context("没有快应用安装服务")?
                .send_install_request_with_progress(
                    MassDataType::ThirdPartyApp,
                    data,
                    Some(&package),
                    std::sync::Arc::new(move |p| report(p.progress)),
                    None,
                )
        })
    })
    .await
    .context("虚拟蓝牙设备不存在")??;
    request.await.context("快应用安装未获成功回执")
}

fn observed_app(rows: Vec<App>, package: &str) -> Result<Option<App>> {
    let mut matches = rows.into_iter().filter(|app| app.package == package);
    let first = matches.next();
    ensure!(
        matches.next().is_none(),
        "设备列表中有多个同名应用 {package}"
    );
    Ok(first)
}

#[cfg(test)]
#[test]
fn app_readback_must_be_unique() {
    let app = App {
        package: "test.one".into(),
        name: String::new(),
        version: 1,
    };
    assert!(
        observed_app(vec![app.clone()], "test.other")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        observed_app(vec![app.clone()], "test.one")
            .unwrap()
            .unwrap()
            .version,
        1
    );
    assert!(observed_app(vec![app.clone(), app], "test.one").is_err());
}

pub(super) async fn install(
    addr: String,
    rpk: PathBuf,
    package: String,
    version_code: i64,
    progress: &mut Progress,
) -> Result<Outcome> {
    let (data, info) = tokio::task::spawn_blocking(move || {
        let data = artifacts::read_file(&rpk)?;
        let info = artifacts::rpk(&data)?;
        Ok::<_, anyhow::Error>((data, info))
    })
    .await??;
    ensure!(
        info.package == package && info.version_code == version_code,
        "RPK 的包名或版本与部署前的检查结果不符"
    );
    install_app(addr.clone(), data, package.clone()).await?;
    progress.accepted(&package, None);
    let rows = action_list(addr).await.context("读回应用列表失败")?;
    Ok(Outcome::AppReadback {
        observed_app: observed_app(rows, &package)?,
        installed_package: package,
    })
}

pub(super) async fn uninstall(
    addr: String,
    package: String,
    progress: &mut Progress,
) -> Result<Outcome> {
    ensure!(
        observed_app(action_list(addr.clone()).await?, &package)?.is_some(),
        "未安装快应用 {package}"
    );
    device::thirdparty_app::uninstall(addr.clone(), package.clone()).await?;
    // Xiaomi queues the request. Confirm removal from the package list.
    progress.uninstall_queued(&package);
    for _ in 0..15 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if observed_app(action_list(addr.clone()).await?, &package)?.is_none() {
            return Ok(Outcome::Uninstall {
                removed_package: package,
            });
        }
    }
    bail!("设备列表中仍有快应用 {package}")
}
