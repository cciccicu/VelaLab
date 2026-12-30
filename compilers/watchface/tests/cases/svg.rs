use super::*;

#[test]
fn inline_and_file_share_viewport_scopes_and_pixels() {
    let lab = Lab::new();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" id="drawing.0"
           width="250px" height="80px" viewBox="5 10 10 10" style="fill:none">
        <defs>
          <linearGradient id="color"><stop stop-color="red"/><stop offset="1" stop-color="#00f"/></linearGradient>
          <clipPath id="crop"><rect x="1" y="2" width="8" height="6"/></clipPath>
          <path id="route" d="M0 0H10V10H0Z"/>
        </defs>
        <style media="screen"><![CDATA[.ink {fill:url(#color)}]]></style>
        <g transform="translate(5,10)" clip-path="url(#crop)" opacity="0.5">
          <use class="ink" xlink:href="#route"/>
        </g>
      </svg>"##;
    lab.write(
        "src/art/Blue/466x466-xmws3.svg",
        format!(
            "<?xml version='1.0'?>{}",
            svg.replace(
                "<svg ",
                r#"<svg xmlns:xlink="http://www.w3.org/1999/xlink" "#
            )
        ),
    );
    let xml = r##"<watchface name="Blue" xmlns:xlink="http://www.w3.org/1999/xlink">
      <screen preview="images/p.png">
        <bitmap id="route" class="box">ART</bitmap>
        <image src="#route"/>
        <vector class="box" style="left:10px" src="art/{theme}/{canvas}-{target}.svg"/>
        <vector class="box" style="top:10px">ART</vector>
        <vector src="missing.svg" media="(shape:pill)"/>
        <rect class="ink" style="width:2px;height:3px"/>
      </screen>
      <screen media="(shape:pill)" preview="missing.png">ART</screen>
      <style>.box {width:20px;height:10px} .ink {background-color:#00ff00} path {stroke:#ffffff}</style>
    </watchface>"##.replace("ART",svg);
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["target"], items[1]["target"]);
    assert_eq!(items[0]["target"], items[2]["target"]);
    let images = records(&doc, 0, "image");
    assert_eq!(images.len(), 2);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (w, h, data) = pixels(&lab, images[0], 0);
    assert_eq!((w, h), (20, 10));
    // Centered meet maps [5,15] to [5,15]. The clip removes one more
    // pixel on either side. Translucent colors must still be straight RGB.
    for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 20, i / 20);
        if (6..14).contains(&x) && (2..8).contains(&y) {
            assert!((127..=128).contains(&p[3]), "{x} {y} {p:?}");
            assert!((252..=258).contains(&(u16::from(p[0]) + u16::from(p[2]))));
            assert_eq!(p[0] > p[2], x < 10);
        } else {
            assert_eq!(p[3], 0, "{x} {y}");
        }
    }
    assert_eq!(pixels(&lab, images[1], 0).2, [0, 255, 0, 255].repeat(6));
}

#[test]
fn svg_view_box_and_intrinsic_size_select_the_same_native_layers() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <group style="width:40px;height:20px;left:30px;top:41px">
          <svg width="10" height="10px" preserveAspectRatio="none">
            <rect x="1" y="2" width="2" height="3" fill="lime"/>
          </svg>
          <vector action="timer">
            <s:svg xmlns="urn:designer" xmlns:s="http://www.w3.org/2000/svg" viewBox="0,0,10,10" preserveAspectRatio="none">
              <s:rect x="1" y="2" width="2" height="3" fill="lime"/>
            </s:svg>
          </vector>
        </group>
    "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(
        (hit["width"].as_u64(), hit["height"].as_u64()),
        (Some(40), Some(20))
    );
    let images = records(&doc, 0, "image");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    for record in images {
        let (w, h, data) = pixels(&lab, record, 0);
        assert_eq!((w, h), (40, 20));
        for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
            let expected = (4..12).contains(&(i % 40)) && (4..10).contains(&(i / 40));
            assert_eq!(p[3] > 0, expected);
        }
    }
}

#[test]
fn invalid_svg_namespaces_references_and_external_resources_are_located() {
    let lab = Lab::new();
    for (body, reason) in [
        (r#"<vector/>"#, "需要一个完整"),
        (r#"<vector src="a.svg"><svg/></vector>"#, "只能选一个"),
        (r#"<vector src="../out.svg"/>"#, "路径"),
        (r#"<vector src="absent.svg"/>"#, "absent.svg"),
        (r#"<vector src="image.png"/>"#, ".svg"),
        (r#"<svg xmlns="urn:example"/>"#, "命名空间"),
        (r#"<svg viewBox="0 0 0 1"/>"#, "viewBox"),
        (r#"<svg viewBox="0 0 8 8 4"/>"#, "viewBox"),
        (r#"<svg><svg viewBox="0,0,8,8px"/></svg>"#, "viewBox"),
        (r#"<svg><symbol id="s" viewBox="1,2,3"/></svg>"#, "symbol"),
        (r#"<svg><path d="M1 1L2 2 Q"/></svg>"#, "path 数据无效"),
        (r#"<svg><g id="a"/><path id="a"/></svg>"#, "重复"),
        (r##"<svg><use href="#missing"/></svg>"##, "#missing"),
        (r#"<svg><use href="other.svg#b"/></svg>"#, "外部引用"),
        (r#"<svg><image href="outside.png"/></svg>"#, "image"),
        (r#"<svg><text>ABC</text></svg>"#, "转成路径"),
        (r#"<svg><script/></svg>"#, "静态 SVG"),
        (r#"<svg><animate/></svg>"#, "静态 SVG"),
    ] {
        error(&lab, &document(body), "xmws3", reason);
    }
    let xml = document(r#"<vector src="nested/a.svg"/>"#);
    for bad in ["<svg><g></svg>", "<root/>", "<!DOCTYPE svg><svg/>"] {
        lab.write("src/nested/a.svg", bad);
        error(&lab, &xml, "xmws3", "a.svg");
    }
}

#[test]
fn svg_instance_places_native_marker_and_progress_on_the_transformed_rail() {
    let lab = Lab::new();
    lab.frame("tip.png", 4, 2, [255; 4]);
    let svg = r##"<svg viewBox="5 4 30 20">
        <defs><path id="leg" fill="none" stroke="#336699" stroke-width="2" d="M0 0H16V12"/></defs>
        <g transform="translate(5,4)">
          <g transform="translate(2,1)">
            <use id="course" href="#leg" x="1" y="2"/>
          </g>
        </g>
      </svg>"##;
    lab.write("src/map.svg", svg);
    // Scale 2x with a 10px left inset. Lengths after mapping are 32 and 24.
    let xml = document(
        r##"<group style="left:20.5px;top:30px;width:80px;height:40px">
        <vector src="map.svg">
          <path href="#course" value="{second}" max="7" action="timer"
                refresh-ms="250" hide-missing="true" marker="images/tip.png" marker-orient="auto"/>
          <path href="#course" value="{battery}" max="7"
                style="stroke:#00ff00;stroke-width:2px;stroke-linecap:butt"/>
          <path href="#absent" media="(shape:pill)"/>
        </vector>
        </group>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 4);
    for item in [items[0], items[2]] {
        assert_eq!(item["x"], 21);
        assert_eq!(item["y"], 30);
    }
    let background = records(&doc, 0, "image")[0];
    assert_eq!(items[0]["target"], background["id"]);
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(hit["width"], 80);
    assert_eq!(hit["height"], 40);
    let sel = records(&doc, 0, "selection");
    assert_eq!(sel[0]["source"], "1811");
    assert_eq!(sel[0]["interval_ms"], 250);
    assert_eq!(sel[0]["missing_frame"], 8);
    assert_eq!(sel[1]["source"], "0841");
    let atlas = records(&doc, 0, "atlas");
    assert_eq!(items[1]["x"], 35);
    assert_eq!(items[1]["y"], 35);
    assert_eq!(atlas[0]["image"]["width"], 36);
    assert_eq!(atlas[0]["image"]["height"], 27);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (_, _, rail) = pixels(&lab, background, 0);
    for (step, x, y, w, h) in [
        (0, 14, 5, 4, 2),
        (4, 46, 5, 4, 2),
        (5, 47, 12, 2, 4),
        (7, 47, 28, 2, 4),
        (8, 0, 0, 0, 0),
    ] {
        let marker = overlay(
            &lab,
            &doc,
            &items[1..2],
            (21, 30),
            (80, 40),
            (step != 8).then_some(step),
        );
        for (pos, px) in marker.as_chunks::<4>().0.iter().enumerate() {
            let inside = (x..x + w).contains(&(pos % 80)) && (y..y + h).contains(&(pos / 80));
            assert_eq!(px[3] > 0, inside, "step {step}, pixel {pos}");
        }
    }
    for step in 0..=7 {
        let line = overlay(
            &lab,
            &doc,
            &items[3..4],
            (21, 30),
            (80, 40),
            Some(step as u64),
        );
        let mut count = 0usize;
        for (i, p) in line.as_chunks::<4>().0.iter().enumerate() {
            if p[3] > 0 {
                assert_eq!(&rail[4 * i..4 * i + 4], &[51, 102, 153, 255]);
                count += 1;
            }
        }
        assert!(count.abs_diff(16 * step) <= 2);
    }
    let pasted = xml.replace(r#"<vector src="map.svg">"#, &format!("<vector>{svg}"));
    assert_eq!(doc["pages"], build(&lab, &pasted, "xmws3")["pages"]);
}

#[test]
fn svg_id_lookup_is_local_even_for_sliced_reflected_or_skewed_paths() {
    let lab = Lab::new();
    let xml = document(
        r##"<group style="width:80px;height:60px">
          <vector>
            <svg viewBox="0 0 40 20" preserveAspectRatio="none">
              <g transform="translate(35 2)"><g transform="scale(-1 1)">
                <polyline id="track" points="0,0 12,0 12,8"/>
              </g></g>
            </svg>
            <path href="#track" value="{second}" max="5" step="2"/>
          </vector>
          <path d="M70 6H46V30" value="{second}" max="5" step="2"/>
          <vector>
            <svg viewBox="-1 -1 10 6" preserveAspectRatio="xMaxYMin slice">
              <path id="track" transform="matrix(1 .5 0 1 1 0)" d="M1 0L7 0"/>
            </svg>
            <path href="#track" value="{second}" max="5" step="2"/>
          </vector>
          <path d="M10 15L70 45" value="{second}" max="5" step="2"/>
        </group>"##,
    ).replace("</watchface>", r##"<style>path {width:100%;height:100%;stroke:#44ff00;stroke-width:3px}</style></watchface>"##);
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 6);
    assert_ne!(items[1]["target"], items[4]["target"]);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    for pair in [1, 4] {
        for v in 0..=5 {
            let rendered = |i| overlay(&lab, &doc, &items[i..i + 1], (0, 0), (80, 60), Some(v));
            assert_eq!(rendered(pair), rendered(pair + 1));
        }
    }
    for sel in records(&doc, 0, "selection") {
        assert_eq!(sel["values"], serde_json::json!([0, 2, 4, 5]));
    }
}

#[test]
fn svg_path_errors_report_the_drawing_and_reference() {
    let lab = Lab::new();
    let src = r##"<svg viewBox="0 0 20 20">
       <defs><path id="template" d="M1 2H5"/></defs>
       <g id="pair"><path id="a" d="M1 2H5"/><path d="M1 4H5"/></g>
       <path id="invisible" display="none" d="M1 2H5"/>
       <path id="distant" d="M10000 0 H11000"/>
       <path id="dot" d="M1 2H1"/>
    </svg>"##;
    lab.write("src/routes/day.svg", src);
    let xml = document(
        r##"<vector src="routes/day.svg" style="width:20px;height:20px">
        <path href="#a" value="{second}" max="4" style="stroke:#336699"/>
    </vector>"##,
    );
    for (reference, reason) in [
        ("#missing", "找不到"),
        ("other.svg#a", "#id"),
        ("#pair", "唯一"),
        ("#template", "defs"),
        ("#invisible", "找不到"),
        ("#distant", "4096"),
        ("#dot", "长度"),
    ] {
        let case = xml.replace("#a", reference);
        for part in [reference, reason, "day.svg"] {
            error(&lab, &case, "xmws3", part);
        }
    }
    for (old, new, reason) in [
        ("href=", r#"d="M1 2H5" href="#, "原图定义"),
        ("href=", r#"viewBox="0 0 1 1" href="#, "原图定义"),
        ("stroke:", "left:2px;stroke:", "共用布局框"),
        ("<path", "<line", "只能放引用"),
    ] {
        error(&lab, &xml.replace(old, new), "xmws3", reason);
    }
    let two_actions = xml
        .replace("<vector", r#"<vector action="timer""#)
        .replace("<path", r#"<path action="settings""#);
    error(&lab, &two_actions, "xmws3", "一个 action");
    error(
        &lab,
        &document(r##"<path href="#a" style="stroke:#336699"/>"##),
        "xmws3",
        "直接放在 vector",
    );
    let bitmap = xml
        .replace(
            "<vector",
            r#"<bitmap id="b" style="width:20px;height:20px"><vector"#,
        )
        .replace("</vector>", "</vector></bitmap>");
    error(&lab, &bitmap, "xmws3", "只接受静态图层");
}

#[test]
fn transparent_margins_and_empty_tiles_cost_no_extra_active_area() {
    for (target, w, h) in [("xmws3", 466, 466), ("xmb9", 192, 490)] {
        let lab = Lab::new();
        lab.set_preview(w, h);
        lab.frame("tip.png", 6, 3, [255; 4]);
        let xml = document(
            r##"<row style="top:13.5px;left:6.5px;gap:1px">
                <vector style="width:81px;height:43px" action="timer">
                  <svg viewBox="0 0 81 43">
                    <path id="track" d="M9 11C32 0 45 21 73 11"/>
                  </svg>
                  <path href="#track" slices="3x2" ATTR/>
                </vector>
                <path d="M9 11C32 0 45 21 73 11" ATTR/>
              </row>"##,
        ).replace("ATTR",r##"value="{second}" max="9" hide-missing="true" marker="images/tip.png" marker-orient="auto"
              style="width:81px;height:43px;opacity:0.7;stroke:linear-gradient(90deg,#ff0044,#00ffaa);stroke-width:3px""##);
        let doc = build(&lab, &xml, target);
        lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
        let items = records(&doc, 0, "element");
        assert_eq!(items.len(), 5); // clickable rail, three occupied tiles and reference
        let hit = records(&doc, 0, "group")[0];
        assert_eq!(hit["width"], 81);
        assert_eq!(hit["height"], 43);
        assert_eq!(items[4]["x"], 89);
        for v in (0..=9).map(Some).chain([None]) {
            let actual = overlay(&lab, &doc, &items[1..4], (7, 14), (81, 43), v);
            let expected = overlay(&lab, &doc, &items[4..], (89, 14), (81, 43), v);
            assert!(actual == expected, "{target}, {v:?}");
        }
    }
}

#[test]
fn cover_uses_the_same_fixed_tip_tangent_and_ink_as_the_native_selection() {
    let lab = Lab::new();
    lab.frame("tip.png", 6, 3, [240, 244, 252, 255]);
    let xml = document(
        r##"
        <bitmap id="sample" style="width:48px;height:36px">
          <vector src="map.svg">
            <path href="#route" progress="62.5%" ATTR/>
          </vector>
        </bitmap>
        <image src="#sample"/>
        <vector src="map.svg" style="width:48px;height:36px">
          <path href="#route" value="{battery}" max="8" ATTR/>
        </vector>"##,
    )
    .replace(
        "ATTR",
        r##"marker="images/tip.png" marker-orient="auto" style="stroke:#19aadd;stroke-width:3px""##,
    );
    lab.write("src/map.svg",r##"<svg viewBox="0 0 48 36"><path id="route" fill="none" d="M6 6C44 6 6 30 42 30"/></svg>"##);
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    assert_eq!(records(&doc, 0, "selection").len(), 1);
    let pose = pixels(&lab, records(&doc, 0, "image")[0], 0).2;
    assert!(pose.iter().any(|&c| c != 0));
    let active = overlay(&lab, &doc, &items[2..3], (0, 0), (48, 36), Some(5));
    assert!(active == pose);
    for bad in ["100.1%", "-1%", "NaN%", "0.4", "{steps}"] {
        error(&lab, &xml.replace("62.5%", bad), "xmws3", "百分比");
    }
    error(
        &lab,
        &xml.replace("progress=", r#"value="{battery}" progress="#),
        "xmws3",
        "固定进度",
    );
    error(
        &lab,
        &xml.replace("progress=", r#"step="1" progress="#),
        "xmws3",
        "step",
    );
}

#[test]
fn named_inline_document_is_reusable_at_independent_sizes_and_page_scopes() {
    let lab = Lab::new();
    let svg = r##"<svg id="export.1" viewBox="0 0 36 24">
        <style>#map { stroke:#779999; stroke-width:2; fill:none }</style>
        <path id="map" d="M2 20Q18 -8 34 20"/>
      </svg>"##;
    let xml = r##"<watchface name="Test">
      <vector id="map" media="(page:screen)">ART</vector>
      <screen preview="images/p.png">
        <bitmap id="card" style="width:36px;height:24px">
          <vector src="#map">
            <path href="#map" progress="20%" style="stroke:#ddcc22"/>
          </vector>
        </bitmap>
        <image src="#card"/>
        <vector src="#map" style="width:90px;height:60px">
          <path href="#map" value="{second}" max="59" style="stroke:#f0df33"/>
        </vector>
      </screen>
      <aod>
        <vector src="#map" media="(page:screen)"/>
        <rect style="width:2px;height:2px;background-color:#cccccc"/>
      </aod>
    </watchface>"##
        .replace("ART", svg);
    let doc = build(&lab, &xml, "xmws3");
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1811");
    assert_eq!(records(&doc, 0, "element").len(), 3);
    let images = records(&doc, 0, "image");
    assert_eq!(images[0]["image"]["width"], 36);
    assert_eq!(images[1]["image"]["width"], 90);
    assert_eq!(records(&doc, 1, "element").len(), 1);
    let expected = std::fs::read(lab.path("out/moon.face")).unwrap();
    lab.write("src/map.svg", svg);
    build(
        &lab,
        &xml.replace(r##"src="#map""##, r#"src="map.svg""#),
        "xmws3",
    );
    assert!(std::fs::read(lab.path("out/moon.face")).unwrap() == expected);
    for (from, to, reason) in [
        ("#map\" media=\"(page:screen)\"", "#map\"", "#map"),
        (
            "#map\" style=\"width:90px",
            "#card\" style=\"width:90px",
            "#card",
        ),
        ("<vector id=\"map\"", "<vector id=\"card\"", "重复"),
        ("<vector id=\"map\"", "<vector", "id"),
        (
            "<vector id=\"map\"",
            "<vector action=\"timer\" id=\"map\"",
            "action",
        ),
        ("</svg>", "</svg><svg/>", "只能声明一份"),
    ] {
        error(&lab, &xml.replace(from, to), "xmws3", reason);
    }
}

#[test]
fn broken_paint_and_clip_references_report_their_document_property_and_id() {
    let lab = Lab::new();
    let xml = document(r#"<vector src="nested/chart.svg" style="width:40px;height:32px"/>"#);
    for (layer, key, missing) in [
        (
            r#"<path fill="url(#wash)" d="M0 0H2V2Z"/>"#,
            "fill",
            "#wash",
        ),
        (
            r#"<g style="clip-path:url('#tile')"/>"#,
            "clip-path",
            "#tile",
        ),
        (
            r#"<style>.a{stroke:url(#ink)}</style><circle class="a" r="1"/>"#,
            "stroke",
            "#ink",
        ),
        (r#"<g mask="url(#cut)"/>"#, "mask", "#cut"),
        (r#"<g filter="blur(1) url(#fade)"/>"#, "filter", "#fade"),
        (
            r#"<path marker-end="url(#arrow)"/>"#,
            "marker-end",
            "#arrow",
        ),
        (
            r#"<rect id="paper" fill="url(#paper)"/>"#,
            "fill",
            "linearGradient",
        ),
        (r#"<path stroke="url(other.svg#r)"/>"#, "stroke", "外部引用"),
    ] {
        lab.write("src/nested/chart.svg", format!("<svg>\n {layer}\n</svg>"));
        for reason in ["chart.svg", "2:", key, missing] {
            error(&lab, &xml, "xmws3", reason);
        }
    }
    let svg = r##"<svg viewBox="0 0 10 8">
        <path fill="url(#wash)" d="M0 0H5V8H0Z"/>
        <path fill="url(#unavailable) #00ff00" d="M5 0H10V8H5Z"/>
        <defs><linearGradient id="wash"><stop stop-color="#ff0000"/></linearGradient></defs>
    </svg>"##;
    lab.write("src/nested/chart.svg", svg);
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (_, _, data) = pixels(&lab, records(&doc, 0, "image")[0], 0);
    assert_eq!(&data[..4], &[255, 0, 0, 255]);
    assert_eq!(&data[data.len() - 4..], &[0, 255, 0, 255]);
}

#[test]
fn a_sparse_route_on_a_full_watch_canvas_consumes_only_the_retained_tile_budget() {
    let lab = Lab::new();
    lab.frame("p.png", 480, 480, [0, 0, 0, 255]);
    lab.frame("cursor.png", 4, 6, [246, 242, 200, 255]);
    let xml = document(
        r##"<vector>
            <svg viewBox="0 0 480 480">
              <path id="rail" d="M15 90H465" stroke="white"/>
            </svg>
            <path href="#rail" marker="images/cursor.png" value="{steps}" max="300" step="2" slices="4"/>
        </vector>"##,
    );
    // 480*480*4*151 exceeds 128 MiB if blank margins count for every sample.
    let doc = build(&lab, &xml, "xmws5");
    let elements = records(&doc, 0, "element");
    assert_eq!(elements.len(), 5);
    let slices = records(&doc, 0, "selection");
    let values: std::collections::BTreeSet<_> = slices
        .iter()
        .flat_map(|r| {
            assert_eq!(r["source"], "0821");
            r["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
        })
        .collect();
    assert_eq!(values, (0..=300).step_by(2).collect());
    for a in records(&doc, 0, "atlas") {
        assert_eq!(a["image"]["height"], 6);
        assert!(a["image"]["width"].as_u64().unwrap() <= 120);
    }
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    // Identical cursors move within and between tiles. Restore their offsets,
    // including blank frames left behind when a cursor changes columns.
    for v in [0, 68, 69, 70, 72, 150, 230, 300] {
        let frame = overlay(&lab, &doc, &elements[1..], (0, 0), (480, 480), Some(v));
        let mut lit = Vec::new();
        for (i, p) in frame.as_chunks::<4>().0.iter().enumerate() {
            if p[3] != 0 {
                lit.push((i % 480, i / 480));
            }
        }
        let x = 15 + 3 * (v as usize / 2);
        let expected: Vec<_> = (87..93)
            .flat_map(|y| (x - 2..x + 2).map(move |x| (x, y)))
            .collect();
        assert_eq!(lit, expected);
    }
    error(
        &lab,
        &xml.replace(
            r#"max="300" step="2" slices="4""#,
            r#"max="2000" slices="8""#,
        ),
        "xmws5",
        "预绘计算量",
    );
}

#[test]
fn a_long_curve_has_a_stable_prefix_and_keeps_every_progress_threshold() {
    let lab = Lab::new();
    let xml = document(
        r##"<vector style="width:326px;height:90px">
          <svg viewBox="0 0 326 90">
            <path id="lane" d="M8 52Q110 -28 159 51C207 112 265 72 318 38"
                  fill="none" stroke="#646c88" stroke-width="5"/>
          </svg>
          <path href="#lane" value="{steps}" max="4000" step="10" slices="4"
                style="stroke:#cceeff;stroke-width:3px"/>
          <path href="#lane" style="stroke:#cceeff;stroke-width:3px"/>
        </vector>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let elements = records(&doc, 0, "element");
    assert_eq!(elements.len(), 6);
    let selectors = records(&doc, 0, "selection");
    assert_eq!(selectors.len(), 4);
    let mut values = std::collections::BTreeSet::new();
    for sel in selectors {
        let keys = sel["values"].as_array().unwrap();
        // Changing the end of a curve used to change coverage far behind
        // the tip, overflowing an atlas or repainting the whole track.
        assert!(keys.len() < 175, "{}", keys.len());
        values.extend(keys.iter().map(|v| v.as_u64().unwrap()));
    }
    assert_eq!(values, (0..=4000).step_by(10).collect());
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let pose = |value| overlay(&lab, &doc, &elements[1..5], (0, 0), (326, 90), Some(value));
    let half = pose(2000);
    let full = pose(4000);
    let start = pose(0);
    assert!(start.iter().all(|&v| v == 0));
    let first = pose(1700);
    for y in 0..90 {
        let left = (y * 326) * 4;
        let right = left + 80 * 4;
        assert_eq!(first[left..right], half[left..right]);
        assert_eq!(half[left..right], full[left..right]);
    }
    let images = records(&doc, 0, "image");
    let (w, h, stroke) = pixels(&lab, images[1], 0);
    assert_eq!((w, h), (326, 90));
    assert_eq!(full, stroke);
}

#[test]
fn svg_text_resolves_only_project_font_faces_and_stays_static() {
    let lab = Lab::new();
    lab.write("src/fonts/Blue/xmws3.ttf", FONT);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 48">
        <style>.label { font: 30px Missing, Horizon; fill: #00ff00 }</style>
        <text class="label" x="60" y="36" text-anchor="middle">A<tspan fill="#ff0000">2</tspan></text>
      </svg>"##;
    let xml = r#"<watchface name="Blue"><screen preview="images/p.png">
      <vector class="box">ART</vector>
      <vector class="box" src="art/logo.svg"/>
    </screen><style>
      .box { width:120px;height:48px }
      .label {color:#ffffff;font-size:9px}
      @font-face {font-family:Unused;src:url("absent.ttf")}
      @media (shape:round) {
        @font-face {font-family:Horizon;src:url("fonts/{theme}/{target}.ttf")}
      }
    </style></watchface>"#
        .replace("ART", svg);
    lab.write("src/art/logo.svg", svg);
    let doc = build(&lab, &xml, "xmws3");
    let images = records(&doc, 0, "image");
    assert_eq!(images.len(), 1);
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["target"], items[1]["target"]);
    assert!(records(&doc, 0, "selection").is_empty());
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (w, h, rgba) = pixels(&lab, images[0], 0);
    assert_eq!((w, h), (120, 48));
    let mut counts = [0; 2];
    for (i, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        if px[3] > 0 {
            let right = usize::from(i % 120 >= 60);
            counts[right] += 1;
            assert_eq!(px[1 - right], 255);
            assert_eq!(px[right], 0);
        }
    }
    assert!(counts.iter().all(|&n| n > 50), "{counts:?}");

    error(
        &lab,
        &xml.replace("{target}.ttf", "bad.png"),
        "xmws3",
        "TTF 或 OTF",
    );
    error(
        &lab,
        &xml.replace("{target}.ttf", "gone.ttf"),
        "xmws3",
        "gone.ttf",
    );
    error(
        &lab,
        &xml.replace("Horizon;", "Arial;"),
        "xmws3",
        "@font-face",
    );
    lab.write("src/art/logo.svg", svg.replace(">A<", ">海<"));
    error(&lab, &xml, "xmws3", "缺少字符");
    error(&lab, &xml, "xmws3", "logo.svg");
}

#[test]
fn reversing_a_route_preserves_the_seam_and_reverses_contours_and_bezier_handles() {
    let lab = Lab::new();
    lab.frame("tip.png", 4, 3, [255, 218, 167, 255]);
    let xml = r##"<watchface name="Return">
      <screen preview="images/p.png">
        <vector style="width:64px;height:40px">
          <svg viewBox="0 0 64 40">
            <g transform="translate(2 3)">
              <path id="course" fill="none" d="M5 5 C10 2 14 9 24 6 Q18 21 5 18 Z M30 17 L41 7 55 18"/>
            </g>
          </svg>
          <path href="#course" value="{second}" direction="reverse" slices="2" SETTINGS/>
        </vector>
        <path value="{minute}" direction="forward"
              d="M57 21 L43 10 32 20 M7 8 L7 21 Q20 24 26 9 C16 12 12 5 7 8 Z"
              style="width:64px;height:40px" SETTINGS/>
      </screen>
      <style>.trace {stroke:#cc72aa;stroke-width:3px;transform-origin:100% 50%}</style>
    </watchface>"##
        .replace("SETTINGS", r#"max="16" marker="images/tip.png" marker-orient="auto" class="trace""#);
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let layers = records(&doc, 0, "element");
    assert_eq!(layers.len(), 4);
    for value in 0..=16 {
        let compare = |items: &[&Value]| overlay(&lab, &doc, items, (0, 0), (64, 40), Some(value));
        assert!(
            compare(&layers[1..3]) == compare(&layers[3..]),
            "reverse frame {value}"
        );
    }
    error(
        &lab,
        &xml.replace("reverse", "sideways"),
        "xmws3",
        "direction",
    );
}

#[test]
fn marker_anchor_follows_the_tip_in_the_direction_of_travel() {
    let lab = Lab::new();
    lab.frame("tip.png", 4, 2, [241, 182, 10, 255]);
    let xml = document(
        r##"<path value="{second}" max="2" d="M4 5 H12 V13" direction="reverse"
                marker="images/tip.png" marker-orient="auto"
                style="width:20px;height:20px;transform-origin:100% 50%"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let atlas = records(&doc, 0, "atlas")[0];
    for (i, x, y, w, h) in [(0, 11, 13, 2, 4), (1, 11, 5, 2, 4), (2, 4, 4, 4, 2)] {
        let frame = pixels(&lab, atlas, i).2;
        for (p, rgba) in frame.chunks_exact(4).enumerate() {
            let visible = (x..x + w).contains(&(p % 20)) && (y..y + h).contains(&(p / 20));
            assert_eq!(rgba[3] != 0, visible, "frame {i} at {},{}", p % 20, p / 20);
        }
    }
    error(
        &lab,
        &document(
            r##"<path progress="5%" d="M1 1L10 1" style="width:20px;height:10px;stroke:#ffffff;transform-origin:50% 50%"/>"##,
        ),
        "xmws3",
        "marker",
    );
}

#[test]
fn foreground_keeps_paint_order_and_transforms_around_native_tiles_and_cover() {
    let lab = Lab::new();
    let svg = r##"<svg viewBox="0 0 20 10">
        <defs>
          <clipPath id="clip"><rect x="4" y="2" width="2" height="4"/></clipPath>
          <path id="span" d="M0 0H1V2H0Z" fill="#00ff00"/>
        </defs>
        <rect width="20" height="10" fill="#000044"/>
        <g transform="translate(2 1)">
          <path id="rail" d="M1 4H15" fill="none" stroke="#0000ff"/>
          <g id="bridge" opacity=".5" clip-path="url(#clip)">
            <rect x="3" y="1" width="6" height="6" fill="#ffffff"/>
          </g>
          <use href="#span" x="6" y="3"/>
        </g>
        <rect x="8" y="4" width="2" height="1" fill="#ff00ff"/>
    </svg>"##;
    lab.write("src/sky.svg", svg);
    let xml = document(r##"
      <bitmap id="pose" style="width:40px;height:20px">
        <vector foreground="#bridge">ART
          <path href="#rail" progress="50%" INK/>
        </vector>
      </bitmap>
      <image src="#pose"/>
      <vector src="sky.svg" foreground="#bridge" style="left:5.5px;top:2.5px;width:40px;height:20px">
        <path href="#rail" value="{second}" max="8" action="timer" INK/>
      </vector>"##)
      .replace("ART",svg)
      .replace("INK",r##"style="stroke:#ff0000;stroke-width:2px;stroke-linecap:butt""##);
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    let images = records(&doc, 0, "image");
    let front = items.last().unwrap();
    assert_eq!(
        (front["x"].as_i64(), front["y"].as_i64()),
        (Some(18), Some(9))
    );
    let image = images
        .iter()
        .find(|img| img["id"] == front["target"])
        .unwrap();
    let (w, h, rgba) = pixels(&lab, image, 0);
    assert_eq!((w, h), (8, 8));
    assert_eq!(rgba[0..3], [255, 255, 255]);
    assert!((127..=128).contains(&rgba[3]));
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(hit["width"], 40);
    assert_eq!(hit["height"], 20);
    assert_eq!(items[1]["target"], images[1]["id"]);
    assert_eq!(items[2]["target"], records(&doc, 0, "selection")[0]["id"]);
    let live = overlay(&lab, &doc, &items[2..3], (6, 3), (40, 20), Some(4));
    let pose = pixels(&lab, images[0], 0).2;
    let at = |x: usize, y: usize| pose.as_chunks::<4>().0[y * 40 + x];
    assert_eq!(at(10, 9), [255, 0, 0, 255]);
    assert!((127..=128).contains(&at(14, 9)[1]));
    assert_eq!(at(16, 9), [255, 0, 255, 255]);
    assert_eq!(at(16, 10), [0, 255, 0, 255]);
    assert_eq!(at(22, 9), [0, 0, 255, 255]);
    for x in 6..34 {
        assert_eq!(
            live.as_chunks::<4>().0[9 * 40 + x][3],
            if x < 20 { 255 } else { 0 }
        );
    }
}

#[test]
fn foreground_reports_bad_boundaries_and_media_can_remove_the_overlay() {
    let lab = Lab::new();
    let svg = r##"<svg viewBox="0 0 20 10">
      <path id="road" d="M2 5H18" stroke="#00f"/>
      <g id="veil" opacity=".3">
        <rect width="2" height="10"/>
        <rect id="stone" width="5" height="10"/>
      </g>
    </svg>"##;
    lab.write("src/veil.svg", svg);
    let xml = document(
        r##"
      <vector src="veil.svg" foreground="#veil">
        <path href="#road" value="{second}" max="9" style="stroke:#000000"/>
      </vector>"##,
    );
    for (bad, why) in [("#notHere", "找不到"), ("#stone", "整组"), ("veil", "#id")] {
        let case = xml.replace("#veil", bad);
        for part in ["veil.svg", bad, why, "foreground"] {
            error(&lab, &case, "xmws3", part);
        }
    }
    let hidden = xml.replace("<path ", r#"<path media="(shape:pill)" "#);
    let doc = build(&lab, &hidden, "xmws3");
    assert_eq!(records(&doc, 0, "element").len(), 1);
    assert_eq!(records(&doc, 0, "image").len(), 1);
    assert!(records(&doc, 0, "selection").is_empty());
}

#[test]
fn a_foreground_boundary_before_the_first_painted_child_keeps_whole_effects() {
    let lab = Lab::new();
    let xml = document(
        r##"
          <vector foreground="#glass" style="width:40px;height:20px">
            <svg viewBox="0 0 40 20">
              <defs><clipPath id="cut"><rect width="9" height="12"/></clipPath></defs>
              <path id="rail" d="M0 10H40" stroke="#443366" stroke-width="4"/>
              <g id="glass" transform="translate(5 4)" clip-path="url(#cut)" opacity=".5">
                <g transform="translate(2 0)">
                  <rect id="pane" width="20" height="12" opacity=".5" fill="#0f0"/>
                </g>
                <rect width="3" height="12" fill="#0ff"/>
              </g>
              <circle cx="24" cy="10" r="4" fill="#fff"/>
            </svg>
            <path href="#rail" value="{second}" max="9" style="stroke:#ff00ff"/>
          </vector>
        "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let original = lab.read("out/moon.face");
    let named = xml.replace("#glass", "#pane");
    let same = build(&lab, &named, "xmws3");
    assert_eq!(records(&doc, 0, "element"), records(&same, 0, "element"));
    assert_eq!(original, lab.read("out/moon.face"));
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (w, h, f) = pixels(&lab, records(&doc, 0, "image").last().unwrap(), 0);
    assert_eq!((w, h), (23, 12));
    let row = &f.as_chunks::<4>().0[6 * 23..7 * 23];
    assert_eq!(row[0], [0, 255, 255, 128]);
    assert_eq!(row[6], [0, 255, 0, 64]);
    assert_eq!(row[9][3], 0);
    assert_eq!(row[19], [255; 4]);
}

#[test]
fn paint_servers_on_flat_lines_work_on_both_sides_of_a_foreground_boundary() {
    let lab = Lab::new();
    let art = r##"<svg viewBox="0 0 36 24">
        <defs>
          <pattern id="stripes" width="4" height="4" patternUnits="userSpaceOnUse">
            <rect width="4" height="2" fill="lime"/>
          </pattern>
          <radialGradient id="lamp" gradientUnits="userSpaceOnUse" cx="14" cy="9" r="12">
            <stop stop-color="#ff0"/><stop offset="1" stop-color="#00f"/>
          </radialGradient>
        </defs>
        <style>.track {stroke:url(#lamp)}.light {stroke:url(#stripes)}</style>
        <g fill="none" stroke-width="4" transform="translate(3 2)">
          <g><line id="route" class="track" x1="0" y1="9" x2="28" y2="9"/></g>
          <g><polyline id="bar" class="light" points="14,0 14,20"/></g>
        </g>
      </svg>"##;
    let xml = document(
        r##"<vector src="lights.svg" foreground="#bar" style="width:36px;height:24px">
          <path href="#route" value="{second}" max="9" style="stroke:#fff"/>
        </vector>"##,
    );
    lab.write("src/lights.svg", art);
    build(&lab, &xml, "xmws3");
    let grouped = lab.read("out/moon.face");
    lab.write(
        "src/lights.svg",
        art.replace("<g><", "<").replace("/></g>", "/>"),
    );
    let doc = build(&lab, &xml, "xmws3");
    assert_eq!(lab.read("out/moon.face"), grouped);
    let images = records(&doc, 0, "image");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (w, h, pixels_behind) = pixels(&lab, images[0], 0);
    assert_eq!((w, h), (28, 4));
    let row = &pixels_behind.as_chunks::<4>().0[28..56];
    assert!(row[0][2] > 240 && row[14][0] > 220 && row[27][2] > 240);
    let (w, _, front) = pixels(&lab, images.last().unwrap(), 0);
    assert_eq!(w, 4);
    assert_eq!(
        front.as_chunks::<4>().0.iter().filter(|p| p[1] > 0).count(),
        40
    );
}

#[test]
fn split_svg_keeps_stroked_lines_with_zero_fill_area() {
    let lab = Lab::new();
    let xml = document(
        r##"
      <vector foreground="#fence" style="width:24px;height:24px" action="settings">
        <svg viewBox="0 0 24 24">
          <defs>
            <linearGradient id="fade" gradientUnits="userSpaceOnUse" x2="24">
              <stop stop-color="#f00"/><stop offset="1" stop-color="#00f"/>
            </linearGradient>
          </defs>
          <g><path id="road" d="M0 12H24" fill="none" stroke="url(#fade)" stroke-width="4"/></g>
          <path id="fence" d="M8 2V22" stroke="#0f0" stroke-width="2" stroke-opacity=".5"/>
        </svg>
        <path href="#road" value="{second}" max="9" style="stroke:#ff00ff"/>
      </vector>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    let images = records(&doc, 0, "image");
    let (w, h, b) = pixels(&lab, images[0], 0);
    assert_eq!((w, h), (24, 24));
    let pixels_on_road = &b.as_chunks::<4>().0[12 * 24..13 * 24];
    assert!(pixels_on_road[0][0] > 240 && pixels_on_road[23][2] > 240);
    let front = items.last().unwrap();
    assert_eq!(front["x"], 7);
    assert_eq!(front["y"], 2);
    let (w, h, f) = pixels(&lab, images.last().unwrap(), 0);
    assert_eq!((w, h), (2, 20));
    assert!(
        f.as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[1] == 255 && (127..=128).contains(&p[3]))
    );
    let original = lab.read("out/moon.face");
    let ungrouped = xml.replace("<g>", "").replace("</g>", "");
    build(&lab, &ungrouped, "xmws3");
    assert_eq!(lab.read("out/moon.face"), original);
}

#[test]
fn instance_cycles_wrong_targets_and_conflicting_ids_are_located_before_rendering() {
    let lab = Lab::new();
    let xml = document(r#"<vector src="art/map.svg"/>"#);
    for (body, link, reason) in [
        (r##"<use id="a" href="#a"/>"##, "#a", "循环"),
        (r##"<g id="a"><use href="#a"/></g>"##, "#a", "循环"),
        (
            r##"<g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g>"##,
            "#b",
            "循环",
        ),
        (
            r##"<linearGradient id="g" href="#r"/><radialGradient id="r" href="#g"/>"##,
            "#r",
            "循环",
        ),
        (
            r##"<linearGradient id="g"/><use href="#g"/>"##,
            "#g",
            "<linearGradient>",
        ),
        (r##"<rect id="r"/><pattern href="#r"/>"##, "#r", "<rect>"),
        (r##"<g id="a" xml:id="b"/>"##, "a", "歧义"),
    ] {
        let art = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{body}</svg>"#);
        lab.write("src/art/map.svg", &art);
        for part in ["map.svg", link, reason] {
            error(&lab, &xml, "xmws3", part);
        }
    }
}

#[test]
fn xml_ids_and_shared_instances_are_resolved_the_same_way_as_normal_ids() {
    let lab = Lab::new();
    let xml = document(
        r##"
      <vector style="width:40px;height:20px">
        <svg viewBox="0 0 40 20">
          <defs>
            <path xml:id="edge" d="M2 10H18" stroke="#fc0" stroke-width="2"/>
            <g id="pair"><use href="#edge"/><use href="#edge" x="20"/></g>
          </defs>
          <use href="#pair"/>
          <use id="route" href="#edge"/>
        </svg>
        <path href="#route" value="{second}" max="59" style="stroke:#ffaa00"/>
      </vector>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    assert_eq!(records(&doc, 0, "selection").len(), 1);
    let encoded = std::fs::read(lab.path("out/moon.face")).unwrap();
    build(&lab, &xml.replace("xml:id", "id"), "xmws3");
    assert_eq!(encoded, std::fs::read(lab.path("out/moon.face")).unwrap());
}

#[test]
fn symbols_have_independent_viewports_and_share_ink_and_local_ids_with_their_sheet() {
    let lab = Lab::new();
    // A typical sprite sheet has no intrinsic size of its own. Only the
    // selected symbol contributes visible pixels and addressable paths.
    let sheet = r##"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0">
        <style>.rail {fill:none;stroke:url(#ink);stroke-width:2}</style>
        <defs>
          <linearGradient id="ink" gradientUnits="userSpaceOnUse" x1="0" x2="20">
            <stop stop-color="red"/><stop offset="1" stop-color="blue"/>
          </linearGradient>
          <path id="line" d="M0 0H16"/>
          <symbol id="road" viewBox="0 0 20 10">
            <g transform="translate(2 5)"><use id="track" href="#line" class="rail"/></g>
          </symbol>
        </defs>
        <symbol id="dot" viewBox="2 2 2 2">
          <rect x="2" y="2" width="2" height="2" fill="#00ff00"/>
        </symbol>
        <rect width="100%" height="100%" fill="black"/>
      </svg>"##;
    lab.write("src/art/maps.svg", sheet);
    let layers = |src: &str, inline: &str| {
        format!(
            r##"<bitmap id="dot" style="width:4px;height:4px">
          <vector {src} symbol="#dot">{inline}</vector>
        </bitmap>
        <vector {src} symbol="#road" style="width:40px;height:30px">{inline}
          <path href="#track" marker="#dot" value="{{second}}" max="2"/>
        </vector>"##
        )
    };
    let body = layers(r#"src="art/maps.svg""#, "");
    let doc = build(&lab, &document(&body), "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 2);
    let (w, h, road) = pixels(&lab, records(&doc, 0, "image")[0], 0);
    assert_eq!((w, h), (40, 30));
    for (i, p) in road.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 40, i / 40);
        let lit = (4..36).contains(&x) && (13..17).contains(&y);
        assert_eq!(p[3] == 255, lit, "{x} {y} {p:?}");
        if lit {
            assert!(p[0] > 0 && p[2] > 0 && p[1] == 0, "{p:?}");
        }
    }
    for (value, center) in [(0, 4), (1, 20), (2, 36)] {
        let pin = overlay(&lab, &doc, &items[1..], (0, 0), (40, 30), Some(value));
        let green = [0, 255, 0, 255];
        assert_eq!(
            pin.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == green)
                .count(),
            16
        );
        assert_eq!(pin.as_chunks::<4>().0[15 * 40 + center], green);
    }
    let named = format!(
        r##"<watchface name="Test"><vector id="sheet">{sheet}</vector>
            <screen preview="images/p.png">{}</screen></watchface>"##,
        layers(r##"src="#sheet""##, "")
    );
    let product = fs::read(lab.path("out/moon.face")).unwrap();
    for source in [named, document(&layers("", sheet))] {
        build(&lab, &source, "xmws3");
        assert!(fs::read(lab.path("out/moon.face")).unwrap() == product);
    }
}

#[test]
fn symbol_diagnostics_name_the_sheet_and_selected_fragment() {
    let lab = Lab::new();
    lab.write(
        "src/icons.svg",
        r#"<svg><g id="x"/><symbol id="box" viewBox="0 0 -1 5"/></svg>"#,
    );
    for (key, why) in [
        ("x", "#id"),
        ("#missing", "找不到 SVG symbol"),
        ("#x", "需要 <symbol>"),
        ("#box", "viewBox"),
    ] {
        let xml = document(&format!(r#"<vector src="icons.svg" symbol="{key}"/>"#));
        for part in [why, "icons.svg", &format!("{key:?}")] {
            error(&lab, &xml, "xmws3", part);
        }
    }
}

#[test]
fn symbol_rebinds_its_own_svg_prefix_without_losing_sheet_definitions_or_foreground() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <vector symbol="#lane" foreground="#front" style="width:20px;height:20px">
          <s:svg xmlns:s="http://www.w3.org/2000/svg" xmlns="urn:editor"
                 xmlns:xlink="http://www.w3.org/1999/xlink">
            <s:defs><s:path id="rail" d="M0 5H10"/></s:defs>
            <s:symbol xmlns="http://www.w3.org/2000/svg" id="lane" viewBox="0 0 10 10">
              <use xlink:href="#rail" id="route" fill="none" stroke="blue"/>
              <rect id="front" width="4" height="4" fill="red"/>
            </s:symbol>
          </s:svg>
          <path href="#route" value="{second}" max="2" style="stroke:#ffff00"/>
        </vector>
    "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 3);
    let foreground = records(&doc, 0, "image")[1];
    assert_eq!(items[2]["target"], foreground["id"]);
    assert_eq!(foreground["image"]["width"], 8);
    assert_eq!(foreground["image"]["height"], 8);
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1811");
}

#[test]
fn svg_image_data_local_and_external_use_the_same_pixels_and_clip() {
    let lab = Lab::new();
    // A red and a translucent green pixel, no source files needed for <image> data.
    let data = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAD0lEQVR4nGP4z8DwHwgbABB5A359Y87XAAAAAElFTkSuQmCC";
    let colors = [255, 0, 0, 255, 0, 255, 0, 128];
    lab.write("src/images/tile.png", png(2, 1, &colors));
    lab.write("src/sky/tile.PNG", png(2, 1, &colors));
    lab.frame("unwanted.png", 2, 1, BG);
    lab.write("src/tile.png", lab.read("src/images/unwanted.png"));
    let graph = r##"<svg xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 4 2">
        <defs>
          <clipPath id="cut"><rect x="1" width="3" height="2"/></clipPath>
          <image id="tile" xlink:href="HREF" width="2" height="1"/>
        </defs>
        <g clip-path="url(#cut)">
          <use href="#tile"/><use href="#tile" x="2"/>
          <image xlink:href="missing.png" href="HREF" x="1" y="1"/>
        </g>
    </svg>"##;
    lab.write("src/sky/a.svg", graph.replace("HREF", "./tile.png"));
    let xml = document(&format!(
        r##"
        <group style="width:4px;height:2px">
            {}
            <vector>{}</vector>
            <vector src="sky/a.svg"/>
            <vector media="(shape:pill)"><svg><image href="missing.png"/></svg></vector>
        </group>"##,
        graph.replace("HREF", data),
        graph.replace("HREF", "images/tile.png")
    ));
    let doc = build(&lab, &xml, "xmws3");
    let parts = records(&doc, 0, "element");
    assert_eq!(parts.len(), 3);
    assert!(
        parts
            .iter()
            .all(|item| item["target"] == parts[0]["target"])
    );
    let media = records(&doc, 0, "image");
    assert_eq!(media.len(), 1);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let (w, h, buf) = pixels(&lab, media[0], 0);
    assert_eq!((w, h), (4, 2));
    assert_eq!(&buf[..4], [0; 4]);
    assert_eq!(&buf[4..8], &colors[4..]);
    assert_eq!(&buf[8..16], &colors);
    assert_eq!(&buf[16..20], [0; 4]);
    assert_eq!(&buf[20..28], &colors);
    assert_eq!(&buf[28..], [0; 4]);
}

#[test]
fn svg_images_in_a_symbol_share_the_existing_vwf_jpeg_and_bmp_decoders() {
    use image::{
        ExtendedColorType,
        codecs::{bmp::BmpEncoder, jpeg::JpegEncoder},
    };
    let lab = Lab::new();
    let mut data = vec![];
    JpegEncoder::new(&mut data)
        .encode(&[128; 4], 2, 2, ExtendedColorType::L8)
        .unwrap();
    lab.write("src/card.jpg", &data);
    let embedded = data.iter().map(|x| format!("%{x:02X}")).collect::<String>();
    data.clear();
    BmpEncoder::new(&mut data)
        .encode(
            &[128, 128, 128, 255].repeat(4),
            2,
            2,
            ExtendedColorType::Rgba8,
        )
        .unwrap();
    lab.write("src/card.bmp", &data);
    let xml = document(&format!(
        r##"
        <image src="card.bmp"/>
        <group style="width:2px;height:2px">
          <vector symbol="#photo"><svg><symbol id="photo" viewBox="0 0 2 2">
            <image href="data:image/jpeg,{embedded}"/>
          </symbol></svg></vector>
          <svg><image href="card.jpg"/></svg>
          <svg><image href="card.bmp"/></svg>
        </group>"##
    ));
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    assert_eq!(items.len(), 4);
    // File assets and compiler-generated assets have separate identities.
    assert!(
        items[1..]
            .iter()
            .all(|item| item["target"] == items[1]["target"])
    );
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    for record in records(&doc, 0, "image") {
        assert_eq!(
            pixels(&lab, record, 0),
            (2, 2, [128, 128, 128, 255].repeat(4))
        );
    }
}

#[test]
fn invalid_svg_images_diagnose_the_original_document_and_never_fetch() {
    let lab = Lab::new();
    lab.write("src/d/bad.png", b"\x89PNG\r\n\x1a\nx");
    let xml = document(r#"<vector src="d/a.svg"/>"#);
    for (image, reason) in [
        (r#"<image/>"#, "缺少 href"),
        (r#"<image href="https://example.org/a.jpg"/>"#, "路径"),
        (r#"<image href="file:///tmp/a.png"/>"#, "路径"),
        (r#"<image href="../images/p.png"/>"#, "路径"),
        (r#"<image href="/tmp/a.png"/>"#, "路径"),
        (r#"<image xml:base="else/" href="x.png"/>"#, "xml:base"),
        (r#"<image href="b.svg"/>"#, "PNG"),
        (r#"<image href="bad.png"/>"#, "bad.png"),
        (
            r#"<image href="data:image/svg+xml;base64,PHN2Zy8+"/>"#,
            "内容匹配",
        ),
        (r#"<image href="data:image/png;base64,!!!"/>"#, "编码无效"),
        (r#"<image href="data:image/png;base64,QQ=="/>"#, "内容匹配"),
        (r#"<image href="data:image/png;base64"/>"#, "格式无效"),
        (r#"<feImage href="p.png"/>"#, "feImage"),
    ] {
        lab.write("src/d/a.svg", format!("<svg>\n  {image}\n</svg>"));
        let err = compile_for_target(&source(&lab, &xml), resolve_target("xmws3").unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("main.vwf")
                && err.contains("a.svg")
                && err.contains("2:3")
                && err.contains(reason),
            "{err}"
        );
    }
}

#[test]
fn dashed_instance_keeps_the_prefix_and_matches_the_same_three_cover_poses() {
    let lab = Lab::new();
    lab.frame("head.png", 6, 4, [255; 4]);
    let xml = r##"<watchface name="Route"><screen preview="images/p.png">
        <vector src="art/road.svg" style="width:180px;height:60px">
          <path href="#bridge" value="{second}" max="40" marker="images/head.png" marker-orient="auto" slices="4"/>
          <path href="#bridge" progress="0%" marker="images/head.png" marker-orient="auto"/>
          <path href="#bridge" progress="50%" marker="images/head.png" marker-orient="auto"/>
          <path href="#bridge" progress="100%" marker="images/head.png" marker-orient="auto"/>
        </vector>
      </screen>
      <style>path {stroke:linear-gradient(90deg,#fea,#4fe);stroke-dasharray:5 4 1 4;stroke-dashoffset:2px;stroke-width:2px}</style>
      </watchface>"##;
    lab.write(
        "src/art/road.svg",
        r##"<svg viewBox="0 0 90 30">
      <defs><path id="shape" d="M0 14 Q19 -8 40 10 C49 20 63 24 80 5"/></defs>
      <g transform="translate(5 3)" fill="none" stroke="#335" stroke-width="2">
        <use id="bridge" href="#shape"/>
      </g>
    </svg>"##,
    );
    let doc = build(&lab, xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let elements = records(&doc, 0, "element");
    let images = records(&doc, 0, "image");
    assert_eq!(elements.len(), 8);
    let pose = |v| overlay(&lab, &doc, &elements[1..5], (0, 0), (180, 60), Some(v));
    for (i, v) in [0, 20, 40].into_iter().enumerate() {
        let pic = images
            .iter()
            .find(|p| p["id"] == elements[i + 5]["target"])
            .unwrap();
        let (w, h, cover) = pixels(&lab, pic, 0);
        assert_eq!((w, h), (180, 60));
        assert!(pose(v) == cover, "incorrect cover at value {v}");
    }
    let full = pose(40);
    for v in [20, 25, 30, 35] {
        let partial = pose(v);
        for (a, b) in partial
            .chunks_exact(180 * 4)
            .zip(full.chunks_exact(180 * 4))
        {
            assert_eq!(&a[..60 * 4], &b[..60 * 4]);
        }
    }
}
