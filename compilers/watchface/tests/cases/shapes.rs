use super::*;

#[test]
fn short_hex_colors_expand_before_paint_and_palette_checks() {
    let lab = Lab::new();
    let short = r##"<watchface name="Ink"><screen colors="#ABc #f03" preview="images/p.png">
      <rect style="width:44px;height:22px;background-image:linear-gradient(#000,#ABc);border:1px solid #FfF"/>
      <path d="M1 1L19 19" style="width:20px;height:20px;stroke:#f03;opacity:0.5"/>
      <text style="color:#ABc">{steps}</text>
      <rect style="width:11px;height:11px;background-color:palette"/>
    </screen></watchface>"##;
    let long = short
        .replace("#ABc", "#aabbcc")
        .replace("#f03", "#ff0033")
        .replace("#000", "#000000")
        .replace("#FfF", "#ffffff");
    let compile = |xml| {
        build(&lab, xml, "xmws3");
        std::fs::read(lab.path("out/moon.face")).unwrap()
    };
    assert_eq!(compile(short), compile(&long));
    error(&lab, &short.replace("#f03", "#aabbcc"), "xmws3", "重复");
    for invalid in ["#fg1", "#12", "#fff8", "#11223344", "#+a1", "abc", "#红"] {
        error(&lab, &short.replace("#000", invalid), "xmws3", "#RGB");
    }
}

#[test]
fn rounded_outline_has_symmetric_coverage_and_a_rectangular_native_hit_area() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <rect action="timer" style="left:15px;top:40px;width:31px;height:15px;border-radius:99px;border:2px solid #44ff66"/>
        <rect style="width:21px;height:13px;border-radius:50%;background-color:#0055ff;opacity:0.5;border:1.5px solid #ff4400"/>
        <rect style="width:5px;height:5px;border:50% solid #abcdef"/>
    "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(hit["width"], 31);
    assert_eq!(hit["height"], 15);
    lab.cmd(&["unpack", "out/moon.face", "-o", "shapes"]);
    let pictures = records(&doc, 0, "image");
    let frame = |i: usize| {
        let path = pictures[i]["image"]["frames"][0]["path"].as_str().unwrap();
        decoded(&lab.path("shapes").join(path)).2
    };
    let outline = frame(0);
    let at = |x: usize, y: usize| &outline[(31 * y + x) * 4..(31 * y + x + 1) * 4];
    for y in 0..15 {
        for x in 0..31 {
            assert_eq!(at(x, y), at(30 - x, y));
            assert_eq!(at(x, y), at(x, 14 - y));
        }
    }
    assert_eq!(at(0, 0)[3], 0);
    assert_eq!(at(15, 7)[3], 0);
    // The arc at x=0 covers 253.58 / 255 of this pixel (radius 7.5).
    assert_eq!(at(0, 7), [68, 255, 102, 254]);
    assert_eq!(at(15, 1), [68, 255, 102, 255]);
    assert_eq!(at(15, 2)[3], 0);
    assert!(outline.chunks_exact(4).any(|p| (1..255).contains(&p[3])));

    let ellipse = frame(1);
    let at = |x: usize, y: usize| &ellipse[(21 * y + x) * 4..(21 * y + x + 1) * 4];
    assert_eq!(at(10, 6), [0, 85, 255, 128]);
    assert_eq!(at(0, 0)[3], 0);
    // Border and fill share the same opacity even on the anti-aliased join.
    assert!(at(10, 1)[0] > 0 && at(10, 1)[2] > 0);
    assert_eq!(at(10, 1)[3], 128);
    assert_eq!(frame(2), [0xab, 0xcd, 0xef, 255].repeat(25));
}

#[test]
fn rounded_palette_rects_can_be_rotated_and_conditionally_hidden() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Rule"><screen colors="#11ee55 #9955ff" preview="images/p.png">
      <group style="width:80px;height:40px;rotate:90deg">
        <rect visible="{charging}" style="width:80px;height:40px;border-radius:50%;border:calc(4px / 2) solid palette"/>
      </group>
    </screen></watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1041");
    for list in records(&doc, 0, "atlas") {
        assert_eq!(list["image"]["width"], 40);
        assert_eq!(list["image"]["height"], 80);
    }
    for (before, after, why) in [
        ("border-radius:50%", "border-radius:-1px", "非负"),
        (
            "solid palette",
            "solid palette;background-color:#444444",
            "混合",
        ),
        ("solid palette", "dashed palette", "solid"),
        ("4px / 2", "80px", "短边"),
        ("4px / 2", "1px - 1px", "正数"),
    ] {
        error(&lab, &xml.replace(before, after), "xmws3", why);
    }
    error(
        &lab,
        &document(r#"<text style="border-radius:10px">X</text>"#),
        "xmws3",
        "border-radius",
    );
}

#[test]
fn gradient_stops_use_the_authored_box_and_resolve_omitted_positions() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <rect style="width:5px;height:3px;background-image:linear-gradient(90deg, #000000, #ff0000)"/>
        <rect style="width:5px;height:3px;background-image:linear-gradient(0deg, #000000, #0000ff)"/>
        <rect style="width:5px;height:3px;background-image:linear-gradient(90deg,#ffaabb 50%,#11ff88 50%)"/>
        <rect style="width:5px;height:3px;background-image:linear-gradient(#ff0000 10%,#00ff00,#0000ff 90%); border-radius:1px;opacity:0.5"/>
    "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "shapes"]);
    let pictures = records(&doc, 0, "image");
    let at = |i: usize, x: usize, y: usize| {
        let path = pictures[i]["image"]["frames"][0]["path"].as_str().unwrap();
        let (w, h, buf) = decoded(&lab.path("shapes").join(path));
        assert_eq!((w, h), (5, 3));
        let p = (5 * y + x) * 4;
        <[u8; 4]>::try_from(&buf[p..p + 4]).unwrap()
    };
    assert_eq!(at(0, 0, 2), [26, 0, 0, 255]);
    assert_eq!(at(0, 2, 0), [128, 0, 0, 255]);
    assert_eq!(at(0, 4, 1), [230, 0, 0, 255]);
    assert_eq!(at(1, 4, 0), [0, 0, 213, 255]);
    assert_eq!(at(1, 0, 2), [0, 0, 43, 255]);
    assert_eq!(at(2, 1, 2), [255, 170, 187, 255]);
    assert_eq!(at(2, 2, 0), [17, 255, 136, 255]);
    assert_eq!(at(3, 2, 1), [0, 255, 0, 128]);
    assert!(at(3, 0, 0)[3] < 128);
}

#[test]
fn native_progress_and_sampled_frames_share_the_same_gradient_coordinates() {
    let lab = Lab::new();
    let grad = "linear-gradient(90deg,#224466,#99ccff,#ffbbcc)";
    let xml = document(&format!(
        r#"
        <rect style="width:41px;height:12px;background-image:{grad}"/>
        <line value="{{second_ones}}" max="9" style="width:41px;height:12px;stroke:{grad}"/>
        <line value="{{second_ones}}" max="9" render="frames" style="width:41px;height:12px;stroke:{grad}"/>
    "#
    ));
    let doc = build(&lab, &xml, "xmws3");
    let pictures = records(&doc, 0, "image");
    let brush = &records(&doc, 0, "progress")[0]["image"];
    let foreground = pictures.iter().find(|pic| pic["id"] == *brush).unwrap();
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1911");
    lab.cmd(&["unpack", "out/moon.face", "-o", "shapes"]);
    let row = |record: &Value, i: usize| {
        let path = record["image"]["frames"][i]["path"].as_str().unwrap();
        let buf = decoded(&lab.path("shapes").join(path)).2;
        buf[41 * 6 * 4..41 * 7 * 4].to_vec()
    };
    let atlas = records(&doc, 0, "atlas")[0];
    let full = row(pictures[0], 0);
    assert_eq!(row(foreground, 0), full);
    assert_eq!(&row(atlas, 4)[0..12 * 4], &full[..12 * 4]);
    assert_eq!(&row(atlas, 4)[32 * 4..], &[0; 9 * 4]);
    assert_eq!(row(atlas, 9), full);
}

#[test]
fn gradient_conflicts_and_bad_positions_locate_the_source() {
    let lab = Lab::new();
    let xml = document(
        r##"<rect style="width:16px;height:13px;background-image:linear-gradient(90deg,#ffaabb,#11ff88)"/>"##,
    );
    for (before, after, why) in [
        ("90deg,", "0.123deg,", "角度"),
        ("#ffaabb,", "", "至少"),
        ("#ffaabb", "#ffaabb 101%", "100%"),
        ("#ffaabb", "#ffaabb 3px", "百分比"),
        ("#ffaabb", "#ffaabb 40% 60%", "一个"),
        ("#ffaabb,#11ff88", "#ffaabb 70%,#11ff88 30%", "顺序"),
        ("#11ff88", "palette", "#RRGGBB"),
        (
            "background-image",
            "background-color:#ffffff;background-image",
            "只能选一个",
        ),
        (
            "background-image",
            "border:1px solid palette;background-image",
            "混合",
        ),
        ("background-image", "stroke", "只适用于"),
    ] {
        error(&lab, &xml.replace(before, after), "xmws3", why);
    }
    let line = xml.replace("rect ", r#"line value="{battery}" src="images/p.png" "#);
    error(&lab, &line, "xmws3", "只适用于");
    error(
        &lab,
        &line.replace("background-image", "stroke"),
        "xmws3",
        "只能选一个",
    );
}

#[test]
fn vector_paths_map_the_view_box_clip_and_composite_in_the_authored_box() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <path d="M 9 21 H19 v8 H9 z M13 23 h4 v4 h-4 Z" viewBox="10, 20 10,1e1"
              action="timer"
              style="left:15px;top:41px;width:30px;height:20px;fill-rule:evenodd;fill:linear-gradient(90deg,#ff0000,#0000ff);stroke:#00ff00;stroke-width:2px;opacity:0.5"/>
        <path d="M 9 21 H19 v8 H9 z M13 23 h4 v4 h-4 Z" viewBox="10 20 10 10"
              style="width:30px;height:20px;fill:#123456"/>
        <path d="M 3,6 q 9 -9 18 0 c-4 3 -12 4 -18 0 Z"
              style="width:24px;height:12px;fill:#abcdef"/>
        <path d="M 2 5 h8" viewBox="0 0 12 10"
              style="width:24px;height:10px;stroke:#ffc83d;stroke-width:4px;stroke-linecap:butt"/>
        "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(hit["width"], 30);
    assert_eq!(hit["height"], 20);
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    let pics = records(&doc, 0, "image");
    let rgba = |i: usize| {
        let f = pics[i]["image"]["frames"][0]["path"].as_str().unwrap();
        decoded(&lab.path("traces").join(f)).2
    };
    let pixel = |im: &[u8], w: usize, x: usize, y: usize| {
        let i: usize = 4 * (w * y + x);
        <[u8; 4]>::try_from(&im[i..i + 4]).unwrap()
    };
    let both = rgba(0);
    assert_eq!(pixel(&both, 30, 15, 10)[3], 0);
    assert_eq!(pixel(&both, 30, 0, 10), [251, 0, 4, 128]);
    assert_eq!(pixel(&both, 30, 25, 10), [38, 0, 217, 128]);
    assert_eq!(pixel(&both, 30, 26, 10), [0, 255, 0, 128]);
    assert_eq!(pixel(&both, 30, 27, 10), [0, 255, 0, 128]);
    assert_eq!(pixel(&both, 30, 28, 10)[3], 0);
    assert_eq!(pixel(&rgba(1), 30, 15, 10), [18, 52, 86, 255]);
    let curves = rgba(2);
    assert_eq!(pixel(&curves, 24, 12, 5), [171, 205, 239, 255]);
    assert!(
        curves
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| (1..255).contains(&c[3]))
    );
    let line = rgba(3);
    for y in 0..10 {
        for x in 0..24 {
            let expected = if (4..20).contains(&x) && (3..7).contains(&y) {
                255
            } else {
                0
            };
            assert_eq!(pixel(&line, 24, x, y)[3], expected, "x={x}, y={y}");
        }
    }
}

#[test]
fn paths_use_page_bitmaps_palette_and_selection_without_new_runtime_controls() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Trace"><screen colors="#11ee55 #9955ff" preview="images/p.png">
        <bitmap id="wing" style="width:40px;height:20px">
          <path d="M1 12 A9 9 0 0 1 19 12 Z" class="half" />
        </bitmap>
        <image src="#wing"/>
        <path d="M1 12 A9 9 0 0 1 19 12 Z" class="half"/>
        <group style="width:40px;height:20px;rotate:90deg">
            <path d="M2 9 L10 3 L18 9" visible="{charging}" class="half"
                  style="fill:none;stroke:palette;stroke-linejoin:bevel;stroke-width:10%"/>
        </group>
        <path media="(shape:pill)" d="invalid"/>
    </screen>
    <style>.half {width:40px;height:20px;fill:#abcdef}</style></watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    let pictures = layer_images(&doc, 0);
    // Two palette variants share one block for the two identical images.
    assert_eq!(pictures.len(), 2);
    assert_eq!(
        pictures[0]["image"]["frames"],
        pictures[1]["image"]["frames"]
    );
    assert_eq!(
        records(&doc, 0, "element")[0]["target"],
        records(&doc, 0, "element")[1]["target"]
    );
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1041");
    for a in records(&doc, 0, "atlas") {
        assert_eq!(a["image"]["width"], 20);
        assert_eq!(a["image"]["height"], 40);
    }
}

#[test]
fn malformed_paths_and_style_mismatches_have_source_locations() {
    let lab = Lab::new();
    let xml = document(
        r##"<path d="M0 0 H8 V8 Z" viewBox="0 0 8 8" style="width:32px;height:32px;fill:#ffeedd"/>"##,
    );
    for (from, to, why) in [
        ("M0 0 H8 V8 Z", "M0 0 H8 C7", "path 的 d 无效"),
        ("M0 0 H8 V8 Z", "H8 V8", "起笔"),
        ("M0 0 H8 V8 Z", "M0 0 z", "线段"),
        ("M0 0 H8 V8 Z", "m0 0L9000 1", "坐标"),
        ("0 0 8 8", "0 0 0 8", "宽高必须为正"),
        ("0 0 8 8", "0 NaN 8 8", "viewBox"),
        ("0 0 8 8", "0 0 8", "viewBox"),
        ("0 0 8 8", "0,0,8,8,", "viewBox"),
        ("0 0 8 8", "0,0,8,8,9", "viewBox"),
        ("fill:#ffeedd", "fill:none", "需要 fill 或 stroke"),
        ("fill:#ffeedd", "fill:palette;stroke:#dd2200", "混合"),
        ("fill:#ffeedd", "fill-rule:odd", "evenodd"),
        (
            "fill:#ffeedd",
            "stroke:palette;stroke-linejoin:arcs",
            "miter",
        ),
        (
            "fill:#ffeedd",
            "stroke:#cc2244;stroke-width:0",
            "stroke-width",
        ),
    ] {
        error(&lab, &xml.replace(from, to), "xmws3", why);
    }
    error(
        &lab,
        &document(r##"<rect style="fill:#ffeedd;width:10px;height:10px"/>"##),
        "xmws3",
        "只适用于 path",
    );
}

fn frame_rgba(lab: &Lab, image: &Value, index: usize) -> Vec<u8> {
    let name = image["image"]["frames"][index]["path"].as_str().unwrap();
    decoded(&lab.path("traces").join(name)).2
}

#[test]
fn progress_follows_pixel_distances_and_keeps_gaps_empty() {
    let lab = Lab::new();
    let xml = document(
        r##"<path value="{second}" max="4" refresh-ms="250" hide-missing="true"
              d="M2 5 H10 M14 5 H38" action="timer"
              style="width:40px;height:10px;stroke:#ff0000;stroke-width:4px;stroke-linecap:butt;background-color:#0000ff"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let sel = records(&doc, 0, "selection")[0];
    assert_eq!(sel["source"], "1811");
    assert_eq!(sel["missing_frame"], 5);
    assert_eq!(sel["interval_ms"], 250);
    let hit = records(&doc, 0, "group")[0];
    assert_eq!(hit["width"], 40);
    assert_eq!(hit["height"], 10);
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    let frames = records(&doc, 0, "atlas")[0];
    for i in 0..=5 {
        let rgba = frame_rgba(&lab, frames, i);
        for (j, &pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (j % 40, j / 40);
            if i == 5 || !(3..7).contains(&y) || !(2..38).contains(&x) || (10..14).contains(&x) {
                assert_eq!(pixel[3], 0, "frame {i}, ({x},{y})");
                continue;
            }
            let distance = x - if x < 10 { 2 } else { 6 };
            let expected = if distance < i * 8 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            assert_eq!(pixel, expected, "frame {i}, ({x},{y})");
        }
    }
}

#[test]
fn progress_uses_curve_length_scaled_axes_closed_segments_and_final_short_step() {
    let lab = Lab::new();
    let xml = document(
        r##"<path value="{battery}" min="-3" max="3" step="3" d="M2 5 C2 5 2 5 34 5"
              style="width:40px;height:10px;stroke:#ff0000;stroke-width:4px;stroke-linecap:butt"/>
           <path value="{second}" max="5" step="2" viewBox="0 0 20 20" d="M2 2H12V12Z"
              style="width:40px;height:20px;stroke:#ff0000;stroke-width:2px;stroke-linecap:butt"/>
           <path d="M4 2H24V12Z"
              style="width:40px;height:20px;stroke:#ff0000;stroke-width:2px;stroke-linecap:butt"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let selectors = records(&doc, 0, "selection");
    assert_eq!(selectors[0]["values"], json!([-3, 0, 3]));
    assert_eq!(selectors[1]["values"], json!([0, 2, 4, 5]));
    let animations = records(&doc, 0, "atlas");
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    let half = frame_rgba(&lab, animations[0], 1);
    let alpha = |buf: &[u8], x: usize, y: usize| buf[(y * 40 + x) * 4 + 3];
    // x(0.5)=6 while the true halfway point on this curve is x=18.
    // Allow subpixel coverage at x=18 from inverse length tolerance.
    assert!(alpha(&half, 17, 5) > 245);
    assert!(alpha(&half, 18, 5) < 10);
    let part = frame_rgba(&lab, animations[1], 1);
    // 40% of (20 + 10 + sqrt(500)) lands just past the first corner.
    assert!(alpha(&part, 23, 2) > 200);
    assert_eq!(alpha(&part, 23, 5), 0);
    let close = frame_rgba(&lab, animations[1], 2);
    assert!(alpha(&close, 17, 8) > 180);
    assert_eq!(alpha(&close, 9, 4), 0);
    assert_eq!(
        frame_rgba(&lab, animations[1], 3),
        frame_rgba(&lab, records(&doc, 0, "image")[0], 0)
    );
}

#[test]
fn path_markers_use_center_and_optionally_follow_the_incoming_tangent() {
    let lab = Lab::new();
    lab.frame("tip.png", 4, 2, [255; 4]);
    let xml = document(
        r##"<bitmap id="dot" style="width:4px;height:2px"><image src="images/tip.png"/></bitmap>
            <path value="{second}" max="4" marker="images/tip.png" marker-orient="auto" d="M6 6 H18 V18"
                    style="width:24px;height:24px"/>
            <path value="{second}" max="4" marker="#dot" d="M6 6 H18 V18"
                    style="width:24px;height:24px;opacity:0.5"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let atlases = records(&doc, 0, "atlas");
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    for (index, step, x, y, w, h, alpha) in [
        (0, 0, 4, 5, 4, 2, 255),
        (0, 2, 16, 5, 4, 2, 255),
        (0, 3, 17, 10, 2, 4, 255),
        (0, 4, 17, 16, 2, 4, 255),
        (1, 4, 16, 17, 4, 2, 128),
    ] {
        let rgba = frame_rgba(&lab, atlases[index], step);
        for (pos, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let inside = (x..x + w).contains(&(pos % 24)) && (y..y + h).contains(&(pos / 24));
            assert_eq!(
                px[3],
                if inside { alpha } else { 0 },
                "atlas {index}, step {step}, pixel {pos}"
            );
        }
    }
}

#[test]
fn progressive_paths_require_a_drawable_integer_scale_and_one_palette() {
    let lab = Lab::new();
    let xml = document(
        r##"<path value="{second}" max="59" d="M2 2H16"
         style="width:18px;height:15px;stroke:#ff0000;background-color:#00ff00"/>"##,
    );
    for (from, to, why) in [
        ("max=\"59\"", "step=\"0\"", "step 不能为 0"),
        ("59", "255", "采样值"),
        ("59", "{step_target}", "固定上限"),
        ("59", "2.5", "整数端点"),
        ("M2 2H16", "M2 2H2", "长度"),
        ("stroke:#ff0000", "fill:#ff0000", "stroke 或 marker"),
        ("stroke:#ff0000", "stroke:palette", "混合"),
        ("max=\"59\"", "marker-orient=\"auto\"", "需要 marker"),
        (
            "max=\"59\"",
            "marker=\"images/p.png\" marker-orient=\"rotate\"",
            "fixed 或 auto",
        ),
        ("max=\"59\"", "marker=\"images/{color}/p.png\"", "配色"),
        ("max=\"59\"", "render=\"native\"", "frames"),
        ("value=\"{second}\" max=\"59\"", "", "需要 value"),
        ("value=\"{second}\"", "", "max"),
    ] {
        error(&lab, &xml.replace(from, to), "xmws3", why);
    }
}

#[test]
fn sliced_tracks_reconstruct_every_unsliced_frame_including_turns_and_missing() {
    let lab = Lab::new();
    lab.frame("tip.png", 4, 6, [178, 226, 255, 242]);
    let mut controls = String::new();
    for body in [
        r##"<path value="{second}" max="9" refresh-ms="200" hide-missing="true" marker="images/tip.png"
             d="M2 10 Q7 -3 18 7 T39 5" style="width:41px;height:14px;stroke:linear-gradient(90deg,#ef2071,#6644ee);opacity:0.7"/>"##,
        r##"<line value="{second}" max="9" style="width:10px;height:41px;from:5px 2px;to:5px 39px;stroke-width:3px;background-color:#232849;color:#51debb"/>"##,
        r##"<arc value="{second}" max="9" style="width:31px;height:31px;radius:12px;stroke-width:4px;color:#72efab"/>"##,
        r##"<gauge value="{second}" max="9" src="images/tip.png" style="width:28px;height:29px;transform-origin:2px 11px"/>"##,
    ] {
        for slices in ["render=\"frames\"", "slices=\"3\"", "slices=\"3x2\""] {
            let xml = body.replace(" max=", &format!(" {slices} max="));
            controls.push_str(&format!(
                r#"<group style="width:52px;height:46px;rotate:90deg">{xml}</group>"#
            ));
        }
    }
    let doc = build(&lab, &document(&controls), "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    let selectors = records(&doc, 0, "selection");
    let lists = records(&doc, 0, "atlas");
    let layers = records(&doc, 0, "element");
    assert_eq!(layers.len(), 40);
    let layer = |e: &Value, n: usize| {
        let sel = selectors.iter().find(|s| s["id"] == e["target"]).unwrap();
        let list = lists.iter().find(|a| a["id"] == sel["atlas"]).unwrap();
        let count = list["image"]["frames"].as_array().unwrap().len();
        let cuts = sel["values"].as_array().unwrap();
        let index = if n == usize::MAX {
            assert_eq!(sel["interval_ms"], 200);
            sel["missing_frame"].as_u64().unwrap() as usize
        } else if cuts.is_empty() {
            n.min(count - 1)
        } else {
            cuts.partition_point(|v| v.as_u64().unwrap() <= n as u64) - 1
        };
        let x = e["x"].as_i64().unwrap();
        let y = e["y"].as_i64().unwrap();
        let width = list["image"]["width"].as_u64().unwrap() as usize;
        (x, y, width, frame_rgba(&lab, list, index))
    };
    for (i, track) in layers.chunks_exact(10).enumerate() {
        for n in (0..=9).chain((i == 0).then_some(usize::MAX)) {
            let (left, top, width, expected) = layer(track[0], n);
            for tiles in [&track[1..4], &track[4..]] {
                let mut stitched = vec![0; expected.len()];
                let mut coverage = vec![0; expected.len() / 4];
                for item in tiles {
                    let (x, y, w, data) = layer(item, n);
                    for (pos, px) in data.as_chunks::<4>().0.iter().enumerate() {
                        let j = (y - top) as usize * width
                            + (x - left) as usize
                            + pos % w
                            + pos / w * width;
                        coverage[j] += 1;
                        stitched[j * 4..j * 4 + 4].copy_from_slice(px);
                    }
                }
                assert!(coverage.iter().all(|v| *v == 1), "track {i} frame {n}");
                assert_eq!(expected, stitched, "track {i} frame {n}");
            }
        }
    }
}

#[test]
fn slicing_compacts_consecutive_identical_frames_without_moving_the_action_or_next_item() {
    let lab = Lab::new();
    let xml = document(
        r##"<row style="width:50px;height:10px;gap:3px">
        <path value="{second}" max="40" slices="4" d="M0 5 H40" action="timer"
            style="width:40px;height:10px;stroke:#fe2070;stroke-linecap:butt;stroke-width:4px"/>
        <rect style="width:2px;height:2px;background-color:#fff000"/>
    </row>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let s = records(&doc, 0, "selection");
    let a = records(&doc, 0, "atlas");
    assert_eq!(s.len(), 4);
    assert!(
        a.iter()
            .all(|r| r["image"]["frames"].as_array().unwrap().len() == 11)
    );
    assert_eq!(
        s[3]["values"],
        json!([0, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40])
    );
    let hit = records(&doc, 0, "group");
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0]["width"], 40);
    assert_eq!(records(&doc, 0, "element").last().unwrap()["x"], 43);
    for count in ["9", "3x3", "10x2"] {
        let grid = xml.replace("slices=\"4\"", &format!("slices=\"{count}\""));
        let doc = build(&lab, &grid, "xmws3");
        assert_eq!(records(&doc, 0, "group").len(), 1);
        assert_eq!(records(&doc, 0, "element").last().unwrap()["x"], 43);
    }
    for count in ["0", "41", "0x2", "1x0", "2x", "2x2x1", "3x11", "65535x2"] {
        error(
            &lab,
            &xml.replace("slices=\"4\"", &format!("slices=\"{count}\"")),
            "xmws3",
            "slices",
        );
    }
    error(
        &lab,
        &xml.replace("width:40px;height:10px", "width:3px;height:1px"),
        "xmws3",
        "slices",
    );
    error(
        &lab,
        &document(
            r#"<line value="{second}" render="native" slices="2" style="width:10px;height:12px"/>"#,
        ),
        "xmws3",
        "slices",
    );
}

#[test]
fn quadrants_keep_801_steps_within_the_per_atlas_limit() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = document(
        r##"<arc value="{steps}" slices="2x2" max="8000" step="10"
           style="width:40px;height:40px;radius:12px;stroke-width:8px;
                  background-color:#252D50;
                  stroke:linear-gradient(122deg,#80feec,#3cacfd 45%,#966dfa)"/>"##,
    );
    let doc = build(&lab, &xml, "xmb11");
    let offsets = records(&doc, 0, "element")
        .into_iter()
        .map(|r| (r["x"].as_i64().unwrap(), r["y"].as_i64().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(offsets, [(0, 0), (20, 0), (0, 20), (20, 20)]);
    let selectors = records(&doc, 0, "selection");
    assert_eq!(selectors.len(), 4);
    for sel in selectors {
        assert_eq!(sel["source"], "0821");
        let keys = sel["values"].as_array().unwrap();
        assert!((2..=255).contains(&keys.len()));
        assert_eq!(keys[0], 0);
        assert!(keys.iter().all(|v| v.as_u64().unwrap().is_multiple_of(10)));
    }
    error(&lab, &xml.replace("2x2", "4"), "xmb11", "255 帧");
    for (from, to) in [("width:40px", "width:1px"), ("height:40px", "height:1px")] {
        error(&lab, &xml.replace(from, to), "xmb11", "slices");
    }
}

#[test]
fn four_strips_cover_401_positions_and_share_repeated_pixel_sequences() {
    let lab = Lab::new();
    let xml = document(
        r##"<path value="{steps}" slices="4" max="6000" step="15" d="M8 12H168"
        style="width:176px;height:24px;stroke:#54FAC1;background-color:#243048;stroke-linecap:butt;stroke-width:8px"/>"##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let sel = records(&doc, 0, "selection");
    assert_eq!(sel.len(), 4);
    assert_eq!(sel[1]["atlas"], sel[2]["atlas"]);
    assert_ne!(sel[1]["values"], sel[2]["values"]);
    let starts: Vec<_> = sel
        .iter()
        .flat_map(|s| s["values"].as_array().unwrap().iter().skip(1))
        .collect();
    assert_eq!(starts.len(), 400);
    for (i, start) in starts.iter().enumerate() {
        assert_eq!(start.as_u64().unwrap(), (i as u64 + 1) * 15);
    }
    // A nearly stationary tail cannot spread the activations across the other strips.
    error(&lab, &xml.replace("H168", "H40"), "xmws3", "第 1 块");
    error(
        &lab,
        &xml.replace("step=\"15\"", "step=\"1\""),
        "xmws3",
        "超过 255 帧",
    );
    // Even when two poses render identically, explicit unknown weather
    // codes must remain visible to the availability validator.
    let hidden = xml
        .replace("{steps}", "{weather_icon}")
        .replace("6000", "45")
        .replace("step=\"15\"", "hide-missing=\"true\"")
        .replace("H168", "H8.01");
    error(&lab, &hidden, "xmws3", "38");
}

#[test]
fn mixed_palette_sizes_do_not_change_the_band9_blend_mode_inside_a_track() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    let xml = document(
        r##"<group style="rotate:90deg;width:180px;height:18px">
        <path value="{second}" max="2" slices="4" d="M2 9H178"
             style="width:180px;height:18px;stroke-width:8px;stroke:linear-gradient(100deg,#207a63,#e46500,#fe1967);opacity:0.7"/>
    </group>"##,
    );
    let doc = build(&lab, &xml, "xmb9");
    assert!(
        records(&doc, 0, "atlas")
            .iter()
            .all(|a| a["image"]["format"] == 6)
    );
    let flat = xml.replace("linear-gradient(100deg,#207a63,#e46500,#fe1967)", "#ee9944");
    let doc = build(&lab, &flat, "xmb9");
    assert!(
        records(&doc, 0, "atlas")
            .iter()
            .all(|a| a["image"]["format"] == 16)
    );
}

#[test]
fn fixed_hand_uses_the_same_bitmap_center_and_pivot_as_a_live_dial() {
    let lab = Lab::new();
    let xml = document(
        r##"
      <bitmap id="needle" style="width:8px;height:20px">
        <svg viewBox="0 0 8 20"><path fill="#00ffcc" d="M4 0 8 20H1Z"/></svg>
      </bitmap>
      <bitmap id="pose" style="width:80px;height:60px">
        <hand src="#needle" angle="-42.5deg" style="ANCHOR"/>
      </bitmap>
      <image src="#pose"/>
      <gauge value="{second}" max="2" render="frames" src="#needle"
             style="width:80px;height:60px;start-angle:-90deg;sweep-angle:95deg;ANCHOR"/>
      <hand value="{minute}" src="#needle" style="width:80px;height:60px;ANCHOR"/>
    "##,
    )
    .replace("ANCHOR", "center:30px 27px;transform-origin:50% 85%");
    let doc = build(&lab, &xml, "xmws3");
    let hand = records(&doc, 0, "pointer");
    assert_eq!(hand.len(), 1);
    assert_eq!(hand[0]["source"], "1011");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let static_image = records(&doc, 0, "image")
        .into_iter()
        .find(|r| r["image"]["width"] == 80)
        .unwrap();
    let pose = pixels(&lab, static_image, 0);
    let frames = records(&doc, 0, "atlas")[0];
    assert!(pixels(&lab, frames, 1) == pose);
    assert!(pixels(&lab, frames, 0) != pose);
    for (bad, reason) in [("42", "deg"), ("361deg", "360"), ("nan", "deg")] {
        error(&lab, &xml.replace("-42.5deg", bad), "xmws3", reason);
    }
    for addition in [r#"value="{minute}""#, r#"refresh-ms="100""#] {
        error(
            &lab,
            &xml.replace(
                "angle=\"-42.5deg\"",
                &format!("angle=\"-42.5deg\" {addition}"),
            ),
            "xmws3",
            addition.split_once('=').unwrap().0,
        );
    }
}

#[test]
fn fixed_progress_matches_every_sample_without_subscribing_the_cover() {
    for control in [
        r##"<line marker="images/tip.png" style="SIZE;from:4px 10px;to:37px 23px;marker-offset:-1px 2px;stroke-width:5px;background-color:#253040;stroke:linear-gradient(90deg,#31fc98,#b982ff)"/>"##,
        r##"<arc marker="images/tip.png" style="SIZE;radius:12px;marker-radius:14px;stroke-linecap:butt;start-angle:80deg;sweep-angle:-228deg;background-color:#254423;color:#cff972"/>"##,
        r##"<gauge src="images/tip.png" style="SIZE;start-angle:27deg;sweep-angle:-199deg;transform-origin:2px 12px"/>"##,
    ] {
        let lab = Lab::new();
        lab.frame("tip.png", 4, 6, [178, 226, 255, 242]);
        let body = |settings: &str| {
            control
                .replace("SIZE", "width:42px;height:36px")
                .replace("/>", &format!(" {settings}/>"))
        };
        let mut items = body(r#"value="{second}" max="8" render="frames""#);
        for i in 0..=8 {
            let at = body(&format!(r#"progress="{}%""#, f64::from(i) * 12.5));
            items.push_str(&format!(r##"<bitmap id="pose{i}" style="width:42px;height:36px">{at}</bitmap><image src="#pose{i}"/>"##));
        }
        let doc = build(&lab, &document(&items), "xmws3");
        assert_eq!(records(&doc, 0, "selection").len(), 1);
        assert!(records(&doc, 0, "pointer").is_empty());
        assert!(records(&doc, 0, "progress").is_empty());
        lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
        let frames = records(&doc, 0, "atlas")[0];
        let poses = records(&doc, 0, "image")
            .into_iter()
            .filter(|r| r["image"]["width"] == 42)
            .collect::<Vec<_>>();
        assert_eq!(poses.len(), 9);
        for (i, pose) in poses.into_iter().enumerate() {
            assert!(
                pixels(&lab, pose, 0) == pixels(&lab, frames, i),
                "{control}, frame {i}"
            );
        }
        for bad in ["-1%", "0.2", "101%", "NaN%"] {
            error(
                &lab,
                &document(&body(&format!(r#"progress="{bad}""#))),
                "xmws3",
                "progress",
            );
        }
        for extra in [
            r#"value="{minute}""#,
            r#"max="7""#,
            r#"render="frames""#,
            r#"slices="3""#,
            r#"refresh-ms="200""#,
        ] {
            error(
                &lab,
                &document(&body(&format!(r#"progress="40%" {extra}"#))),
                "xmws3",
                extra.split_once('=').unwrap().0,
            );
        }
    }
}

#[test]
fn a_moving_dial_keeps_one_fixed_hit_and_a_distinct_absent_state() {
    for tag in ["line", "arc", "gauge", "hand"] {
        let lab = Lab::new();
        lab.frame("tip.png", 4, 8, [221, 255, 173, 255]);
        let param = match tag {
            "hand" => r#"src="images/tip.png" value="{minute}""#,
            "gauge" => r#"src="images/tip.png" value="{second}" max="8""#,
            _ => r#"marker="images/tip.png" value="{second}" max="8""#,
        };
        let check = |extra: &str| {
            let xml = document(&format!(
                r#"<{tag} {param} {extra} action="steps" style="left:30px;top:11px;width:60px;height:40px"/>"#
            ));
            let doc = build(&lab, &xml, "xmws3");
            let hits = records(&doc, 0, "group");
            assert_eq!(hits.len(), 1);
            let hit = hits[0];
            assert_eq!(hit["flags"], 0x1133);
            assert_eq!(hit["width"], 60);
            assert_eq!(hit["height"], 40);
            let layer = records(&doc, 0, "element")
                .into_iter()
                .find(|v| v["target"] == hit["id"])
                .unwrap();
            assert_eq!(layer["x"], 30);
            assert_eq!(layer["y"], 11);
            doc
        };
        let doc = check("");
        let expected = if matches!(tag, "gauge" | "hand") {
            "pointer"
        } else {
            "progress"
        };
        assert_eq!(records(&doc, 0, expected).len(), 1);
        if tag == "hand" {
            continue;
        }
        for (args, count) in [
            (r#"hide-missing="true""#, 1),
            (r#"slices="2x2" hide-missing="true""#, 4),
        ] {
            let doc = check(args);
            let selections = records(&doc, 0, "selection");
            assert_eq!(selections.len(), count);
            let dir = format!("render-{count}");
            lab.cmd(&["unpack", "out/moon.face", "-o", &dir]);
            for sel in selections {
                let atlas = records(&doc, 0, "atlas")
                    .into_iter()
                    .find(|a| a["id"] == sel["atlas"])
                    .unwrap();
                let missing = sel["missing_frame"].as_u64().unwrap() as usize;
                assert_eq!(sel["values"][missing], i32::MAX);
                let path = atlas["image"]["frames"][missing]["path"].as_str().unwrap();
                assert!(
                    decoded(&lab.path(&dir).join(path))
                        .2
                        .chunks_exact(4)
                        .all(|p| p[3] == 0)
                );
            }
        }
        error(
            &lab,
            &document(&format!(
                r#"<{tag} {param} render="native" hide-missing="true" style="width:44px;height:48px"/>"#
            )),
            "xmws3",
            "hide-missing",
        );
    }
}

#[test]
fn square_caps_cover_the_svg_rail_and_extend_each_dash_without_moving_the_tip() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <vector style="width:24px;height:10px">
          <svg viewBox="0,0,24,10">
            <path id="rail" d="M4 5H20" stroke="#fff" stroke-width="4" stroke-linecap="square"/>
          </svg>
          <path href="#rail" value="{second}" max="2"
                style="stroke:#fff;stroke-width:4px;stroke-linecap:square"/>
        </vector>
        <path d="M4 5H20" style="width:24px;height:10px;stroke:#fff;
              stroke-width:4px;stroke-linecap:square;stroke-dasharray:4 8"/>
        <ticks count="1" style="width:20px;height:20px;tick-length:4px;
               stroke:#fff;stroke-width:4px;stroke-linecap:square"/>
        "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    let images = records(&doc, 0, "image");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let live = |v| overlay(&lab, &doc, &items[1..2], (0, 0), (24, 10), Some(v));
    assert_eq!(live(2), pixels(&lab, images[0], 0).2);
    let area = |p: Vec<u8>| p.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
    assert_eq!(area(live(0)), 0);
    assert_eq!(area(live(1)), 12 * 4);
    assert_eq!(area(live(2)), 20 * 4);
    assert_eq!(area(pixels(&lab, images[1], 0).2), 2 * 8 * 4);
    assert_eq!(area(pixels(&lab, images[2], 0).2), 8 * 4);
    for tag in ["line", "arc"] {
        let xml = document(&format!(
            r#"<{tag} value="{{battery}}" style="width:40px;height:40px;stroke-linecap:square"/>"#
        ));
        error(&lab, &xml, "xmws3", "round 或 butt");
    }
}

#[test]
fn dashes_do_not_shortcut_a_gap_or_move_an_already_painted_prefix() {
    let lab = Lab::new();
    lab.frame("tip.png", 2, 2, [255; 4]);
    let mut controls = String::new();
    for direction in ["forward", "reverse"] {
        controls.push_str(&format!(
            r##"
        <path value="{{second}}" max="8" marker="images/tip.png" direction="{direction}"
              d="M4 6H52" style="width:56px;height:12px;stroke:#f00;background-color:#00f;
              stroke-width:4px;stroke-linecap:butt;stroke-dasharray:4px, clamp(6px, 8px, 10px)"/>
        "##
        ));
    }
    let doc = build(&lab, &document(&controls), "xmws3");
    let lists = records(&doc, 0, "atlas");
    assert_eq!(lists.len(), 2);
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    for (reverse, atlas) in lists.iter().enumerate() {
        for n in 0..=8 {
            let rgba = frame_rgba(&lab, atlas, n);
            let pixel = |x: usize, y: usize| &rgba[4 * (y * 56 + x)..4 * (y * 56 + x + 1)];
            let tip = if reverse == 0 { 4 + 6 * n } else { 52 - 6 * n };
            assert_eq!(pixel(tip, 5), [255; 4]);
            for i in 0..48 {
                let x = if reverse == 0 { 4 + i } else { 51 - i };
                let color = if i % 12 >= 4 {
                    [0; 4]
                } else if i < 6 * n {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                };
                assert_eq!(pixel(x, 4), color, "reverse={reverse}, pose {n}, x={x}");
            }
        }
    }
}

#[test]
fn dash_lengths_wrap_and_restart_on_each_contour() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <path d="M4 4H36 M4 12H36" style="width:40px;height:40px;stroke:#fc3;
              stroke-dasharray:10%;stroke-dashoffset:-1px;stroke-linecap:butt"/>
        <path progress="100%" d="M4 4H36 M4 12H36" style="width:40px;height:40px;stroke:#fc3;
              stroke-dasharray:4 4px;stroke-dashoffset:7;stroke-linecap:butt"/>
        <path d="M4 4H36" style="width:40px;height:40px;stroke:#fc3;stroke-dasharray:0 8"/>
        <path d="M4 4H36" style="width:40px;height:40px;stroke:#fc3;stroke-dasharray:0 0"/>
        <path d="M4 4H36" style="width:40px;height:40px;stroke:#fc3;stroke-dasharray:none"/>
        <path d="M4 4H36" style="width:40px;height:40px;stroke:#fc3;stroke-dasharray:0 8;stroke-linecap:butt"/>
    "##,
    );
    let doc = build(&lab, &xml, "xmws3");
    let items = records(&doc, 0, "element");
    let pictures = records(&doc, 0, "image");
    assert_eq!(items[0]["target"], items[1]["target"]);
    assert_eq!(items[3]["target"], items[4]["target"]);
    lab.cmd(&["unpack", "out/moon.face", "-o", "traces"]);
    let buffer = |i: usize| {
        let image = pictures
            .iter()
            .find(|v| v["id"] == items[i]["target"])
            .unwrap();
        frame_rgba(&lab, image, 0)
    };
    let lines = buffer(0);
    let dots = buffer(2);
    assert!(buffer(5).chunks_exact(4).all(|pixel| pixel[3] == 0));
    for y in [4, 12] {
        for x in 4..36 {
            let on = (x - 4) % 8;
            assert_eq!(
                lines[(y * 40 + x) * 4 + 3],
                if (1..=4).contains(&on) { 255 } else { 0 },
                "x={x},y={y}"
            );
        }
    }
    for x in [4, 12, 20, 28] {
        assert_eq!(dots[(4 * 40 + x) * 4 + 3], 255, "dot at {x}");
        assert_eq!(dots[(4 * 40 + x + 4) * 4 + 3], 0);
    }
}

#[test]
fn dash_patterns_reject_bad_units_separators_and_unbounded_expansion() {
    let lab = Lab::new();
    let xml = document(
        r##"<path d="M3 3H43" style="width:48px;height:16px;stroke:#fff;stroke-dasharray:2px 5px"/>"##,
    );
    for (value, reason) in [
        ("-2px 1px", "非负"),
        ("calc(1% - 8px) 4px", "非负"),
        ("2px-5px", "空格或逗号"),
        ("2px,,4px", "长度"),
        ("3px,", "长度"),
        ("2mm 4px", "单位"),
        ("2 3;stroke-dashoffset:4 3", "一个长度"),
        ("0.001 0.001", "16384"),
    ] {
        error(&lab, &xml.replace("2px 5px", value), "xmws3", reason);
    }
    error(
        &lab,
        &document(r#"<rect style="width:3px;height:3px;stroke-dasharray:2 2"/>"#),
        "xmws3",
        "只适用于 path",
    );
}
