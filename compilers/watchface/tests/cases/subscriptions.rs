//! All cases use the same source syntax and verify the native records.
use super::*;

#[test]
fn battery_step_swap_and_threshold_colors_keep_their_native_bindings() {
    let lab = Lab::new();
    let case = |xml: &str| xml.replace("images/{canvas}.jpg", "images/p.png");
    let swap = case(include_str!("../../fixtures/swap.xml"));
    let color = case(include_str!("../../fixtures/color.xml"));
    for t in velalab_watchface::targets().unwrap() {
        let (w, h) = t.profile.canvas;
        lab.set_preview(w.into(), h.into());
        for (xml, code, readings) in [
            (&swap, "1911", ["0841", "0821"]),
            (&color, "0841", ["0841", "0841"]),
        ] {
            if !t.conditional_groups {
                error(&lab, xml, t.id, "条件");
                continue;
            }
            let d = build(&lab, xml, t.id);
            assert_eq!(d["format_version"], 0x900);
            let anchors = records(&d, 0, "selection");
            if code == "1911" {
                assert_eq!(anchors.len(), 1);
                assert_eq!(anchors[0]["source"], "1821");
                let frame = &records(&d, 0, "atlas")[0]["image"]["frames"];
                assert_eq!(frame.as_array().unwrap().len(), 1);
            } else {
                assert!(anchors.is_empty());
            }
            assert_eq!(records(&d, 0, "element").len(), 2 + anchors.len());
            let terms = &records(&d, 0, "condition")[0]["terms"];
            assert_eq!(terms[0]["comparisons"][0]["source"], code);
            let labels = records(&d, 0, "system_text");
            for (label, source) in labels[1..].iter().zip(readings) {
                assert_eq!(label["sources"], json!([source]));
            }
            assert_eq!(labels.len(), 3);
            if code == "0841" {
                assert_eq!(labels[1]["color"], "ff4433");
                assert_eq!(labels[2]["color"], "ffffff");
            }
        }
    }
}

fn switch(test: &str, a: &str, b: &str) -> String {
    format!(
        r#"<choose style="top:70px;height:120px">
        <when test="{test}">{a}</when>
        <otherwise>{b}</otherwise>
    </choose>"#
    )
}

#[test]
fn check_every_binding_including_other_conditions_panels_digits_and_bounds() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let live = switch(
        "{second_ones} &lt; 5",
        "<text>{battery} {steps} {step_target}</text>",
        "<text>Rest</text>",
    );
    let goal = switch("{step_target} &gt; 50", "<text>X</text>", "<text>Y</text>");
    let mixed = switch(
        "{battery} &lt; 20 or {minute} == 0",
        "<text>{battery}</text>",
        "<text>OK</text>",
    );
    error(&lab, &document(&mixed), "xmb11", "0841");
    for (external, code) in [
        (r#"<panel><text>{hour} {steps_ones}</text></panel>"#, "0821"),
        (
            r#"<line value="{calories}" max="{step_target}" style="width:64px;height:8px"/>"#,
            "2021",
        ),
        (
            r#"<gauge value="{calories}" max="{step_target}" src="images/图.png" style="width:64px;height:64px"/>"#,
            "2021",
        ),
        (
            r#"<options>
            <choice name="Time" thumbnail="images/图.png"><text>{hour}</text></choice>
            <choice name="Power" thumbnail="images/图.png"><text>{battery}</text></choice>
        </options>"#,
            "0841",
        ),
        (goal.as_str(), "2021"),
    ] {
        for body in [format!("{live}{external}"), format!("{external}{live}")] {
            error(&lab, &document(&body), "xmb11", code);
        }
    }
    for source in ["bluetooth", "alarm_hour", "wifi", "compass"] {
        let text = format!("<text>{{{source}}}</text>");
        let only = switch("{minute} == 0", &text, "<text>OK</text>");
        error(&lab, &document(&only), "xmb11", "显示为零");
    }
}

#[test]
fn one_slot_can_own_numbers_atlases_progress_and_hands_in_different_places() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let layers = format!(
        r##"<digits value="{{battery}}" cells="3">{}</digits>
        <atlas value="{{step_target}}"><frame at="0" src="images/图.png"/><frame at="1" src="images/alt.png"/></atlas>
        <line value="{{steps}}" max="{{step_target}}" style="width:100px;height:12px;stroke-width:8px;color:#20ddaa"/>
        <gauge value="{{battery}}" max="100" src="images/图.png" style="width:48px;height:48px;transform-origin:2px 6px"/>"##,
        r#"<frame src="images/图.png"/>"#.repeat(10)
    );
    let b = format!(r#"<panel style="left:20px;top:10px">{layers}</panel>"#);
    let live = switch("{second_ones} &lt; 5", &layers, &b);
    let d = build(&lab, &document(&live), "xmb11");
    assert_eq!(records(&d, 0, "switch").len(), 1);
    for kind in ["pointer", "progress"] {
        assert_eq!(records(&d, 0, kind).len(), 2, "{kind}");
    }
    let signals: Vec<_> = records(&d, 0, "selection")
        .iter()
        .map(|v| v["source"].clone())
        .collect();
    // One progress subscription keeps both the counter and its goal live.
    assert_eq!(signals, ["2021", "2021", "1021"]);
    // The same upper bound outside the switch blocks this layered form.
    error(
        &lab,
        &document(&format!("<text>{{step_target}}</text>{live}")),
        "xmb11",
        "2021",
    );
}

#[test]
fn lift_only_conflicting_readings_and_recheck_the_resulting_slots() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let held = "<text>{step_target}</text>";
    let battery = "<text>{battery}</text>";
    let mixed = switch("{minute} &gt; 10", &format!("{held}{battery}"), held);
    let d = build(&lab, &document(&format!("{held}{mixed}")), "xmb11");
    assert_eq!(records(&d, 0, "switch").len(), 1);
    assert_eq!(records(&d, 0, "element").len(), 3);
    // In the original XML the two battery subscriptions are alternatives.
    // Extracting the intervening goal would put them in separate slots.
    let crossed = switch(
        "{minute} &gt; 10",
        &format!("{battery}{held}"),
        &format!("{held}{battery}"),
    );
    error(
        &lab,
        &document(&format!("{held}{crossed}")),
        "xmb11",
        "0841",
    );
}

#[test]
fn same_driver_and_weather_do_not_need_sole_ownership() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let permanent = "<text>{battery} {temperature} {humidity}</text>";
    let color = switch(
        "{battery} &lt; 20 or {battery} == 100",
        "<text>! {battery}</text>",
        "<text>{battery}</text>",
    );
    let outdoor = switch(
        "{minute} == 15",
        "<text>{temperature}</text>",
        "<text>{humidity}</text>",
    );
    let d = build(
        &lab,
        &document(&format!("{permanent}{color}{outdoor}")),
        "xmb11",
    );
    assert_eq!(records(&d, 0, "switch").len(), 2);
    assert_eq!(records(&d, 0, "system_text").len(), 5);
}

#[test]
fn weather_cache_workaround_is_page_local_and_tracks_media_and_target_queries() {
    let lab = Lab::new();
    let simple = switch(
        "{second_ones} &lt; 5",
        r#"<image src="images/图.png"/>"#,
        r#"<image src="images/alt.png"/>"#,
    );
    let media = r#"<text media="(supports: conditional_weather)">Native</text>
        <text media="(lacks: conditional_weather)">Frames</text>"#;
    for id in ["xmws3", "xmws4", "xmrw5xring", "xmrw6"] {
        let caps = velalab_watchface::target_capabilities(resolve_target(id).unwrap()).unwrap();
        let (w, h) = caps.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let safe = matches!(id, "xmws4" | "xmrw6");
        assert!(caps.conditional_groups);
        assert_eq!(caps.conditional_weather, safe);
        // Even an unrelated condition refreshes *all* of this page's data.
        let xml = document(&format!(
            r#"{media}<panel><text>{{temperature}}</text></panel>{simple}"#
        ));
        let d = build(&lab, &xml, id);
        let first = records(&d, 0, "system_text")[0];
        assert_eq!(first["format"], if safe { "Native" } else { "Frames" });
        assert_eq!(records(&d, 0, "switch").len(), usize::from(safe));
        assert_eq!(records(&d, 0, "selection").len(), usize::from(!safe));
        let forecast = build(&lab, &xml.replace("{temperature}", "{today_low}"), id);
        assert_eq!(records(&forecast, 0, "switch").len(), 1);
        if !safe {
            let mixed = switch(
                "{weather} &lt; 99",
                "<text>{minute}</text>",
                "<text>?</text>",
            );
            error(&lab, &document(&mixed), id, "conditional_weather");
            let paired = document(&simple).replace(
                "</watchface>",
                r#"<aod><text>{temperature}</text></aod></watchface>"#,
            );
            let d = build(&lab, &paired, id);
            assert_eq!(records(&d, 0, "switch").len(), 1);
        }
    }
}

#[test]
fn adjacent_matching_switches_change_as_one_with_independent_tap_bounds() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let top = r#"<choose style="left:90px;top:147px;width:86px;height:55px">
      <when test="{second_ones} &lt; 5" action="timer"><text>A {battery}</text></when>
      <otherwise action="alarm"><text>B {step_target}</text></otherwise>
    </choose>"#;
    let low = r#"<choose style="left:20px;top:236px;width:90px;height:65px">
      <when test="{second_ones} &lt; 5" action="stopwatch"><text>A {step_target}</text></when>
      <otherwise action="calendar"><text>B {battery}</text></otherwise>
    </choose>"#;
    let d = build(&lab, &document(&format!("{top}{low}")), "xmb11");
    let elements = records(&d, 0, "element");
    assert_eq!(elements.len(), 2);
    assert_eq!(records(&d, 0, "selection")[0]["source"], "1823");
    assert_eq!(elements[0]["x"], 20);
    assert_eq!(elements[0]["y"], 147);
    assert_eq!(records(&d, 0, "condition").len(), 1);
    let groups = records(&d, 0, "group");
    let group = |id: &Value| groups.iter().find(|g| g["id"] == *id).unwrap();
    let cases = &records(&d, 0, "switch")[0]["cases"];
    for (i, flag) in [0x1263, 0x1283].into_iter().enumerate() {
        let parent = group(&cases[i]["groups"][0]);
        assert_eq!(parent["width"], 156);
        assert_eq!(parent["height"], 154);
        let children = parent["children"].as_array().unwrap();
        assert_eq!(children.len(), 4);
        for (item, (x, y)) in children.iter().zip([(70, 0), (70, 0), (0, 89), (0, 89)]) {
            assert_eq!(item["x"], x);
            assert_eq!(item["y"], y);
        }
        let a = group(&children[0]["target"]);
        let b = group(&children[2]["target"]);
        assert_eq!(a["flags"], flag);
        assert_eq!(a["width"], 86);
        assert_eq!(a["height"], 55);
        assert_eq!(b["width"], 90);
        assert_eq!(b["height"], 65);
    }

    let changed = low.replace("5\" action", "6\" action");
    let d = build(&lab, &document(&format!("{top}{changed}")), "xmb11");
    // The first card showing A implies that the second is also showing A.
    assert_eq!(
        records(&d, 0, "switch")[0]["cases"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(records(&d, 0, "condition").len(), 2);

    // Never move another control across the two switches or absorb
    // a third user's subscription.
    for xml in [
        format!("{top}<text>Between</text>{low}"),
        format!("{top}{changed}<text>{{battery}}</text>"),
        format!("{top}{low}<text>{{battery}}</text>"),
    ] {
        error(&lab, &document(&xml), "xmb11", "0841");
    }
}

#[test]
fn multiway_neighbors_keep_live_layout_and_individual_priority() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let first = r#"<when test="{second} &lt; 3" style="flex-direction:row"><text>A {battery}</text><text>%</text></when>"#;
    let second = r#"<when test="{second} &lt; 5"><text>B</text></when>"#;
    let layout = |n, a, b| {
        format!(
            r#"<choose style="left:{n}px;top:10px;width:56px;height:60px">{a}{b}<otherwise><text>C</text></otherwise></choose>"#
        )
    };
    let a = layout(92, first, second);
    let b = layout(36, first, second);
    let c = layout(6, first, second);
    let d = build(&lab, &document(&format!("{a}{b}{c}")), "xmb10");
    assert_eq!(records(&d, 0, "condition").len(), 2);
    assert_eq!(records(&d, 0, "switch").len(), 1);
    assert_eq!(records(&d, 0, "element")[0]["x"], 6);
    assert_eq!(
        records(&d, 0, "group")
            .iter()
            .filter(|g| g["layout"].is_number())
            .count(),
        3
    );
    let change = layout(6, second, first);
    let d = build(&lab, &document(&format!("{a}{change}")), "xmb10");
    let conditions = records(&d, 0, "condition");
    let cases = records(&d, 0, "switch")[0]["cases"].as_array().unwrap();
    for second in 0..60 {
        let matching = cases.iter().position(|case| {
            case["condition"].is_null()
                || conditions.iter().any(|c| {
                    c["id"] == case["condition"] && conditions::eval_condition(c, |_| second)
                })
        });
        // The second card tests <5 before <3, unlike the first.
        assert_eq!(
            matching,
            Some(if second < 3 {
                0
            } else if second < 5 {
                3
            } else {
                8
            })
        );
    }
}

#[test]
fn editable_first_style_has_its_own_condition_capability() {
    let lab = Lab::new();
    let xml = include_str!("../../fixtures/edit.xml")
        .replace("{canvas}.jpg", "p.png")
        .replace(
            "</screen>",
            r#"<text media="(supports: conditional_editing)">Native</text>
            <text media="(lacks: conditional_editing)">Layers</text></screen>"#,
        );
    for target in velalab_watchface::targets().unwrap() {
        let native = target.conditional_groups && target.id != "xmws3";
        assert_eq!(target.conditional_editing, native, "{}", target.id);
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, &xml, target.id);
        let labels = records(&doc, 0, "system_text");
        assert_eq!(
            labels[1]["format"],
            if native { "Native" } else { "Layers" }
        );
        assert_eq!(doc["page_flags"], 2);
        assert_eq!(records(&doc, 0, "switch").len(), usize::from(native));
        assert_eq!(records(&doc, 0, "selection").len(), usize::from(!native));
        assert_eq!(records(&doc, 0, "options").len(), 1);
    }
}

#[test]
fn only_the_default_editable_screen_needs_layers_on_watch_s3() {
    let lab = Lab::new();
    let one = switch(
        "{second_ones} &lt; 5",
        r#"<image src="images/图.png"/>"#,
        r#"<image src="images/alt.png"/>"#,
    );
    let single = document(&one);
    let native = build(&lab, &single, "xmws3");
    assert_eq!(records(&native, 0, "switch").len(), 1);
    let pair = single.replace("<screen ", r#"<screen themes="One|Two" "#);
    let d = build(&lab, &pair, "xmws3");
    assert_eq!(d["format_version"], 0x900);
    assert_eq!(records(&d, 0, "selection").len(), 1);
    assert!(records(&d, 0, "switch").is_empty());
    assert_eq!(records(&d, 1, "switch").len(), 1);

    let mixed = switch(
        "{second_ones} &lt; 5 and {minute} == 0",
        "<text>A</text>",
        "<text>B</text>",
    );
    error(
        &lab,
        &pair.replace(&one, &mixed),
        "xmws3",
        "conditional_editing",
    );
    let later = pair.replace(
        &one,
        &format!(r#"<text>Clock</text><group media="(theme: Two)">{mixed}</group>"#),
    );
    let d = build(&lab, &later, "xmws3");
    assert!(records(&d, 0, "switch").is_empty());
    assert_eq!(records(&d, 1, "switch").len(), 1);

    let dim = pair.replace("</watchface>", &format!("<aod>{one}</aod></watchface>"));
    let d = build(&lab, &dim, "xmws3");
    for i in [1, 2, 3] {
        assert_eq!(records(&d, i, "switch").len(), 1);
    }
    let colors = single
        .replace("<screen ", r##"<screen colors="#FFFF00 #0000FF" "##)
        .replace(
            "</screen>",
            r#"<rect style="width:10px;height:10px;background-color:palette"/></screen>"#,
        );
    let d = build(&lab, &colors, "xmws3");
    assert_eq!(records(&d, 0, "selection").len(), 1);
    assert!(records(&d, 0, "switch").is_empty());
}

#[test]
fn conditional_activity_needs_one_continuous_stream_not_another_consumer_of_the_same_key() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let flip = "{second_ones} &lt; 5";
    let moves = switch(
        flip,
        "<text>A {steps_ones}</text>",
        "<text>B {steps}</text>",
    );
    // A goal is on a separate event channel. It cannot refresh the counter.
    for (prefix, expected) in [
        ("<text>{step_target}</text>", Some("1821")),
        ("<text>{distance_km}</text>", None),
        ("<panel><text>{exercise_progress}</text></panel>", None),
        (
            r#"<options><choice name="A" thumbnail="images/图.png"><text>{distance_km}</text></choice>
        <choice name="B" thumbnail="images/图.png"><text>{hour}</text></choice></options>"#,
            Some("0823"),
        ),
    ] {
        let xml = document(&format!("{prefix}{moves}"));
        let d = build(&lab, &xml, "xmb11");
        let signals = records(&d, 0, "selection");
        assert_eq!(signals.len(), usize::from(expected.is_some()), "{prefix}");
        if let Some(code) = expected {
            assert_eq!(signals[0]["source"], code);
        }
    }
    let driven = switch(
        "{steps} &lt; 760",
        "<text>A {steps}</text>",
        "<text>B {steps}</text>",
    );
    let d = build(&lab, &document(&driven), "xmb11");
    assert!(records(&d, 0, "selection").is_empty());
    let both = format!(
        "{moves}{}",
        switch(
            "{minute} &lt; 30",
            "<text>{distance_km}</text>",
            "<text>{stands}</text>"
        )
    );
    let d = build(&lab, &document(&both), "xmb11");
    let signals = records(&d, 0, "selection");
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0]["source"], "0823");
    let path = &records(&d, 0, "atlas")[0]["image"]["frames"][0]["path"];
    lab.cmd(&["unpack", "out/moon.face", "-o", "frames"]);
    assert_eq!(
        decoded(&lab.path("frames").join(path.as_str().unwrap())),
        (1, 1, vec![0; 4])
    );
}

#[test]
fn every_activity_key_cannot_be_temporary_at_the_same_time() {
    let lab = Lab::new();
    let mut text = String::new();
    for code in [
        "steps",
        "step_progress",
        "distance_km",
        "calories",
        "calorie_progress",
        "stands",
        "stand_progress",
        "exercise_minutes",
        "exercise_progress",
    ] {
        text.push_str(&format!("<text>{{{code}}}</text>"));
    }
    let flip = switch("{second_ones} &lt; 5", &text, "<text>Rest</text>");
    error(&lab, &document(&flip), "xmws3", "活动数据");
}

#[test]
fn two_independent_clocks_keep_their_own_actions_and_readings() {
    let lab = Lab::new();
    let xml = include_str!("../../fixtures/duet.xml").replace("{canvas}.jpg", "p.png");
    for target in velalab_watchface::targets().unwrap() {
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        if !target.conditional_groups {
            error(&lab, &xml, target.id, "条件");
            continue;
        }
        let doc = build(&lab, &xml, target.id);
        let switches = records(&doc, 0, "switch");
        assert_eq!(switches.len(), 1);
        let anchors = records(&doc, 0, "selection");
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0]["source"], "1823");
        let cases = switches[0]["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 4);
        let conditions = records(&doc, 0, "condition");
        let groups = records(&doc, 0, "group");
        let group = |id: &Value| groups.iter().find(|g| g["id"] == *id).unwrap();
        for minute in 0..10 {
            for second in 0..10 {
                let case = cases
                    .iter()
                    .find(|case| {
                        case["condition"].is_null()
                            || conditions.iter().any(|c| {
                                c["id"] == case["condition"]
                                    && conditions::eval_condition(c, |field| match field {
                                        "1911" => second,
                                        "1111" => minute,
                                        other => panic!("{other}"),
                                    })
                            })
                    })
                    .unwrap();
                let children = &group(&case["groups"][0])["children"];
                let top = group(&children[0]["target"]);
                let bottom = group(&children[3]["target"]);
                assert_eq!(
                    (children[0]["x"].as_i64(), children[3]["y"].as_i64()),
                    (Some(70), Some(89))
                );
                assert_eq!(
                    top["flags"],
                    if (3..8).contains(&second) {
                        0x1283
                    } else {
                        0x1263
                    }
                );
                assert_eq!(bottom["flags"], if minute < 5 { 0x1203 } else { 0x1453 });
            }
        }
    }
}

#[test]
fn independent_slots_do_not_restart_timed_content_or_change_a_sole_driver() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let fixed = "<text>{step_target}</text>";
    let left = switch(
        "{battery} &lt; 20",
        &format!("{fixed}<text>Low {{battery}}</text>"),
        &format!("{fixed}<text>Full {{battery}}</text>"),
    );
    let right = switch(
        "{second} &lt; 30",
        &format!("{fixed}<text>A</text>"),
        &format!("{fixed}<text>B</text>"),
    );
    let d = build(&lab, &document(&format!("{left}{right}")), "xmb11");
    assert_eq!(records(&d, 0, "switch").len(), 2);
    assert_eq!(records(&d, 0, "system_text").len(), 6);
    let right = switch(
        "{minute} &lt; 10",
        "<text>{battery}</text>",
        "<text>B</text>",
    );
    for timed in [
        r#"<animation interval-ms="250"><frame src="images/图.png"/><frame src="images/alt.png"/></animation>"#,
        r#"<text style="text-overflow:scroll">A long sentence</text>"#,
        r#"<text style="text-overflow:scroll_circular">ROTATING CAPTION</text>"#,
    ] {
        let left = switch(
            "{second} &lt; 10",
            &format!("{timed}<text>A {{battery}}</text>"),
            "<text>B</text>",
        );
        error(&lab, &document(&format!("{left}{right}")), "xmb11", "0841");
    }
    let cycle = r#"<choose><when test="{second} &lt; 10" cycle="forward">
        <panel><text>A {battery}</text></panel><panel><text>B</text></panel>
        </when><otherwise><text>C</text></otherwise></choose>"#;
    error(&lab, &document(&format!("{cycle}{right}")), "xmb11", "0841");
}

#[test]
fn intersect_clock_thresholds_before_charging_the_firmware_branch_budget() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let card = |start, field| {
        let mut xml = String::from("<choose>");
        for i in 0..6 {
            let cut = start + i * 5;
            xml += &format!(
                r#"<when test="{{{field}}} &lt; {cut}"><text>{cut} {{battery}}</text></when>"#
            );
        }
        xml.push_str("<otherwise><text>End</text></otherwise></choose>");
        xml
    };
    let a = card(1, "second");
    let b = card(3, "second");
    let c = card(3, "minute");
    let d = build(&lab, &document(&format!("{a}{b}")), "xmb10");
    assert_eq!(
        records(&d, 0, "switch")[0]["cases"]
            .as_array()
            .unwrap()
            .len(),
        13
    );
    let all = document(&format!("{a}{c}"));
    error(&lab, &all, "xmb10", "0841");
    let d = build(&lab, &all, "xmb11");
    assert_eq!(
        records(&d, 0, "switch")[0]["cases"]
            .as_array()
            .unwrap()
            .len(),
        49
    );
}

#[test]
fn goals_need_a_live_subscription_even_when_activity_is_visible() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    for (fixed, temporary, signals) in [
        ("steps", "{step_target}", "1823"),
        ("steps", "{calorie_target}", "2021"),
        ("steps", "{step_progress}", "2021"),
        ("distance_km", "{exercise_target}", "2021"),
        ("step_target", "{calorie_target}", ""),
        ("step_target", "{calorie_progress}", "0821"),
        ("stand_progress", "{steps} {calorie_target}", ""),
        ("battery", "{steps} {step_target}", "1021"),
        ("battery", "{step_progress}", "1023"),
        (
            "battery",
            "{calorie_target} {stand_target} {exercise_target} {step_target}",
            "1021",
        ),
    ] {
        let slot = switch(
            "{second} &lt; 30",
            &format!("<text>{temporary}</text>"),
            "<text>Ready</text>",
        );
        let xml = document(&format!("<text>{{{fixed}}}</text>{slot}"));
        let d = build(&lab, &xml, "xmb11");
        let found = records(&d, 0, "selection")
            .into_iter()
            .map(|s| s["source"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(found, signals, "{fixed} / {temporary}");
    }
    let gate = switch(
        "{calorie_target} &lt; 500",
        "<text>{step_target}</text>",
        "<text>End</text>",
    );
    let d = build(&lab, &document(&gate), "xmb11");
    assert!(records(&d, 0, "selection").is_empty());
    let all = [
        "step_target",
        "stand_target",
        "calorie_target",
        "exercise_target",
        "step_progress",
        "stand_progress",
        "calorie_progress",
        "exercise_progress",
    ]
    .map(|name| format!("<text>{{{name}}}</text>"))
    .concat();
    let slot = switch("{second} &lt; 30", &all, "<text>Ready</text>");
    error(&lab, &document(&slot), "xmb11", "活动目标");
}
