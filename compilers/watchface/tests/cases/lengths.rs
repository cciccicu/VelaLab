//! Compare native records against independent layouts with fixed coordinates.
use super::*;

#[test]
fn math_uses_the_local_axis_inside_each_instance_of_a_rule() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = r#"<watchface name="Types">
      <screen preview="images/p.png">
        <group class="card">
          <text class="title">{minute:D2}</text>
          <group style="left: calc(100% - 100px); top: 50%; width: 100px; height: 50%">
            <text class="title">{second:D2}</text>
          </group>
          <tap action="timer" style="width: calc(100% / (1 + 1)); left: max(50%, 40px); height:100%"/>
        </group>
      </screen>
      <style>
        .card {
          left: calc(50vw - 94px); top: calc((100vh - 156px) / 2);
          width: calc(100% - 2 * 12px); height: 30vh;
          font-size: clamp(18px, 10vmin, 48px);
        }
        .title {
          left: 50%; top: calc(25% - 4px);
          translate: calc(-50% + 1px) clamp(-30px, -50%, 0px);
          width: min(100%,182px); height: clamp(32px,6vmax,44px);
          letter-spacing: calc(1vmin - 4px);
        }
      </style>
    </watchface>"#;
    let doc = build(&lab, xml, "xmb11");
    let fixed = r#"<watchface name="Types"><screen preview="images/p.png">
        <text style="left:16px;top:201px;width:182px;height:32px;font-size:21px;letter-spacing:-2px">{minute:D2}</text>
        <text style="left:101px;top:259.5px;width:100px;height:32px;font-size:21px;letter-spacing:-2px">{second:D2}</text>
        <tap action="timer" style="left:106px;top:182px;width:94px;height:156px"/>
        </screen></watchface>"#;
    assert_eq!(doc, build(&lab, fixed, "xmb11"));
}

#[test]
fn viewport_units_apply_without_a_style_block_and_pivots_use_the_image() {
    let lab = Lab::new();
    let xml = document(
        r##"
      <group style="width:50vw; height:50vh">
        <hand value="{hour}" src="images/图.png"
              style="center:calc(100% - 4px) min(100%, 117px);transform-origin: calc(1px * 2) calc(50% + 1.5px)"/>
        <line value="{steps}" max="{step_target}" style="width:100%;height:12px;from:2px calc(100% / 2);to:calc(100% - 2px) 50%;stroke-width: max(2px,1vmin)"/>
      </group>
      <group style="left:50vw;top:50vh;width:20px;height:60px;rotate:90deg;translate:calc(-50% + 2px) max(-16px,-50%)">
        <rect action="alarm" style="width:100%;height:100%;background-color:#00cc99"/>
      </group>"##,
    );
    let fixed = document(
        r##"
      <group style="width:233px;height:233px">
        <hand value="{hour}" src="images/图.png" style="center:229px 117px;transform-origin:2px 5px"/>
        <line value="{steps}" max="{step_target}" style="width:233px;height:12px;from:2px 6px;to:231px 6px;stroke-width:5px"/>
      </group>
      <group style="left:205px;top:223px;width:20px;height:60px;rotate:90deg">
        <rect action="alarm" style="width:20px;height:60px;background-color:#00cc99"/>
      </group>"##,
    );
    assert_eq!(build(&lab, &xml, "xmws4"), build(&lab, &fixed, "xmws4"));
}

#[test]
fn invalid_math_reports_the_exact_declaration_and_keeps_dimensions() {
    let lab = Lab::new();
    for (entry, why) in [
        ("left: calc(1px + 4)", "无单位"),
        ("top:calc(1em + 3px)", "单位"),
        ("width:calc(4px * 3%)", "相乘"),
        ("height:calc(5px / 2px)", "除数"),
        ("left:calc(50% / (2 - 2))", "零"),
        ("top:clamp(1px, 5px)", "三个参数"),
        ("left:max(3px,)", "数值"),
        ("left:calc(50%+3px)", "空格"),
        ("left:1px + 50%", "calc"),
        ("left:calc(50% - 12px)px", "多余"),
        ("height:calc(1px - 1vh)", "正数"),
        ("translate:calc(50% - 4px)1px", "两个长度"),
        ("font-size:clamp(12px,100%,22px)", "没有参照"),
    ] {
        let xml = document(&format!(r#"<text style="{entry}">X</text>"#));
        error(&lab, &xml, "xmws3", why);
    }
    let flow = document(
        r#"<panel style="flex-direction:row;gap:calc(5vmin + 600px)">
        <text>A</text><text>B</text></panel>"#,
    );
    error(&lab, &flow, "xmws3", "-511..511");
    let deep = format!("{}1px{}", "calc(".repeat(35), ")".repeat(35));
    error(
        &lab,
        &document(&format!(r#"<text style="top:{deep}">X</text>"#)),
        "xmws3",
        "32 层",
    );
}

#[test]
fn row_alignment_uses_final_boxes_and_moves_all_layers_together() {
    let lab = Lab::new();
    let content = r#"
        <group style="width:50px;height:24px;rotate:90deg">
            <image src="images/图.png"/>
            <tap action="timer" style="width:100%;height:100%"/>
        </group>
        <image media="(shape:pill)" src="missing.png"/>
        <group style="left:2px;width:34px;height:40px">
            <image src="images/图.png"/>
            <image src="images/alt.png" style="top:50%"/>
        </group>
        <panel action="calendar" style="width:50px;height:30px">
            <text style="left:1px;top:2px;width:44px;height:24px">{second}</text>
        </panel>"#;
    let xml = document(&format!(
        r#"<row style="left:10.4px;top:5px;width:200.8px;height:76.5px;gap:-3px;
                       justify-content:center;align-items:end">{content}</row>"#
    ));
    // Turned 24 + 34 + 50 minus two gaps of three. 98.8px remain.
    let fixed = document(
        &content
            .replace(
                "width:50px;height:24px",
                "left:59.8px;top:31.5px;width:50px;height:24px",
            )
            .replace("left:2px", "left:82.8px;top:41.5px")
            .replace(
                "width:50px;height:30px",
                "left:111.8px;top:51.5px;width:50px;height:30px",
            ),
    );
    assert_eq!(build(&lab, &xml, "xmws3"), build(&lab, &fixed, "xmws3"));
    error(
        &lab,
        &xml.replace("align-items", "align-content"),
        "xmws3",
        "排列属性",
    );
}

#[test]
fn row_moves_every_editable_preset_and_checks_the_final_ten_bit_coordinates() {
    let lab = Lab::new();
    lab.set_preview(336, 480);
    let xml = document(
        r#"
        <row style="left:12px;top:40px;width:100px;height:120px;justify-content:end;align-items:center">
            <options style="width:24px;height:30px">
                <position style="top:12px"/><position style="top:70px"/>
                <panel action="timer"><image src="images/图.png"/></panel>
            </options>
        </row>"#,
    );
    let doc = build(&lab, &xml, "xmb10p");
    assert_eq!(
        records(&doc, 0, "options")[0]["positions"],
        json!([[88, 97], [88, 155]])
    );
    let slot = records(&doc, 0, "element")[0];
    assert_eq!((&slot["x"], &slot["y"]), (&json!(88), &json!(97)));
    error(
        &lab,
        &xml.replace("top:70px", "top:946px"),
        "xmb10p",
        "1023",
    );
}

#[test]
fn centered_bitmap_rows_use_the_actual_selected_frames_even_on_odd_canvases() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Badge">
        <bitmap id="badge" style="width:17px;height:9px">
            <row style="justify-content:center;align-items:center;gap:2px">
                <rect style="width:4px;height:3px;background-color:#00ff00"/>
                <rect media="(shape:round)" style="width:5px;height:2px;background-color:#ff0000"/>
            </row>
        </bitmap>
        <screen preview="images/p.png"><image src="#badge"/></screen>
    </watchface>"##;
    for (target, w, h, left) in [("xmws3", 466, 466, 3), ("xmb11", 212, 520, 7)] {
        lab.set_preview(w, h);
        let doc = build(&lab, xml, target);
        let path = &records(&doc, 0, "image")[0]["image"]["frames"][0]["path"];
        lab.cmd(&["unpack", "out/moon.face", "-o", target]);
        let (_, _, rgba) = decoded(&lab.path(target).join(path.as_str().unwrap()));
        for (i, pixel) in rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % 17, i / 17);
            let expected = if (left..left + 4).contains(&x) && (3..6).contains(&y) {
                [0, 255, 0, 255]
            } else if target == "xmws3" && (9..14).contains(&x) && (4..6).contains(&y) {
                [255, 0, 0, 255]
            } else {
                [0; 4]
            };
            assert_eq!(pixel, expected, "{target} {x} {y}");
        }
    }
}

#[test]
fn columns_and_rows_align_rotated_groups_svg_and_taps_as_units() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <column style="left:10px;top:16px;width:160px;height:210px;gap:6px;
                       justify-content:center;align-items:end">
            <row style="width:120px;height:40px;justify-content:center;align-items:center;gap:4px">
                <rect style="width:12px;height:18px;background-color:#dd2255"/>
                <group style="width:20px;height:14px;rotate:90deg">
                    <image src="images/图.png"/>
                    <tap action="timer" style="width:100%;height:100%"/>
                </group>
            </row>
            <image media="(shape:pill)" src="missing.png"/>
            <vector style="width:100%;height:60px">
                <svg viewBox="0 0 160 60">
                    <path id="rail" d="M10,30 H150" stroke="grey"/>
                </svg>
                <path href="#rail" value="{second}" min="0" max="59" action="calendar"
                      style="stroke-width:3px;stroke:#ff0000"/>
            </vector>
        </column>"##,
    );
    // 40 + 6 + 60 tall. First row starts at (50,68) and its contents span 30px.
    let fixed = document(
        r##"
        <rect style="left:95px;top:79px;width:12px;height:18px;background-color:#dd2255"/>
        <group style="left:111px;top:78px;width:20px;height:14px;rotate:90deg">
            <image src="images/图.png"/>
            <tap action="timer" style="width:100%;height:100%"/>
        </group>
        <vector style="left:10px;top:114px;width:160px;height:60px">
            <svg viewBox="0 0 160 60">
                <path id="rail" d="M10,30 H150" stroke="grey"/>
            </svg>
            <path href="#rail" value="{second}" min="0" max="59" action="calendar"
                  style="stroke-width:3px;stroke:#ff0000"/>
        </vector>"##,
    );
    assert_eq!(build(&lab, &xml, "xmws3"), build(&lab, &fixed, "xmws3"));
    error(
        &lab,
        &xml.replace("gap:6px", "gap:-41px"),
        "xmws3",
        "顺序倒置",
    );
    error(
        &lab,
        &xml.replace("gap:6px", "flex-direction:row"),
        "xmws3",
        "排列属性",
    );
}

#[test]
fn column_reflows_a_bitmap_when_media_omits_a_middle_row() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Status">
        <bitmap id="bar" style="width:11px;height:21px">
            <column>
                <rect style="width:9px;height:5px;background-color:#ffffff"/>
                <rect media="(shape:round)" style="width:1px;height:6px;background-color:#ffff00"/>
                <rect style="width:5px;height:3px;background-color:#00ff00"/>
            </column>
        </bitmap>
        <screen preview="images/p.png"><image src="#bar"/></screen>
        <style>column { justify-content:end;align-items:center;gap:2px }</style>
    </watchface>"##;
    for (target, w, h, first) in [("xmws3", 466, 466, 3), ("xmb11", 212, 520, 11)] {
        lab.set_preview(w, h);
        let doc = build(&lab, xml, target);
        let path = &records(&doc, 0, "image")[0]["image"]["frames"][0]["path"];
        lab.cmd(&["unpack", "out/moon.face", "-o", target]);
        let (_, _, rgba) = decoded(&lab.path(target).join(path.as_str().unwrap()));
        for (i, pixel) in rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % 11, i / 11);
            let expected = if (1..10).contains(&x) && (first..first + 5).contains(&y) {
                [255; 4]
            } else if target == "xmws3" && x == 5 && (10..16).contains(&y) {
                [255, 255, 0, 255]
            } else if (3..8).contains(&x) && (18..21).contains(&y) {
                [0, 255, 0, 255]
            } else {
                [0; 4]
            };
            assert_eq!(pixel, expected, "{target} {x} {y}");
        }
    }
}
