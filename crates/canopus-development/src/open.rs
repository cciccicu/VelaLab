//! Open an already active module without changing its state. Use only
//! visible Manager rows, never issue an action inside the module itself.
use super::{manager, module, target::Target};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;
use velalab_emulator::{Session, WidgetLayer, WidgetNode, WidgetTree};

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Step {
    Home,
    Manager,
    Modules,
    Details,
    Open,
}

struct Page<'a>(&'a WidgetTree);

impl Page<'_> {
    fn has(&self, text: &str) -> bool {
        self.0
            .nodes
            .iter()
            .any(|n| n.text.as_deref() == Some(text) && n.visible != Some(false))
    }

    fn step<'a>(&self, id: &'a str) -> Option<(Step, &'a str)> {
        if self.0.layer != WidgetLayer::Active {
            return None;
        }
        if self.has("安装完成")
            && self.has("返回首页")
            && self.has("+ 安装完成，请从应用列表打开「Canopus 管理器」")
        {
            Some((Step::Home, "返回首页"))
        } else if self.has("Canopus") && self.has("运行中") && self.has("打开 Canopus") {
            Some((Step::Manager, "打开 Canopus"))
        } else if self.has("Canopus") && self.has("设备信息") && self.has("模块") {
            Some((Step::Modules, "模块"))
        } else if self.has("模块") && self.has(id) {
            Some((Step::Details, id))
        } else if self.has(id) && self.has("状态") && self.has("生命周期") {
            Some((Step::Open, "打开界面"))
        } else {
            None
        }
    }

    fn unique(&self, label: &str) -> Result<&WidgetNode> {
        let mut nodes = self
            .0
            .nodes
            .iter()
            .filter(|n| n.text.as_deref() == Some(label) && n.visible != Some(false));
        let row = nodes
            .next()
            .with_context(|| format!("未找到 {label}，请确认该模块有可见界面"))?;
        ensure!(nodes.next().is_none(), "{label} 不唯一");
        ensure!(
            row.unclipped_bounds.is_none()
                && (0..2).all(|i| {
                    let (start, end) = (row.bounds[i], row.bounds[i + 2]);
                    0 <= start && start <= end && end < i32::from(self.0.screen[i])
                }),
            "{label} 未完整显示"
        );
        Ok(row)
    }

    fn title(&self, open: &WidgetNode) -> Result<&str> {
        ensure!(open.parent.is_some(), "未找到界面名称所在行");
        let mut subtitles = self
            .0
            .nodes
            .iter()
            .filter(|n| n.id != open.id && n.parent == open.parent && n.visible != Some(false))
            .filter_map(|n| n.text.as_deref())
            .filter(|s| !s.is_empty());
        let title = subtitles.next().context("未找到界面名称")?;
        ensure!(subtitles.next().is_none(), "界面名称不唯一");
        // A template may use the module ID both in the page header and in this row.
        Ok(title)
    }
}

pub(super) async fn navigate(
    session: &Session,
    target: &Target,
    id: &str,
) -> Result<Value, crate::Failure> {
    let mut report = json!({"session": session.id(), "target":target.target_id, "module":id,
        "opened":false, "taps":[], "display_wakes":[], "widget_issues":[]});
    if let Err(e) = run(session, target, id, &mut report).await {
        return Err(crate::Failure::at(report, e));
    }
    Ok(report)
}

// A touch may start an expensive page transition on larger
// screens. Give each distinct action its own observation window, while
// keeping a hard bound across the whole navigation.
fn page_deadline(started: Instant, sent: Instant) -> Instant {
    (started + Duration::from_secs(180)).min(sent + Duration::from_secs(60))
}

async fn run(session: &Session, target: &Target, id: &str, report: &mut Value) -> Result<()> {
    ensure!(
        artifacts::valid_module_id(id),
        "模块标识不符合 Canopus 约定"
    );
    let verified = module::verified(session, target).await?;
    let boot = verified.boot;
    report["boot_generation"] = json!(boot);
    ensure!(
        verified.current == Some(true),
        "请先切到开发表盘或从 Manager 打开模块"
    );
    let modules = session.canopus_modules().await?;
    let row = modules.iter().find(|m| m.id == id).context("模块未安装")?;
    report["observed"] = json!(row);
    ensure!(
        module::running(row, id, row.version),
        "未确认该模块已启用且当前激活"
    );
    report["wake"] = json!(session.wake().await?);
    let mut after = None;
    let mut last = None;
    let mut title: Option<String> = None;
    let started = Instant::now();
    let mut deadline = page_deadline(started, started);
    loop {
        let tree = tokio::time::timeout_at(
            deadline,
            super::observe::next_page(session, boot, after.as_deref(), last.is_some(), report),
        )
        .await
        .context("等待 Manager 切页超时，请检查当前界面")??;
        ensure!(
            tree.layer == WidgetLayer::Active,
            "前台存在其他图层，请先手动处理"
        );
        let page = Page(&tree);
        if let Some(name) = &title {
            if !page.has("打开界面") && page.has(name) {
                page.unique(name)?;
                ensure!(
                    session.status().await?.boot_generation == Some(boot),
                    "打开模块期间固件已复位"
                );
                report["opened"] = json!(true);
                return Ok(());
            }
        } else if let Some((step, label)) = page.step(id) {
            // Revisions may differ only by a clock label or a pressed state.
            // No page, including one just tapped, can be tapped twice.
            if last.is_none_or(|s| step > s) {
                let button = page.unique(label)?;
                let point = manager::action_point(&tree, button)?;
                if step == Step::Open {
                    title = Some(page.title(button)?.to_owned());
                    report["title"] = json!(title);
                }
                manager::before_tap(session, boot).await?;
                let taps = report["taps"].as_array_mut().unwrap();
                taps.push(json!({"label":label,"point":point,"sent":null}));
                session.tap(point, 180).await?;
                taps.last_mut().unwrap()["sent"] = json!(true);
                last = Some(step);
                deadline = page_deadline(started, Instant::now());
            }
        } else if last.is_none() {
            anyhow::bail!("请在 Manager 首页、模块列表或所选模块详情中打开界面");
        }
        after = Some(tree.revision);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::WidgetProperty;

    fn sample(labels: &[&str]) -> WidgetTree {
        WidgetTree {
            instance: "test".into(),
            session: "one".into(),
            screen: [212, 520],
            layer: WidgetLayer::Active,
            revision: "initial".into(),
            nodes: labels
                .iter()
                .enumerate()
                .map(|(i, label)| {
                    let top = 40 * i as i32;
                    WidgetNode {
                        id: i as u32,
                        parent: None,
                        kind: "label".into(),
                        text: Some(label.to_string()),
                        bounds: [20, top, 180, top + 28],
                        unclipped_bounds: None,
                        properties: vec![],
                        visible: None,
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn a_late_action_gets_time_to_show_its_result_within_the_total_limit() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(page_deadline(start, start), at(60));
        assert_eq!(page_deadline(start, at(59)), at(119));
        assert_eq!(page_deadline(start, at(127)), at(180));
    }

    #[test]
    fn navigate_only_visible_manager_pages() {
        let id = "lab_water";
        assert_eq!(Page(&sample(&["安装完成", "返回首页"])).step(id), None);
        assert_eq!(
            Page(&sample(&["Canopus", "运行中", "打开 Canopus"])).step(id),
            Some((Step::Manager, "打开 Canopus"))
        );
        assert_eq!(
            Page(&sample(&["Canopus", "模块", "设备信息"])).step(id),
            Some((Step::Modules, "模块"))
        );
        let mut list = sample(&["模块", "lab_counter", id]);
        assert_eq!(Page(&list).step(id), Some((Step::Details, id)));
        assert_eq!(Page(&list).step("absent"), None);
        list.layer = WidgetLayer::Top;
        assert_eq!(Page(&list).step(id), None);
        list.layer = WidgetLayer::Active;
        list.nodes[2].visible = Some(false);
        assert_eq!(Page(&list).step(id), None);
        assert_eq!(
            Page(&sample(&["喝水记录", "记录一杯", "已喝杯数"])).step(id),
            None
        );
    }

    #[test]
    fn require_a_unique_complete_row_and_its_own_title() -> Result<()> {
        let id = "lab_water";
        let mut details = sample(&[id, "状态", "生命周期", "", "打开界面", "喝水记录"]);
        details.nodes[3].bounds = [8, 140, 202, 240];
        details.nodes[3].properties.push(WidgetProperty::Clickable);
        details.nodes[4].parent = Some(3);
        details.nodes[5].parent = Some(3);
        let page = Page(&details);
        assert_eq!(page.step(id), Some((Step::Open, "打开界面")));
        let row = page.unique("打开界面")?;
        assert_eq!(manager::action_point(&details, row)?, [100, 174]);
        assert_eq!(page.title(row)?, "喝水记录");
        details.nodes[5].parent = None;
        assert!(Page(&details).title(&details.nodes[4]).is_err());
        details.nodes[3].properties.push(WidgetProperty::Disabled);
        assert!(manager::action_point(&details, &details.nodes[4]).is_err());
        details.nodes[4].unclipped_bounds = Some([-10, 160, 180, 188]);
        assert!(Page(&details).unique("打开界面").is_err());
        details.nodes[4].unclipped_bounds = None;
        details.nodes.push(details.nodes[4].clone());
        assert!(Page(&details).unique("打开界面").is_err());
        Ok(())
    }
}
