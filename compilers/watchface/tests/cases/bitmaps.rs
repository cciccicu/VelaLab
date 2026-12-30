use super::*;

#[test]
fn page_bitmaps_crop_and_blend_into_images_and_animation_frames() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Ink">
      <screen preview="#cover">
        <image src="#stamp" style="left:20px"/>
        <image src="#stamp" style="top:25px"/>
        <animation interval-ms="250"><frame src="#stamp"/><frame src="#clear"/></animation>
        <bitmap id="clear" class="small"/>
        <bitmap id="stamp" class="small">
          <rect style="left:-1px;top:-1px;width:4px;height:3px;background-color:#ff0000;opacity:0.5"/>
          <row style="left:1px;top:1px">
            <rect style="width:1px;height:2px;background-color:#00ff00"/>
            <rect style="width:3px;height:4px;background-color:#0000ff;opacity:0.5"/>
          </row>
        </bitmap>
        <bitmap id="cover" style="width:100%;height:100%">
          <rect style="width:100%;height:100%;background-color:#000000"/>
          <image src="#stamp" style="left:50%;top:50%"/>
        </bitmap>
      </screen>
      <style>.small {width:4px;height:3px}</style>
    </watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    assert_eq!(records(&doc, 0, "element").len(), 3);
    let pictures = records(&doc, 0, "image");
    assert_eq!(pictures.len(), 1);
    let frames = &records(&doc, 0, "atlas")[0]["image"]["frames"];
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    let read = |frame: &Value| decoded(&lab.path("paint").join(frame["path"].as_str().unwrap()));
    let (w, h, data) = read(&pictures[0]["image"]["frames"][0]);
    assert_eq!((w, h), (4, 3));
    let pixel = |x: usize, y: usize| &data[4 * (4 * y + x)..4 * (4 * y + x + 1)];
    assert_eq!(pixel(0, 0), [255, 0, 0, 128]);
    assert_eq!(pixel(3, 0), [0; 4]);
    assert_eq!(pixel(0, 2), [0; 4]);
    assert_eq!(pixel(1, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(2, 1), [85, 0, 170, 192]);
    assert_eq!(pixel(3, 2), [0, 0, 255, 128]);
    assert_eq!(read(&frames[0]).2, data);
    assert_eq!(read(&frames[1]).2, [0; 48]);
    let (w, h, data) = decoded(&lab.path("paint/preview.png"));
    assert_eq!((w, h), (466, 466));
    let p = (234 * 466 + 234) * 4;
    assert_eq!(&data[p..p + 4], [0, 255, 0, 255]);
}

#[test]
fn bitmap_declarations_follow_target_and_theme_without_losing_actions() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    let xml = r##"<watchface name="Label">
      <screen themes="Blue|Red" preview="#print">
        <bitmap id="print" style="width:100%;height:100%">
          <image src="missing.png" media="(width: 333px)"/>
          <group style="left:50%;top:50%;width:52px;height:40px;translate:-50% -50%;rotate:90deg">
            <text style="height:40px">17</text>
          </group>
        </bitmap>
        <image src="#print" action="timer"/>
      </screen>
      <style>
        @font-face {font-family:Dial;src:url("fonts/Dial.ttf")}
        bitmap {font-family:Dial;font-size:24px;color:#0000ff}
        @media (theme: Red) {text {color:#ff0000}}
      </style>
    </watchface>"##;
    for (target, w, h) in [("xmb11", 212, 520), ("xmws3", 466, 466)] {
        let doc = build(&lab, xml, target);
        lab.cmd(&["unpack", "out/moon.face", "-o", target]);
        for i in 0..2 {
            let hit = records(&doc, i, "group")[0];
            assert_eq!(hit["width"], w);
            assert_eq!(hit["height"], h);
            let frame = &records(&doc, i, "image")[0]["image"]["frames"][0];
            let (_, _, rgba) = decoded(&lab.path(target).join(frame["path"].as_str().unwrap()));
            let ink: Vec<_> = rgba.chunks_exact(4).filter(|p| p[3] > 0).collect();
            assert!(ink.len() > 50);
            assert!(ink.iter().all(|p| p[2 - i * 2] == 255 && p[i * 2] == 0));
        }
    }
}

#[test]
fn bitmap_errors_identify_hidden_dynamic_and_unresolved_inputs() {
    let lab = Lab::new();
    let asset = r#"<bitmap id="shape" style="width:42px;height:44px">INPUT</bitmap>"#;
    let xml = document(&format!(r##"{asset}<image src="#shape"/>"##));
    for (item, why) in [
        ("<text>X</text>", "静态图层"),
        ("<text>{hour}</text>", "静态图层"),
        (r#"<image src="images/图.png" action="timer"/>"#, "静态图层"),
        (
            r#"<image src="images/图.png" visible="{charging}"/>"#,
            "静态图层",
        ),
        (
            r#"<rect style="width:10px;height:10px;background-color:palette"/>"#,
            "不能随配色变化",
        ),
        (r##"<image src="#shape"/>"##, "先前"),
        (r#"<bitmap id="foo"/>"#, "必须直接"),
    ] {
        error(&lab, &xml.replace("INPUT", item), "xmws3", why);
    }
    let xml = xml.replace("INPUT", "");
    for (a, b, why) in [
        ("width:42px;", "", "明确设置"),
        ("width:42px;", "left:10px;width:42px;", "不能设置"),
        ("id=\"shape\"", "", "id"),
        ("<bitmap ", "<bitmap media=\"(width: 33px)\" ", "找不到图片"),
        ("#shape", "#other", "找不到图片"),
        ("<bitmap ", "<bitmap id=\"shape\"/><bitmap ", "重复"),
        (r##"<image src="#shape"/>"##, "", "可见控件"),
        ("images/p.png", "#shape", "预览图"),
    ] {
        error(&lab, &xml.replace(a, b), "xmws3", why);
    }
}

#[test]
fn shared_bitmap_recipes_expand_for_each_screen_and_aod_before_local_art() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Double">
      <screen themes="Sun|Moon" preview="#cover">
        <bitmap id="cover" style="width:100%;height:100%"><image src="#pair"/></bitmap>
        <bitmap id="day" class="tile"><image src="#pair"/></bitmap>
        <image src="#day"/>
      </screen>
      <aod themes="Sun|Moon"><image src="#pair"/></aod>
      <bitmap id="base" class="tile"><rect class="ink"/></bitmap>
      <bitmap id="pair" class="tile">
        <image src="#base"/>
        <rect media="(theme:Moon)" style="width:1px;height:1px;background-color:#77cc11"/>
        <image media="(target:xmb10)" src="not-used.png"/>
      </bitmap>
      <style>
        .tile {width:13px;height:4px}
        .ink {width:100%;height:100%;background-color:#ff8800}
        @media (page:aod) {
          .tile {width:8px}
          .ink {background-color:#224488}
        }
      </style>
    </watchface>"##;
    let doc = build(&lab, xml, "xmb11");
    lab.cmd(&["unpack", "out/moon.face", "-o", "expanded"]);
    assert_eq!(doc["pages"].as_array().unwrap().len(), 4);
    for i in 0..4 {
        assert_eq!(records(&doc, i, "element").len(), 1);
        let frame = &records(&doc, i, "image")[0]["image"]["frames"][0];
        let (w, h, rgba) = decoded(&lab.path("expanded").join(frame["path"].as_str().unwrap()));
        let dim = doc["pages"][i]["mode"] == "aod";
        let ink = if dim {
            [34, 68, 136, 255]
        } else {
            [255, 136, 0, 255]
        };
        assert_eq!((w, h), (if dim { 8 } else { 13 }, 4));
        assert_eq!(rgba[4..8], ink);
        let moon = doc["pages"][i]["theme"]["name"] == "Moon";
        assert_eq!(rgba[0..4], if moon { [119, 204, 17, 255] } else { ink });
    }
    for (from, to, why) in [
        (
            r##"id="base""##,
            r##"id="base" media="(page:screen)""##,
            "找不到图片 #base",
        ),
        (r##"id="base""##, r##"id="day""##, "重复"),
        (r##"src="#base""##, r##"src="#day""##, "先前"),
    ] {
        error(&lab, &xml.replace(from, to), "xmb11", why);
    }
}

#[test]
fn solstice_reuses_drawings_but_keeps_clocks_and_target_specific_actions_live() {
    let lab = Lab::new();
    let xml = include_str!("../../../../examples/watchface/solstice/Solstice.vwf");
    lab.write(
        "src/fonts/Dial.ttf",
        include_bytes!("../../../../examples/watchface/solstice/fonts/Dial.ttf"),
    );
    for name in ["dawn.svg", "dusk.svg", "ridge.svg"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/watchface/solstice/art")
            .join(name);
        lab.write(&format!("src/art/{name}"), fs::read(path).unwrap());
    }
    for id in ["xmb9", "xmb11", "xmrw5", "xmrw5xring", "xmws5"] {
        let caps = velalab_watchface::target_capabilities(resolve_target(id).unwrap()).unwrap();
        let doc = build(&lab, xml, id);
        let (w, h) = caps.profile.canvas;
        assert_eq!(doc["preview"]["width"], w);
        assert_eq!(doc["preview"]["height"], h);
        assert_eq!(doc["page_flags"], 4);
        let has = |page, kind, code: &str| {
            records(&doc, page, kind)
                .iter()
                .any(|r| r["source"] == code)
        };
        for page in [0, 1] {
            for code in ["3011", "1011", "1012", "1812"] {
                assert!(has(page, "digits", code), "{id} page {page} {code}");
            }
        }
        assert!(has(0, "selection", "1911") && has(0, "selection", "3011"));
        assert!(records(&doc, 1, "selection").is_empty());
        assert_eq!(has(0, "selection", "0841"), !caps.conditional_groups);
        assert_eq!(has(0, "digits", "0841"), caps.conditional_groups);
        assert_eq!(has(0, "selection", "4014"), caps.timezone_picker);
        assert_eq!(has(0, "digits", "0821"), !caps.timezone_picker);
        assert_eq!(
            records(&doc, 0, "options").len(),
            usize::from(caps.timezone_picker)
        );
    }
}
