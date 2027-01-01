use super::*;

fn area(doc: &Value) -> usize {
    records(doc, 0, "atlas")
        .iter()
        .map(|a| {
            let image = &a["image"];
            image["width"].as_u64().unwrap() as usize
                * image["height"].as_u64().unwrap() as usize
                * image["frames"].as_array().unwrap().len()
        })
        .sum()
}

#[test]
fn auto_tiles_match_every_fixed_pose_on_odd_canvases_and_keep_one_action() {
    for piece in [
        r##"<vector style="left:9px;top:7px;width:159px;height:67px">
            <svg viewBox="0 0 159 67">
              <path id="track" d="M7 51 C31 2 70 12 84 32 S130 57 152 11" fill="none" stroke="blue"/>
            </svg>
            <path href="#track" marker="images/tip.png" marker-orient="auto" PARAM
                  style="stroke-width:3px;stroke:linear-gradient(25deg,#ef52bb,#5588ff)"/>
            </vector>"##,
        r##"<ticks count="32" PARAM style="left:9px;top:7px;width:159px;height:67px;
            radius:31px;tick-length:4px;stroke-width:3px;stroke:#33ddff"/>"##,
        r##"<arc PARAM style="left:9px;top:7px;width:159px;height:67px;
            radius:28px;stroke-width:8px;background-color:#1a1144;color:#12ff40"/>"##,
        r##"<line PARAM style="left:9px;top:7px;width:159px;height:67px;
            stroke-width:4px;color:#33ddff"/>"##,
        r##"<gauge src="images/tip.png" PARAM style="left:9px;top:7px;width:159px;height:67px;
            transform-origin:2px 2px;start-angle:0deg;sweep-angle:340deg"/>"##,
    ] {
        let mut original = Vec::new();
        let mut baseline = 0;
        for choice in ["1", "auto"] {
            let lab = Lab::new();
            lab.frame("tip.png", 12, 4, [255; 4]);
            let body = piece.replace(
                "PARAM",
                &format!(
                    r#"value="{{steps}}" max="32" refresh-ms="1000"
                            hide-missing="true" action="steps" slices="{choice}""#
                ),
            );
            let doc = build(&lab, &document(&body), "xmws3");
            let hit = records(&doc, 0, "group");
            assert_eq!(hit.len(), 1);
            assert_eq!(hit[0]["width"], 159);
            assert_eq!(hit[0]["height"], 67);
            let sels = records(&doc, 0, "selection");
            assert!((1..=8).contains(&sels.len()));
            assert!(
                sels.iter()
                    .all(|s| s["interval_ms"] == 1000 && s["source"] == "0821")
            );
            let items = records(&doc, 0, "element");
            let layers: Vec<_> = items
                .iter()
                .copied()
                .filter(|r| sels.iter().any(|s| s["id"] == r["target"]))
                .collect();
            assert_eq!(layers.len(), sels.len());
            lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
            for value in (0..=32).map(Some).chain([None]) {
                let frame = overlay(&lab, &doc, &layers, (9, 7), (159, 67), value);
                if value.is_none() {
                    assert!(frame.iter().all(|b| *b == 0));
                }
                if choice == "1" {
                    original.push(frame);
                } else {
                    assert!(
                        frame == original[value.unwrap_or(33) as usize],
                        "{value:?} {piece}"
                    );
                }
            }
            if choice == "1" {
                baseline = area(&doc);
            } else {
                assert!(area(&doc) < baseline, "{piece}");
            }
        }
    }
}

#[test]
fn auto_tiles_follow_the_active_axis_and_preserve_all_401_thresholds() {
    let lab = Lab::new();
    let xml = document(
        r##"<path value="{steps}" max="4000" step="10" slices="auto"
        d="M10 3V103" style="width:117px;height:107px;stroke:#e0eeff;stroke-linecap:butt;stroke-width:4px"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let selections = records(&doc, 0, "selection");
    assert!((2..=8).contains(&selections.len()));
    let mut thresholds = std::collections::BTreeSet::new();
    for sel in selections {
        let values = sel["values"].as_array().unwrap();
        assert!(values.len() <= 255);
        thresholds.extend(values.iter().map(|v| v.as_u64().unwrap()));
    }
    assert!(thresholds.into_iter().eq((0..=4000).step_by(10)));
    assert!(area(&doc) < 4 * 100 * 100);
    // Equal-width columns cannot spread a vertical track across tiles.
    error(&lab, &xml.replace("auto", "8"), "xmws3", "超过 255 帧");
}

#[test]
fn auto_tiles_handle_empty_poses_missing_and_reserved_readings() {
    let lab = Lab::new();
    lab.frame("p.png", 212, 520, [0; 4]);
    let tiny = document(
        r##"<path d="M0 5H9" value="{steps}" max="3000" slices="auto" hide-missing="true"
        action="steps" style="width:1px;height:1px;stroke-width:1px;stroke:#cceeff"/>"##,
    );
    let doc = build(&lab, &tiny, "xmb11");
    let sel = records(&doc, 0, "selection");
    assert_eq!(sel.len(), 1);
    assert_eq!(sel[0]["source"], "0821");
    assert_eq!(area(&doc), 2); // one transparent pose plus missing
    assert_eq!(records(&doc, 0, "group").len(), 1);

    // Even an invariant pose must not erase explicit indices that the
    // missing-value logic needs to diagnose.
    error(
        &lab,
        &tiny
            .replace("steps}", "weather_icon}")
            .replace("3000", "39"),
        "xmb11",
        "与隐藏未知天气的要求冲突",
    );
    error(
        &lab,
        &tiny.replace("max=\"3000\"", "min=\"2147483646\" max=\"2147483647\""),
        "xmb11",
        "已保留给 missing",
    );
}

#[test]
fn auto_tiles_explain_capacity_if_no_grid_can_fit() {
    let lab = Lab::new();
    lab.frame("needle.png", 31, 4, [255; 4]);
    let xml = document(
        r#"<gauge value="{steps}" max="1600" src="images/needle.png" slices="auto"
            style="width:65px;height:65px;transform-origin:0px 2px;sweep-angle:360deg"/>"#,
    );
    error(&lab, &xml, "xmws3", "找不到每块不超过 255 帧的布局");
}
