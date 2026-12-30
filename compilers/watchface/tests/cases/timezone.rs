//! A city picker is a table-8 slot. It can follow the device position
//! menu but has no choices for the editor to display.
use super::*;

#[test]
fn timezone_card_and_calendar_fallback_match_target_and_field_queries() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    let xml = include_str!("../../fixtures/zone.xml").replace("{canvas}.jpg", "p.png");
    let fields = lab.cmd(&["sources"]);
    let city = fields
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["code"] == "4014")
        .unwrap();
    let names = city["abbreviations"].as_array().unwrap();
    assert_eq!(names.len(), 43);
    assert_eq!(
        [0, 1, 24, 40, 42].map(|i| names[i].as_str().unwrap()),
        ["GMT", "WLG", "RIO", "NYC", "LAX"]
    );
    for target in velalab_watchface::targets().unwrap() {
        let id = target.id;
        let picker = !matches!(
            id,
            "xmb8p" | "xmb9p" | "xmrw4" | "xmrw5" | "xmrw5xring" | "xmrw6"
        );
        assert_eq!(target.timezone_picker, picker, "{id}");
        let (width, height) = target.profile.canvas;
        lab.set_preview(width.into(), height.into());
        let doc = build(&lab, &xml, id);
        assert_eq!(doc["page_flags"], 0, "{id}");
        assert_eq!(doc["format_version"], 0x800);
        let opts = records(&doc, 0, "options");
        let group = records(&doc, 0, "group")[0];
        if picker {
            assert_eq!(opts.len(), 1);
            assert_eq!(opts[0]["mode"], 0x60);
            assert_eq!(opts[0]["targets"], json!([group["id"]]));
            assert_eq!(opts[0]["bytes"], 8);
            assert_eq!(group["flags"], 0x1000);
            assert_eq!(group["width"], 176);
            assert!(group["image"].is_null());
            assert_eq!(records(&doc, 0, "selection")[0]["source"], "4014");
            assert_eq!(
                records(&doc, 0, "atlas")[0]["image"]["frames"]
                    .as_array()
                    .unwrap()
                    .len(),
                43
            );
            let text = records(&doc, 0, "system_text");
            assert_eq!(text[1]["sources"], json!(["3014", "1014", "1814"]));
            assert_eq!(text[2]["sources"], json!(["4014"]));
        } else {
            assert!(opts.is_empty());
            assert_eq!(group["flags"], 0x1453);
            assert!(records(&doc, 0, "selection").is_empty());
            for body in [
                r#"<text>{world_city}</text>"#,
                r#"<tap action="timezone" style="width:45px;height:25px"/>"#,
            ] {
                error(&lab, &document(body), id, "timezone_picker");
            }
        }
    }
}

#[test]
fn timezone_slot_keeps_its_bounds_and_only_pads_wide_records_on_s3() {
    let lab = Lab::new();
    let tap = r#"<tap action="timezone" style="left:42px;top:126px;width:84px;height:36px"/>"#;
    let case = r#"<choose><when test="{second_ones} &lt; 5"><text>A</text></when><otherwise><text>B</text></otherwise></choose>"#;
    for (id, width, height, bytes) in [("xmws3", 466, 466, 12), ("xmb11", 212, 520, 8)] {
        lab.set_preview(width, height);
        let r = build(&lab, &document(&format!("{tap}{case}")), id);
        assert_eq!(r["format_version"], 0x900);
        let options = records(&r, 0, "options");
        assert_eq!(options[0]["bytes"], bytes);
        assert_eq!(records(&r, 0, "switch").len(), 1);
        let elem = records(&r, 0, "element")[0];
        assert_eq!(elem["target"], options[0]["id"]);
        assert_eq!((&elem["x"], &elem["y"]), (&json!(42), &json!(126)));
        let g = records(&r, 0, "group")[0];
        assert_eq!(g["width"], 84);
        assert_eq!(g["height"], 36);
    }
    error(
        &lab,
        &document(&format!("<panel>{tap}</panel>")),
        "xmb11",
        "页面顶层",
    );
    lab.write("src/fonts/Dial.ttf", FONT);
    for (field, labels, reason) in [
        ("battery", "abbr", "缩写表"),
        ("world_city", "city", "labels"),
    ] {
        let xml = document(&format!(r#"<text value="{{{field}}}" labels="{labels}"/>"#)).replace(
            "</watchface>",
            r#"<style>@font-face { font-family: Dial; src: url("fonts/Dial.ttf"); }
              text {font-family:Dial;}</style></watchface>"#,
        );
        error(&lab, &xml, "xmb11", reason);
    }
    lab.write(
        PROJECT,
        extended_xml(
            466,
            r#"v:format="auto""#,
            r#"<Widget Shape="34" v:action="timezone" Width="70" Height="44"/>"#,
        ),
    );
    compile_for_target(&lab.request(), resolve_target("xmb11").unwrap()).unwrap();
    assert_eq!(records(&lab.details(), 0, "options")[0]["mode"], 0x60);
}

#[test]
fn timezone_follows_a_position_menu_without_making_one_on_its_own() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let primary = r#"<options style="left:72px;width:60px;height:35px">
          <position style="top:72px"/><position style="top:156px"/>
          <panel action="timer"><text>GO</text></panel></options>"#;
    let city = r#"<panel action="timezone"><text>{world_hour24}</text></panel>"#;
    let secondary = r#"<options style="left:80px;width:176px;height:84px">
        <position style="top:160px"/><position style="top:256px"/>
        <panel action="timezone"><text>{world_hour24}</text></panel></options>"#;
    let fixed = city.replace(
        "<panel ",
        r#"<panel style="left:80px;top:198px;width:176px;height:84px" "#,
    );
    for (picker, y, y2) in [(secondary, 160, 256), (fixed.as_str(), 198, 198)] {
        let doc = build(&lab, &document(&format!("{picker}{primary}")), "xmb10p");
        assert_eq!(doc["page_flags"], 2);
        let options = records(&doc, 0, "options");
        assert_eq!(options.len(), 2);
        assert_eq!(options[0]["mode"], 0x261);
        assert_eq!(options[0]["positions"], json!([[80, y], [80, y2]]));
        assert_eq!(options[1]["mode"], 0x201);
        assert_eq!(options[1]["positions"], json!([[72, 72], [72, 156]]));
        assert!(
            records(&doc, 0, "group")
                .iter()
                .all(|g| g["image"].is_null())
        );
    }
    error(&lab, &document(secondary), "xmb10p", "位置菜单");
    error(
        &lab,
        &document(&format!("<options>{city}</options>")),
        "xmb10p",
        "可选位置",
    );
    error(
        &lab,
        &document(&primary.replace("<options ", r#"<options default="A" "#)),
        "xmb10p",
        "default",
    );
}

#[test]
fn short_date_labels_use_firmware_indices_and_match_explicit_frames() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    let fields = lab.cmd(&["sources"]);
    for (code, name, labels) in [
        ("2012", "weekday", "SUN MON TUE WED THU FRI SAT"),
        (
            "1012",
            "month",
            "--- JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC",
        ),
    ] {
        let words: Vec<_> = labels.split_whitespace().collect();
        let source = fields
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["code"] == code)
            .unwrap();
        assert_eq!(source["abbreviations"], json!(words));
        let xml = document(&format!(r#"<text value="{{{name}}}" labels="abbr"/>"#)).replace(
            "</watchface>",
            r#"<style>
         @font-face {font-family:Dial;src:url("fonts/Dial.ttf")}
         text {width:74px;height:36px;font-size:24px;font-family:Dial;text-align:center}
       </style></watchface>"#,
        );
        let explicit = words
            .iter()
            .map(|w| format!("<frame>{w}</frame>"))
            .collect::<String>();
        let manual = xml.replace(r#" labels="abbr"/>"#, &format!(">{explicit}</text>"));
        for (id, w, h) in [
            ("xmb9", 192, 490),
            ("xmws5", 480, 480),
            ("xmb10p", 336, 480),
        ] {
            lab.set_preview(w, h);
            let doc = build(&lab, &xml, id);
            let sel = records(&doc, 0, "selection")[0];
            assert_eq!(sel["source"], code);
            assert!(sel["values"].as_array().unwrap().is_empty());
            let a = records(&doc, 0, "atlas")[0];
            assert_eq!(a["image"]["frames"].as_array().unwrap().len(), words.len());
            let bytes = std::fs::read(lab.path("out/moon.face")).unwrap();
            build(&lab, &manual, id);
            assert!(
                bytes == std::fs::read(lab.path("out/moon.face")).unwrap(),
                "{id} {name}"
            );
        }
    }
}
