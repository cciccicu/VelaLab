//! Compare the emitted table-10 logic with the author's predicate.
use super::*;

fn scene(test: &str, a: &str, b: &str) -> String {
    document(&format!(
        r#"<choose style="top:80px;height:64px"><when test="{test}">{a}</when>
        <otherwise>{b}</otherwise></choose>"#
    ))
}

pub(super) fn eval_condition(c: &Value, value: impl Fn(&str) -> i32) -> bool {
    let join = |value: &Value, items: Vec<bool>| {
        if value["all"].as_bool().unwrap() {
            !items.contains(&false)
        } else {
            items.contains(&true)
        }
    };
    let row = |r: &Value| {
        let compare = |cmp: &Value| {
            let x = value(cmp["source"].as_str().unwrap());
            let n = cmp["value"].as_i64().unwrap() as i32;
            match cmp["operator"].as_str().unwrap() {
                "<" => x < n,
                "<=" => x <= n,
                "==" => x == n,
                ">" => x > n,
                ">=" => x >= n,
                op => panic!("{op}"),
            }
        };
        let parts = r["comparisons"].as_array().unwrap();
        assert!((1..=16).contains(&parts.len()));
        join(r, parts.iter().map(compare).collect())
    };
    join(c, c["terms"].as_array().unwrap().iter().map(row).collect())
}

#[test]
fn parentheses_and_inequalities_choose_an_exact_compact_native_table() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let check = |test: &str, expected: fn(i32) -> bool, rows: usize| {
        let xml = scene(
            &test.replace('$', "{second_ones}"),
            "<text>A</text>",
            "<text>B</text>",
        );
        let d = build(&lab, &xml, "xmb10");
        let c = records(&d, 0, "condition")[0];
        assert_eq!(c["terms"].as_array().unwrap().len(), rows);
        for x in -1..=12 {
            let actual = eval_condition(c, |source| {
                assert_eq!(source, "1911");
                x
            });
            assert_eq!(actual, expected(x), "{test} at {x}");
        }
    };
    check(
        "($ &lt; 3 or $ >= 7) and $ != 1",
        |x| !(3..7).contains(&x) && x != 1,
        2,
    );
    check(
        "$ >= 2 and $ &lt; 4 or $ == 7 or $ == 9",
        |x| (2..4).contains(&x) || matches!(x, 7 | 9),
        2,
    );
    check(
        "(($>=1 and $&lt;=7) and ($!=4))",
        |x| (1..=7).contains(&x) && x != 4,
        2,
    );
    check(
        "$ == 3 or ($ == 5 or $ == 6) and $ &lt;= 5",
        |x| matches!(x, 3 | 5),
        2,
    );
    let all = |n: usize, op: &str| (0..n).map(|i| format!("$ {op} {i}")).collect::<Vec<_>>();
    check(&all(14, "!=").join(" and "), |x| !(0..14).contains(&x), 14);
    check(&all(17, ">=").join(" and "), |x| x >= 16, 2);
    check(&all(33, "==").join(" or "), |x| (0..33).contains(&x), 3);
}

#[test]
fn selectors_and_native_conditions_share_the_same_expression_grammar() {
    let lab = Lab::new();
    let xml = scene(
        "({second_ones} &lt; 3 or {second_ones} >= 7) and {second_ones} != 1",
        r#"<image src="images/图.png"/>"#,
        r#"<image src="images/alt.png"/>"#,
    );
    lab.set_preview(192, 490);
    let d = build(&lab, &xml, "xmb9");
    assert!(records(&d, 0, "condition").is_empty());
    assert_eq!(
        records(&d, 0, "selection")[0]["values"],
        json!([i32::MIN, 1, 2, 3, 7, i32::MAX])
    );
    for (test, why) in [
        ("({second} == 2", "右括号"),
        ("{second} == 2)", "括号"),
        ("() or {second} == 1", "整数比较"),
        ("{second} == 2 and", "整数比较"),
        ("{second} == 2 ({second} == 1)", "逻辑运算符"),
        ("({second} == 2 or {month} == 2)", "多个数据源"),
    ] {
        error(
            &lab,
            &scene(
                test,
                r#"<image src="images/图.png"/>"#,
                r#"<image src="images/alt.png"/>"#,
            ),
            "xmb9",
            why,
        );
    }
}

#[test]
fn slot_capacities_match_target_queries_and_compile_time_media() {
    let lab = Lab::new();
    let xml = document(
        r#"<text media="(min-positions: 15)">Positions</text>
    <text media="(min-positions: 16)">Lost</text>
    <text media="(min-branches: 1)">Native</text>
    <text media="(min-branches: 33) and (min-choices: 128)">Large</text>
    <text media="(min-choices: 129)">Early</text>"#,
    );
    for t in velalab_watchface::targets().unwrap() {
        let (expected, choices) = match t.id {
            "xmb8p" | "xmb9" | "xmb9p" | "xmrw4" => (0, 255),
            "xmrw5" => (0, 32),
            "xmb10p" | "xmb11" | "xmb11nfc" | "xmrw6" | "xmws5" | "xmws541" => (128, 128),
            _ => (32, 32),
        };
        assert_eq!(
            (t.max_branches, t.max_choices, t.max_positions),
            (expected, choices, 15),
            "{}",
            t.id
        );
        lab.set_preview(t.profile.canvas.0.into(), t.profile.canvas.1.into());
        let d = build(&lab, &xml, t.id);
        let count =
            1 + usize::from(expected > 0) + usize::from(expected > 32) + usize::from(choices > 128);
        assert_eq!(records(&d, 0, "system_text").len(), count, "{}", t.id);
    }
    error(&lab, &xml.replace("15", "3px"), "xmb10", "需要整数数量");
}

#[test]
fn overflow_can_use_layers_without_downgrading_other_slots() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let mk = |n: usize, last: &str| {
        let mut body = String::from(r#"<choose style="top:170px">"#);
        for i in 0..n - 1 {
            body +=
                &format!(r#"<when test="{{second}} == {i}"><image src="images/图.png"/></when>"#);
        }
        body += &format!("<otherwise>{last}</otherwise></choose>");
        body += r#"<choose><when test="{hour} &lt; 12"><text>AM</text></when><otherwise><text>PM</text></otherwise></choose>"#;
        document(&body)
    };
    for (id, n) in [("xmb10", 32), ("xmb11", 128)] {
        let native = build(&lab, &mk(n, "<text>END</text>"), id);
        assert_eq!(records(&native, 0, "switch").len(), 2);
        let layers = build(&lab, &mk(n + 1, r#"<image src="images/alt.png"/>"#), id);
        assert_eq!(records(&layers, 0, "switch").len(), 1);
        assert_eq!(records(&layers, 0, "condition").len(), 1);
        let selectors = records(&layers, 0, "selection");
        assert_eq!(selectors.len(), 1);
        assert_eq!(selectors[0]["values"], json!([i32::MIN, 0, n, i32::MAX]));
        error(
            &lab,
            &mk(n + 1, "<text>END</text>"),
            id,
            &format!("最多支持 {n} 个分支"),
        );
    }
    let test = (0..33)
        .map(|i| format!("{{second}} != {i}"))
        .collect::<Vec<_>>()
        .join(" and ");
    let many = scene(&test, "<text>Yes</text>", "<text>No</text>");
    error(&lab, &many, "xmb10", "最多 32 行");
    let wide = build(&lab, &many, "xmb11");
    assert_eq!(
        records(&wide, 0, "condition")[0]["terms"]
            .as_array()
            .unwrap()
            .len(),
        33
    );
}

#[test]
fn editable_positions_and_choices_are_limited_by_the_actual_reader() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let menu = |n: usize, k: usize| {
        let positions = (0..k)
            .map(|i| format!(r#"<position style="top:{i}px"/>"#))
            .collect::<String>();
        let choices=(0..n).map(|i|format!(r#"<choice name="Choice{i}" thumbnail="images/图.png"><text>{i}</text></choice>"#)).collect::<String>();
        document(&format!("<options>{positions}{choices}</options>"))
    };
    let d = build(&lab, &menu(1, 15), "xmb10");
    assert_eq!(
        records(&d, 0, "options")[0]["positions"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
    error(&lab, &menu(1, 16), "xmb10", "可选位置超过 15");
    for (id, n) in [("xmb10", 32), ("xmb11", 128)] {
        let d = build(&lab, &menu(n, 0), id);
        assert_eq!(records(&d, 0, "group").len(), n);
        error(&lab, &menu(n + 1, 0), id, &format!("最多支持 {n} 个候选项"));
    }
}

#[test]
fn state_layers_keep_a_shared_clock_panel_and_shifted_tap_area() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    let xml = include_str!("../../fixtures/card.xml")
        .replace("images/{canvas}.jpg", "images/p.png")
        .replace("alarm", "timer")
        .replace(
            "{battery}</text>",
            "{battery}</text><panel><text>{second}</text></panel>",
        );
    let d = build(&lab, &xml, "xmb9");
    assert_eq!(d["format_version"], 0x800);
    assert!(records(&d, 0, "switch").is_empty());
    assert_eq!(records(&d, 0, "selection").len(), 1);
    assert_eq!(records(&d, 0, "system_text").len(), 3);
    let groups = records(&d, 0, "group");
    let area = groups.iter().find(|g| g["flags"] == 0x1263).unwrap();
    assert_eq!(area["width"], 60);
    assert_eq!(area["height"], 40);
    let elements = records(&d, 0, "element");
    let hit = elements.iter().find(|e| e["target"] == area["id"]).unwrap();
    assert_eq!(hit["x"], 95);
    assert_eq!(hit["y"], 145);
    for invalid in [
        xml.replacen("timer", "alarm", 1),
        xml.replacen("95px", "97px", 1),
        xml.replacen("{second}", "{minute}", 1),
    ] {
        error(&lab, &invalid, "xmb9", "点击动作");
    }
    let clock = xml.replace("{battery}", "{hour}");
    let d = build(&lab, &clock, "xmb9");
    assert_eq!(records(&d, 0, "system_text").len(), 3);
}

fn cycling_xml(order: &str, first: &str, last: &str) -> String {
    document(&format!(
        r#"<choose style="left:14px;top:140px;width:184px;height:180px">
    <when test="{{second_ones}} &lt; 5" cycle="{order}" style="left:10px;top:10px">
        {first}
    </when>
    <otherwise>{last}</otherwise>
    </choose>"#
    ))
}

#[test]
fn a_cycle_uses_one_condition_and_all_its_offset_panels_in_order() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml=cycling_xml("forward",
      r#"<panel action="timer" style="width:128px;height:56px"><text>A {battery}</text></panel>
      <panel action="alarm" style="left:18px;top:24px;width:128px;height:56px"><text>B {battery}</text></panel>
      <panel style="left:36px;top:48px;flex-direction:row"><text>C {battery}</text></panel>"#,
      r#"<panel><text>Rest</text></panel><panel><text>Walk</text></panel>"#)
       .replace("<otherwise>",r#"<otherwise cycle="reverse">"#);
    let d = build(&lab, &xml, "xmb10");
    let records_by_id = records(&d, 0, "group");
    let group = |id: &Value| records_by_id.iter().find(|r| r["id"] == *id).unwrap();
    let switch = records(&d, 0, "switch")[0];
    assert_eq!(records(&d, 0, "condition").len(), 1);
    assert_eq!(switch["bytes"], 4 + 2 * 8 + 5 * 4);
    let cases = &switch["cases"];
    assert_eq!(cases[0]["mode"], 0);
    assert_eq!(cases[1]["mode"], 1);
    assert_eq!(cases[1]["condition"], Value::Null);
    assert_eq!(cases[1]["groups"].as_array().unwrap().len(), 2);
    let targets = &cases[0]["groups"];
    assert_eq!(targets.as_array().unwrap().len(), 3);
    for (i, (x, y, flag)) in [(10, 10, 0x1263), (28, 34, 0x1283)].into_iter().enumerate() {
        let hit = &group(&targets[i])["children"][0];
        assert_eq!(hit["x"], x);
        assert_eq!(hit["y"], y);
        let area = group(&hit["target"]);
        assert_eq!(area["flags"], flag);
        assert_eq!(area["width"], 128);
        assert_eq!(area["height"], 56);
    }
    let flex = &group(&targets[2])["children"][0];
    assert!(group(&flex["target"])["layout"].is_number());

    // Check the exact variable-length row layout and inverse reader.
    let p = lab.path("out/moon.face");
    let bytes = lab.read("out/moon.face");
    let offset = switch["offset"].as_u64().unwrap() as usize;
    assert_eq!(bytes[offset..offset + 4], [2, 0, 0x70, 0]);
    assert_eq!(bytes[offset + 8..offset + 12], [3, 0, 0, 0]);
    assert_eq!(bytes[offset + 24..offset + 32], [0, 0, 0, 0, 2, 0, 1, 0]);
    for (field, value) in [(8, 0), (8, 2), (10, 3), (19, 10), (28, 3)] {
        let mut invalid = bytes.clone();
        invalid[offset + field] = value;
        lab.write("out/moon.face", invalid);
        assert!(inspect(&p).is_err(), "bad field {field}");
    }
}

#[test]
fn cycle_capacity_is_per_arm_and_media_filtering_precedes_validation() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let panels = r#"<panel><text>{second}</text></panel>"#;
    let cycle = |n: usize| cycling_xml("random", &panels.repeat(n), "<text>Stop</text>");
    for (id, n) in [("xmb10", 32), ("xmb11", 128)] {
        let d = build(&lab, &cycle(n), id);
        let row = &records(&d, 0, "switch")[0]["cases"][0];
        assert_eq!(row["mode"], 2);
        assert_eq!(row["groups"].as_array().unwrap().len(), n);
        error(&lab, &cycle(n + 1), id, &format!("最多轮换 {n}"));
    }
    let masked = cycle(2).replacen("<panel>", r#"<panel media="(min-branches: 33)">"#, 1);
    error(&lab, &masked, "xmb10", "至少需要两个 panel");
    build(&lab, &masked, "xmb11");
    for (from, to, why) in [
        ("random", "bad", "forward"),
        ("cycle=", r#"action="timer" cycle="#, "各个 panel"),
        ("<panel>", "<text>Hi</text><panel>", "只能包含 panel"),
    ] {
        error(&lab, &cycle(2).replacen(from, to, 1), "xmb10", why);
    }
    lab.set_preview(192, 490);
    error(&lab, &cycle(2), "xmb9", "cycle 轮换需要原生条件组");
}

#[test]
fn a_random_choice_keeps_one_index_for_every_visual_layer() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let item = |ch| format!("<text>{ch}</text><text>{{battery}}</text><text>{ch}</text>");
    let choices = format!("<panel>{}</panel><panel>{}</panel>", item('A'), item('B'));
    let xml =
        cycling_xml("random", &choices, &item('X')).replace("left:10px;top:10px", "left:0;top:0");
    let d = build(&lab, &xml, "xmb11");
    assert_eq!(records(&d, 0, "switch").len(), 1);
    let duplicate = xml.replace("<choose ", "<text>{battery}</text><choose ");
    error(&lab, &duplicate, "xmb11", "随机轮换不能分拆");
    let deterministic = build(&lab, &duplicate.replace("random", "reverse"), "xmb11");
    assert_eq!(records(&deterministic, 0, "switch").len(), 2);
    for s in records(&deterministic, 0, "switch") {
        assert_eq!(s["cases"][0]["mode"], 1);
        assert_eq!(s["cases"][0]["groups"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn s3_reserves_only_the_length_its_fixed_stride_preflight_requires() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    let panels = "<panel><text>A</text></panel>".repeat(3);
    let cycle = format!(
        r#"<choose>
    <when test="{{second}} == 1" cycle="forward">{panels}</when>
    <otherwise cycle="reverse">{panels}</otherwise>
    </choose>"#
    );
    let cycles = document(&cycle.repeat(3));
    let mut many = String::from("<choose>");
    for i in 0..31 {
        many += &format!(r#"<when test="{{second}} == {i}"><text>{i}</text></when>"#);
    }
    let many = document(&format!(
        "{many}<otherwise><text>End</text></otherwise></choose>"
    ));
    for (xml, raw, lengths) in [
        (&cycles, 44usize, vec![44, 52, 76]),
        (&many, 388, vec![940]),
    ] {
        let normal = build(&lab, xml, "xmws4");
        let original = lab.read("out/moon.face");
        let s3 = build(&lab, xml, "xmws3");
        let mut bytes = lab.read("out/moon.face");
        let slots = records(&s3, 0, "switch");
        assert_eq!(slots.len(), lengths.len());
        for (i, row) in slots.iter().enumerate() {
            let portable = records(&normal, 0, "switch")[i];
            assert_eq!(portable["bytes"], raw);
            assert_eq!(row["bytes"], lengths[i]);
            assert_eq!(row["cases"], portable["cases"]);
            let base = portable["offset"].as_u64().unwrap() as usize;
            let at = row["offset"].as_u64().unwrap() as usize;
            assert_eq!(original[base..base + raw], bytes[at..at + raw]);
            assert!(bytes[at + raw..at + lengths[i]].iter().all(|&b| b == 0));
            if lengths[i] > raw {
                bytes[at + raw] = 1;
            }
        }
        lab.write("out/moon.face", bytes);
        assert!(inspect(&lab.path("out/moon.face")).is_err());
    }
}
