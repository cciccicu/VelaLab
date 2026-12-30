use super::*;

const TWO: &str = r#"<watchface name="Twin">
    <screen themes="Amber|Blue" preview="images/p.png">
        <text id="time" class="clock">{hour:D2}</text>
        <text media="(theme: Amber)">{battery}%</text>
        <text media="(theme: Blue)">{steps}</text>
        <image media="(theme: Other)" src="absent.png"/>
    </screen>
    <screen media="(target: xmws441)" theme="Other" preview="absent.png"/>
    <aod>
        <text class="clock">{minute:D2}</text>
        <text media="(theme: Blue)">{day}</text>
        <text media="(lacks: per_theme_aod)">{month}</text>
    </aod>
    <style>
        .clock { left:3px; }
        @media (theme: Blue) and (page: screen) { .clock { left:31px; } }
        @media (page: aod) {
            .clock { left:15px; }
            @media (theme: Blue) { .clock { left:25px; } }
        }
    </style>
</watchface>"#;

#[test]
fn page_and_theme_are_evaluated_after_ordering_the_pairs() {
    let lab = Lab::new();
    for (target, w, h, per_theme) in [
        ("xmb10", 212, 520, true),
        ("xmws3", 466, 466, true),
        ("xmb8p", 336, 480, false),
        ("xmrw4", 390, 450, false),
    ] {
        lab.set_preview(w, h);
        let doc = build(&lab, TWO, target);
        let pages = doc["pages"].as_array().unwrap();
        assert_eq!(pages.len(), if per_theme { 4 } else { 3 });
        let check = |i: usize, x, fields: &[&str]| {
            assert_eq!(records(&doc, i, "element")[0]["x"], json!(x));
            let labels = records(&doc, i, "system_text");
            assert_eq!(labels.len(), fields.len());
            for (label, field) in labels.iter().zip(fields) {
                assert_eq!(label["sources"], json!([field]));
            }
        };
        check(0, 3, &["0811", "0841"]);
        check(2, 31, &["0811", "0821"]);
        if per_theme {
            check(1, 15, &["1011"]);
            check(3, 25, &["1011", "1812"]);
        } else {
            check(1, 15, &["1011", "1012"]);
        }
    }
}

#[test]
fn theme_filters_keep_fonts_and_resources_local_and_diagnose_typos() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/one.ttf", FONT);
    lab.write("src/two.ttf", FONT);
    let xml = TWO.replace(
        "<style>",
        r#"<style>
        @media (theme: Amber) { @font-face { font-family:D; src:url(one.ttf); } }
        @media (theme: Blue) { @font-face { font-family:D; src:url(two.ttf); } }
        @media (theme: Other) { @font-face { font-family:D; src:url(no.ttf); } }
        #time {font-family:D;}"#,
    );
    let doc = build(&lab, &xml, "xmb10");
    for page in [0, 2] {
        assert_eq!(records(&doc, page, "digits")[0]["source"], "0811");
    }
    for (from, to, reason) in [
        ("(theme: Amber)", "(theme: Ambr)", "Ambr"),
        ("(page: aod)", "(page: dim)", "dim"),
        ("(target: xmws441)", "(theme: Other)", "子元素"),
        ("(theme: Other)", "(theme: Other) and (bad: field)", "bad"),
        ("(page: screen)", "(theme: Ble)", "Ble"),
        (
            r#"<text media="(theme: Amber)""#,
            r#"<text id="time" media="(theme: Amber)""#,
            "重复",
        ),
    ] {
        error(&lab, &TWO.replace(from, to), "xmb10", reason);
    }
}

#[test]
fn palette_modes_partition_targets_and_select_a_buildable_style() {
    use velalab_watchface::IndexedLayout;
    let lab = Lab::new();
    let targets = velalab_watchface::targets().unwrap();
    let mode = |target: &velalab_watchface::TargetCapabilities| match target.profile.indexed_layout
    {
        IndexedLayout::Named => "variants",
        IndexedLayout::Short if target.global_recolor => "global",
        IndexedLayout::Short => "none",
    };
    for key in ["variants", "global", "none"] {
        let xml = format!(
            r#"<watchface name="Select"><screen media="(palette: {key})" preview="missing.png"/></watchface>"#
        );
        let matches = project_targets(&source(&lab, &xml).project).unwrap();
        for target in &targets {
            assert_eq!(
                matches.iter().any(|item| item.id == target.id),
                mode(target) == key,
                "{key} on {}",
                target.id
            );
        }
    }
    let xml = r##"<watchface name="Select">
      <screen media="(palette:variants), (palette:global)" colors="#f00 #0b7" preview="images/p.png">
        <vector style="width:24px;height:12px">
          <svg viewBox="0 0 24 12"><rect width="24" height="12" fill="currentColor"/></svg>
        </vector>
        <rect media="(palette:variants)" style="left:28px;width:8px;height:8px;background-color:#fff"/>
      </screen>
      <screen media="(palette:none)" preview="images/p.png">
        <rect style="width:8px;height:8px;background-color:#fff"/>
      </screen>
      <style>
        @media (palette:variants), (palette:global) { vector { color:palette; } }
      </style>
    </watchface>"##;
    for target in &targets {
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, xml, target.id);
        assert_eq!(doc["pages"].as_array().unwrap().len(), 1);
        let page = &doc["pages"][0];
        let images = layer_images(&doc, 0);
        assert_eq!(
            page["theme"]["background_image"].is_number(),
            mode(target) == "variants",
            "{} page header",
            target.id
        );
        match mode(target) {
            "variants" => {
                assert_eq!(page["theme"]["color_indices"], json!([0, 1]));
                // The fixed white square has two IDs sharing one payload.
                assert_eq!(images.len(), 4);
                assert_ne!(images[0]["image"]["frames"], images[2]["image"]["frames"]);
                assert_eq!(images[1]["image"]["frames"], images[3]["image"]["frames"]);
            }
            "global" => assert_eq!(page["theme"]["recolor_images"], json!([images[0]["id"]])),
            _ => {
                assert_eq!(images.len(), 1);
                assert_eq!(images[0]["image"]["width"], 8);
            }
        }
    }
    error(
        &lab,
        &xml.replace("(palette:none)", "(width:1px) and (palette:hue)"),
        "xmws3",
        "palette \"hue\"",
    );
}

#[test]
fn palette_pages_use_one_black_payload_and_remap_each_background_family() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Midnight">
        <screen theme="Day" colors="#f00 #0f0" preview="images/p.png">
            <rect style="width:16px;height:8px;background-color:palette"/>
        </screen>
        <screen theme="Night" colors="#fa0 #0f0" preview="images/p.png">
            <rect style="width:16px;height:8px;background-color:palette"/>
        </screen>
        <aod><rect style="width:4px;height:8px;background-color:#345"/></aod>
    </watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let mut background_payload = None;
    let mut bases = std::collections::HashSet::new();
    for (page, slots) in [[0, 1], [0, 1], [2, 1], [2, 1]].into_iter().enumerate() {
        let theme = &doc["pages"][page]["theme"];
        let bg = theme["background_image"].as_u64().unwrap();
        assert!(bases.insert(bg));
        assert_eq!(theme["color_indices"], json!(slots));
        assert_eq!(records(&doc, page, "element").len(), 1);
        let rows = records(&doc, page, "image");
        assert_eq!(rows.len(), 4);
        for slot in slots {
            let id = bg | (slot << 19);
            let row = rows.iter().find(|r| r["id"] == id).unwrap();
            assert_eq!(
                background_payload.get_or_insert(row["offset"].clone()),
                &row["offset"]
            );
            assert_eq!(pixels(&lab, row, 0), (2, 2, [0, 0, 0, 255].repeat(4)));
        }
    }
}
