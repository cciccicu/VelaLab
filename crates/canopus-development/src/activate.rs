//! A deliberate run of the selected Manager, including after cold boot.
//! Never infer service availability from a button, file or installed resource.
use super::{developer, release, target::Target};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;
use velalab_emulator::{Session, WidgetLayer, WidgetNode, WidgetTree};

#[derive(Clone, Copy, clap::ValueEnum, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Channel {
    Community,
    Developer,
}

impl Channel {
    pub(super) fn expected(self, target: &Target) -> Result<(&'static str, String)> {
        Ok(match self {
            Self::Community => (release::FACE_ID, release::digest(target)?.to_owned()),
            Self::Developer => (developer::FACE_ID, developer::load(target)?.sha256),
        })
    }
}

#[derive(Debug, PartialEq)]
enum Screen {
    Run([u16; 2]),
    Running,
    Reboot,
    UpdatePending,
    Failed,
    Pending,
}

fn visible_nodes(tree: &WidgetTree) -> impl Iterator<Item = &WidgetNode> {
    tree.nodes.iter().filter(move |node| {
        node.visible != Some(false)
            && (0..2).all(|i| node.bounds[i] < i32::from(tree.screen[i]) && node.bounds[i + 2] >= 0)
    })
}

fn screen(tree: &WidgetTree) -> Result<Screen> {
    use Screen::*;
    let visible = |label: &'static str| {
        visible_nodes(tree).filter(move |node| node.text.as_deref() == Some(label))
    };
    let any = |labels: &[&'static str]| labels.iter().any(|s| visible(s).next().is_some());
    // The stock UI can show the Manager's success notification before
    // returning to its activity. Neither screen substitutes for CPC2.
    if any(&["Canopus"]) && any(&["Canopus 已加载，管理器可用。"]) {
        return Ok(Running);
    }
    if tree.layer != WidgetLayer::Active {
        return Ok(Pending);
    }
    if any(&[
        "需重启",
        "重启更新",
        "Reboot Needed",
        "需重啟",
        "重啟更新",
        "要再起動",
        "Reboot to Update",
    ]) {
        return Ok(Reboot);
    }
    if any(&["Canopus"])
        && any(&["待更新", "Update", "更新待機"])
        && any(&["完成更新", "Finish Update", "更新を完了"])
    {
        return Ok(UpdatePending);
    }
    if any(&["安装失败", "Install Failed", "安裝失敗", "導入失敗"]) {
        return Ok(Failed);
    }
    if any(&[
        "运行中",
        "Running",
        "運行中",
        "稼働中",
        "安装完成",
        "Installed",
        "安裝完成",
        "導入完了",
        "安装完成（有警告）",
        "Installed (Warnings)",
        "安裝完成（有警告）",
        "導入完了（警告あり）",
    ]) {
        return Ok(Running);
    }
    if !any(&["Canopus"]) || !any(&["未安装", "Not Installed", "未安裝", "未導入"]) {
        return Ok(Pending);
    }
    let mut buttons = [
        "安装 Canopus",
        "Install Canopus",
        "安裝 Canopus",
        "Canopus を導入",
    ]
    .into_iter()
    .flat_map(visible);
    let Some(button) = buttons.next() else {
        return Ok(Pending);
    };
    ensure!(buttons.next().is_none(), "有多个安装按钮，未点击");
    Ok(Run(super::manager::action_point(tree, button)?))
}

// The installer can show an error code and a reboot instruction on the
// same failure page. Keep its visible diagnostics before the screen sleeps.
fn record_screen(tree: &WidgetTree, receipt: &mut Value) -> Result<Screen> {
    let state = screen(tree)?;
    receipt["last_screen"] = json!(format!("{state:?}"));
    if state == Screen::Reboot {
        receipt["reboot_required"] = json!(true);
    }
    if state == Screen::UpdatePending {
        receipt["manager_update_pending"] = json!(true);
    }
    if state == Screen::Failed {
        let diagnostics: Vec<_> = visible_nodes(tree)
            .filter_map(|node| node.text.as_deref())
            .filter(|s| s.starts_with("x ") || s.starts_with("! "))
            .collect();
        if diagnostics.iter().any(|s| {
            matches!(
                *s,
                "! 请重启手环后再试"
                    | "! 請重啟手環後再試"
                    | "! Please reboot band and retry"
                    | "! バンドを再起動して再試行してください"
            )
        }) {
            receipt["reboot_required"] = json!(true);
        }
        receipt["manager_diagnostics"] = json!(diagnostics);
    }
    Ok(state)
}

async fn wait_manager(
    session: &Session,
    boot: u64,
    sent: bool,
    receipt: &mut Value,
) -> Result<Screen> {
    let waiting = async {
        let mut after = None;
        loop {
            let tree =
                super::observe::next_page(session, boot, after.as_deref(), sent, receipt).await?;
            let state = record_screen(&tree, receipt)?;
            if state != Screen::Pending && !(sent && matches!(state, Screen::Run(_))) {
                return Ok(state);
            }
            after = Some(tree.revision);
        }
    };
    timeout(Duration::from_secs(if sent { 180 } else { 45 }), waiting)
        .await
        .context("未等到可确认的 Manager 状态，请查看设备界面")?
}

pub(super) async fn resume(
    session: &Session,
    target: &Target,
    channel: Channel,
    expected_boot: Option<u64>,
) -> Result<Value, crate::Failure> {
    let mut receipt = json!({ "session": session.id(), "channel": channel,
        "target": target.target_id, "selected": false, "tap": null, "display_wakes": [], "widget_issues": [] });
    if let Some(note) = target.startup_note {
        receipt["startup_note"] = json!(note);
    }
    if let Err(e) = run(session, target, channel, expected_boot, &mut receipt).await {
        return Err(crate::Failure::at(receipt, e));
    }
    Ok(receipt)
}

async fn run(
    session: &Session,
    target: &Target,
    channel: Channel,
    expected_boot: Option<u64>,
    receipt: &mut Value,
) -> Result<()> {
    let (id, sha256) = channel.expected(target)?;
    let boot = super::manager::boot_generation(session).await?;
    receipt["boot_generation"] = json!(boot);
    super::manager::require_boot(boot, expected_boot)?;
    let face = super::manager::verified(session, id, &sha256).await?;
    receipt["verified_sha256"] = json!(sha256);
    super::manager::check_boot(session, boot).await?;
    if face.current != Some(true) {
        receipt["selected"] = Value::Null;
        session.set_watchface(id).await?;
        receipt["selected"] = json!(true);
        super::manager::check_boot(session, boot).await?;
    }
    receipt["wake"] = json!(session.wake().await?);
    let mut state = wait_manager(session, boot, false, receipt).await?;
    if let Screen::Run(point) = state {
        super::manager::before_tap(session, boot).await?;
        receipt["tap"] = json!({"point":point,"sent": null});
        session.tap(point, 100).await?;
        receipt["tap"]["sent"] = json!(true);
        state = wait_manager(session, boot, true, receipt).await?;
    }
    ensure!(
        state != Screen::UpdatePending,
        "Manager 提示完成更新，未点击。请查看设备界面并手动处理"
    );
    ensure!(
        state == Screen::Running,
        "Manager 未确认运行，请检查设备界面和重启提示"
    );
    receipt["manager_running"] = json!(true);
    let info = session.canopus_info().await?;
    receipt["supervisor"] = json!(info);
    ensure!(
        info.target_id.as_ref() == Some(&target.target_id),
        "Supervisor 未返回实例的精确目标"
    );
    super::manager::check_boot(session, boot)
        .await
        .context("启用后检查开机代次失败")?;
    receipt["confirmed"] = json!(true);
    if matches!(channel, Channel::Developer) && receipt["tap"]["sent"] == true {
        super::module::witnessed(session, boot, target, &sha256)?;
        receipt["developer_launch_recorded"] = json!(true);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::WidgetProperty;

    fn tree() -> WidgetTree {
        let labels = ["Canopus", "未安装", "安装 Canopus", "清理环境"];
        WidgetTree {
            instance: "test".into(),
            session: "one".into(),
            screen: [212, 520],
            layer: WidgetLayer::Active,
            revision: "one".into(),
            nodes: labels
                .iter()
                .enumerate()
                .map(|(i, label)| {
                    let y = i as i32 * 70;
                    WidgetNode {
                        id: i as u32,
                        parent: None,
                        kind: "label".into(),
                        text: Some(label.to_string()),
                        bounds: [18, y, 192, y + 36],
                        unclipped_bounds: None,
                        properties: vec![WidgetProperty::Clickable],
                        visible: Some(true),
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn failure_preserves_visible_diagnostics_and_distinguishes_reboot_advice() -> Result<()> {
        let mut sample = tree();
        sample.nodes[0].text = Some("安装失败".into());
        sample.nodes[1].text = Some("x 失败步骤: 确认原生加载结果".into());
        sample.nodes[2].text = Some("x native loader rc=-201".into());
        sample.nodes[3].text = Some("! 请重启手环后再试".into());
        let mut receipt = json!({});
        assert_eq!(record_screen(&sample, &mut receipt)?, Screen::Failed);
        assert_eq!(receipt["last_screen"], "Failed");
        assert_eq!(receipt["reboot_required"], true);
        assert_eq!(
            receipt["manager_diagnostics"],
            json!([
                "x 失败步骤: 确认原生加载结果",
                "x native loader rc=-201",
                "! 请重启手环后再试"
            ])
        );
        sample.nodes[1].visible = Some(false);
        sample.nodes[3].bounds = [10, 530, 100, 550];
        let mut receipt = json!({});
        assert_eq!(record_screen(&sample, &mut receipt)?, Screen::Failed);
        assert!(receipt.get("reboot_required").is_none());
        assert_eq!(
            receipt["manager_diagnostics"],
            json!(["x native loader rc=-201"])
        );
        sample.layer = WidgetLayer::Top;
        let mut receipt = json!({});
        assert_eq!(record_screen(&sample, &mut receipt)?, Screen::Pending);
        assert!(receipt.get("manager_diagnostics").is_none());
        Ok(())
    }

    #[test]
    fn finishing_an_update_is_never_an_install_tap() -> Result<()> {
        for (status, button) in [
            ("待更新", "完成更新"),
            ("Update", "Finish Update"),
            ("更新待機", "更新を完了"),
        ] {
            let mut sample = tree();
            sample.nodes[1].text = Some(status.into());
            sample.nodes[2].text = Some(button.into());
            let mut receipt = json!({});
            assert_eq!(record_screen(&sample, &mut receipt)?, Screen::UpdatePending);
            assert_eq!(receipt["manager_update_pending"], true);
            assert!(receipt.get("reboot_required").is_none());
            sample.nodes[0].text = Some("其他应用".into());
            assert_eq!(screen(&sample)?, Screen::Pending);
        }
        let mut sample = tree();
        sample.nodes[1].text = Some("Update".into());
        sample.nodes[2].text = Some("Reboot to Update".into());
        assert_eq!(screen(&sample)?, Screen::Reboot);
        Ok(())
    }

    #[test]
    fn use_the_real_button_behind_a_label_but_never_just_the_page() -> Result<()> {
        let mut sample = tree();
        sample.screen = [392, 450];
        sample.nodes[0].bounds = [0, 0, 391, 449];
        let mut container = sample.nodes[2].clone();
        container.kind = "obj".into();
        container.id = 4;
        container.text = None;
        container.parent = Some(0);
        container.bounds = [8, 120, 220, 200];
        sample.nodes[2].properties.clear();
        sample.nodes[2].parent = Some(4);
        sample.nodes.insert(2, container);
        assert_eq!(screen(&sample)?, Screen::Run([105, 158]));
        sample.nodes[2].visible = Some(false);
        assert!(screen(&sample).is_err());
        sample.nodes[2].visible = Some(true);
        sample.nodes[2].properties.push(WidgetProperty::Disabled);
        assert!(screen(&sample).is_err());
        sample.nodes[2].properties.clear();
        assert!(screen(&sample).is_err());
        sample.nodes[2].properties.push(WidgetProperty::Clickable);
        sample.nodes[2].bounds = [8, 120, 90, 200];
        assert!(screen(&sample).is_err());
        sample.nodes[2].bounds = [8, 120, 220, 200];
        sample.nodes[2].parent = Some(99);
        assert!(screen(&sample).is_err());
        Ok(())
    }

    #[test]
    fn never_move_a_clipped_label_tap_out_of_its_original_center() -> Result<()> {
        let mut sample = tree();
        sample.nodes[2].unclipped_bounds = Some([0, 140, 192, 176]);
        assert_eq!(screen(&sample)?, Screen::Run([96, 158]));
        sample.nodes[2].bounds[0] = 110;
        assert!(screen(&sample).is_err());
        Ok(())
    }

    #[test]
    fn click_only_a_unique_visible_install_row_on_an_idle_page() -> Result<()> {
        let mut sample = tree();
        assert_eq!(screen(&sample)?, Screen::Run([105, 158]));
        sample.nodes[1].text = Some("运行中".into());
        assert_eq!(screen(&sample)?, Screen::Running);
        sample.nodes[1].text = Some("需重启".into());
        assert_eq!(screen(&sample)?, Screen::Reboot);
        sample.nodes[1].text = Some("安装失败".into());
        assert_eq!(screen(&sample)?, Screen::Failed);
        sample.nodes[1].text = Some("检查中".into());
        assert_eq!(screen(&sample)?, Screen::Pending);
        sample = tree();
        sample.nodes[0].text = Some("其他表盘".into());
        assert_eq!(screen(&sample)?, Screen::Pending);
        sample = tree();
        sample.nodes[1].text = Some("Canopus 已加载，管理器可用。".into());
        sample.layer = WidgetLayer::Top;
        assert_eq!(screen(&sample)?, Screen::Running);
        sample = tree();
        sample.nodes[2].visible = Some(false);
        assert_eq!(screen(&sample)?, Screen::Pending);
        sample = tree();
        sample.nodes.push(sample.nodes[2].clone());
        assert!(screen(&sample).is_err());
        sample = tree();
        sample.nodes[2].properties.push(WidgetProperty::Disabled);
        assert!(screen(&sample).is_err());
        sample = tree();
        sample.nodes[2].bounds[0] = -1;
        assert!(screen(&sample).is_err());
        sample = tree();
        sample.layer = WidgetLayer::Top;
        assert_eq!(screen(&sample)?, Screen::Pending);
        Ok(())
    }
}
