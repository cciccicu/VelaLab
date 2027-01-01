use super::*;
use velalab_watchface::{compile_for_target, project_targets, resolve_target, validate_project};

#[path = "apps.rs"]
mod apps;
#[path = "bitmaps.rs"]
mod bitmaps;
#[path = "clips.rs"]
mod clips;
#[path = "conditions.rs"]
mod conditions;
#[path = "fields.rs"]
mod fields;
#[path = "inline_frames.rs"]
mod inline_frames;
#[path = "layers.rs"]
mod layers;
#[path = "lengths.rs"]
mod lengths;
#[path = "shapes.rs"]
mod shapes;
#[path = "slicing.rs"]
mod slicing;
#[path = "subscriptions.rs"]
mod subscriptions;
#[path = "svg.rs"]
mod svg;
#[path = "svg_color.rs"]
mod svg_color;
#[path = "themes.rs"]
mod themes;
#[path = "ticks.rs"]
mod ticks;
#[path = "timezone.rs"]
mod timezone;
#[path = "workouts.rs"]
mod workouts;

const ENTRY: &str = "src/main.vwf";
const MINT: &str = include_str!("../../../../examples/watchface/mint/Mint.vwf");
const FONT: &[u8] = include_bytes!("../../../../examples/watchface/mint/fonts/Dial.ttf");

fn source(lab: &Lab, xml: &str) -> CompileRequest {
    lab.write(ENTRY, xml);
    CompileRequest {
        project: lab.path(ENTRY),
        ..lab.request()
    }
}

fn build(lab: &Lab, xml: &str, id: &str) -> Value {
    compile_for_target(&source(lab, xml), resolve_target(id).unwrap()).unwrap();
    lab.details()
}

fn pixels(lab: &Lab, record: &Value, frame: usize) -> (u32, u32, Vec<u8>) {
    let path = record["image"]["frames"][frame]["path"].as_str().unwrap();
    decoded(&lab.path("render").join(path))
}

// Restore the transparent part of the original viewport from the native
// element offsets. Resolve each tile by its original value, not frame index.
fn overlay(
    lab: &Lab,
    doc: &Value,
    layers: &[&Value],
    origin: (i64, i64),
    size: (usize, usize),
    value: Option<u64>,
) -> Vec<u8> {
    let mut result = vec![0; size.0 * size.1 * 4];
    let selections = records(doc, 0, "selection");
    let atlases = records(doc, 0, "atlas");
    for item in layers {
        let sel = selections
            .iter()
            .find(|s| s["id"] == item["target"])
            .unwrap();
        let atlas = atlases.iter().find(|a| a["id"] == sel["atlas"]).unwrap();
        let values = sel["values"].as_array().unwrap();
        let index = match value {
            None => sel["missing_frame"].as_u64().unwrap() as usize,
            Some(v) if values.is_empty() => {
                (v as usize).min(atlas["image"]["frames"].as_array().unwrap().len() - 1)
            }
            Some(v) => values.partition_point(|n| n.as_u64().unwrap() <= v) - 1,
        };
        let (w, h, data) = pixels(lab, atlas, index);
        let x = (item["x"].as_i64().unwrap() - origin.0) as usize;
        let y = (item["y"].as_i64().unwrap() - origin.1) as usize;
        assert!(x + w as usize <= size.0 && y + h as usize <= size.1);
        for (j, row) in data.chunks_exact(w as usize * 4).enumerate() {
            let start = ((y + j) * size.0 + x) * 4;
            result[start..start + row.len()].copy_from_slice(row);
        }
    }
    result
}

fn document(contents: &str) -> String {
    format!(
        r#"<watchface name="Test">
    <screen preview="images/p.png">
        {contents}
    </screen>
</watchface>"#
    )
}

fn error(lab: &Lab, xml: &str, id: &str, reason: &str) {
    let err = compile_for_target(&source(lab, xml), resolve_target(id).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains(reason)
            && err.contains("main.vwf")
            && err.contains(id)
            && err.contains('行')
            && err.contains('列'),
        "expected {reason:?}, got {err}"
    );
}

fn records<'a>(report: &'a Value, i: usize, kind: &str) -> Vec<&'a Value> {
    report["pages"][i]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == kind)
        .collect()
}

// The page header can also refer to an image family. Keep the images
// used by elements separate when checking their exact count and order.
fn layer_images(report: &Value, page: usize) -> Vec<&Value> {
    let bg = report["pages"][page]["theme"]["background_image"].as_u64();
    records(report, page, "image")
        .into_iter()
        .filter(|r| r["id"].as_u64().map(|id| id & !0xf80000) != bg)
        .collect()
}

#[test]
fn style_errors_use_original_xml_columns_after_entities_and_chinese_text() {
    let lab = Lab::new();
    let page = document(r#"<text style="height:32px; /*&amp;甲乙*/ typo:9px">X</text>"#);
    let sheet = document("<text>X</text>").replace(
        "</watchface>",
        "<style>\ntext { /*&amp;甲乙*/ typo:9px; }\n</style></watchface>",
    );
    for xml in [page, sheet.clone(), sheet.replace('\n', "\r\n")] {
        let (row, line) = xml
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("typo"))
            .unwrap();
        let col = line.split_once("typo").unwrap().0.chars().count() + 1;
        error(&lab, &xml, "xmb11", &format!("行 {} 列 {col}", row + 1));
    }
}

#[test]
fn mint_places_equal_cells_identically_to_easyface_and_reflows_for_wide_screens() {
    let lab = Lab::new();
    let req = source(&lab, MINT);
    validate_project(&req.project).unwrap();
    assert_eq!(
        project_targets(&req.project).unwrap().len(),
        velalab_watchface::targets().unwrap().len()
    );
    assert!(compile(&req).unwrap_err().to_string().contains("--target"));
    lab.write("src/fonts/Dial.ttf", FONT);
    for (target, device, width, height, top, steps, dim, px, line) in [
        ("xmb10", 466, 212, 520, 182, 286, 224, 56, 72),
        ("xmb10p", 567, 336, 480, 168, 264, 190, 80, 100),
    ] {
        lab.frame(&format!("{target}.png"), width, height, BG);
        let report = build(&lab, MINT, target);
        let native = fs::read(&req.output).unwrap();
        for (p, y) in [(0, top), (1, dim)] {
            let elements = records(&report, p, "element");
            assert!(elements[..3].iter().all(|r| r["y"] == y));
            let digits = records(&report, p, "digits");
            assert_eq!(digits.len(), 2);
            assert_eq!(digits[0]["source"], "0811");
            assert_eq!(digits[1]["source"], "1011");
            assert_eq!(digits[0]["atlas"], digits[1]["atlas"]);
            assert_eq!(records(&report, p, "image")[0]["image"]["height"], line);
        }
        assert_eq!(records(&report, 0, "element")[3]["y"], steps);
        assert_eq!(
            records(&report, 0, "system_text")[0]["sources"],
            json!(["0821"])
        );
        let clock = |y, color: &str| {
            format!(
                r#"<Widget Shape="33" Y="{y}" Width="{width}" Height="{line}" Format="{{0:D2}}:{{1:D2}}" Data_Src_List="@hour|@minute" v:font="fonts/Dial.ttf" v:size="{px}" Color="{color}" Alignment="1"/>"#
            )
        };
        lab.write(PROJECT,format!(r#"<FaceProject DeviceType="{device}" xmlns:v="urn:velalab:watchface" v:format="auto" v:version="65537">
            <Screen Title="Mint" Bitmap="{target}.png" v:theme="Mint">{}
                <Widget Shape="33" Y="{steps}" Width="{width}" Height="36" Format="{{0}} 步" Data_Src_List="@steps" v:font="system" v:size="24" Alignment="1"/>
            </Screen>
            <Screen v:theme="Mint" v:aod="1">{}</Screen>
        </FaceProject>"#,clock(top,"7ee6c5"),clock(dim,"61706b")));
        compile_for_target(&lab.request(), resolve_target(target).unwrap()).unwrap();
        assert!(
            fs::read(&req.output).unwrap() == native,
            "{target} native cells or metadata diverged"
        );
    }
}

#[test]
fn inactive_branches_skip_fonts_scripts_artwork_ids_and_runtime_requirements() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Gate">
      <screen media="(shape: pill) and (min-height: 520px)" preview="images/p.png">
        <group media="(target: xmb11)">
          <image id="clock" src="no.png"/>
          <text style="font-family: Missing">XX</text>
          <text style="rotate: 45deg">Y</text>
        </group>
        <text id="clock">{second:D2}</text>
        <lua media="(target: xmb11)" src="app/lua/missing.lua"/>
      </screen>
      <screen media="(width: 336px)" preview="absent.png"/>
      <aod media="(shape: round)" theme="unused"/>
      <style>
        @font-face { font-family: Missing; src: url("missing/never.ttf"); }
        @media (target: xmb11) { #clock { rotate: 10deg; } }
      </style>
    </watchface>"##;
    let req = source(&lab, xml);
    let candidates = project_targets(&req.project).unwrap();
    assert!(candidates.iter().any(|c| c.id == "xmb9p"));
    assert!(
        candidates
            .iter()
            .all(|c| matches!(c.profile.canvas, (212, 520) | (336, 480)))
    );
    lab.set_preview(212, 520);
    lab.write("src/app/unused.invalid", "ignored");
    let doc = build(&lab, xml, "xmb10");
    assert_eq!(records(&doc, 0, "element").len(), 1);
    assert_eq!(
        records(&doc, 0, "system_text")[0]["sources"],
        json!(["1811"])
    );
    error(&lab, xml, "xmb11", "重复");
    error(&lab, xml, "xmws541", "没有匹配");
    error(
        &lab,
        &xml.replace("(target: xmb11)", "(target: xmb11) and (steps: 500)"),
        "xmb10",
        "steps",
    );
}

#[test]
fn cascade_uses_per_property_priority_then_inheritance_and_rounds_once() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = r##"<watchface name="CSS">
    <style>
      text, group { color: #aaff09; }
      #hero { color: #abcdef; left: 50%; top: 11px; }
      .small { left: 12px; top: 14px; letter-spacing: 2px }
      .green { letter-spacing: -1px; color: #00ff00; }
      @media (max-width: 212px) and (shape: pill) {
        group { text-align: right; font-size: 32px }
        #hero { top: 6px; }
      }
    </style>
    <screen preview="images/p.png">
      <group style="left: -0.5px; top: 0.25px; width: 50%; height: 50%">
        <text class="green small" id="hero" style="top: 50%; translate: -50% -50%">{hour:D2}  {minute:D2} {battery}%</text>
        <group style="left: 0.5px; top: 0.25px">
          <image src="images/图.png" style="left: 50%; translate: -50% 0" />
          <rect style="left: 1.5px; width: 25%; height: 10%; background-color: #f4800e" />
        </group>
      </group>
    </screen>
    </watchface>"##;
    let doc = build(&lab, xml, "xmb10");
    let e = records(&doc, 0, "element");
    assert_eq!(
        e.iter().map(|v| (&v["x"], &v["y"])).collect::<Vec<_>>(),
        vec![
            (&json!(-1), &json!(114)),
            (&json!(51), &json!(1)),
            (&json!(2), &json!(1))
        ]
    );
    let t = records(&doc, 0, "system_text")[0];
    assert_eq!(t["spacing"], -1);
    assert_eq!(t["size"], 32);
    assert_eq!(t["alignment"], "right");
    assert_eq!(t["color"], "abcdef");
    assert_eq!(t["bounds"]["width"], 106);
    assert_eq!(t["format"], "%02d  %02d %d%%");
}

#[test]
fn named_styles_pair_by_theme_and_share_only_an_anonymous_aod() {
    let lab = Lab::new();
    let xml = r#"<watchface name="Duo">
        <aod theme="two"><text>Second dim</text></aod>
        <screen theme="one" preview="images/p.png"><text>A</text></screen>
        <screen theme="two" preview="images/p.png"><text>B</text></screen>
        <aod theme="one"><text id="dim">First dim</text></aod>
    </watchface>"#;
    let doc = build(&lab, xml, "xmws3");
    let lines = |doc: &Value| {
        (0..4)
            .map(|i| records(doc, i, "system_text")[0]["format"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(&doc), ["A", "First dim", "B", "Second dim"]);
    let shared = xml
        .replace(r#"<aod theme="two"><text>Second dim</text></aod>"#, "")
        .replace(r#"<aod theme="one">"#, "<aod>");
    assert_eq!(
        lines(&build(&lab, &shared, "xmws3")),
        ["A", "First dim", "B", "First dim"]
    );
    error(
        &lab,
        &xml.replace(r#"<aod theme="two">"#, "<aod>"),
        "xmws3",
        "混用",
    );
    error(
        &lab,
        &xml.replace(r#"theme="two" preview"#, r#"theme="one" preview"#),
        "xmws3",
        "重复",
    );
}

#[test]
fn theme_templates_expand_after_media_selection_and_keep_live_resources_separate() {
    let lab = Lab::new();
    for (name, color) in [("Dawn", BG), ("Dusk", FG)] {
        lab.frame(&format!("{name}/xmb10.png"), 212, 520, color);
        lab.frame(&format!("{name}/212x520/star.png"), 5, 7, color);
        lab.write(&format!("src/app/{name}.lua"), format!("return '{name}'"));
        lab.write(&format!("src/fonts/{name}.ttf"), FONT);
    }
    let day = r#"<screen themes="Dawn | Dusk" preview="images/{theme}/{target}.png">
        <image id="star" src="images/{theme}/{canvas}/star.png" action="lua:app/{theme}.lua"/>
        <text style="font-family:Dial">{second:D2}</text>
        <lua src="app/{theme}.lua"/>
    </screen>"#;
    let night = r#"<aod themes="Dusk|Dawn"><image src="images/{theme}/{canvas}/star.png"/></aod>"#;
    let doc = format!(
        r#"<watchface name="Clock">{day}{night}
        <screen media="(target: xmb9)" themes="A|B" preview="absent.png"/>
        <style>@font-face {{font-family:Dial;src:url("fonts/{{theme}}.ttf");}}</style>
    </watchface>"#
    );
    let info = build(&lab, &doc, "xmb10");
    let result = lab.read("out/moon.face");
    let pages = info["pages"].as_array().unwrap();
    assert_eq!(
        pages
            .iter()
            .map(|p| p["theme"]["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Dawn", "Dawn", "Dusk", "Dusk"]
    );
    assert_ne!(
        pages[0]["theme"]["preview_offset"],
        pages[2]["theme"]["preview_offset"]
    );
    assert_eq!(records(&info, 0, "digits")[0]["source"], "1811");
    assert_eq!(records(&info, 2, "digits")[0]["source"], "1811");
    let pair = |name: &str| {
        let day = day
            .replace(r#"themes="Dawn | Dusk""#, &format!(r#"theme="{name}""#))
            .replace(r#" id="star""#, "");
        let night = night.replace(r#"themes="Dusk|Dawn""#, &format!(r#"theme="{name}""#));
        format!("{day}{night}")
            .replace("{theme}", name)
            .replace("{canvas}", "212x520")
    };
    let explicit = format!(
        r#"<watchface name="Clock">{}{}
        <style>@font-face {{font-family:Dial;src:url("fonts/Dawn.ttf");}}</style>
    </watchface>"#,
        pair("Dawn"),
        pair("Dusk")
    );
    build(&lab, &explicit, "xmb10");
    assert!(lab.read("out/moon.face") == result);

    let shared = doc.replace(r#" themes="Dusk|Dawn""#, "");
    build(&lab, &shared, "xmb10");
    assert!(lab.read("out/moon.face") == result);
    for (from, to, why) in [
        ("Dawn | Dusk", "Dawn | Dawn", "重复"),
        ("Dawn | Dusk", "Dawn | ", "空样式名"),
        ("Dawn | Dusk", "Dawn | ../Dusk", "样式名"),
        ("Dawn | Dusk", "Dawn | {color}", "样式名"),
        ("Dawn | Dusk", "Dawn | ..", "样式名"),
        ("Dawn | Dusk", "Dawn | Unknown", "Unknown"),
        ("themes=", r#"theme="A" themes="#, "不能同时指定"),
    ] {
        error(&lab, &shared.replacen(from, to, 1), "xmb10", why);
    }
}

#[test]
fn a_short_directory_cannot_switch_shared_aod_files_by_theme() {
    let lab = Lab::new();
    let xml = r#"<watchface name="Clock">
        <screen themes="Dawn|Dusk" preview="images/p.png"><text>{hour}</text></screen>
        <aod><image src="images/{theme}/star.png"/></aod>
    </watchface>"#;
    for (target, w, h) in [("xmb8p", 336, 480), ("xmrw4", 390, 450)] {
        lab.set_preview(w, h);
        error(&lab, xml, target, "息屏资源不能使用");
        let shared = xml.replace("{theme}/star", "图");
        assert_eq!(
            build(&lab, &shared, target)["pages"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }
}

#[test]
fn variable_cells_and_source_diagnostics_compile_only_whole_values() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    lab.set_preview(212, 520);
    let var = MINT
        .replace(
            r#"<text id="steps">{steps} 步"#,
            r#"<text id="steps" style="font-family: Dial" cells="5">{steps} km"#,
        )
        .replace("images/{target}", "images/p");
    let doc = build(&lab, &var, "xmb10");
    let digits = records(&doc, 0, "digits")[2];
    assert_eq!(digits["digits"], 5);
    assert_eq!(digits["blanking"], true);
    assert!(digits["attachment"].is_number());
    let before = lab.read("out/moon.face");
    for (from, to, why) in [
        ("{minute:D2}", "{minite:D2}", "minite"),
        ("{steps}", "{Steps}", "Steps"),
        ("{steps}", "{steps:F1}", "小数"),
        ("{steps} km", "{steps} 步", "缺少字符"),
        ("cells=\"5\"", "cells=\"16\"", "cells"),
        ("color: #61706B", "colro: #61706B", "colro"),
        ("#dim { top: 50%", "#dim { top: 50", "px"),
        (
            "<text id=\"steps\"",
            "<text fake=\"1\" id=\"steps\"",
            "fake",
        ),
        ("<text id=\"steps\"", "<tex id=\"steps\"", "XML"),
        ("images/p.png", "none.png", "none.png"),
        ("fonts/Dial.ttf", "ghost.ttf", "ghost.ttf"),
    ] {
        error(&lab, &var.replacen(from, to, 1), "xmb10", why);
    }
    error(&lab, &document("<clock/>"), "xmb10", "clock");
    error(
        &lab,
        &document("<group><lua src=\"app/main.lua\"/></group>"),
        "xmb10",
        "Lua",
    );
    assert_eq!(before, lab.read("out/moon.face"));
}

#[test]
fn sprites_keep_holds_units_thresholds_fallback_and_data_loss_separate() {
    let lab = Lab::new();
    for i in 0..10 {
        lab.frame(&format!("{i}.png"), 5, 7, [i, 20, 80, 255]);
    }
    let xml = document(
        r#"
    <digits value="{second}" src="images/{digit}.png" cells="2" leading-zero="true" unit="images/图.png"
            style="left:20px;width:60px;text-align:center;letter-spacing:1px"/>
    <atlas value="{heart_rate}" style="rotate:90deg;transform-origin:2px 3px">
        <frame at="0" src="images/图.png"/><frame at="5" src="images/alt.png"/>
        <missing src="images/1.png"/>
    </atlas>
    <atlas value="{second_ones}">
        <frame value="5" src="images/5.png"/><frame value="0" src="images/0.png"/>
        <missing src="images/alt.png"/><default src="images/图.png"/>
    </atlas>
    <animation interval-ms="200" play="ping-pong" repeat="3">
        <frame src="images/1.png"/><frame src="images/2.png" duration-ms="300"/>
        <frame src="images/ghost.png" media="(shape: pill)"/><frame src="images/3.png"/>
    </animation>
    <tap action="timer" style="width:91px;height:41px"/>
    "#,
    );
    let info = build(&lab, &xml, "xmws3");
    let number = records(&info, 0, "digits")[0];
    assert_eq!(number["blanking"], false);
    assert_eq!(number["spacing"], 1);
    assert_eq!(number["source"], "1811");
    assert!(number["attachment"].is_number());
    assert_eq!(records(&info, 0, "element")[0]["x"], 50);
    let selectors = records(&info, 0, "selection");
    assert_eq!(selectors[0]["angle_degrees"], 90);
    assert_eq!(selectors[0]["values"], json!([0, 5, i32::MAX]));
    assert_eq!(
        selectors[1]["values"],
        json!([i32::MIN, 0, 1, 5, 6, i32::MAX])
    );
    assert_eq!(selectors[1]["missing_frame"], 5);
    let anim = records(&info, 0, "animation")[0];
    assert_eq!(anim["interval_ms"], 100);
    assert_eq!(anim["repeat"], 3);
    let hit = records(&info, 0, "group")[0];
    assert_eq!(hit["width"], 91);
    assert_eq!(hit["height"], 41);
    let narrow = build(
        &lab,
        &xml.replace("width:60px", "width:12px;height:3px"),
        "xmws3",
    );
    assert_eq!(records(&narrow, 0, "element")[0]["x"], 26);
    assert_eq!(records(&narrow, 0, "digits")[0], number);
    for (a, b, reason) in [
        ("{second}", "{second:D2}", "单个数值"),
        ("{digit}", "{unknown}", "digit"),
        ("leading-zero=\"true\"", "leading-zero=\"1\"", "true"),
        ("value=\"0\"", "value=\"5\"", "重复"),
        ("value=\"0\"", "at=\"0\"", "精确匹配"),
        ("90deg", "90.5deg", "整数度"),
        ("duration-ms=\"300\"", "duration-ms=\"0\"", "间隔"),
        ("action=\"timer\"", "action=\"ghost\"", "ghost"),
    ] {
        error(&lab, &xml.replace(a, b), "xmws3", reason);
    }
}

#[test]
fn decimal_point_moves_the_fraction_once_and_advances_the_next_row_item() {
    let lab = Lab::new();
    lab.frame("glyph.png", 14, 21, FG);
    let frames = r#"<frame src="images/glyph.png"/>"#.repeat(12);
    for (offset, space, width) in [(-4, 0, 80), (4, 0, 88), (-4, 3, 95), (4, 3, 103)] {
        let xml = document(&format!(
            r#"<row><digits value="{{distance_km}}" cells="6" decimals="2" leading-zero="true"
                     point-spacing="{offset}" style="letter-spacing:{space}px">{frames}</digits>
               <image src="images/图.png"/></row>"#
        ));
        let d = build(&lab, &xml, "xmws3");
        assert_eq!(records(&d, 0, "element")[1]["x"], width);
        assert_eq!(records(&d, 0, "digits")[0]["point_spacing"], offset);
        let legacy = format!(
            r#"<Widget Shape="39">
            <Widget Shape="32" Value_Src="@distance_km" Digits="6" v:decimals="2" v:point-spacing="{offset}"
                      Spacing="{space}" BitmapList="{}"/>
            <Widget Shape="30" Bitmap="图.png"/>
        </Widget>"#,
            ["glyph.png"; 12].join("|")
        );
        lab.write(PROJECT, extended_xml(362, r#"v:format="auto""#, &legacy));
        lab.build();
        let fprj = lab.details();
        for kind in ["digits", "element"] {
            assert_eq!(records(&d, 0, kind), records(&fprj, 0, kind));
        }
        let narrow = build(
            &lab,
            &xml.replace(
                "letter-spacing:",
                &format!("width:{}px;letter-spacing:", width - 1),
            ),
            "xmws3",
        );
        assert_eq!(records(&narrow, 0, "element")[1]["x"], width - 1);
        error(
            &lab,
            &xml.replace("decimals=\"2\"", ""),
            "xmws3",
            "point-spacing",
        );
    }
}

#[test]
fn decimal_glyphs_and_status_visibility_use_native_bindings() {
    let lab = Lab::new();
    let xml = document(&format!(
        r#"
        <digits value="{{distance_km}}" cells="5" decimals="2" trailing-zero="false" refresh-ms="100">{}</digits>
        <image src="images/图.png" visible="{{charging}}"/>
    "#,
        r#"<frame src="images/图.png"/>"#.repeat(12)
    ));
    for (target, w, h) in [
        ("xmb9p", 336, 480),
        ("xmb10p", 336, 480),
        ("xmb9", 192, 490),
        ("xmb10", 212, 520),
        ("xmb11nfc", 212, 520),
    ] {
        lab.set_preview(w, h);
        let info = build(&lab, &xml, target);
        let num = records(&info, 0, "digits")[0];
        assert_eq!(num["decimals"], 2);
        assert_eq!(num["interval_ms"], 100);
        assert_eq!(num["trailing_zero"], false);
        assert_eq!(records(&info, 0, "selection")[0]["source"], "1041");
        error(
            &lab,
            &xml.replace("distance_km", "battery"),
            target,
            "整数数据源",
        );
    }
}

#[test]
fn dial_origins_and_track_samples_agree_with_native_coordinates() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
    <group style="left: 13px; top: 25px; width:120px; height:80px">
        <hand src="images/图.png" value="{hour}" style="transform-origin: 2px 5px"/>
        <hand src="images/图.png" value="{second}" refresh-ms="45" style="center:75% 25%; transform-origin:0 0"/>
        <gauge src="images/图.png" value="{battery}" outside="hide" min="20" max="80"
               style="transform-origin:1px 3px;start-angle:-120.5deg;sweep-angle:241deg"/>
        <line value="{steps}" max="{step_target}" marker="images/图.png"
              style="width:80%;height:12px;from:0 50%;to:100% 50%;marker-offset:-2px 1px;color:#88AF00"/>
        <arc value="{second}" max="60" marker="images/alt.png"
             style="width:60px;height:60px;radius:26px;start-angle:-50deg;sweep-angle:-200deg;
                    marker-radius:22px;stroke-width:6px;background-color:#000066"/>
        <gauge render="frames" step="2" value="{second_ones}" max="9" src="images/图.png" refresh-ms="250"/>
    </group>"#,
    );
    let r = build(&lab, &xml, "xmb9p");
    let elem = records(&r, 0, "element");
    assert_eq!(
        (elem[0]["x"].as_i64(), elem[0]["y"].as_i64()),
        (Some(71), Some(60))
    );
    assert_eq!(
        (elem[1]["x"].as_i64(), elem[1]["y"].as_i64()),
        (Some(103), Some(45))
    );
    assert_eq!(
        (elem[5]["x"].as_i64(), elem[5]["y"].as_i64()),
        (Some(13), Some(25))
    );
    let hands = records(&r, 0, "pointer");
    assert_eq!(hands[0]["sweep_tenths"], 7200);
    assert_eq!(hands[1]["interval_ms"], 45);
    assert_eq!(hands[2]["pivot"], json!([1, 3]));
    assert_eq!(hands[2]["start_tenths"], -1205);
    assert_eq!(hands[2]["sweep_tenths"], 2410);
    assert_eq!(hands[2]["hide_outside"], true);
    let tracks = records(&r, 0, "progress");
    let line = &tracks[0]["geometry"];
    assert_eq!(tracks[0]["range"], json!([0, "2021"]));
    assert_eq!(line["kind"], "line");
    assert_eq!(line["start"], json!([0, 6]));
    assert_eq!(line["end"], json!([96, 6]));
    assert_eq!(line["marker"]["offset"], json!([-2, 1]));
    let ring = &tracks[1]["geometry"];
    assert_eq!(ring["kind"], "arc");
    assert_eq!(ring["center"], json!([30, 30]));
    assert_eq!(ring["marker"]["radius"], 22);
    assert_eq!(ring["sweep_tenths"], -2000);
    let steps = records(&r, 0, "selection")[0];
    assert_eq!(steps["values"], json!([0, 2, 4, 6, 8, 9]));
    assert_eq!(steps["interval_ms"], 250);
    for (a, b, reason) in [
        ("{hour}", "{heart_rate}", "gauge"),
        ("start-angle:-120.5deg", "start-angle:-120.53deg", "角度"),
        ("min=\"20\"", "min=\"20.5\"", "整数端点"),
        ("marker=\"images/alt.png\"", "", "marker-radius"),
        ("{step_target}", "{weekday_en_upper}", "文字数据源"),
        ("to:100%", "to:0", "重合"),
        ("sweep-angle:-200deg", "sweep-angle:0", "sweep-angle"),
    ] {
        error(&lab, &xml.replacen(a, b, 1), "xmb9p", reason);
    }
}

#[test]
fn large_fixed_panels_keep_paint_order_hit_bounds_and_the_minimum_number_of_groups() {
    fn walk(groups: &[&Value], id: &Value, xs: &mut Vec<u64>) {
        let g = groups.iter().find(|g| g["id"] == *id).unwrap();
        let items = g["children"].as_array().unwrap();
        assert!((1..=10).contains(&items.len()));
        for child in items {
            if child["target"].as_u64().unwrap() >> 24 == 9 {
                assert_eq!(child["x"], 0);
                assert_eq!(child["y"], 0);
                walk(groups, &child["target"], xs);
            } else {
                assert_eq!(child["y"], 8);
                xs.push(child["x"].as_u64().unwrap());
            }
        }
    }
    let lab = Lab::new();
    lab.set_preview(212, 520);
    for n in [10usize, 11, 19, 20, 100, 101, 256] {
        let images: String = (0..n)
            .map(|x| {
                format!(
                    r#"<image src="images/图.png" style="left:{}px;top:8px"/>"#,
                    x % 167
                )
            })
            .collect();
        let body = format!(
            r#"<panel action="timer" style="left:15px;top:22px;width:180px;height:40px">{images}</panel>"#
        );
        let d = build(&lab, &document(&body), "xmb11");
        let groups = records(&d, 0, "group");
        assert_eq!(groups.len(), (n - 1).div_ceil(9));
        let root = records(&d, 0, "element")[0];
        assert_eq!(root["x"], 15);
        assert_eq!(root["y"], 22);
        for g in &groups {
            if g["id"] == root["target"] {
                assert_eq!(g["width"], 180);
                assert_eq!(g["height"], 40);
                assert_eq!(g["flags"], 0x1263);
            } else {
                assert_eq!(g["flags"], 0);
            }
        }
        let mut xs = Vec::new();
        walk(&groups, &root["target"], &mut xs);
        assert!(xs.into_iter().eq((0..n as u64).map(|i| i % 167)));
    }
}

#[test]
fn choices_and_native_conditions_pack_each_variant_but_never_split_live_flow() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let images = r#"<image src="images/图.png"/>"#.repeat(11);
    let doc = document(&format!(
        r#"
        <options>
          <choice name="A" thumbnail="images/图.png">{images}</choice>
          <choice name="B" thumbnail="images/alt.png">{images}</choice>
        </options>
        <choose>
          <when test="{{second}} &lt; 30">{images}</when>
          <otherwise>{images}</otherwise>
        </choose>"#
    ));
    let d = build(&lab, &doc, "xmb11");
    assert_eq!(d["format_version"], 0x900);
    let groups = records(&d, 0, "group");
    assert_eq!(groups.len(), 8);
    assert_eq!(groups.iter().filter(|g| !g["image"].is_null()).count(), 2);
    for g in groups {
        assert!(matches!(g["children"].as_array().unwrap().len(), 2 | 10));
    }
    let doc = document(&format!(
        r#"<panel style="width:180px;height:50px;flex-direction:row">{images}</panel>"#
    ));
    error(&lab, &doc, "xmb11", "自动排版最多支持 10 个直接成员");
    let d = build(
        &lab,
        &doc.replacen(r#"<image src="images/图.png"/>"#, "", 1),
        "xmb11",
    );
    assert!(records(&d, 0, "group")[0]["layout"].is_number());
}

#[test]
fn authored_rows_measure_boxes_while_panels_keep_their_native_layout() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
        <row style="left:5.4px; top:8px; gap:2px">
            <gauge src="images/图.png" value="{battery}" style="width:10%;height:40px;transform-origin:1px 3px"/>
            <group style="width:20%;left:1px"><image src="images/图.png"/></group>
            <image src="images/alt.png"/>
            <panel style="width:100px;height:30px;flex-direction:row;gap:3px;align-items:start">
                <image src="images/图.png"/>
                <text style="width:80px">{battery}%</text>
            </panel>
        </row>
    "#,
    );
    let info = build(&lab, &xml, "xmb10p");
    let e = records(&info, 0, "element");
    assert_eq!(
        e.iter()
            .map(|r| r["x"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [21, 42, 110, 117]
    );
    assert_eq!(e[0]["y"], 25);
    let panel = records(&info, 0, "group")[0];
    assert!(panel["layout"].is_number());
    assert_eq!(panel["width"], 100);
    assert_eq!(panel["children"][1]["x"], 0);
    error(
        &lab,
        &xml.replace("flex-direction:row;", ""),
        "xmb10p",
        "flex-direction",
    );
    error(
        &lab,
        &xml.replace("width:80px", "width:80px;left:4px"),
        "xmb10p",
        "坐标",
    );
}

#[test]
fn firmware_flow_keeps_a_dial_and_formatted_label_in_their_own_cells() {
    let lab = Lab::new();
    lab.write("src/Dial.ttf", FONT);
    lab.frame("hand.png", 5, 18, FG);
    let xml = r#"<watchface name="Test">
        <style>@font-face {font-family:Dial;src:url("Dial.ttf");}</style>
        <screen preview="images/p.png">
          <panel style="width:240px;height:60px;flex-direction:row;gap:8px" action="timer">
            <gauge value="{second}" max="60" src="images/hand.png" style="width:52px;height:48px;transform-origin:2px 16px"/>
            <group style="font-family:Dial;text-align:center">
              <text style="width:136px;height:42px;font-size:26px">{hour:D2}:{minute:D2}</text>
            </group>
            <image src="images/图.png"/>
          </panel>
        </screen>
    </watchface>"#;
    let native = build(&lab, xml, "xmws3");
    let legacy = r#"<Widget Shape="34" Width="240" Height="60" v:layout="row" v:gap="8" v:action="timer">
       <Widget Shape="43" Width="52" Height="48" Origo_x="26" Origo_y="24" Pointer_Bitmap="hand.png"
                Pointer_Rotate_xc="2" Pointer_Rotate_yc="16" StartAngle="0" EndAngle="360" Range_Max="60" Range_Val_Src="@second"/>
       <Widget Shape="34">
         <Widget Shape="33" Width="136" Height="42" Format="{0:D2}:{1:D2}" v:font="Dial.ttf" v:size="26"
                 Data_Src_List="@hour|@minute" Alignment="1"/>
       </Widget>
       <Widget Shape="30" Bitmap="图.png"/>
     </Widget>"#;
    let fprj = extended_xml(362, r#"v:format="auto""#, legacy).replace("望月", "Test");
    lab.write(PROJECT, &fprj);
    lab.build();
    let old = lab.details();
    for kind in ["digits", "pointer", "element", "group"] {
        assert_eq!(records(&native, 0, kind), records(&old, 0, kind), "{kind}");
    }
    let groups = records(&native, 0, "group");
    assert_eq!(groups.len(), 3);
    let [dial, label, row] = groups[..] else {
        unreachable!()
    };
    assert_eq!(dial["width"], 52);
    assert_eq!(dial["children"][0]["x"], 24);
    assert_eq!(dial["children"][0]["y"], 8);
    assert_eq!(label["width"], 136);
    assert_eq!(label["children"].as_array().unwrap().len(), 3);
    assert_eq!(row["children"].as_array().unwrap().len(), 3);
    assert_eq!(row["children"][0]["target"], dial["id"]);
    assert_eq!(row["children"][1]["target"], label["id"]);
    // Even a single field can expand later to a sign and several unit
    // positions. Those need to stay inside the same fixed cell.
    let variable = xml
        .replace("text-align:center", "text-align:left")
        .replace(
            "<text style=",
            r#"<text hide-missing="true" cells="3" style="#,
        )
        .replace("{hour:D2}:{minute:D2}", "{temperature}C");
    let info = build(&lab, &variable, "xmws3");
    let boxes = records(&info, 0, "group");
    assert_eq!(boxes[2]["children"].as_array().unwrap().len(), 3);
    assert!(boxes[1]["children"].as_array().unwrap().len() > 1);
    error(
        &lab,
        &xml.replace("width:52px", "left:3px;width:52px"),
        "xmws3",
        "坐标",
    );
    lab.write(
        PROJECT,
        fprj.replace("Shape=\"33\"", "Shape=\"33\" X=\"3\""),
    );
    lab.rejected(ID, "X、Y");
}

#[test]
fn swatches_editable_positions_and_localized_choices_bind_by_name() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = r##"<watchface name="Shift" lang-zh-cn="换挡">
        <screen preview="images/p.png" colors="#7ee6c5 #ffb96c">
            <rect style="width:40px;height:12px;background-color:palette"/>
            <options default="Timer" focus="images/图.png" style="left:73px;width:190px;height:76px">
              <position style="top:328px"/><position style="top:86px"/>
              <choice name="Steps" thumbnail="images/图.png" action="steps"><text>{steps}</text></choice>
              <choice name="Timer" lang-zh-cn="倒计时" thumbnail="images/alt.png" action="timer"><text>{second:D2}</text></choice>
              <choice name="Excluded" thumbnail="ghost.png" media="(shape: round)"/>
            </options>
        </screen>
    </watchface>"##;
    let info = build(&lab, xml, "xmb10p");
    assert_eq!(info["pages"][0]["theme"]["color_indices"], json!([0, 1]));
    let opts = records(&info, 0, "options")[0];
    assert_eq!(opts["positions"], json!([[73, 328], [73, 86]]));
    let slot = records(&info, 0, "element")[1];
    assert_eq!(slot["y"], 328);
    assert_eq!(slot["default_index"], 1);
    let groups = records(&info, 0, "group");
    assert_eq!(groups[0]["focus"], groups[1]["focus"]);
    assert_eq!(groups[1]["name"], "Timer");
    assert_eq!(
        records(&info, 0, "translations")[0]["values"][1]["value"],
        "倒计时"
    );
    for (from, to, why) in [
        ("lang-zh-cn", "lang-unknown", "unknown"),
        ("ffb96c", "7ee6c5", "重复"),
        ("default=\"Timer\"", "default=\"Excluded\"", "未匹配"),
        ("name=\"Steps\"", "name=\"Timer\"", "重复"),
        ("top:86px", "top:1024px", "1023"),
        ("top:328px", "width:60px", "position"),
        ("thumbnail=\"images/alt.png\"", "", "thumbnail"),
    ] {
        error(&lab, &xml.replace(from, to), "xmb10p", why);
    }
}

#[test]
fn runtime_switch_retains_common_subscribers_and_rejects_unsafe_readings() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
        <choose style="top:268px;height:40px">
            <when test="{second_ones} &lt; 5 and {minute} != 0">
                <text style="left:185px">{battery}%</text><text>{month:D2}/{day:D2}</text>
            </when>
            <otherwise>
                <text style="left:185px">{battery}%</text><text>{second:D2} SEC</text>
            </otherwise>
        </choose>"#,
    );
    let info = build(&lab, &xml, "xmb10p");
    let condition = records(&info, 0, "condition")[0];
    assert_eq!(condition["all"], true);
    let terms = &condition["terms"];
    assert_eq!(terms[0]["comparisons"][0]["source"], "1911");
    assert_eq!(terms[1]["all"], false);
    assert_eq!(terms[1]["comparisons"][0]["operator"], "<");
    assert_eq!(terms[1]["comparisons"][1]["operator"], ">");
    let e = records(&info, 0, "element");
    assert_eq!(e[0]["x"], 185);
    assert_eq!(e[0]["y"], 268);
    assert_eq!(e[1]["target"], records(&info, 0, "switch")[0]["id"]);
    let world = xml.replace("{month:D2}/{day:D2}", "{world_hour24:D2}:{world_minute:D2}");
    let info = build(&lab, &world, "xmb10p");
    assert_eq!(records(&info, 0, "condition").len(), 1);
    error(&lab, &xml, "xmb9p", "条件");
    let alternate = xml.replacen("{battery}", "{steps}", 1);
    let info = build(&lab, &alternate, "xmb10p");
    let elements = records(&info, 0, "element");
    assert_eq!(elements.len(), 2);
    assert_eq!(elements[0]["target"], records(&info, 0, "switch")[0]["id"]);
    assert_eq!(records(&info, 0, "selection")[0]["source"], "1821");
    error(
        &lab,
        &alternate.replace("</choose>", "</choose><text>{steps}</text>"),
        "xmb10p",
        "显示为零",
    );
    error(&lab, &xml.replace("minute", "ghost"), "xmb10p", "ghost");
    error(
        &lab,
        &xml.replace("second_ones", "distance_km"),
        "xmb10p",
        "整数",
    );
    error(
        &lab,
        &xml.replace("otherwise", "panel"),
        "xmb10p",
        "otherwise",
    );
}

#[test]
fn changing_slot_position_cannot_reset_an_unrelated_switch_to_the_screen_origin() {
    // p67 indexes every table-8 entry on a position change. A switch
    // cannot carry positions; keep its content in a positioned local panel.
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
      <choose style="left:12px;top:268px;height:40px;width:216px">
        <when test="{second_ones} &lt; 5" action="timer"><text>{second}</text></when>
        <otherwise style="flex-direction:row"><image src="images/图.png"/></otherwise>
      </choose>
      <options>
        <position style="left:73px;top:328px"/><position style="left:73px;top:86px"/>
        <choice name="Steps" thumbnail="images/图.png"><text>{steps}</text></choice>
      </options>"#,
    );
    let info = build(&lab, &xml, "xmb10p");
    let e = records(&info, 0, "element")[0];
    assert_eq!((&e["x"], &e["y"]), (&json!(0), &json!(0)));
    let groups = records(&info, 0, "group");
    let group = |id: &Value| groups.iter().find(|g| g["id"] == *id).unwrap();
    let switch = records(&info, 0, "switch")[0];
    for i in 0..2 {
        let slot = group(&switch["cases"][i]["groups"][0]);
        assert_eq!(slot["height"], 480);
        let child = &slot["children"][0];
        assert_eq!(child["x"], 12);
        assert_eq!(child["y"], 268);
        let inner = group(&child["target"]);
        assert_eq!(inner["width"], 216);
        assert_eq!(inner["height"], 40);
        assert_eq!(inner["layout"].is_number(), i == 1);
    }
}

#[test]
fn indexed_paint_reuses_a_picture_but_not_a_different_brush_canvas() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    lab.frame("dot.png", 1, 1, FG);
    let xml = document(
        r#"<image src="images/dot.png"/>
        <line src="images/dot.png" value="{second}" max="60" style="width:48px;height:6px"/>
        <line src="images/dot.png" value="{minute}" max="60" style="width:72px;height:6px"/>
        <line src="images/dot.png" value="{battery}" max="100" style="width:48px;height:6px"/>
        <image src="images/dot.png" style="left:24px"/>"#,
    );
    let d = build(&lab, &xml, "xmb11");
    let pictures = records(&d, 0, "image");
    assert_eq!(
        pictures
            .iter()
            .map(|p| p["image"]["width"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 48, 72]
    );
    let lines = records(&d, 0, "progress");
    assert_eq!(lines[0]["image"], lines[2]["image"]);
    assert_ne!(lines[0]["image"], lines[1]["image"]);
    let draws = records(&d, 0, "element");
    assert_eq!(draws.len(), 5);
    assert_eq!(draws[0]["target"], draws[4]["target"]);
    assert_eq!(draws[4]["x"], 24);
}

#[test]
fn rive_and_lua_keep_independent_entries_and_one_shared_file_table() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    let wave = include_bytes!("../../../../examples/watchface/drift/app/wave.riv");
    let animation = r#"<rive src="wave.riv"/>"#;
    let lua = r#"<lua src="scripts/clock.lua"/>"#;
    let xml = document(&format!("{animation}{lua}"))
        .replace("<screen ", r#"<files src="scripts/"/><screen "#);
    lab.write("src/wave.riv", wave);
    lab.write("src/scripts/clock.lua", "return 1");
    lab.write("src/scripts/util.lua", "return 2");
    lab.write("src/app/unrelated.lua", "return 3");
    let doc = build(&lab, &xml, "xmws541");
    let files = records(&doc, 0, "app_file");
    let layers = records(&doc, 0, "element");
    assert_eq!(files.len(), 3);
    for (layer, key) in layers.iter().zip(["wave.riv", "scripts/clock.lua"]) {
        let asset = files.iter().find(|f| f["id"] == layer["target"]).unwrap();
        assert_eq!(asset["path"], format!("v65537/{key}"));
    }
    assert_eq!(layers.len(), 2);
    lab.cmd(&["unpack", "out/moon.face", "-o", "split"]);
    assert_eq!(lab.read("split/app/v65537/wave.riv"), wave);
    assert_eq!(lab.read("split/app/v65537/scripts/util.lua"), b"return 2");
    error(&lab, &xml, "xmws4", "Rive");
    error(
        &lab,
        &xml.replace("clock.lua", "wave.riv"),
        "xmws541",
        ".lua",
    );
    error(&lab, &xml.replace(lua, animation), "xmws541", "一个 Rive");
    let only_day = document(lua).replace(
        "</watchface>",
        &format!("<aod>{animation}</aod></watchface>"),
    );
    error(&lab, &only_day, "xmws541", "息屏");
    let disabled = xml
        .replace("<rive", "<rive media=\"(target: xmws541)\"")
        .replace("wave.riv", "missing.riv");
    let doc = build(&lab, &disabled, "xmws4");
    assert_eq!(records(&doc, 0, "element").len(), 1);
}

#[test]
fn arc_text_places_the_center_by_line_height_and_uses_signed_tenths() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    lab.write("src/dial.ttf", FONT);
    let xml = r##"<watchface name="Dial">
      <style>
        @font-face {font-family: Dial;src:url("dial.ttf");}
        arc-text {radius:184px; text-align:center; font-size:24px; start-angle:230.5deg; sweep-angle:-100.5deg;}
        #local {font-family: Dial;}
      </style>
      <screen preview="images/p.png">
        <arc-text style="radial-align:center">{second:D2}</arc-text>
        <arc-text id="local">12</arc-text>
        <arc-text style="center:30% 25%;radius:10%;font-size:12px">PM</arc-text>
      </screen>
    </watchface>"##;
    let d = build(&lab, xml, "xmws541");
    let at = records(&d, 0, "element");
    let xy = at
        .iter()
        .map(|r| (r["x"].as_i64().unwrap(), r["y"].as_i64().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(xy, [(17, 17), (25, 25), (77, 54)]);
    let labels = records(&d, 0, "system_text");
    assert_eq!(
        labels[0]["arc"],
        json!({"radius":184,"start_tenths":2305,"sweep_tenths":-1005,"vertical_align":"center"})
    );
    assert_eq!(labels[0]["sources"], json!(["1811"]));
    assert_eq!(records(&d, 0, "image")[0]["image"]["width"], 416);
    for (key, replacement, reason) in [
        ("184px", "1024px", "1023"),
        ("-100.5deg", "0", "sweep-angle"),
        ("radial-align:center", "radial-align:base", "径向"),
        (
            "font-family: Dial;}",
            "font-family: Dial;radial-align:top;}",
            "radial-align",
        ),
        ("font-size:24px", "font-size:24px;rotate:20deg", "rotate"),
    ] {
        error(&lab, &xml.replace(key, replacement), "xmws541", reason);
    }
    lab.set_preview(192, 490);
    error(&lab, xml, "xmb9", "弧形");
}

#[test]
fn curved_clock_uses_cropped_independent_columns_in_both_inputs() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    lab.write("src/dial.ttf", FONT);
    let xml = r#"<watchface name="Arc">
      <style>
        @font-face {font-family:Dial;src:url("dial.ttf");}
        arc-text {font-family:Dial;font-size:16px;radius:70px;text-align:center;
                  start-angle:-60deg;sweep-angle:120deg;}
      </style>
      <screen preview="images/p.png">
        <arc-text>{hour:D2}:{minute:D2}:{second:D2}</arc-text>
      </screen>
    </watchface>"#;
    let d = build(&lab, xml, "xmb9");
    let select = records(&d, 0, "selection");
    let sources = select
        .iter()
        .map(|item| item["source"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(sources, ["0A11", "0911", "1211", "1111", "1A11", "1911"]);
    let atlases = records(&d, 0, "atlas");
    for (field, count) in select.iter().zip([3, 10, 6, 10, 6, 10]) {
        let atlas = atlases.iter().find(|a| a["id"] == field["atlas"]).unwrap();
        let image = &atlas["image"];
        assert_eq!(image["frames"].as_array().unwrap().len(), count);
        assert!(image["width"].as_u64().unwrap() < 24 && image["height"].as_u64().unwrap() < 24);
    }
    let old = extended_xml(
        366,
        r#"v:format="auto""#,
        r#"<Widget Shape="33" X="10" Y="159"
       Format="{0:D2}:{1:D2}:{2:D2}" Data_Src_List="@hour|@minute|@second"
       Alignment="1" v:font="dial.ttf" v:size="16" Radius="70" StartAngle="-60" EndAngle="60"/>"#,
    );
    lab.write(PROJECT, old);
    compile_for_target(&lab.request(), resolve_target("xmb9").unwrap()).unwrap();
    let other = lab.details();
    for table in ["selection", "element", "atlas"] {
        assert_eq!(records(&d, 0, table), records(&other, 0, table));
    }
    let custom = |expr: &str| xml.replace("{hour:D2}:{minute:D2}:{second:D2}", expr);
    let states = build(&lab, &custom("{battery:D3}%"), "xmb9");
    assert_eq!(
        records(&states, 0, "atlas")[0]["image"]["frames"]
            .as_array()
            .unwrap()
            .len(),
        101
    );
    error(&lab, &custom("{battery:D2}"), "xmb9", "完整显示 100");
    error(&lab, &custom("{hour:D1}"), "xmb9", "至少需要 D2");
    error(&lab, &custom("{temperature:D3}"), "xmb9", "独立数字位");
}

#[test]
fn local_state_words_share_thresholds_exact_matches_and_no_data_with_images() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    lab.write("src/dial.ttf", FONT);
    let xml = r#"<watchface name="States">
      <style>
        @font-face {font-family:Dial;src:url("dial.ttf");}
        text,arc-text {font-family:Dial;font-size:16px;text-align:center;}
        arc-text {radius:60px;start-angle:-60deg;sweep-angle:120deg;}
      </style>
      <screen preview="images/p.png">
        <text value="{temperature}" refresh-ms="500">
          <frame value="0">ZERO</frame><default>OTHER</default><missing>NONE</missing>
          <frame media="(shape: round)" value="1">缺</frame>
        </text>
        <arc-text value="{second_ones}">
          <frame at="0">BEFORE</frame><frame at="5">AFTER</frame>
        </arc-text>
      </screen>
    </watchface>"#;
    let d = build(&lab, xml, "xmb9");
    let r = records(&d, 0, "selection");
    assert_eq!(r[0]["interval_ms"], 500);
    assert_eq!(r[0]["values"], json!([i32::MIN, 0, 1, i32::MAX]));
    assert_eq!(r[0]["missing_frame"], 3);
    assert_eq!(r[1]["source"], "1911");
    assert_eq!(r[1]["values"], json!([0, 5]));
    for (key, repl, reason) in [
        ("ZERO", "{minute}", "固定的单行文字"),
        ("ZERO", "缺", "字体缺少字符"),
        ("<default>OTHER</default>", "", "需要 default"),
        ("<missing>NONE", "x<missing>NONE", "不能混用模板"),
        ("value=\"0\"", "value=\"0\" src=\"p.png\"", "src"),
        (
            "font-family:Dial;font-size",
            "font-family:system;font-size",
            "本地字体",
        ),
    ] {
        error(&lab, &xml.replace(key, repl), "xmb9", reason);
    }
}

#[test]
fn negative_members_move_the_group_origin_without_moving_the_hit_target() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    let xml = document(
        r#"
      <choose style="left:155px;top:156px;width:156px;height:72px">
        <when test="{second_ones} &lt; 5" action="timer">
          <rect style="left:-40px;top:20px;width:236px;height:22px;background-color:#229977"/>
        </when>
        <otherwise style="flex-direction:row" action="alarm"><text>{second}</text></otherwise>
      </choose>"#,
    );
    let d = build(&lab, &xml, "xmws541");
    let element = records(&d, 0, "element")[0];
    assert_eq!(element["x"], 115);
    assert_eq!(element["y"], 156);
    let groups = records(&d, 0, "group");
    let id = |value: &Value| groups.iter().find(|g| g["id"] == *value).unwrap();
    let cases = &records(&d, 0, "switch")[0]["cases"];
    let first = id(&cases[0]["groups"][0]);
    assert_eq!(first["width"], 236);
    let hit = &first["children"][0];
    assert_eq!(hit["x"], 40);
    assert_eq!(id(&hit["target"])["width"], 156);
    assert_eq!(id(&hit["target"])["flags"], 0x1263);
    assert_eq!(first["children"][1]["x"], 0);
    let other = &id(&cases[1]["groups"][0])["children"][0];
    assert_eq!(other["x"], 40);
    assert!(id(&other["target"])["layout"].is_number());
}

#[test]
fn branch_offsets_move_actions_and_graphics_before_sharing_readings() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let card =
        include_str!("../../fixtures/card.xml").replace("images/{canvas}.jpg", "images/p.png");
    let shifted = card
        .replace("<choose>", r#"<choose style="left:67px;top:76px">"#)
        .replace("left:95px; top:145px", "left:28px; top:69px");
    for xml in [&card, &shifted] {
        let d = build(&lab, xml, "xmb11");
        let elements = records(&d, 0, "element");
        assert_eq!(elements.len(), 3);
        assert_eq!(elements[2]["x"], 95);
        assert_eq!(elements[2]["y"], 151);
        let groups = records(&d, 0, "group");
        let group = |id: &Value| groups.iter().find(|g| g["id"] == *id).unwrap();
        let cases = &records(&d, 0, "switch")[0]["cases"];
        for (i, flags) in [0x1263, 0x1283].into_iter().enumerate() {
            let panel = group(&cases[i]["groups"][0]);
            let hit = &panel["children"][0];
            let action = group(&hit["target"]);
            assert_eq!(action["flags"], flags);
            assert_eq!(action["width"], 60);
            assert_eq!(action["height"], 40);
            for (axis, size, expected) in [("x", "width", 95), ("y", "height", 145)] {
                let start = hit[axis].as_i64().unwrap();
                assert_eq!(start + elements[1][axis].as_i64().unwrap(), expected);
                assert_eq!(panel["children"][1][axis], start);
                assert_eq!(panel[size], start + action[size].as_i64().unwrap());
            }
        }
    }
}

#[test]
fn choice_offsets_follow_every_position_and_keep_inner_layout_and_action() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
        <options style="left:90px;top:10px;width:140px;height:80px">
          <position style="top:80px"/><position style="top:205px"/>
          <choice name="Left" thumbnail="images/图.png" action="timer"
                  style="left:-18px;top:4px;width:72px;height:30px">
            <text>{second}</text>
          </choice>
          <choice name="Right" thumbnail="images/alt.png" action="alarm"
                  style="left:32px;top:-6px;width:80px;height:32px;flex-direction:row">
            <text>{hour}</text><text>{minute}</text>
          </choice>
        </options>"#,
    );
    let d = build(&lab, &xml, "xmb10p");
    assert_eq!(
        records(&d, 0, "options")[0]["positions"],
        json!([[72, 84], [72, 209]])
    );
    let groups = records(&d, 0, "group");
    let named = |s| groups.iter().find(|g| g["name"] == s).unwrap();
    let left = &named("Left")["children"];
    assert_eq!(left[0]["y"], 10);
    assert_eq!(left[1]["y"], 10);
    let right = &named("Right")["children"][0];
    assert_eq!(right["x"], 50);
    assert_eq!(right["y"], 0);
    let inner = groups.iter().find(|g| g["id"] == right["target"]).unwrap();
    assert_eq!(inner["flags"], 0x5283);
    assert_eq!(inner["width"], 80);
    assert_eq!(inner["height"], 32);
    assert!(inner["layout"].is_number());
}

#[test]
fn interactive_switches_keep_live_middle_layers_and_relative_paint_order() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    let card = |label: &str, rule: &str| {
        let line = if label == "B" {
            r##"<rect style="width:34px;height:2px;background-color:#ee4422"/>"##
        } else {
            ""
        };
        format!(
            r#"<text>{label}</text>
            <text style="left:12px">{{battery}}%</text>
            {line}
            <panel style="left:2px;top:53px"><text>{{step_target}}</text></panel>
            <text>{rule}</text>"#
        )
    };
    let doc = document(&format!(
        r#"
      <choose style="left:89px;top:174px;width:288px;height:116px">
        <when test="{{second_ones}} &lt; 5" action="timer">{}</when>
        <otherwise action="alarm">{}</otherwise>
      </choose>"#,
        card("A", "TIMER"),
        card("B", "ALARM")
    ));
    let info = build(&lab, &doc, "xmws541");
    let switches = records(&info, 0, "switch");
    let elements = records(&info, 0, "element");
    assert_eq!(switches.len(), 3);
    assert_eq!(elements.len(), 5);
    for i in 0..3 {
        assert_eq!(elements[2 * i]["target"], switches[i]["id"]);
    }
    assert_eq!(elements[1]["x"], 101);
    assert_eq!(elements[3]["y"], 227);
    let groups = records(&info, 0, "group");
    for flags in [0x1263, 0x1283] {
        assert!(
            groups
                .iter()
                .any(|g| g["flags"] == flags && g["width"] == 288)
        );
    }
    let labels = records(&info, 0, "system_text");
    for source in ["0841", "2021"] {
        assert_eq!(
            labels
                .iter()
                .filter(|label| label["sources"] == json!([source]))
                .count(),
            1
        );
    }
    let moved = doc.replacen("top:53px", "top:59px", 1);
    let info = build(&lab, &moved, "xmws541");
    assert_eq!(records(&info, 0, "switch").len(), 1);
    error(
        &lab,
        &moved.replace("<choose ", "<text>{step_target}</text><choose "),
        "xmws541",
        "显示为零",
    );
    let identical = document(
        r#"<choose>
        <when test="{hour} &lt; 12"><text>{steps}</text></when>
        <otherwise><text>{steps}</text></otherwise>
    </choose>"#,
    );
    assert_eq!(
        records(&build(&lab, &identical, "xmws541"), 0, "system_text").len(),
        1
    );
}

#[test]
fn watch5_shows_native_arc_labels_but_omits_lua_on_both_boards() {
    let lab = Lab::new();
    lab.set_preview(432, 514);
    lab.write("src/app/lua/main.lua", "return 1");
    let mixed = document(
        r#"<arc-text style="radius:132px; start-angle:-50deg; sweep-angle:100deg">{second:D2}</arc-text>
        <lua src="app/lua/main.lua"/>"#,
    );
    let native = mixed.replace("<lua ", r#"<lua media="(target: xmrw6)" "#);
    for id in ["xmrw5", "xmrw5xring"] {
        let caps = velalab_watchface::target_capabilities(resolve_target(id).unwrap()).unwrap();
        assert!(!caps.lua_entry && !caps.lua_shortcuts && caps.lvgl9.is_empty());
        error(&lab, &mixed, id, "Lua");
        let report = build(&lab, &native, id);
        assert_eq!(
            records(&report, 0, "system_text")[0]["sources"],
            json!(["1811"])
        );
        assert_eq!(records(&report, 0, "element").len(), 1);
    }
    let full = build(&lab, &native, "xmrw6");
    assert_eq!(records(&full, 0, "element").len(), 2);
    lab.project(465, "Glint", LUA);
    lab.rejected(ID, "Lua");
}

#[test]
fn early_global_palette_marks_only_main_screen_masks_without_variant_ids() {
    let lab = Lab::new();
    lab.write("src/Dial.ttf", FONT);
    lab.set_preview(230, 328);
    let xml = r##"<watchface name="Tint">
      <style>@font-face {font-family:Dial;src:url("Dial.ttf");}</style>
      <screen preview="images/p.png" colors="#45cb55 #fbff46 #619bd6 #ffc0d7 #ffffff">
        <image src="images/图.png"/>
        <text style="color:palette;font-family:Dial;font-size:32px">{hour:D2}:{minute:D2}</text>
      </screen>
      <aod><image src="images/图.png"/></aod>
    </watchface>"##;
    let report = build(&lab, xml, "xmb8p");
    let bytes = lab.read("out/moon.face");
    // M67, 1.6.113, 267130002. Only byte 29 holds the palette count.
    assert_eq!(u32_field(&bytes, 24), 0);
    assert_eq!(&bytes[28..32], &[2, 5, 6, 0]);
    assert_eq!(u32_field(&bytes, 168), 0x45cb55);
    assert_eq!(u32_field(&bytes, 188 + 12), 188 + 2 * 88);
    let marked = report["pages"][0]["theme"]["recolor_images"]
        .as_array()
        .unwrap();
    let images = records(&report, 0, "image");
    let lists = records(&report, 0, "atlas");
    assert_eq!(images.len(), 2);
    assert!(!lists.is_empty());
    assert_eq!(marked.len(), 1 + lists.len());
    assert_eq!(images[0]["image"]["compression"], 4);
    for row in images[1..].iter().chain(&lists) {
        assert!(marked.contains(&row["id"]));
        assert_eq!(row["id"].as_u64().unwrap() & 0xf80000, 0);
        assert_eq!(row["image"]["format"], 16);
        assert_eq!(row["image"]["compression"], 5);
    }
    lab.cmd(&["unpack", "out/moon.face", "-o", "tint"]);
    let colon = images[1]["image"]["frames"][0]["path"].as_str().unwrap();
    let pixels = decoded(&lab.path("tint").join(colon)).2;
    assert!(pixels.chunks_exact(4).any(|p| p[3] != 0));
    assert!(
        pixels
            .chunks_exact(4)
            .all(|p| p[3] == 0 || p[..3] == [0x45, 0xcb, 0x55])
    );
    assert!(report["pages"][1]["theme"].get("recolor_images").is_none());
    assert_eq!(records(&report, 1, "image")[0]["image"]["compression"], 4);
    error(
        &lab,
        &xml.replace("name=", r#"images="i8-raw" name="#),
        "xmb8p",
        "i8-rle",
    );
    error(
        &lab,
        &xml.replace("color:palette", "color:#45cb55"),
        "xmb8p",
        "palette",
    );
    error(
        &lab,
        &xml.replace(
            "<aod>",
            r#"<aod><rect style="width:10px;height:10px;background-color:palette"/>"#,
        ),
        "xmb8p",
        "息屏换色",
    );
    lab.frame("45cb55.png", 5, 7, FG);
    error(
        &lab,
        &xml.replace("图.png", "{color}.png"),
        "xmb8p",
        "{color}",
    );
    lab.set_preview(234, 270);
    error(&lab, xml, "xmrw4", "colors");
}

#[test]
fn early_global_palette_preserves_hidden_frames_and_fixed_ink_after_rotation() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    let xml = r##"<watchface name="States">
      <screen preview="images/p.png" colors="#123456 #abcdef">
        <rect visible="{charging}" style="width:16px;height:36px;background-color:palette"/>
        <group style="width:32px;height:64px;rotate:90deg">
          <rect style="width:16px;height:36px;background-color:palette"/>
          <rect available="{temperature}" style="width:16px;height:36px;background-color:palette"/>
          <rect visible="{charging}" style="width:16px;height:36px;background-color:#f17231"/>
        </group>
      </screen>
    </watchface>"##;
    let report = build(&lab, xml, "xmb8p");
    lab.cmd(&["unpack", "out/moon.face", "-o", "states"]);
    let check = |row: &Value, size, mode, frames: &[[u8; 4]]| {
        let image = &row["image"];
        assert_eq!(image["compression"], mode);
        assert_eq!(image["frames"].as_array().unwrap().len(), frames.len());
        for (i, rgba) in frames.iter().enumerate() {
            let file = image["frames"][i]["path"].as_str().unwrap();
            let (w, h, data) = decoded(&lab.path("states").join(file));
            assert_eq!((w, h), size);
            assert!(data.chunks_exact(4).all(|px| px == rgba));
        }
    };
    let ink = [0x12, 0x34, 0x56, 255];
    let clear = [0; 4];
    check(records(&report, 0, "image")[0], (36, 16), 5, &[ink]);
    let lists = records(&report, 0, "atlas");
    check(lists[0], (16, 36), 5, &[clear, ink]);
    check(lists[1], (36, 16), 5, &[ink, clear]);
    check(lists[2], (36, 16), 4, &[clear, [0xf1, 0x72, 0x31, 255]]);
    lab.frame("123456.png", 5, 7, FG);
    error(
        &lab,
        &xml.replace("</group>", r#"<image src="images/{color}.png"/></group>"#),
        "xmb8p",
        "{color}",
    );
}

#[test]
fn early_global_palette_accepts_the_hidden_temperature_digit_and_sign() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    lab.write("src/Dial.ttf", FONT);
    let xml = r##"<watchface name="Temp">
      <style>@font-face {font-family:Dial;src:url("Dial.ttf");}</style>
      <screen preview="images/p.png" colors="#123456 #abcdef">
        <text hide-missing="true" style="font-family:Dial;color:palette;font-size:25px">{temperature:D3}</text>
      </screen>
    </watchface>"##;
    let report = build(&lab, xml, "xmb8p");
    assert_eq!(records(&report, 0, "digits").len(), 1);
    let lists = records(&report, 0, "atlas");
    assert_eq!(lists.len(), 2);
    assert!(lists.iter().all(|r| r["image"]["compression"] == 5));
}

#[test]
fn early_indexed_styles_use_one_aod_slot_and_short_page_directories() {
    let lab = Lab::new();
    let xml = r#"<watchface name="Early">
        <screen theme="one" preview="images/p.png"><text>A</text></screen>
        <screen theme="two" preview="images/p.png"><text>B</text></screen>
        <aod><text>Dim</text></aod>
    </watchface>"#;
    for (id, w, h) in [("xmb8p", 230, 328), ("xmrw4", 234, 270)] {
        lab.set_preview(w, h);
        let doc = build(&lab, xml, id);
        let bytes = lab.read("out/moon.face");
        assert_eq!(u32_field(&bytes, 20), 1);
        assert_eq!(u32_field(&bytes, 28), 0x60003);
        assert_eq!(u32_field(&bytes, 180), 168 + 3 * 88);
        assert_eq!(u32_field(&bytes, 172 + 88), 0);
        for (i, line) in ["A", "Dim", "B"].into_iter().enumerate() {
            assert_eq!(u32_field(&bytes, 168 + 88 * i), 0);
            assert_eq!(records(&doc, i, "system_text")[0]["format"], line);
        }
        assert_eq!(doc["pages"][1]["mode"], "aod");
        error(
            &lab,
            &xml.replace(
                "<aod>",
                r#"<aod theme="one"><text>A</text></aod><aod theme="two">"#,
            ),
            id,
            "共用息屏",
        );
        error(
            &lab,
            &xml.replace("<screen ", r##"<screen colors="#ffcc00 #cc2200" "##),
            id,
            "colors",
        );
    }
}

#[test]
fn weather_loss_preserves_zero_minus_and_sparse_conditions_in_both_inputs() {
    let lab = Lab::new();
    let mut paths = vec![];
    for i in 0..11 {
        let name = format!("{i}.png");
        lab.frame(&name, 5, 7, [i * 20, 50, 80, 255]);
        paths.push(name);
    }
    let legacy = format!(
        r#"
        <Widget Shape="30" Bitmap="图.png" Visible_Src="1"/>
        <Widget Shape="31" BitmapList="0:0.png|301:1.png" Index_Src="@weather" Visible_Src="4"/>
        <Widget Shape="32" Digits="3" BitmapList="{}" Value_Src="@temperature" Visible_Src="4"
                Blanking="1" Spacing="2" v:suffix="图.png"/>"#,
        paths.join("|")
    );
    lab.write(
        PROJECT,
        extended_xml(362, r#"v:format="auto""#, &legacy).replace("望月", "Test"),
    );
    lab.build();
    let reference = lab.details();
    let xml = document(
        r#"
        <image src="images/图.png" unavailable="{temperature}"/>
        <atlas value="{weather}" hide-missing="true">
            <frame at="0" src="images/0.png"/>
            <frame at="301" src="images/1.png"/>
        </atlas>
        <digits value="{temperature}" cells="3" src="images/{digit}.png" minus="images/10.png"
                hide-missing="true" unit="images/图.png" style="letter-spacing:2px"/>"#,
    );
    let doc = build(&lab, &xml, "xmws3");
    for kind in ["digits", "selection", "element", "atlas"] {
        assert_eq!(
            records(&doc, 0, kind),
            records(&reference, 0, kind),
            "{kind}"
        );
    }
    let maps = records(&doc, 0, "selection");
    assert_eq!(maps[0]["values"], json!([i32::MIN, i32::MAX]));
    assert_eq!(maps[1]["values"], json!([0, 99, 100, 301, i32::MAX]));
    assert_eq!(maps[2]["values"], json!([i32::MIN, 0, i32::MAX]));
    let xs = records(&doc, 0, "element")
        .iter()
        .map(|item| item["x"].as_i64().unwrap())
        .collect::<Vec<_>>();
    // Three distinct positions of the unit, one gap after each digit.
    assert_eq!(xs, [0, 0, 0, 7, 14, 21, 0]);

    let narrow = xml.replace("letter-spacing:2px", "width:25px;letter-spacing:2px");
    let small = build(&lab, &narrow, "xmws3");
    assert_eq!(records(&small, 0, "element"), records(&doc, 0, "element"));
    for (a, b, why) in [
        (r#"minus="images/10.png""#, "", "minus"),
        (
            "unavailable=",
            r#"available="{battery}" unavailable="#,
            "只能指定一项",
        ),
        ("at=\"301\"", "at=\"99\"", "99"),
        (
            "</atlas>",
            r#"<missing src="images/alt.png"/></atlas>"#,
            "missing",
        ),
    ] {
        error(&lab, &xml.replace(a, b), "xmws3", why);
    }
    for (a, b, why) in [
        (r#"Visible_Src="1""#, r#"Visible_Src="3""#, "Visible_Src"),
        ("@temperature", "@battery", "数据源"),
    ] {
        lab.write(PROJECT, extended_xml(362, "", &legacy.replace(a, b)));
        lab.rejected(ID, why);
    }
}

#[test]
fn padded_local_reading_hides_its_prefix_and_unit_together() {
    let lab = Lab::new();
    lab.write("src/Dial.ttf", FONT);
    let xml = r#"<watchface name="Test">
        <style>@font-face {font-family:Dial;src:url("Dial.ttf");}</style>
        <screen preview="images/p.png">
            <text hide-missing="true" style="font-family:Dial;font-size:26px;height:42px">AIR {temperature:D3} C</text>
        </screen>
    </watchface>"#;
    let actual = build(&lab, xml, "xmws3");
    let fprj = extended_xml(
        362,
        r#"v:format="auto""#,
        r#"<Widget Shape="33" Visible_Src="4" Width="466" Height="42" Format="AIR {0:D3} C"
                v:font="Dial.ttf" v:size="26" Data_Src_List="@temperature"/>"#,
    )
    .replace("望月", "Test");
    lab.write(PROJECT, &fprj);
    lab.build();
    let reference = lab.details();
    for kind in ["digits", "element", "selection", "atlas"] {
        assert_eq!(
            records(&actual, 0, kind),
            records(&reference, 0, kind),
            "{kind}"
        );
    }
    // Prefix, minus and unit each have a transparent missing state.
    let masks = records(&actual, 0, "selection");
    assert_eq!(masks.len(), 3);
    assert!(masks.iter().all(|m| m["missing_frame"].is_number()));
    error(
        &lab,
        &xml.replace("} C", "} {battery:D3}%"),
        "xmws3",
        "同一个数据源",
    );
    error(
        &lab,
        &xml.replace("{temperature:D3}", "NA"),
        "xmws3",
        "需要数字",
    );
    lab.write(PROJECT, fprj.replace("@temperature", "@battery"));
    lab.rejected(ID, "数据源");
}

#[test]
fn local_units_follow_the_number_anchor_and_can_disappear_with_it() {
    let lab = Lab::new();
    lab.write("src/Dial.ttf", FONT);
    let xml = r##"<watchface name="Cold">
    <screen preview="images/p.png">
        <text cells="3" hide-missing="true">{temperature}C</text>
        <text cells="3" style="top:40px">{temperature}C</text>
    </screen>
    <style>
      @font-face {font-family:Dial;src:url("Dial.ttf");}
      text {font-family:Dial;font-size:26px;text-align:right;letter-spacing:4px;left:16px;width:168px;height:38px;}
    </style>
    </watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    let elements = records(&doc, 0, "element");
    // The unit remains fixed at the right, the minus sign has two possible positions.
    assert_eq!(records(&doc, 0, "selection").len(), 3);
    assert_eq!(elements[3]["x"], 184);
    assert_eq!(elements[4]["x"], 184);
    assert_eq!(elements[4]["y"], 40);
    error(
        &lab,
        &xml.replace("font-family:Dial;font-size", "font-family:system;font-size"),
        "xmws3",
        "本地字体",
    );
    error(
        &lab,
        &xml.replace("{temperature}C", "{distance_km:F1}"),
        "xmws3",
        "整数",
    );
}

#[test]
fn linked_slots_keep_choice_identity_when_the_aod_has_a_different_paint_order() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let a =
        r#"<choice name="Walk" thumbnail="images/图.png"><image src="images/图.png"/></choice>"#;
    let b =
        r#"<choice name="Rest" thumbnail="images/alt.png"><image src="images/alt.png"/></choice>"#;
    let xml = format!(
        r#"<watchface name="Follow">
        <screen preview="images/p.png">
            <options link="1" default="Rest">{a}{b}</options>
            <options link="2">{b}{a}</options>
        </screen>
        <aod>
            <options link="2">{a}{b}</options>
            <options link="1">{b}{a}</options>
        </aod>
    </watchface>"#
    );
    let doc = build(&lab, &xml, "xmb11");
    let bytes = lab.read("out/moon.face");
    assert_eq!(bytes[30] & 6, 6); // a single style needs both AOD and editor
    for i in 0..2 {
        let els = records(&doc, i, "element");
        let options = records(&doc, i, "options");
        let groups = records(&doc, i, "group");
        for (j, o) in options.iter().enumerate() {
            let first = i == j;
            assert_eq!(o["mode"], 2);
            assert_eq!(o["link"], if first { 1 } else { 2 });
            assert_eq!(els[j]["default_index"], u8::from(first));
            let name = groups.iter().find(|g| g["id"] == o["targets"][0]).unwrap();
            assert_eq!(name["name"], if first { "Walk" } else { "Rest" });
        }
    }
    error(&lab, &xml, "xmb10", "组件联动");
    let (day, night) = xml.split_once("<aod>").unwrap();
    for (a, b, why) in [
        ("link=\"2\"", "link=\"1\"", "重复"),
        ("link=\"1\"", "link=\"3\"", "对应主屏"),
        ("link=\"2\"", "link=\"0\"", "1..9"),
        ("Walk", "Ride", "候选项名称"),
        (a, "", "候选项"),
        ("link=\"1\"", "link=\"1\" default=\"Walk\"", "初始选项"),
    ] {
        error(
            &lab,
            &format!("{day}<aod>{}", night.replacen(a, b, 1)),
            "xmb11",
            why,
        );
    }
}

#[test]
fn media_reads_the_same_capabilities_for_pages_nodes_and_css() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = r#"<watchface name="Select">
       <screen media="(width: 336px)" preview="images/p.png">
           <text media="(supports: linked_options)">Cards</text>
           <text media="(lacks: linked_options)">Plain</text>
       </screen>
       <style>@media (supports: rotated_system_text) { text { rotate: 20deg; } }</style>
    </watchface>"#;
    for (id, caption, angle) in [("xmb9p", "Plain", 0), ("xmb10p", "Cards", 200)] {
        let report = build(&lab, xml, id);
        let labels = records(&report, 0, "system_text");
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0]["format"], caption);
        assert_eq!(labels[0]["bounds"]["angle_tenths"], angle);
    }
    let narrowed = xml.replace(
        "(width: 336px)",
        "(width: 336px) and (supports: linked_options)",
    );
    let targets = project_targets(&source(&lab, &narrowed).project).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].id, "xmb10p");
    error(
        &lab,
        &xml.replace("linked_options", "linked_option"),
        "xmb9p",
        "linked_option",
    );
}

#[test]
fn media_can_test_each_public_boolean_capability() {
    let lab = Lab::new();
    let targets = velalab_watchface::targets().unwrap();
    let info = json!(targets);
    for (key, value) in info[0].as_object().unwrap() {
        if !value.is_boolean() {
            continue;
        }
        let xml = format!(
            r#"<watchface name="Check"><screen media="(supports: {key})" preview="missing.png"/></watchface>"#
        );
        let matches = project_targets(&source(&lab, &xml).project).unwrap();
        for item in info.as_array().unwrap() {
            assert_eq!(
                matches.iter().any(|t| t.id == item["id"]),
                item[key],
                "{key} for {}",
                item["id"]
            );
        }
    }
}

#[test]
fn system_text_modes_match_their_media_flags_on_every_canvas() {
    let lab = Lab::new();
    for t in velalab_watchface::targets().unwrap() {
        let (w, h) = t.profile.canvas;
        lab.set_preview(w.into(), h.into());
        for (mode, capability, allowed, reason) in [
            ("wrap", "system_text_wrap", t.system_text_wrap, "自动折行"),
            (
                "scroll",
                "system_text_overflow",
                t.system_text_overflow,
                "滚动",
            ),
        ] {
            let label = format!(
                r#"<text style="width:144px;height:64px;text-overflow:{mode}">Long forecast</text>"#
            );
            let xml = document(&format!(
                r#"<group media="(supports: {capability})">{label}</group>
                   <text media="(lacks: {capability})" style="text-overflow:dots">Brief</text>"#
            ));
            let d = build(&lab, &xml, t.id);
            let items = records(&d, 0, "system_text");
            assert_eq!(items.len(), 1);
            if allowed {
                assert_eq!(items[0]["overflow"], mode, "{}", t.id);
            } else {
                assert_eq!(items[0]["format"], "Brief");
                assert_eq!(items[0]["overflow"], "dots");
                error(&lab, &document(&label), t.id, reason);
            }
        }
    }
}

#[test]
fn system_digits_is_a_device_font_not_a_unicode_fallback() {
    let lab = Lab::new();
    let xml = document(
        r#"<text style="font-family:system-digits">{hour:D2}:{minute:D2} ({battery}%) ±1℃</text>"#,
    );
    lab.set_preview(212, 520);
    let doc = build(&lab, &xml, "xmb11");
    let t = records(&doc, 0, "system_text")[0];
    assert_eq!(t["font_id"], 4);
    assert_eq!(t["format"], "%02d:%02d (%d%%) ±1℃");
    error(
        &lab,
        &xml.replace("{battery}%", "{steps}步"),
        "xmb11",
        "缺少字符",
    );
    error(
        &lab,
        &xml.replace("system-digits", "system-not-digits"),
        "xmb11",
        "@font-face",
    );
    lab.set_preview(192, 490);
    error(&lab, &xml, "xmb9", "system-digits");
    lab.set_preview(466, 466);
    let sunrise = document(
        r#"<text media="(supports: system_digits)" style="font-family:system-digits">{sunrise_hour:D2}:{sunrise_minute:D2}</text>"#,
    );
    let doc = build(&lab, &sunrise, "xmws4");
    let label = records(&doc, 0, "system_text")[0];
    assert_eq!(label["font_id"], 4);
    assert_eq!(label["sources"], json!(["B031", "B831"]));
}

#[test]
fn curved_text_keeps_color_spans_and_repeated_fields_in_one_record() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = r#"<watchface name="Halo">
      <screen preview="images/p.png">
        <arc-text><span class="cap">BAT </span><span id="power">{battery}%</span> {battery}
          <span media="(shape: round)">{not_selected}</span>
        </arc-text>
      </screen>
      <style>
        arc-text {radius:74px; font-size:20px}
        span {color:#67ddb9}
        .cap {color:#ffffdd}
        #power {color:#fcdf95}
      </style>
    </watchface>"#;
    let d = build(&lab, xml, "xmb11");
    let t = records(&d, 0, "system_text");
    assert_eq!(t.len(), 1);
    assert_eq!(t[0]["format"], "#ffffdd BAT ##fcdf95 %d%%# %d");
    assert_eq!(t[0]["sources"], json!(["0841", "0841"]));
    for (from, to, reason) in [
        ("arc-text", "text", "arc-text"),
        ("color:#67ddb9", "top:4px", "span"),
        ("color:#fcdf95", "color:palette", "color"),
        ("BAT ", "#BAT ", "保留符号"),
        ("BAT ", "{bogus}", "bogus"),
    ] {
        let mut bad = xml.replace(from, to);
        if to == "text" {
            bad = bad.replace("radius:74px;", "");
        }
        error(&lab, &bad, "xmb11", reason);
    }
}

#[test]
fn tilted_local_clock_keeps_lit_columns_and_separator_on_one_baseline() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    lab.write("src/dial.ttf", FONT);
    let sheet = r#"<watchface name="Lean">
    <style>
      @font-face {font-family:Dial;src:url("dial.ttf");}
      text {font-family:Dial;font-size:24px; text-align:center; height:130px; rotate:-45deg;}
    </style>
    <screen preview="images/p.png"><text>{world_hour24:D2}:{world_minute:D2}</text></screen>
    </watchface>"#;
    let d = build(&lab, sheet, "xmb9");
    let sources: Vec<_> = records(&d, 0, "selection")
        .iter()
        .map(|s| s["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["3214", "3114", "1214", "1114"]);
    let items = records(&d, 0, "element");
    assert_eq!(items.len(), 5);
    let get = |i: usize| {
        (
            items[i]["x"].as_i64().unwrap(),
            items[i]["y"].as_i64().unwrap(),
        )
    };
    assert!(get(0).0 < get(2).0 && get(2).0 < get(4).0);
    assert!(get(0).1 > get(2).1 && get(2).1 > get(4).1);
    let short = build(&lab, &sheet.replace("130px", "12px"), "xmb9");
    assert_eq!(records(&short, 0, "atlas"), records(&d, 0, "atlas"));
    for (i, cell) in records(&short, 0, "element").iter().enumerate() {
        assert_eq!(cell["x"], get(i).0);
        assert!((cell["y"].as_i64().unwrap() - (get(i).1 - 59)).abs() <= 1);
    }
    let other = extended_xml(
        366,
        r#"v:format="auto""#,
        r#"<Widget Shape="33" Name="clock_angle[-450]" X="0" Y="0" Width="192" Height="130"
        Format="{0:D2}:{1:D2}" Data_Src_List="@world_hour24|@world_minute"
        Alignment="1" v:font="dial.ttf" v:size="24"/>"#,
    );
    lab.write(PROJECT, other);
    compile_for_target(&lab.request(), resolve_target("xmb9").unwrap()).unwrap();
    let old = lab.details();
    for table in ["selection", "element", "atlas"] {
        assert_eq!(records(&d, 0, table), records(&old, 0, table));
    }
}

#[test]
fn group_weather_masks_replace_only_synthetic_boundaries_and_restore_the_right_frame() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.frame("default.png", 5, 7, BG);
    for (source, last, resume) in [("weather_icon", 37, 40), ("weather", 98, 100)] {
        let atlas = format!(
            r#"<atlas value="{{{source}}}">
              <frame value="{last}" src="images/图.png"/>
              <default src="images/default.png"/>
            </atlas>"#
        );
        let group = |body: &str| {
            document(&format!(
                r#"<group available="{{{source}}}">{body}</group>"#
            ))
        };
        let grouped = build(&lab, &group(&atlas), "xmb11");
        let local = atlas.replace("<atlas ", r#"<atlas hide-missing="true" "#);
        for xml in [document(&local), group(&local)] {
            let d = build(&lab, &xml, "xmb11");
            assert_eq!(grouped["pages"], d["pages"]);
        }
        assert_eq!(
            records(&grouped, 0, "selection")[0]["values"],
            json!([i32::MIN, last, last + 1, resume, i32::MAX])
        );
        lab.cmd(&["unpack", "out/moon.face", "-o", source]);
        let list = &records(&grouped, 0, "atlas")[0]["image"]["frames"];
        let pixels =
            |i: usize| decoded(&lab.path(source).join(list[i]["path"].as_str().unwrap())).2;
        assert_ne!(pixels(0), pixels(1));
        assert_eq!(pixels(3), pixels(0));
        assert_eq!(pixels(2), pixels(4));
        assert!(pixels(2).chunks_exact(4).all(|p| p[3] == 0));

        // Explicit matches at both ends of the reserved range. A key
        // exactly at the first known code wins over the implicit default.
        let next = atlas.replace(
            "</atlas>",
            &format!(r#"<frame value="{resume}" src="images/图.png"/></atlas>"#),
        );
        let d = build(&lab, &group(&next), "xmb11");
        assert_eq!(
            records(&d, 0, "selection")[0]["values"],
            json!([i32::MIN, last, last + 1, resume, resume + 1, i32::MAX])
        );
        for unknown in last + 1..resume {
            let extra = format!(r#"<frame value="{unknown}" src="images/default.png"/>"#);
            let xml = group(&atlas.replace("<default ", &format!("{extra}<default ")));
            error(&lab, &xml, "xmb11", &format!("{unknown} 帧"));
            let xml = group(&format!(
                r#"<atlas value="{{{source}}}"><frame at="{unknown}" src="images/图.png"/></atlas>"#
            ));
            error(&lab, &xml, "xmb11", &format!("{unknown} 帧"));
        }
    }
}

#[test]
fn first_weather_threshold_still_covers_low_values_after_hiding_unknown_codes() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.frame("second.png", 5, 7, BG);
    for (source, unknown, resume) in [("weather_icon", 38, 40), ("weather", 99, 100)] {
        // An at-list clamps to frame 0 even below its first threshold.
        for start in [resume, resume + 5] {
            let xml = document(&format!(
                r#"<atlas value="{{{source}}}" hide-missing="true">
                <frame at="{start}" src="images/图.png"/>
                <frame at="120" src="images/second.png"/>
            </atlas>"#
            ));
            let d = build(&lab, &xml, "xmb11");
            let r = records(&d, 0, "selection")[0];
            assert_eq!(
                r["values"],
                json!([i32::MIN, unknown, resume, 120, i32::MAX])
            );
            assert_eq!(r["missing_frame"], 4);
            let dir = format!("{source}-{start}");
            lab.cmd(&["unpack", "out/moon.face", "-o", &dir]);
            let list = &records(&d, 0, "atlas")[0]["image"]["frames"];
            let pixels =
                |i: usize| decoded(&lab.path(&dir).join(list[i]["path"].as_str().unwrap())).2;
            assert_eq!(pixels(0), pixels(2));
            assert_ne!(pixels(0), pixels(3));
            assert_ne!(pixels(0), pixels(1));
            assert_eq!(pixels(1), pixels(4));
        }
    }
}

#[test]
fn exact_weather_words_inherit_availability_through_a_rotated_group() {
    let lab = Lab::new();
    lab.write("src/dial.ttf", FONT);
    let xml = r#"<watchface name="States">
      <style>
        @font-face {font-family:Dial;src:url("dial.ttf");}
        text {font-family:Dial;font-size:16px;width:90px;height:32px;}
      </style>
      <screen preview="images/p.png">
        <group available="{weather}" style="width:90px;height:32px;rotate:90deg">
          <text value="{weather}"><default>OK</default><frame value="98">END</frame></text>
        </group>
      </screen>
    </watchface>"#;
    let d = build(&lab, xml, "xmws3");
    assert_eq!(
        records(&d, 0, "selection")[0]["values"],
        json!([i32::MIN, 98, 99, 100, i32::MAX])
    );
    error(&lab, &xml.replace("98", "99"), "xmws3", "99 帧");
}

#[test]
fn weather_icon_reserves_both_unknown_states_and_has_a_portable_alternative() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = document(
        r#"<atlas value="{weather_icon}" hide-missing="true"
                                  media="(supports: weather_icon)">
        <frame value="5" src="images/图.png"/><frame value="37" src="images/alt.png"/>
        <default src="images/图.png"/>
      </atlas>
      <text media="(lacks: weather_icon)">{weather}</text>"#,
    );
    let d = build(&lab, &xml, "xmb11");
    let icons = records(&d, 0, "selection");
    assert_eq!(icons[0]["source"], "7832");
    assert_eq!(
        icons[0]["values"],
        json!([i32::MIN, 5, 6, 37, 38, 40, i32::MAX])
    );
    error(&lab, &xml.replace("37", "39"), "xmb11", "39");
    let d = build(&lab, &xml, "xmb10");
    assert!(records(&d, 0, "selection").is_empty());
    error(
        &lab,
        &document("<text>{weather_icon}</text>"),
        "xmb10",
        "weather_icon",
    );
}

#[test]
fn alternative_layouts_share_their_art_and_world_clock_hands() {
    let lab = Lab::new();
    let xml = r#"<watchface name="Zones">
      <style>
      @media (width: 212px), (shape: round) and (supports: weather_icon) {
        hand {center: 38px 35px; transform-origin: 2px 3px;}
      }
      </style>
      <screen media="(width: 212px), (shape: round) and (supports: weather_icon)" preview="images/p.png">
        <hand value="{world_hour24}" src="images/图.png"/>
        <hand value="{world_minute}" src="images/图.png"/>
        <hand value="{world_second}" src="images/图.png"/>
      </screen>
    </watchface>"#;
    let req = source(&lab, xml);
    let names = project_targets(&req.project)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect::<Vec<_>>();
    assert!(names.contains(&"xmb10") && names.contains(&"xmws541"));
    assert!(names.contains(&"xmws5") && !names.contains(&"xmb10p"));
    for (id, w, h) in [
        ("xmb10", 212, 520),
        ("xmws541", 466, 466),
        ("xmws5", 480, 480),
    ] {
        lab.set_preview(w, h);
        let doc = build(&lab, xml, id);
        let hands = records(&doc, 0, "pointer");
        assert_eq!(hands.len(), 3);
        assert_eq!(hands[0]["source"], "3014");
        assert_eq!(hands[1]["source"], "1014");
        assert_eq!(hands[2]["source"], "1814");
        assert_eq!(records(&doc, 0, "element")[0]["x"], 36);
    }
    error(
        &lab,
        &xml.replace("weather_icon", "misspelled"),
        "xmb10",
        "misspelled",
    );
    error(
        &lab,
        &xml.replace(", (shape: round)", ", , (shape: round)"),
        "xmb10",
        "括号",
    );
}

#[test]
fn clock_only_fonts_and_short_tens_sheets_do_not_require_unreachable_glyphs() {
    let lab = Lab::new();
    lab.write("src/dial.ttf", super::controls::test_glyphs(false));
    let xml = r#"<watchface name="Subset">
       <style>@font-face { font-family:Dial; src:url("dial.ttf"); }</style>
       <screen preview="images/p.png">
         <text style="font-family:Dial; font-size:26px">{hour24:D2}.{minute:D2}</text>
       </screen></watchface>"#;
    let info = build(&lab, xml, "xmws3");
    assert_eq!(records(&info, 0, "digits").len(), 2);
    let signed = xml.replace("{hour24:D2}.{minute:D2}", "{temperature:D3}");
    error(&lab, &signed, "xmws3", "缺少字符");
    let f = r#"<Widget Shape="32" v:font="dial.ttf" v:size="26" Digits="2" Value_Src="0811"/>"#;
    lab.write(PROJECT, extended_xml(362, "", f));
    let b = lab.build();
    assert_eq!(b[pos(&b, 3, 0) + 1], 10);
    lab.write(
        PROJECT,
        extended_xml(362, "", &format!("{f}{}", f.replace("0811", "2031"))),
    );
    lab.rejected(ID, "缺少字符");

    for (name, n) in [
        ("month_tens", 2),
        ("day_tens", 4),
        ("hour12_tens", 2),
        ("world_hour24_tens", 3),
        ("world_second_tens", 6),
        ("tomorrow_day_tens", 4),
        ("day_period", 9),
    ] {
        let short = |count| {
            document(&format!(
                r#"<digits cells="1" value="{{{name}}}">{}</digits>"#,
                r#"<frame src="images/图.png"/>"#.repeat(count)
            ))
        };
        build(&lab, &short(n), "xmws3");
        error(&lab, &short(n - 1), "xmws3", "数字图集");
    }
}

#[test]
fn root_typos_cannot_silently_publish_the_default_version_or_skip_conversion() {
    let lab = Lab::new();
    let xml = document("<text>{hour:D2}</text>");
    for key in ["versoin", "lua-image", "lang-zz", "target"] {
        let invalid = xml.replace("<watchface ", &format!(r#"<watchface {key}="12345" "#));
        error(&lab, &invalid, "xmws3", key);
    }
    error(
        &lab,
        &xml.replace("<screen", "oops<screen"),
        "xmws3",
        "文字",
    );
}

#[test]
fn bitmap_encoding_is_independent_of_page_format_and_live_group_width() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let template = r#"<watchface name="Modes" images="MODE">
        <screen preview="images/p.png">
          <choose>
            <when test="{second} &lt; 30"><image src="images/图.png"/></when>
            <otherwise><image src="images/alt.png"/></otherwise>
          </choose>
        </screen>
        <aod><image src="images/图.png"/></aod>
    </watchface>"#;
    for (mode, format, compression) in [
        ("truecolor-raw", 0, 0),
        ("truecolor-rle", 0, 4),
        ("i8-raw", 16, 0),
        ("i8-rle", 16, 4),
    ] {
        let report = build(&lab, &template.replace("MODE", mode), "xmb11");
        assert_eq!(report["format_version"], 0x900);
        assert_eq!(records(&report, 0, "condition").len(), 1);
        for page in 0..=1 {
            let image = &records(&report, page, "image")[0]["image"];
            assert_eq!(image["format"], format);
            assert_eq!(image["compression"], compression);
        }
    }
    error(&lab, template, "xmb11", "images");
}

#[test]
fn animation_tolerance_bounds_cumulative_drift_and_preserves_all_frames() {
    let lab = Lab::new();
    // 12 fps stored in centiseconds, with a partial cycle at the end.
    let frames = (0..49)
        .map(|i| {
            let duration = if i % 3 == 1 { 90 } else { 80 };
            lab.frame(&format!("f{i}.png"), 2, 2, [i, 50, 100, 255]);
            format!(r#"<frame src="images/f{i}.png" duration-ms="{duration}"/>"#)
        })
        .collect::<String>();
    let s = document(&format!(r#"<animation repeat="2">{frames}</animation>"#));
    error(&lab, &s, "xmws3", "255");
    let with_budget = |ms| {
        s.replace(
            "<animation ",
            &format!(r#"<animation tolerance-ms="{ms}" "#),
        )
    };
    let doc = build(&lab, &with_budget(20), "xmws3");
    let anim = records(&doc, 0, "animation")[0];
    assert_eq!(anim["repeat"], 2);
    assert_eq!(anim["interval_ms"], 83);
    let images = records(&doc, 0, "atlas")[0]["image"]["frames"]
        .as_array()
        .unwrap();
    assert_eq!(images.len(), 49);
    // A tighter bound can force holds but must not admit the 49 x 83ms cycle.
    let doc = build(&lab, &with_budget(10), "xmws3");
    assert!(
        records(&doc, 0, "atlas")[0]["image"]["frames"]
            .as_array()
            .unwrap()
            .len()
            > 49
    );
}

#[test]
fn refresh_periods_survive_native_and_sampled_controls() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    let xml = document(
        r#"
      <hand value="{minute}" src="images/图.png" refresh-ms="60000"/>
      <hand value="{second}" src="images/图.png" refresh-ms="16"/>"#,
    );
    let data = build(&lab, &xml, "xmws3");
    let hands = records(&data, 0, "pointer");
    assert_eq!(hands[0]["interval_ms"], 60000);
    assert_eq!(hands[1]["interval_ms"], 16);
    let fast = build(&lab, &xml.replace("16", "15"), "xmws3");
    assert_eq!(records(&fast, 0, "pointer")[1]["interval_ms"], 15);
    let sampled = document(
        r#"<gauge value="{second}" max="2" render="frames"
        src="images/图.png" refresh-ms="60000" style="width:20px;height:20px"/>"#,
    );
    let data = build(&lab, &sampled, "xmws3");
    assert_eq!(records(&data, 0, "selection")[0]["interval_ms"], 60000);
}

#[test]
fn native_text_uses_the_size_and_radius_fields_without_editor_limits() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = document(
        r#"<text refresh-ms="65535" style="font-size:8px">{minute:D15}</text>
           <arc-text style="font-size:255px;radius:1023px;start-angle:0deg;sweep-angle:20deg">8</arc-text>"#,
    );
    let data = build(&lab, &xml, "xmb10");
    let labels = records(&data, 0, "system_text");
    assert_eq!(labels[0]["size"], 8);
    assert_eq!(labels[0]["interval_ms"], 65535);
    assert_eq!(labels[0]["format"], "%015d");
    assert_eq!(labels[1]["size"], 255);
    assert_eq!(labels[1]["arc"]["radius"], 1023);
    error(&lab, &xml.replace("255px", "256px"), "xmb10", "字号");
    error(&lab, &xml.replace("1023px", "1024px"), "xmb10", "半径");
    let repeated = |n| document(&format!("<text>{}</text>", "{second_ones}".repeat(n)));
    let data = build(&lab, &repeated(15), "xmb10");
    assert_eq!(
        records(&data, 0, "system_text")[0]["sources"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
    error(&lab, &repeated(16), "xmb10", "15 个动态字段");
}

#[test]
fn local_seconds_can_match_a_sweeping_hand_without_timing_the_separator() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    lab.write("src/Dial.ttf", FONT);
    let src = r#"<watchface name="Sweep">
      <screen preview="images/p.png">
        <text refresh-ms="16">{minute:D2}:{second:D2}</text>
        <text style="rotate:15deg" refresh-ms="33">{minute:D2}:{second:D2}</text>
      </screen>
      <style>
        @font-face {font-family: Dial; src: url("Dial.ttf");}
        text {font-family: Dial; font-size: 22px; height: 72px;}
      </style>
    </watchface>"#;
    let data = build(&lab, src, "xmws3");
    for (kind, count, interval) in [("digits", 2, 16), ("selection", 4, 33)] {
        let fields = records(&data, 0, kind);
        assert_eq!(fields.len(), count);
        assert!(fields.iter().all(|v| v["interval_ms"] == interval));
    }
    error(
        &lab,
        &src.replace("{minute:D2}:{second:D2}", "10:30"),
        "xmws3",
        "refresh-ms",
    );
    let widget = r#"<Widget Shape="33" Width="184" Height="62" Format="{0:D2}:{1:D2}"
        Data_Src_List="@minute|@second" v:font="Dial.ttf" v:size="22" v:refresh-ms="16"/>"#;
    lab.write(PROJECT, extended_xml(362, "", widget));
    lab.build();
    let data = lab.details();
    let fields = records(&data, 0, "digits");
    assert_eq!(fields.len(), 2);
    assert!(fields.iter().all(|v| v["interval_ms"] == 16));
}

#[test]
fn quarter_turns_preserve_native_digits_and_rotate_the_button_pixels_and_bounds() {
    let lab = Lab::new();
    let pixel = |n| [n, 16, 201, 255];
    lab.write(
        "src/images/icon.png",
        png(3, 2, &(1..=6).flat_map(pixel).collect::<Vec<_>>()),
    );
    let xml = document(&format!(
        r#"<group style="left:11px;top:13px;width:64px;height:40px;rotate:90deg">
            <image style="left:6px;top:5px" action="timer" src="images/icon.png"/>
            <digits value="{{second}}" cells="2" leading-zero="true"
                    style="left:12px;top:9px;text-align:center">{}</digits>
        </group>"#,
        r#"<frame src="images/图.png"/>"#.repeat(10)
    ));
    let d = build(&lab, &xml, "xmws3");
    let numbers = records(&d, 0, "digits");
    assert_eq!(numbers[0]["angle"], 900);
    let elements = records(&d, 0, "element");
    assert_eq!(elements[0]["x"], 44);
    assert_eq!(elements[0]["y"], 19);
    assert_eq!(elements[1]["x"], 42);
    assert_eq!(elements[1]["y"], 30);
    let hit = records(&d, 0, "group")[0];
    assert_eq!(hit["width"], 2);
    assert_eq!(hit["height"], 3);
    lab.cmd(&["unpack", "out/moon.face", "-o", "turned"]);
    let frame = &records(&d, 0, "image")[0]["image"]["frames"][0]["path"];
    assert_eq!(
        decoded(&lab.path("turned").join(frame.as_str().unwrap())),
        (
            2,
            3,
            [4, 1, 5, 2, 6, 3].into_iter().flat_map(pixel).collect()
        )
    );
    let fprj = format!(
        r#"<Widget Shape="34" Name="group_rot_90" X="11" Y="13" Width="64" Height="40">
        <Widget Name="btn_[timer]_RGBA" Shape="30" Bitmap="icon.png" X="6" Y="5"/>
        <Widget Shape="32" X="12" Y="9" Digits="2" Alignment="1" Value_Src="@second" Blanking="0" BitmapList="{}"/>
    </Widget>"#,
        ["图.png"; 10].join("|")
    );
    lab.write(PROJECT, extended_xml(362, r#"v:format="auto""#, &fprj));
    lab.build();
    let legacy = lab.details();
    for kind in ["digits", "element", "group", "image"] {
        assert_eq!(records(&d, 0, kind), records(&legacy, 0, kind), "{kind}");
    }
    let large = fprj.replace(r#"Shape="30""#, r#"Shape="30" Width="12" Height="8""#);
    lab.write(PROJECT, extended_xml(362, r#"v:format="auto""#, &large));
    lab.build();
    let larger = lab.details();
    let hit = records(&larger, 0, "group")[0];
    assert_eq!(hit["width"], 8);
    assert_eq!(hit["children"][0]["x"], 6);
    lab.project(362, "S", &fprj.replace("_90", "_m90"));
    lab.build();
    let left = lab.details();
    assert_eq!(records(&left, 0, "digits")[0]["angle"], -900);
    assert_eq!(records(&left, 0, "button")[0]["width"], 2);
    lab.project(362, "S", &fprj.replace("_90", "_45"));
    lab.rejected(ID, "group_rot");
    error(&lab, &xml.replace("90deg", "45deg"), "xmws3", "90 度");
}

#[test]
fn fprj_rows_advance_by_the_turned_box_including_unpainted_space() {
    let lab = Lab::new();
    for (turn, w, h) in [("90", 60, 20), ("M90", 60, 20), ("180", 20, 60)] {
        // Neither the union of painted pixels nor a single layer measures
        // the cell. Both a flattened and a clickable group use the same box.
        let row = format!(
            r#"<Widget Shape="39" Y="220" Spacing="4">
              <Widget Shape="34" Name="Group_Rot_{turn}" Width="20" Height="60">
                <Widget Shape="44" Width="4" Height="10" Color="FFCC00"/>
                <Widget Shape="44" X="8" Y="20" Width="4" Height="4" Color="225500"/>
              </Widget>
              <Widget Shape="44" Width="8" Height="8" Color="CC44FF"/>
            </Widget>"#
        );
        lab.project(362, "Row", &row);
        lab.build();
        let flat = lab.details();
        let elements = records(&flat, 0, "element");
        assert_eq!(elements.len(), 3);
        assert_eq!(elements[2]["x"], w + 4);
        assert_eq!(elements[2]["y"], 220);

        let clickable = row.replace(r#"Shape="34""#, r#"Shape="34" v:action="timer""#);
        lab.write(PROJECT, extended_xml(362, r#"v:format="auto""#, &clickable));
        lab.build();
        let grouped = lab.details();
        let group = records(&grouped, 0, "group")[0];
        assert_eq!(group["width"], w);
        assert_eq!(group["height"], h);
        assert_eq!(records(&grouped, 0, "element")[1]["x"], w + 4);

        let fixed = row.replace(r#"Y="220""#, r#"Width="60" AutoWidth_En="0" Alignment="2""#);
        lab.project(362, "Row", &fixed);
        if w == 60 {
            lab.rejected(ID, "横排内容宽度 72");
        } else {
            lab.build();
            assert_eq!(records(&lab.details(), 0, "element")[2]["x"], 52);
        }
    }
}

#[test]
fn rotated_panel_uses_the_final_box_in_a_row_and_transforms_dial_geometry() {
    let lab = Lab::new();
    let xml = document(
        r#"<row>
        <panel action="timer" style="width:80px;height:60px;rotate:-90deg">
            <hand value="{second}" src="images/图.png" style="transform-origin:2px 4px"/>
            <line value="{battery}" marker="images/图.png"
                  style="width:60px;height:10px;from:2px 4px;to:57px 4px;marker-offset:2px 1px"/>
            <arc value="{second}" max="60" style="width:50px;height:44px;center:20px 25px;radius:14px;start-angle:20deg"/>
        </panel>
        <image src="images/图.png"/>
    </row>"#,
    );
    let d = build(&lab, &xml, "xmws3");
    let panel = records(&d, 0, "group")[0];
    assert_eq!(panel["width"], 60);
    assert_eq!(panel["height"], 80);
    assert_eq!(panel["children"][0]["x"], 28);
    assert_eq!(panel["children"][0]["y"], 36);
    assert_eq!(records(&d, 0, "element")[1]["x"], 60);
    assert_eq!(records(&d, 0, "pointer")[0]["start_tenths"], -900);
    let bars = records(&d, 0, "progress");
    let line = &bars[0]["geometry"];
    assert_eq!(line["start"], json!([4, 58]));
    assert_eq!(line["end"], json!([4, 3]));
    assert_eq!(line["marker"]["offset"], json!([1, -2]));
    let arc = &bars[1]["geometry"];
    assert_eq!(arc["center"], json!([25, 30]));
    assert_eq!(arc["start_tenths"], -700);
    error(
        &lab,
        &xml.replace("rotate:", "flex-direction:row;rotate:"),
        "xmws3",
        "固定排版",
    );
}

#[test]
fn turned_missing_value_overlays_keep_unit_and_minus_on_the_number_axis() {
    let lab = Lab::new();
    let page = document(&format!(
        r#"<group style="width:50px;height:32px;rotate:90deg">
            <digits value="{{temperature}}" cells="3" hide-missing="true" unit="images/图.png"
                    style="left:3px;top:4px;letter-spacing:2px">{}</digits>
        </group>"#,
        r#"<frame src="images/图.png"/>"#.repeat(11)
    ));
    let d = build(&lab, &page, "xmws3");
    let elements = records(&d, 0, "element");
    let points: Vec<_> = elements.iter().map(|w| json!([w["x"], w["y"]])).collect();
    assert_eq!(
        points,
        vec![
            json!([21, 3]),
            json!([21, 10]),
            json!([21, 17]),
            json!([21, 24]),
            json!([28, 3])
        ]
    );
    assert!(
        records(&d, 0, "selection")
            .iter()
            .all(|m| m["missing_frame"].is_number())
    );
}

#[test]
fn simple_conditions_select_layers_and_retain_subscriptions_on_older_renderers() {
    let lab = Lab::new();
    let body = r#"<choose style="left:5px;top:16px;height:80px">
      <when test="{second_ones} &lt;= 3 or {second_ones} == 9">
        <rect style="left:2px;width:12px;height:8px;background-color:#00aa66"/>
        <text style="top:20px">{battery}</text>
        <image src="images/图.png"/>
      </when>
      <when test="{second_ones} != 6 and {second_ones} &lt; 8">
        <rect style="left:2px;width:12px;height:8px;background-color:#ffaa00"/>
        <text style="top:20px">{battery}</text>
        <image src="images/alt.png"/>
      </when>
      <otherwise>
        <rect style="left:2px;width:12px;height:8px;background-color:#ff1133"/>
        <text style="top:20px">{battery}</text>
        <image src="images/图.png"/>
      </otherwise>
    </choose>"#;
    let xml = document(body);
    for (id, w, h) in [
        ("xmb8p", 336, 480),
        ("xmrw4", 390, 450),
        ("xmrw5", 432, 514),
        ("xmb9", 192, 490),
        ("xmb9p", 336, 480),
    ] {
        lab.set_preview(w, h);
        let d = build(&lab, &xml, id);
        assert!(records(&d, 0, "switch").is_empty());
        let selections = records(&d, 0, "selection");
        assert_eq!(selections.len(), 2);
        assert_eq!(
            selections[0]["values"],
            json!([i32::MIN, 4, 6, 7, 8, 9, 10, i32::MAX])
        );
        assert_eq!(selections[0]["missing_frame"], 7);
        // The second layer is identical across the last three intervals.
        assert_eq!(
            selections[1]["values"],
            json!([i32::MIN, 4, 6, 7, 8, i32::MAX])
        );
        assert_eq!(selections[1]["missing_frame"], 5);
        assert_eq!(records(&d, 0, "system_text").len(), 1);
        let elements = records(&d, 0, "element");
        assert_eq!(elements[0]["x"], 7);
        assert_eq!(elements[1]["y"], 36);
    }
    let moved = xml
        .replacen("left:2px;width:12px", "left:44px;width:18px", 1)
        .replacen(
            "<otherwise>",
            r#"<otherwise><image src="images/图.png"/>"#,
            1,
        );
    let d = build(&lab, &moved, "xmb9p");
    let elements = records(&d, 0, "element");
    assert_eq!(elements[0]["x"], 49);
    assert_eq!(elements[1]["x"], 7);
    assert_eq!(elements[2]["x"], 5);
    assert_eq!(elements[4]["y"], 36);
    assert_eq!(records(&d, 0, "selection").len(), 5);
    for (old, new, reason) in [
        ("{second_ones} == 9", "{hour} == 9", "多个数据源"),
        ("<otherwise>", r#"<otherwise action="timer">"#, "点击"),
        (
            "{second_ones} &lt;= 3",
            "{second_ones} &lt;= 10",
            "不会匹配",
        ),
    ] {
        error(&lab, &xml.replacen(old, new, 1), "xmb9p", reason);
    }
    let d = build(&lab, &xml, "xmb10p");
    assert_eq!(records(&d, 0, "switch").len(), 2);
}

#[test]
fn status_artwork_and_readings_can_share_a_visibility_rule() {
    let lab = Lab::new();
    lab.write("src/dial.ttf", FONT);
    let xml = document(
        r##"<group hidden="{charging}" style="width:90px;height:30px;rotate:90deg">
             <image src="images/图.png"/>
             <rect style="width:20px;height:6px;background-color:#ff6600"/>
           </group>
           <text visible="{charging}" style="font-family:Dial;font-size:22px">12</text>
           <group available="{battery}">
              <image src="images/图.png"/>
              <text style="font-family:Dial;font-size:22px">{battery:D3}</text>
           </group>"##,
    )
    .replace(
        "</watchface>",
        r#"<style>@font-face {font-family:Dial;src:url("dial.ttf");}</style></watchface>"#,
    );
    let result = build(&lab, &xml, "xmws3");
    let selectors = records(&result, 0, "selection");
    assert_eq!(selectors[0]["values"], json!([0, 1, i32::MAX]));
    assert_eq!(selectors[0]["missing_frame"], 2);
    assert_eq!(selectors[1]["source"], "1041");
    assert!(selectors.iter().any(|s| s["source"] == "1041"
        && s["bytes"] == 16
        && s["values"] == json!([])
        && s["missing_frame"].is_null()));
    assert!(selectors.iter().any(|s| s["source"] == "0841"));
    for (old, new, why) in [
        ("hidden=", r#"visible="{charging}" hidden="#, "只能指定一项"),
        ("{battery:D3}", "{steps:D3}", "同一数据源"),
        ("hidden=\"{charging}\"", r#"hidden="{steps}""#, "hidden"),
        ("<image ", r#"<image action="timer" "#, "action"),
        (
            "font-family:Dial;font-size:22px",
            "font-family:system;font-size:22px",
            "本地固定文字",
        ),
    ] {
        error(&lab, &xml.replacen(old, new, 1), "xmws3", why);
    }
}
