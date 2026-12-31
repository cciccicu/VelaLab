//! Optional, destructive only on guest_matrix's disposable test devices.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::time::timeout;
use velalab_emulator::{Model, Session, Watchface, WidgetTree};

pub(super) const PACKAGE: &str = "org.velalab.pulsepad";

// Only guest_matrix's opt-in test, on fresh devices. An initial tree
// traversal and a screenshot can outlast the default display timeout.
pub(super) async fn screen_timeout(s: &Session, evidence: &mut Value) -> Result<Value> {
    use velalab_emulator::settings::{ScreenTimeout, Setting};
    let setting = Setting::ScreenTimeout(ScreenTimeout::Milliseconds(30_000));
    let controls = s.settings();
    let started = Instant::now();
    let request = controls.write(setting).await;
    evidence["write_ms"] = json!(started.elapsed().as_millis());
    let request = request?;
    evidence["observed"] = json!(request.observed);

    // Do not read again on failure. The final observation belongs to
    // this particular write and firmware boot.
    let started = Instant::now();
    let result = controls
        .wait_published(&request, Duration::from_secs(35))
        .await;
    evidence["wait_ms"] = json!(started.elapsed().as_millis());
    let published = result.inspect_err(|failure| {
        evidence["last"] = json!(failure.last);
    })?;
    ensure!(published.matches(setting), "未确认 30 秒亮屏设置生效");
    Ok(json!(published))
}

pub(super) async fn watchfaces(
    s: &Session,
    faces: &[Watchface],
    evidence: &mut Value,
) -> Result<bool> {
    let current = faces
        .iter()
        .find(|f| f.current == Some(true))
        .context("未报告当前表盘")?;
    let other = faces
        .iter()
        .find(|f| f.id != current.id)
        .context("没有第二个表盘")?;
    evidence["original"] = json!(current);
    evidence["other"] = json!(other);
    for (key, target) in [("selected", other), ("restored", current)] {
        s.set_watchface(&target.id).await?;
        evidence[key] = json!(
            s.watchfaces()
                .await?
                .into_iter()
                .find(|f| f.current == Some(true))
        );
        ensure!(
            evidence[key]["id"] == target.id,
            "未确认表盘 {} 为当前表盘",
            target.id
        );
    }
    Ok(true)
}

fn position(tree: &WidgetTree, label: &str) -> Result<Option<[u16; 2]>> {
    let mut matches = tree
        .nodes
        .iter()
        .filter(|n| n.text.as_deref() == Some(label) && n.visible != Some(false));
    let Some(node) = matches.next() else {
        return Ok(None);
    };
    ensure!(matches.next().is_none(), "匹配到多个 {label}");
    let [x, y, right, bottom] = node.bounds;
    if x >= right || y >= bottom {
        return Ok(None);
    }
    let point = [
        u16::try_from(x.midpoint(right))?,
        u16::try_from(y.midpoint(bottom))?,
    ];
    ensure!(
        point[0] < tree.screen[0] && point[1] < tree.screen[1],
        "标签超出屏幕"
    );
    Ok(Some(point))
}

fn center(tree: &WidgetTree, label: &str) -> Result<[u16; 2]> {
    position(tree, label)?.with_context(|| format!("没有找到可见的 {label}"))
}

// LVGL can expose every label before the first flex layout. For this
// fixture the Stats action is below and to the right of the third key.
fn laid_out(model: &Model, tree: &WidgetTree) -> Result<bool> {
    let (Some([x, y]), Some([sx, sy])) = (position(tree, "3")?, position(tree, "Stats")?) else {
        return Ok(false);
    };
    Ok(x < sx
        && y < sy
        && model.visible_span(y).contains(&x)
        && model.visible_span(sy).contains(&sx))
}

async fn wait(s: &Session, label: &str, after: Option<&str>) -> Result<WidgetTree> {
    timeout(
        Duration::from_secs(20),
        s.wait_for_widgets(Some(label), after),
    )
    .await
    .with_context(|| format!("等待 PulsePad 标签 {label} 超时"))?
}

// This is a presentation check for a known fixture, not a boot condition.
// The stock dialog can stay up for ~30 seconds of device time on first
// pairing. Allow slow TCG to advance, but do not dismiss the dialog or
// repeat a launch. Errors (including a sleeping panel) propagate.
pub(super) async fn first_page(
    s: &Session,
    package: &str,
    progress: &mut Value,
) -> Result<WidgetTree> {
    ensure!(package == PACKAGE, "交互检查仅适用于 PulsePad");
    progress["wake"] = json!(s.wake().await?);
    timeout(Duration::from_secs(360), async {
        let mut after = None;
        loop {
            let tree = s
                .wait_for_widgets(Some("PulsePad"), after.as_deref())
                .await?;
            ensure!(
                tree.layer == velalab_emulator::WidgetLayer::Active,
                "PulsePad 仍被系统界面遮挡"
            );
            if laid_out(s.model(), &tree)? {
                return Ok(tree);
            }
            after = Some(tree.revision);
        }
    })
    .await
    .context("等待 PulsePad 首页布局完成超时")?
}

// Only this fixture has known tap effects. Each input is sent once, using
// the current layout. Leave the app on its nested page for restart_app.
pub(super) async fn pulsepad(
    s: &Session,
    first: &WidgetTree,
    progress: &mut Value,
) -> Result<bool> {
    let key = center(first, "3")?;
    progress["key"] = json!(key);
    s.tap(key, 70).await?;
    let entered = wait(s, "/ 1", Some(&first.revision)).await?;
    let counter = entered
        .nodes
        .iter()
        .filter_map(|n| n.text.as_deref())
        .find(|s| s.contains("PulsePad"))
        .context("未读到计数")?;
    progress["counter"] = json!(counter);
    ensure!(counter.trim_end().ends_with('1'), "按键后计数未变为 1");
    let stats = center(&entered, "Stats")?;
    progress["stats"] = json!(stats);
    s.tap(stats, 70).await?;
    let detail = wait(s, "Keys entered", Some(&entered.revision)).await?;
    let text: Vec<_> = detail
        .nodes
        .iter()
        .filter_map(|n| n.text.as_deref())
        .collect();
    progress["detail"] = json!(text);
    ensure!(
        ["1", "Last ten", "3", "Back"]
            .iter()
            .all(|t| text.contains(t)),
        "统计页内容不符"
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::{MODELS, WidgetLayer, WidgetNode};

    #[test]
    fn require_distinct_visible_targets_before_the_first_tap() -> Result<()> {
        let model = MODELS.iter().find(|m| m.corner_radius > 10).unwrap();
        let [x, y] = model.screen.map(|v| i32::from(v) / 2);
        let label = |id, name: &str| WidgetNode {
            id,
            parent: None,
            kind: "label".into(),
            text: Some(name.into()),
            bounds: [0, 0, 50, 30],
            unclipped_bounds: None,
            properties: vec![],
            visible: Some(true),
        };
        let mut tree = WidgetTree {
            instance: String::new(),
            session: String::new(),
            screen: model.screen,
            layer: WidgetLayer::Active,
            revision: String::new(),
            nodes: vec![label(1, "3")],
        };
        assert!(!laid_out(model, &tree)?);
        tree.nodes.push(label(2, "Stats"));
        assert!(!laid_out(model, &tree)?);
        tree.nodes[1].bounds = [x, y, x + 20, y + 20];
        tree.nodes[0].bounds = [0, 0, 2, 2];
        assert!(!laid_out(model, &tree)?);
        tree.nodes[0].bounds = [x - 20, y - 20, x, y];
        assert!(laid_out(model, &tree)?);
        tree.nodes.push(label(3, "3"));
        assert!(laid_out(model, &tree).is_err());
        Ok(())
    }
}
