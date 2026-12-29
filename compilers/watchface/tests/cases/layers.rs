//! State selectors must keep both the branch decision and the frame
//! selected within that branch, including the separate no-reading case.
use super::*;

fn colors(lab: &Lab) {
    for (i, color) in INK.into_iter().enumerate() {
        lab.frame(&format!("c{i}.png"), 8, 10, color);
    }
}
const INK: [[u8; 4]; 5] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [255, 255, 0, 255],
    [255, 255, 255, 255],
];

fn pixels(lab: &Lab, d: &Value, sel: &Value, ink: &[Option<usize>]) {
    let list = records(d, 0, "atlas")
        .into_iter()
        .find(|a| a["id"] == sel["atlas"])
        .unwrap();
    let frames = list["image"]["frames"].as_array().unwrap();
    assert_eq!(frames.len(), ink.len());
    for (frame, index) in frames.iter().zip(ink) {
        let (_, _, rgba) = decoded(&lab.path("paint").join(frame["path"].as_str().unwrap()));
        let color = index.map_or([0; 4], |i| INK[i]);
        assert!(
            rgba.chunks_exact(4).all(|px| px == color),
            "{frame} {:?}",
            &rgba[..4]
        );
    }
}

#[test]
fn branch_thresholds_intersect_sparse_values_and_missing_at_the_same_pixel() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    colors(&lab);
    let xml = document(
        r#"
      <choose style="top:60px;left:6px">
        <when test="{humidity} &lt; 20">
          <atlas value="{humidity}">
            <frame at="3" src="images/c0.png"/>
            <frame at="12" src="images/c1.png"/>
            <frame at="22" src="images/c2.png"/>
            <missing src="images/c2.png"/>
          </atlas>
        </when>
        <otherwise>
          <atlas value="{humidity}">
            <frame value="8" src="images/c0.png"/>
            <frame value="55" src="images/c3.png"/>
            <default src="images/c1.png"/>
            <missing src="images/c4.png"/>
          </atlas>
        </otherwise>
      </choose>"#,
    );
    let d = build(&lab, &xml, "xmb9");
    let frames = records(&d, 0, "selection");
    assert_eq!(frames.len(), 1);
    let row = frames[0];
    assert_eq!(row["source"], "2831");
    assert_eq!(row["values"], json!([i32::MIN, 12, 55, 56, i32::MAX]));
    assert_eq!(row["missing_frame"], 4);
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    pixels(
        &lab,
        &d,
        row,
        &[Some(0), Some(1), Some(3), Some(1), Some(4)],
    );
    // A native page retains two normal selectors. S3 has to use the
    // same state fallback as Band 9 for the current weather.
    lab.set_preview(466, 466);
    let wide = build(&lab, &xml, "xmws4");
    assert_eq!(records(&wide, 0, "switch").len(), 1);
    assert_eq!(records(&wide, 0, "selection").len(), 2);
    let fallback = build(&lab, &xml, "xmws3");
    assert!(records(&fallback, 0, "switch").is_empty());
    assert_eq!(
        records(&fallback, 0, "selection")[0]["values"],
        row["values"]
    );
}

#[test]
fn ordinal_and_rotated_layers_retain_their_origin_interval_and_hidden_frame() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    colors(&lab);
    let xml = document(
        r#"
      <choose style="left:20px;top:110px;width:150px;height:40px">
        <when test="{minute} &lt; 5" style="left:6px;top:3px">
          <atlas value="{minute}" style="left:3px">
            <frame src="images/c0.png"/><frame src="images/c1.png"/>
          </atlas>
        </when>
        <otherwise style="left:32px">
          <atlas value="{minute}" hide-missing="true" refresh-ms="250" style="rotate:90deg;transform-origin:0 0">
            <frame value="12" src="images/c3.png"/><default src="images/c4.png"/>
          </atlas>
        </otherwise>
      </choose>"#,
    );
    let d = build(&lab, &xml, "xmb9p");
    let rows = records(&d, 0, "selection");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["values"], json!([i32::MIN, 1, 5, i32::MAX]));
    assert_eq!(rows[1]["values"], json!([i32::MIN, 5, 12, 13, i32::MAX]));
    assert_eq!(rows[1]["angle_degrees"], 90);
    assert_eq!(rows[1]["interval_ms"], 250);
    let positions = records(&d, 0, "element");
    assert_eq!(positions[0]["x"], 29);
    assert_eq!(positions[0]["y"], 113);
    assert_eq!(positions[1]["x"], 52);
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    pixels(&lab, &d, rows[0], &[Some(0), Some(1), None, None]);
    pixels(&lab, &d, rows[1], &[None, Some(4), Some(3), Some(4), None]);
    error(
        &lab,
        &xml.replacen("value=\"{minute}\"", "value=\"{hour}\"", 1),
        "xmb9p",
        "点击动作",
    );
    lab.frame("c1.png", 8, 13, INK[1]);
    error(&lab, &xml, "xmb9p", "每帧");
}

// Use alpha as a stable glyph ID even with RGB565 artwork. Read the
// emitted element origins and decoded bitmap lists, without assuming
// which cells share a list or have been split by position.
fn sample_layers(lab: &Lab, d: &Value, folder: &str) -> impl Fn(i32) -> Vec<(i64, u8)> + use<> {
    lab.cmd(&["unpack", "out/moon.face", "-o", folder]);
    let elements = records(d, 0, "element");
    let lists = records(d, 0, "atlas");
    let tracks = records(d, 0, "selection")
        .into_iter()
        .map(|sel| {
            let elem = elements.iter().find(|e| e["target"] == sel["id"]).unwrap();
            let origin = elem["x"].as_i64().unwrap();
            let atlas = lists.iter().find(|a| a["id"] == sel["atlas"]).unwrap();
            let frames = atlas["image"]["frames"].as_array().unwrap();
            let cuts = sel["values"].as_array().unwrap();
            assert!(cuts.is_empty() || frames.len() == cuts.len());
            let states = frames
                .iter()
                .enumerate()
                .map(|(index, f)| {
                    let (_, _, rgba) = decoded(&lab.path(folder).join(f["path"].as_str().unwrap()));
                    let from = if !cuts.is_empty() {
                        cuts[index].as_i64().unwrap() as i32
                    } else if sel["missing_frame"] == index {
                        i32::MAX
                    } else {
                        index as i32
                    };
                    (from, rgba[3])
                })
                .collect::<Vec<_>>();
            (origin, states)
        })
        .collect::<Vec<_>>();
    move |n| {
        let mut shown = vec![];
        for (x, states) in &tracks {
            let i = states.partition_point(|&(start, _)| start <= n);
            let alpha = states[i - 1].1;
            if alpha != 0 {
                shown.push((*x, alpha));
            }
        }
        shown
    }
}

#[test]
fn every_percent_and_missing_match_alignment_padding_tracking_and_unit() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    for v in 0..=9 {
        lab.frame(&format!("a{v}.png"), 8, 10, [255, 255, 255, v + 10]);
        lab.frame(&format!("b{v}.png"), 8, 10, [255, 255, 255, v + 20]);
    }
    lab.frame("minus.png", 8, 10, [255, 255, 255, 30]);
    lab.frame("unit.png", 5, 10, [255, 255, 255, 31]);
    let xml = document(
        r#"
      <choose style="left:10px;top:146px;width:168px;height:36px">
        <when test="{humidity} &lt; 20" style="left:8px">
          <digits value="{humidity}" cells="2" leading-zero="true" src="images/a{digit}.png" style="letter-spacing:1px"/>
        </when>
        <otherwise>
          <digits value="{humidity}" cells="3" src="images/b{digit}.png" minus="images/minus.png" unit="images/unit.png"
             style="left:16px;width:100px;letter-spacing:-1px;text-align:center"/>
        </otherwise>
      </choose>"#,
    );
    let d = build(&lab, &xml, "xmb9");
    assert!(records(&d, 0, "digits").is_empty());
    assert!(records(&d, 0, "switch").is_empty());
    let at = sample_layers(&lab, &d, "full");
    for value in 0u8..=100 {
        let actual = at(value.into());
        if value < 20 {
            assert_eq!(
                actual,
                [(18, 10 + value / 10), (27, 10 + value % 10)],
                "{value}"
            );
        } else {
            let length = if value < 100 { 2 } else { 3 };
            let left = 76 - (7 * length + 5) / 2;
            let mut expected = value
                .to_string()
                .bytes()
                .enumerate()
                .map(|(i, d)| (left + i as i64 * 7, 20 + d - b'0'))
                .collect::<Vec<_>>();
            expected.push((left + length * 7, 31));
            assert_eq!(actual, expected, "{value}");
        }
    }
    assert_eq!(at(i32::MAX), [(67, 30), (74, 30), (81, 31)]);
    let hidden = build(
        &lab,
        &xml.replace("unit=", r#"hide-missing="true" unit="#),
        "xmb9",
    );
    let hide = sample_layers(&lab, &hidden, "hidden");
    assert!(hide(i32::MAX).is_empty());
    for v in 0..=100 {
        assert_eq!(hide(v), at(v));
    }
    error(
        &lab,
        &xml.replace("cells=\"3\"", "cells=\"2\""),
        "xmb9",
        "100 超过 2 格",
    );
    error(&lab, &xml.replace("humidity", "steps"), "xmb9", "取值范围");
}

#[test]
fn charge_keeps_native_digit_runs_when_possible_and_uses_local_glyphs_elsewhere() {
    let lab = Lab::new();
    let xml = include_str!("../../fixtures/charge.xml")
        .replace("images/{canvas}.jpg", "images/p.png");
    lab.write("src/fonts/Dial.ttf", FONT);
    for target in velalab_watchface::targets().unwrap() {
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let d = build(&lab, &xml, target.id);
        if target.conditional_groups {
            assert_eq!(records(&d, 0, "digits").len(), 4);
            assert_eq!(records(&d, 0, "condition").len(), 2);
            assert!(records(&d, 0, "selection").is_empty());
        } else {
            assert!(records(&d, 0, "digits").is_empty());
            assert!(records(&d, 0, "condition").is_empty());
            let selectors = records(&d, 0, "selection");
            assert_eq!(
                selectors.iter().filter(|r| r["source"] == "1911").count(),
                2
            );
            assert!(
                selectors
                    .iter()
                    .any(|r| r["source"] == "0841" && r["values"].as_array().unwrap().len() > 80)
            );
            assert!(selectors.iter().all(|r| r["missing_frame"].is_number()));
        }
    }
}

#[test]
fn a_global_palette_must_not_tint_the_low_battery_warning() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    lab.write("src/fonts/Dial.ttf", FONT);
    let xml = include_str!("../../fixtures/charge.xml")
        .replace(
            r#"<screen preview="images/{canvas}.jpg""#,
            r##"<screen colors="#56eacb #f2b756" preview="images/p.png""##,
        )
        .replace("#56eacb;", "palette;");
    let d = build(&lab, &xml, "xmb8p");
    let lists = records(&d, 0, "atlas");
    let mut fixed = false;
    let mut tinted = false;
    for r in records(&d, 0, "selection") {
        if r["source"] != "0841" {
            continue;
        }
        let list = lists.iter().find(|a| a["id"] == r["atlas"]).unwrap();
        let changes = r["values"].as_array().unwrap();
        if list["image"]["compression"] == 5 {
            tinted = true;
            assert!(changes[1].as_i64().unwrap() >= 20);
        } else {
            fixed = true;
            assert!(changes[changes.len() - 2].as_i64().unwrap() <= 20);
        }
    }
    assert!(fixed && tinted);
}

#[test]
fn ordinal_no_data_slot_never_steals_a_high_reading() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    colors(&lab);
    let mut xml = String::new();
    for (field, count, offset, missing) in [
        ("minute_tens", 6, 0, true),
        ("minute_tens", 5, 0, true),
        ("minute_tens", 6, 1, true),
        ("steps", 6, 0, true),
        ("steps", 6, 0, false),
        ("humidity", 101, 0, true),
    ] {
        xml.push_str(&format!(r#"<atlas value="{{{field}}}">"#));
        for i in 0..count {
            xml.push_str(&format!(
                r#"<frame at="{}" src="images/c{}.png"/>"#,
                i + offset,
                i % 4
            ));
        }
        if missing {
            xml.push_str(r#"<missing src="images/c4.png"/>"#);
        }
        xml.push_str("</atlas>");
    }
    let doc = build(&lab, &document(&xml), "xmb9");
    let rows = records(&doc, 0, "selection");
    assert_eq!(rows.len(), 6);
    for (i, missing) in [(0, Some(6)), (4, None), (5, Some(101))] {
        assert_eq!(rows[i]["bytes"], 16);
        assert_eq!(rows[i]["values"], json!([]));
        assert_eq!(rows[i]["missing_frame"], json!(missing));
    }
    assert_eq!(rows[1]["values"], json!([0, 1, 2, 3, 4, i32::MAX]));
    assert_eq!(rows[2]["values"], json!([1, 2, 3, 4, 5, 6, i32::MAX]));
    assert_eq!(rows[3]["values"], json!([0, 1, 2, 3, 4, 5, i32::MAX]));
}

#[test]
fn periodic_images_repeat_only_inside_the_reading_domain_and_keep_missing_separate() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    colors(&lab);
    let xml = document(
        r#"
      <atlas value="{second_ones}" period="4">
        <frame src="images/c0.png"/>
        <frame src="images/c1.png"/>
        <frame src="images/c2.png"/>
        <missing src="images/c4.png"/>
      </atlas>
      <atlas value="{minute_ones}" period="5" hide-missing="true">
        <frame at="0" src="images/c0.png"/>
        <frame at="1" src="images/c1.png"/>
        <frame at="4" src="images/c3.png"/>
      </atlas>
      <choose>
        <when test="{second_tens} &lt; 5">
          <atlas value="{second_tens}" period="2">
            <frame src="images/c2.png"/><frame src="images/c3.png"/>
          </atlas>
        </when>
        <otherwise><image src="images/c4.png"/></otherwise>
      </choose>"#,
    );
    let doc = build(&lab, &xml, "xmb9");
    let rows = records(&doc, 0, "selection");
    assert_eq!(rows.len(), 3);
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    assert_eq!(rows[0]["source"], "1911");
    assert_eq!(rows[0]["values"], json!([0, 2, 3, 4, 6, 7, 8, i32::MAX]));
    pixels(
        &lab,
        &doc,
        rows[0],
        &[
            Some(0),
            Some(1),
            Some(2),
            Some(0),
            Some(1),
            Some(2),
            Some(0),
            Some(4),
        ],
    );
    assert_eq!(rows[1]["values"], json!([0, 1, 4, 5, 6, 9, i32::MAX]));
    pixels(
        &lab,
        &doc,
        rows[1],
        &[Some(0), Some(1), Some(3), Some(0), Some(1), Some(3), None],
    );
    assert_eq!(rows[2]["source"], "1A11");
    assert_eq!(
        rows[2]["values"],
        json!([i32::MIN, 1, 2, 3, 4, 5, i32::MAX])
    );
    pixels(
        &lab,
        &doc,
        rows[2],
        &[
            Some(2),
            Some(3),
            Some(2),
            Some(3),
            Some(2),
            Some(4),
            Some(4),
        ],
    );
}

#[test]
fn periodic_text_preserves_generated_frames_across_wrap_and_screen_modes() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    let text = r#"<text value="{minute}" period="12" style="font-family:Dial; font-size:20px; height:40px">
        <frame>AM</frame><frame>PM</frame><frame>:</frame>
    </text>"#;
    let xml = document(text).replace(
        "</watchface>",
        &format!(
            r#"<aod>{text}</aod>
        <style>@font-face {{font-family:Dial;src:url("fonts/Dial.ttf")}}</style></watchface>"#
        ),
    );
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    for page in [0, 1] {
        let sel = records(&doc, page, "selection")[0];
        assert_eq!(sel["source"], "1011");
        assert_eq!(sel["values"], json!((0..60).step_by(4).collect::<Vec<_>>()));
        let frames = records(&doc, page, "atlas")[0]["image"]["frames"]
            .as_array()
            .unwrap();
        assert_eq!(frames.len(), 15);
        let data: Vec<_> = frames
            .iter()
            .map(|f| decoded(&lab.path("paint").join(f["path"].as_str().unwrap())))
            .collect();
        assert_ne!(data[0], data[1]);
        assert_ne!(data[1], data[2]);
        for (i, word) in data.iter().enumerate() {
            assert_eq!(word, &data[i % 3]);
        }
    }
}

#[test]
fn periodic_states_reject_unused_frames_and_unbounded_sources() {
    let lab = Lab::new();
    let xml = document(
        r#"<atlas value="{minute_ones}" period="5">
        <frame at="0" src="images/图.png"/>
        <frame at="1" src="images/alt.png"/>
    </atlas>"#,
    );
    for (a, b, why) in [
        ("minute_ones", "steps", "已知上限"),
        ("minute_ones", "temperature", "已知上限"),
        (r#"period="5""#, r#"period="0""#, "2..10"),
        (r#"period="5""#, r#"period="11""#, "2..10"),
        (r#"at="0""#, r#"at="1""#, "从 0"),
        (r#"at="1""#, r#"at="5""#, "小于 5"),
        (r#"at="1""#, "", "逐帧"),
        (r#"at="1""#, r#"value="1""#, "精确匹配"),
    ] {
        error(&lab, &xml.replace(a, b), "xmws3", why);
    }
}

#[test]
fn decimal_columns_share_one_bounded_sample_in_conditions_and_displays() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    for value in 0..=9 {
        lab.frame(&format!("a{value}.png"), 8, 10, [255, 255, 255, 10 + value]);
        lab.frame(&format!("b{value}.png"), 8, 10, [255, 255, 255, 20 + value]);
    }
    let xml = document(
        r#"
    <choose style="left:30px;top:122px">
      <when test="{second_tens} == 3 and {second_ones} &lt; 5">
        <digits value="{second}" cells="2" src="images/a{digit}.png"/>
      </when>
      <when test="{second_ones} &lt; 5">
        <digits value="{second_tens}" cells="1" src="images/b{digit}.png"/>
        <digits value="{second_ones}" cells="1" src="images/a{digit}.png" style="left:8px"/>
      </when>
      <otherwise>
        <digits value="{second}" cells="2" leading-zero="true" src="images/b{digit}.png"/>
      </otherwise>
    </choose>"#,
    );
    let d = build(&lab, &xml, "xmb9");
    assert!(records(&d, 0, "condition").is_empty());
    assert!(
        records(&d, 0, "selection")
            .iter()
            .all(|sel| sel["source"] == "1811")
    );
    let frames = sample_layers(&lab, &d, "seconds");
    for n in 0u8..60 {
        let tens = if (30..35).contains(&n) { 10 } else { 20 };
        let ones = if n % 10 < 5 { 10 } else { 20 };
        assert_eq!(
            frames(n.into()),
            [(30, tens + n / 10), (38, ones + n % 10)],
            "{n}"
        );
    }
    assert_eq!(frames(i32::MAX), [(30, 20)]);
    error(
        &lab,
        &xml.replace("second_tens", "minute_tens"),
        "xmb9",
        "多个数据源",
    );
    error(&lab, &xml.replace("second", "steps"), "xmb9", "多个数据源");
    error(&lab, &xml.replace("== 3", "== 6"), "xmb9", "不会匹配");
}

#[test]
fn projected_atlas_thresholds_repeat_for_each_decade_and_keep_missing_separate() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    for value in 1..=5 {
        lab.frame(&format!("a{value}.png"), 8, 10, [255, 255, 255, value * 20]);
    }
    let xml = document(
        r#"
    <choose style="left:12px;top:150px">
      <when test="{minute} &lt; 30">
        <atlas value="{minute_ones}">
          <frame at="0" src="images/a1.png"/>
          <frame at="6" src="images/a2.png"/>
        </atlas>
      </when>
      <otherwise>
        <atlas value="{minute_tens}">
          <frame value="4" src="images/a3.png"/>
          <default src="images/a4.png"/>
          <missing src="images/a5.png"/>
        </atlas>
      </otherwise>
    </choose>"#,
    );
    let d = build(&lab, &xml, "xmb9");
    assert_eq!(records(&d, 0, "selection")[0]["source"], "1011");
    let at = sample_layers(&lab, &d, "minutes");
    for n in 0..60 {
        let alpha = match n {
            0..30 if n % 10 < 6 => 20,
            0..30 => 40,
            40..50 => 60,
            _ => 80,
        };
        assert_eq!(at(n), [(12, alpha)], "{n}");
    }
    assert_eq!(at(i32::MAX), [(12, 100)]);
    lab.set_preview(212, 520);
    let native = build(&lab, &xml, "xmb11");
    assert_eq!(records(&native, 0, "condition").len(), 1);
    assert_eq!(
        records(&native, 0, "selection")
            .iter()
            .map(|r| r["source"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["1111", "1211"]
    );
}
