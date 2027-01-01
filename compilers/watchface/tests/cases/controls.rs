use super::*;

const GAUGE: &str = r#"<Widget Shape="43" Name="needle" X="8" Y="-3" Width="9" Height="9"
  Origo_x="4" Origo_y="4" Pointer_Bitmap="hand.png" Pointer_Rotate_xc="0" Pointer_Rotate_yc="2"
  StartAngle="0" EndAngle="360" Range_Min="-2" Range_Max="2" Range_Val_Src="0841"
  Render_Height_Quality_En="1"/>"#;

#[test]
fn row_uses_gauge_bounds_for_both_native_and_sampled_rotation() {
    let lab = Lab::new();
    lab.frame("hand.png", 1, 3, FG);
    for quality in [0, 1] {
        let gauge = GAUGE
            .replace(r#"X="8""#, r#"X="0""#)
            .replace(r#"En="1""#, &format!(r#"En="{quality}""#));
        let row = format!(
            r#"<Widget Shape="39" X="17" Y="20" Spacing="2">{gauge}<Widget Shape="30" Bitmap="图.png"/></Widget>"#
        );
        lab.project(362, "横排", &row);
        lab.build();
        let info = lab.details();
        let r = &info["pages"][0]["records"];
        assert_eq!(r[1]["x"], 28);
        assert_eq!(r[1]["y"], 20);
        if quality == 0 {
            assert_eq!(r[0]["x"], 21);
            assert_eq!(r[0]["y"], 19);
            assert_eq!(
                r.as_array().unwrap().last().unwrap()["pivot"],
                json!([0, 2])
            );
        } else {
            assert_eq!(r[0]["x"], 17);
            assert_eq!(r[0]["y"], 17);
            assert_eq!(
                r.as_array().unwrap().last().unwrap()["values"],
                json!([-2, -1, 0, 1, 2])
            );
        }
    }
}

#[test]
fn gauge_samples_every_integer_about_its_pivot_without_writing_files() {
    let lab = Lab::new();
    lab.frame("hand.png", 1, 3, FG);
    lab.project(362, "指针", GAUGE);
    let b = lab.build();
    let n = pos(&b, 7, 0);
    assert_eq!(&b[n..n + 2], &[8, 65]);
    let m = lab.details();
    let r = &m["pages"][0]["records"];
    assert_eq!(r[0]["x"], 8);
    assert_eq!(r[0]["y"], -3);
    assert_eq!(r[2]["values"], json!([-2, -1, 0, 1, 2]));
    lab.cmd(&["unpack", "out/moon.face", "-o", "paint"]);
    for (ix, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .enumerate()
    {
        let (width, height, rgba) =
            decoded(&lab.path(&format!("paint/normal/atlases/0000/{ix:03}.png")));
        assert_eq!((width, height), (9, 9));
        let mut expected = vec![0; 9 * 9 * 4];
        for v in 0..=2 {
            let pos = ((4 + v * dy) * 9 + 4 + v * dx) as usize * 4;
            expected[pos..pos + 4].copy_from_slice(&FG);
        }
        assert_eq!(rgba, expected);
    }
    lab.project(
        362,
        "指针",
        &GAUGE
            .replace("360", "-360")
            .replace(r#"En="1""#, r#"En="0""#),
    );
    assert_ne!(lab.build(), b);
    assert_eq!(fs::read_dir(lab.path("src/images")).unwrap().count(), 4);
    lab.project(
        362,
        "分档",
        &GAUGE.replace("Name=", r#"Range_Step="3" Name="#),
    );
    lab.build();
    assert_eq!(
        lab.details()["pages"][0]["records"][2]["values"],
        json!([-2, 1, 2])
    );
    for (from, to, why) in [
        ("360", "361", "角度差"),
        ("360", "0", "角度差"),
        (r#"Max="2""#, r#"Max="253""#, "255"),
        (r#"En="1""#, r#"En="4""#, "Quality"),
        ("Name=", r#"Range_Max_Src="1021" Name="#, "固定上限"),
        ("hand.png", "absent.png", "absent.png"),
    ] {
        lab.project(362, "指针", &GAUGE.replace(from, to));
        lab.rejected(ID, why);
    }
}

#[test]
fn native_needles_share_fixed_and_live_scales_with_progress() {
    let lab = Lab::new();
    lab.frame("hand.png", 1, 3, FG);
    let widget = GAUGE.replace(r#"Render_Height_Quality_En="1""#, r#"v:render="native""#);
    let range = r#"Range_Min="-2" Range_Max="2""#;
    let body = [
        widget.replace(
            range,
            r#"Range_Min="-2026" Range_Max="6078" v:outside="hide""#,
        ),
        widget.replace(range, r#"Range_Min_Src="@month" Range_Max_Src="@battery""#),
        widget.replace(range, r#"Range_Min="2025.875" Range_Max="2026.125""#),
    ]
    .join("");
    lab.write(PROJECT, extended_xml(362, "", &body));
    let b = lab.build();
    let first = pos(&b, 7, 0);
    assert_eq!(b[first + 4], 4);
    assert_eq!(u32_field(&b, first + 12) as i32, -2026 << 8);
    assert_eq!(u32_field(&b, first + 16), 8104 << 8);
    let live = pos(&b, 7, 1);
    assert_eq!(b[live + 28], 12);
    assert_eq!(&b[live + 12..live + 20], &[0x10, 0x12, 0, 0, 8, 0x41, 0, 0]);
    let details = lab.details();
    let hands: Vec<_> = details["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "pointer")
        .collect();
    assert_eq!(hands[0]["hide_outside"], true);
    assert_eq!(hands[0]["range"], json!([-2026, 6078]));
    assert_eq!(hands[1]["range"], json!(["1012", "0841"]));
    assert_eq!(hands[2]["range"], json!([2025.875, 2026.125]));
    for (bad, why) in [
        (r#"Range_Max="1.5" v:outside="hide""#, "整数端点"),
        (r#"Range_Max="100" Range_Min_Src="@month""#, "Range_Max_Src"),
        (r#"Range_Max="NaN""#, "有限数值"),
        (r#"Range_Max="8388608""#, "24 位"),
        (r#"Range_Max="2" Range_Step="2""#, "步长 1"),
    ] {
        lab.write(PROJECT, extended_xml(362, "", &widget.replace(range, bad)));
        lab.rejected(ID, why);
    }
}

#[test]
fn weather_week_and_boolean_visibility_match_explicit_atlases() {
    let lab = Lab::new();
    let week = ["图.png"; 7].join("|");
    let body = format!(
        r#"<Widget Shape="1001" BitmapList="{week}"/>
        <Widget Shape="1000" BitmapList="0:图.png|301:alt.png"/>
        <Widget Shape="30" Bitmap="图.png" Visible_Src="1041"/>
        <Widget Shape="30" Bitmap="图.png" Visible_Src="1841"/>
        <Widget Shape="30" Bitmap="图.png" Visible_Src="2041"/>
        <Widget Shape="30" Bitmap="图.png" Visible_Src="3041"/>"#
    );
    lab.project(362, "图标", &body);
    let a = lab.build();
    let m = lab.details();
    let sources = m["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["source"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(sources, ["2012", "3031", "1041", "1841", "2041", "3041"]);
    assert_eq!(m["pages"][0]["counts"][3], 3);
    lab.frame("empty.png", 5, 7, [0; 4]);
    let plain = body
        .replace(
            r#"Shape="1001""#,
            r#"Shape="31" Value_Src="0" Index_Src="2012""#,
        )
        .replace(
            r#"Shape="1000""#,
            r#"Shape="31" Index_Src="0" Value_Src="3031""#,
        )
        .replace(
            r#"Shape="30" Bitmap="图.png" Visible_Src"#,
            r#"Shape="31" BitmapList="0:empty.png|1:图.png" Index_Src"#,
        );
    lab.project(362, "图标", &plain);
    assert_eq!(lab.build(), a);
    for (n,reason) in [
        (plain.replace(r#"Value_Src="0""#,r#"Value_Src="3031""#),"冲突"),
        (body.replace(&week,"图.png|图.png"),"7 帧"),
        (body.replace("1841","0841"),"Visible_Src"),
        (body.replace(r#"Shape="1000""#,r#"Shape="1000" Index_Src="2012""#),"冲突"),
        (body.replace(r#"Shape="1001""#,r#"Shape="1001" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="FaceWidgetWeatherIcon""#),"xsi:type"),
    ] {
        lab.project(362,"图标",&n);
        lab.rejected(ID,reason);
    }
}

// Minimal test outlines from rectangles of increasing width. This keeps the
// rasterization test independent of system fonts and redistributed artwork.
fn synthetic_font() -> Vec<u8> {
    test_glyphs(true)
}

pub(super) fn test_glyphs(minus: bool) -> Vec<u8> {
    let words = |v: &[i16]| {
        v.iter()
            .copied()
            .flat_map(i16::to_be_bytes)
            .collect::<Vec<_>>()
    };
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x00010000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5f0f3cf5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut hhea = vec![0; 36];
    hhea[..8].copy_from_slice(&words(&[1, 0, 800, -200]));
    hhea[35] = 12;
    let mut maxp = vec![0; 32];
    maxp[..10].copy_from_slice(&words(&[1, 0, 12, 4, 1]));
    let mut glyf = vec![];
    let mut loca = Vec::with_capacity(13);
    for i in 0..12 {
        let (w, h) = (100 + i * 42, if i == 1 { 100 } else { 700 });
        loca.push((glyf.len() / 2) as i16);
        glyf.extend(words(&[
            1, 0, 0, w, h, 3, 0, 0x101, 0x101, 0, 0, w, 0, 0, h, 0, -h,
        ]));
    }
    loca.push((glyf.len() / 2) as i16);
    // Segments for U+002D..002E, U+0030..0039 and the sentinel.
    let start = if minus { 45 } else { 46 };
    let cmap = words(&[
        0, 1, 3, 1, 0, 12, 4, 40, 0, 6, 4, 1, 2, 46, 57, -1, 0, start, 48, -1, -44, -46, 1, 0, 0, 0,
    ]);
    let tables = [
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", words(&[700, 0]).repeat(12)),
        (b"loca", words(&loca)),
        (b"maxp", maxp),
    ];
    let mut ttf = words(&[1, 0, 7, 64, 2, 48]);
    let mut data = vec![];
    for (name, table) in tables {
        ttf.extend(name);
        ttf.extend([0; 4]);
        ttf.extend(((12 + 7 * 16 + data.len()) as u32).to_be_bytes());
        ttf.extend((table.len() as u32).to_be_bytes());
        data.extend(table);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    ttf.extend(data);
    ttf
}

#[test]
fn generated_digits_share_a_single_sheet_and_keep_source_tree_clean() {
    let lab = Lab::new();
    let font = synthetic_font();
    lab.write("src/Type/Mini.ttf", &font);
    let n = r##"<Widget Shape="32" Value_Src="0811" v:font="type/mini.TTF" v:color="#1177BBA0" v:size="50" Digits="2"/>"##;
    lab.write(
        PROJECT,
        extended_xml(362, "", &format!("{n}{}", n.replace("0811", "1011"))),
    );
    let b = lab.build();
    assert_eq!(u32_field(&b, 0xb0 + 3 * 8), 1);
    assert_eq!(b[pos(&b, 3, 0) + 1], 11);
    assert_eq!(lab.read("src/Type/Mini.ttf"), font);
    assert_eq!(fs::read_dir(lab.path("src/images")).unwrap().count(), 3);
    lab.cmd(&["unpack", "out/moon.face", "-o", "fonts"]);
    lab.cmd(&[
        "glyphs",
        "src/Type/Mini.ttf",
        "--size",
        "50",
        "--color",
        "1177BBA0",
        "-o",
        "glyphs",
    ]);
    let mut areas = vec![];
    for i in 0..11 {
        let got = decoded(&lab.path(&format!("fonts/normal/atlases/0000/{i:03}.png")));
        assert_eq!(got, decoded(&lab.path(&format!("glyphs/{i:03}.png"))));
        let n = got
            .2
            .chunks_exact(4)
            .filter(|p| *p == [17, 119, 187, 160])
            .count();
        assert!(n > 0);
        areas.push(n);
    }
    assert!(areas[..10].windows(2).all(|v| v[0] < v[1]));
    assert!(areas[10] < areas[0]);
    for (from, to, reason) in [
        ("type/mini.TTF", "not_here.ttf", "not_here.ttf"),
        ("v:font=", r#"BitmapList="图.png" v:font="#, "只能指定一项"),
        ("1177BBA0", "abc", "RRGGBB"),
        ("50", "0", "字号"),
        (r#"v:size="50""#, "", "v:size"),
        ("type/mini.TTF", "images/图.png", "字体无效"),
        ("type/mini.TTF", "../mini.ttf", "路径"),
    ] {
        lab.write(PROJECT, extended_xml(362, "", &n.replace(from, to)));
        lab.rejected(ID, reason);
        assert_eq!(lab.read("out/moon.face"), b);
    }
}

#[test]
fn text_plus_places_outline_labels_on_a_single_baseline() {
    let lab = Lab::new();
    lab.write("src/line.ttf", synthetic_font());
    let labels = r##"
      <Widget Name="count" Shape="33" Format="10-9" Alignment="2" Color="#34569B" Width="96" Height="30"
              v:font="line.ttf" v:size="22" FontIndex="0"/>
      <Widget Name="mapped" Shape="33" Format="1-{0}" Data_Src_List="0841" Alignment="1" MaxLength="4"
              v:font="line.ttf" v:size="22" v:values="0:0|50:5|100:99" v:color="F7AB34C0"/>
    "##;
    lab.write(PROJECT, extended_xml(362, "", labels));
    let a = lab.build();
    assert_eq!(&a[pos(&a, 2, 0) + 4..pos(&a, 2, 0) + 8], &[96, 0, 30, 0]);
    let off = pos(&a, 7, 0);
    assert_eq!(&a[off..off + 4], &[8, 65, 0, 32]);
    assert_eq!(
        (
            u32_field(&a, off + 16),
            u32_field(&a, off + 20),
            u32_field(&a, off + 24)
        ),
        (0, 50, 100)
    );
    lab.cmd(&["unpack", "out/moon.face", "-o", "text"]);
    let (_, _, text) = decoded(&lab.path("text/normal/images/0000.png"));
    assert!(text.chunks_exact(4).any(|p| p == [0x34, 0x56, 0x9b, 255]));
    assert!(
        text.chunks_exact(4)
            .enumerate()
            .all(|(i, p)| i % 96 > 30 || p[3] == 0)
    );
    let frame = |i| decoded(&lab.path(&format!("text/normal/atlases/0000/{i:03}.png")));
    let (w, h, small) = frame(0);
    let (w2, h2, large) = frame(2);
    assert_eq!((w, h), (w2, h2));
    let ink = |data: &[u8]| {
        data.chunks_exact(4)
            .filter(|p| *p == [247, 171, 52, 192])
            .count()
    };
    assert!(ink(&small) > 0 && ink(&small) < ink(&large));
    assert_ne!(frame(1).2, small);
    lab.write(PROJECT, extended_xml(362, "", &labels.replace("96", "2")));
    let narrow = lab.build();
    let width = u32_field(&narrow, pos(&narrow, 2, 0) + 4) as u16;
    let x = u32_field(&narrow, pos(&narrow, 0, 0) + 4) as i16;
    assert!(width > 2);
    assert_eq!(i32::from(x) + i32::from(width), 2);
    for (s, v, err) in [
        ("100:99", "50:9", "重复"),
        ("1-{0}", "2-", "占位符"),
        ("10-9", "10X9", "缺少字符"),
        (r#"FontIndex="0""#, r#"FontIndex="7""#, "FontIndex"),
        (r#"MaxLength="4""#, r#"MaxLength="3""#, "MaxLength"),
        ("0841", "0841|2012", "Data_Src_List"),
    ] {
        lab.write(PROJECT, extended_xml(362, "", &labels.replace(s, v)));
        lab.rejected(ID, err);
    }
}

#[test]
fn concatenated_cells_and_cached_lists_match_explicit_operations() {
    let lab = Lab::new();
    let row = r#"
    <Widget Shape="39" X="20" Y="9" Width="60" Spacing="2" Alignment="1" AutoWidth_En="0">
      <Widget Shape="30" Bitmap="图.png" Y="-2"/>
      <Widget Shape="41" BitmapList="图.png|alt.png" Index_Src="2012"/>
      <Widget Shape="32" Value_Src="1011" BitmapList="图.png|alt.png" Digits="2" Spacing="1"/>
      <Widget Name="anim_a[4@60]" Shape="41" BitmapList="图.png|alt.png"/>
    </Widget>"#;
    // Content is 5 + 5 + 11 + 5 + 3*2 = 32 pixels.
    let plain = r#"
      <Widget Shape="30" Bitmap="图.png" X="34" Y="7"/>
      <Widget Shape="31" BitmapList="图.png|alt.png" Index_Src="2012" X="41" Y="9"/>
      <Widget Shape="32" Value_Src="1011" BitmapList="图.png|alt.png" Digits="2" Spacing="1" X="48" Y="9"/>
      <Widget Name="anim_a[4@60]" Shape="31" BitmapList="图.png|alt.png" X="61" Y="9"/>"#;
    lab.project(362, "横排", row);
    let a = lab.build();
    lab.project(362, "横排", plain);
    assert_eq!(lab.build(), a);
    lab.project(
        362,
        "横排",
        &row.replace(r#"AutoWidth_En="0""#, r#"AutoWidth_En="1""#),
    );
    let auto = lab.build();
    for (i, x) in [20, 27, 34, 47].into_iter().enumerate() {
        assert_eq!(auto[pos(&auto, 0, i) + 4], x);
    }
    for (from, to, why) in [
        (r#"Width="60""#, r#"Width="31""#, "超过 Width"),
        (r#"Index_Src="2012""#, "", "图集数据源"),
        (r#"Y="-2""#, r#"X="1""#, "子项的 X"),
        (r#"Spacing="2""#, r#"Spacing="-20""#, "间距"),
        (r#"AutoWidth_En="0""#, r#"AutoWidth_En="3""#, "AutoWidth_En"),
    ] {
        lab.project(362, "横排", &row.replace(from, to));
        lab.rejected(ID, why);
    }
}

const PROGRESS: &str = r#"<Widget Shape="42" Name="lineprogress_batt" Width="12" Height="8" Rotate_xc="2" Rotate_yc="4" Line_Width="2" StartAngle="10" EndAngle="4" Range_Min="0" Range_Max="2" Range_Val_Src="0841" Foreground_ImageName="ink.png" Butt_cap_ending_style_En="1"/>"#;
#[test]
fn native_progress_expands_pixel_brush_per_box_without_scaling_icons_or_markers() {
    let lab = Lab::new();
    lab.frame("ink.png", 1, 1, FG);
    let first = PROGRESS.replace(
        "/>",
        r#" Background_ImageName="ink.png" v:marker="ink.png"/>"#,
    );
    let second = PROGRESS.replace(r#"Width="12""#, r#"Width="21""#);
    lab.write(
        PROJECT,
        extended_xml(
            362,
            "",
            &format!(r#"{first}{second}<Widget Shape="30" Bitmap="ink.png"/>"#),
        ),
    );
    lab.build();
    let sizes: Vec<_> = lab.details()["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "image")
        .map(|r| json!([r["image"]["width"], r["image"]["height"]]))
        .collect();
    assert_eq!(
        json!(sizes),
        json!([[12, 8], [12, 8], [1, 1], [21, 8], [1, 1]])
    );
}

#[test]
fn prepainted_progress_respects_endpoints_and_arc_direction() {
    let lab = Lab::new();
    lab.frame("ink.png", 1, 1, FG);
    let arc = PROGRESS
        .replace("lineprogress_batt", "arc")
        .replace(r#"Rotate_xc="2""#, r#"Radius="3" Rotate_xc="6""#)
        .replace(
            r#"StartAngle="10" EndAngle="4""#,
            r#"StartAngle="0" EndAngle="180""#,
        );
    let ops = format!("{PROGRESS}{arc}");
    lab.write(
        PROJECT,
        extended_xml(
            362,
            "",
            &ops.replace(" Name=", r#" v:render="frames" Name="#),
        ),
    );
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "progress"]);
    let get = |n, i| decoded(&lab.path(&format!("progress/normal/atlases/{n:04}/{i:03}.png"))).2;
    for i in 0..3 {
        let line = get(0, i);
        for (j, px) in line.chunks_exact(4).enumerate() {
            let active = (3..5).contains(&(j / 12)) && (2..(2 + 4 * i)).contains(&(j % 12));
            assert_eq!(px, if active { FG } else { [0; 4] });
        }
    }
    let front = get(1, 1);
    let half = get(1, 2);
    let alpha = |b: &[u8], x: usize, y: usize| b[(x + y * 12) * 4 + 3];
    assert_eq!(alpha(&front, 8, 2), 135);
    assert_eq!(alpha(&front, 8, 5), 0);
    assert_eq!(alpha(&half, 8, 5), 135);
    assert_eq!(alpha(&half, 3, 5), 0);
    let neg = arc.replace("180", "-180");
    lab.write(
        PROJECT,
        extended_xml(
            362,
            "",
            &neg.replace(" Name=", r#" v:render="frames" Name="#),
        ),
    );
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "negative"]);
    let left = decoded(&lab.path("negative/normal/atlases/0000/002.png")).2;
    assert_eq!(alpha(&left, 3, 5), 135);
    assert_eq!(alpha(&left, 8, 5), 0);
    let bad = PROGRESS.replace("ink.png", "图.png");
    lab.write(
        PROJECT,
        extended_xml(
            362,
            "",
            &bad.replace(" Name=", r#" v:render="frames" Name="#),
        ),
    );
    lab.rejected("30781", "1×1");
}

#[test]
fn sampled_progress_markers_travel_with_the_value_and_clip_to_the_cell() {
    let lab = Lab::new();
    lab.frame("ink.png", 1, 1, FG);
    let color = [17, 230, 255, 255];
    lab.frame("head.png", 3, 1, color);
    let line = PROGRESS.replace(
        " Name=",
        r#" v:render="frames" v:marker="head.png" v:marker-offset="1,-2" Name="#,
    );
    let arc = line
        .replace("lineprogress_batt", "arc")
        .replace(
            r#"v:marker-offset="1,-2""#,
            r#"Radius="3" v:marker-radius="2""#,
        )
        .replace(r#"Rotate_xc="2""#, r#"Rotate_xc="6""#)
        .replace(
            r#"StartAngle="10" EndAngle="4""#,
            r#"StartAngle="0" EndAngle="-180""#,
        );
    lab.write(PROJECT, extended_xml(362, "", &format!("{line}{arc}")));
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "heads"]);
    for (group, positions) in [[(2, 2), (6, 2), (10, 2)], [(5, 2), (4, 3), (5, 6)]]
        .iter()
        .enumerate()
    {
        for (i, &(x, y)) in positions.iter().enumerate() {
            let image =
                decoded(&lab.path(&format!("heads/normal/atlases/{group:04}/{i:03}.png"))).2;
            for (j, pixel) in image.chunks_exact(4).enumerate() {
                let (width, height) = if group == 1 && i == 1 { (1, 3) } else { (3, 1) };
                let expected =
                    (x..x + width).contains(&(j % 12)) && (y..y + height).contains(&(j / 12));
                assert_eq!(pixel == color, expected, "{group}:{i} pixel {j}");
            }
        }
    }
}

#[test]
fn generated_boxes_and_patterned_cache_lists_match_explicit_sources() {
    let lab = Lab::new();
    lab.frame("fill.png", 7, 9, [254, 211, 41, 128]);
    for n in 4..=6 {
        lab.frame(&format!("part{n}.png"), 7, 9, [n, 35, 92, 255]);
    }
    let implicit = r#"<Widget Shape="44" Width="7" Height="9" Color="fed329" Alpha="128" Visible_Src="1841" X="7" Y="31"/>
      <Widget Shape="41" Name="anim_books[3@55]" BitmapList="part{4,6}.png" X="100"/>"#;
    lab.project(362, "光", implicit);
    let a = lab.build();
    lab.project(362,"光",r#"<Widget Shape="30" Width="7" Height="9" Bitmap="fill.png" Visible_Src="1841" X="7" Y="31"/>
      <Widget Shape="31" Name="anim_books[3@55]" BitmapList="part4.png|part5.png|part6.png" X="100"/>"#);
    assert_eq!(a, lab.build());
    lab.project(362, "光", &implicit.replace("fed329", "123"));
    lab.rejected(ID, "Color");
    lab.project(362, "光", &implicit.replace("7\" Height", "0\" Height"));
    lab.rejected(ID, "Width");
}

#[test]
fn grouped_atlas_keys_expand_in_source_value_order() {
    let lab = Lab::new();
    for (dev, w, h, id) in [
        (362, 326, 326, ID),
        (466, 212, 520, ID),
        (367, 230, 328, ID),
    ] {
        lab.set_preview(w, h);
        let build = |list: &str| {
            let xml = format!(r#"<Widget Shape="31" Index_Src="0841" BitmapList="{list}"/>"#);
            lab.project(dev, "电量", &xml);
            compile(&lab.named(id)).unwrap();
            lab.read("out/moon.face")
        };
        let explicit = build("(0):图.png|(1):图.png|(2):图.png|(3):alt.png|(4):alt.png|(5):图.png");
        assert_eq!(explicit, build("(0/2, 5):图.png|(3,4):alt.png"));
        assert_eq!(explicit, build("(3/4):alt.png|(5,0/2):图.png"));
    }
    lab.set_preview(326, 326);
    let pattern =
        r#"<Widget Shape="31" Index_Src="2031" BitmapList="(-3/-1,2):图.png|(0/1):alt.png"/>"#;
    lab.project(362, "温度", pattern);
    let b = lab.build();
    let at = pos(&b, 7, 0);
    assert_eq!(u32_field(&b, at + 16) as i32, -3);
    assert_eq!(u32_field(&b, at + 36), 2);
    for (keys, why) in [
        ("-2147483648/2147483647", "超限"),
        ("-2/-3", "方向"),
        ("-3,-1,0", "重复"),
        ("-2,", "索引"),
        ("1/40/42", "索引"),
        ("2/254,255,256,257", "超限"),
    ] {
        lab.project(362, "温度", &pattern.replace("-3/-1,2", keys));
        lab.rejected(ID, why);
    }
    lab.project(
        362,
        "温度",
        &pattern.replace("Shape=", "Name=\"anim_x[1@150]\" Shape="),
    );
    lab.rejected(ID, "分组索引");
}

#[test]
fn visibility_propagates_through_static_groups_and_keeps_rgba() {
    let lab = Lab::new();
    lab.write("src/line.ttf", synthetic_font());
    let group = r#"
      <Widget Shape="34" Visible_Src="2041" X="15" Y="40">
        <Widget Shape="39" Spacing="3" X="2" Y="-7">
          <Widget Shape="30" Name="mark_RGBA" Bitmap="图.png" Visible_Src="0"/>
          <Widget Shape="44" Width="6" Height="7" Color="FBB024" Alpha="168" Y="1"/>
          <Widget Shape="33" Width="52" Height="26" Format="1-2" v:font="line.ttf" v:size="18" Visible_Src="2041"/>
        </Widget>
      </Widget>"#;
    let flat = r#"
      <Widget Shape="30" Visible_Src="2041" X="17" Y="33" Bitmap="图.png"/>
      <Widget Shape="44" Visible_Src="2041" X="25" Y="34" Width="6" Height="7" Color="FBB024" Alpha="168"/>
      <Widget Shape="33" Visible_Src="2041" X="34" Y="33" Width="52" Height="26" Format="1-2" v:font="line.ttf" v:size="18"/>"#;
    for (dev, w, h) in [(565, 432, 514), (466, 212, 520), (362, 326, 326)] {
        lab.set_preview(w, h);
        lab.write(PROJECT, extended_xml(dev, "", group));
        let b = lab.build();
        lab.write(PROJECT, extended_xml(dev, "", flat));
        assert_eq!(lab.build(), b);
        let dir = format!("status-{dev}");
        lab.cmd(&["unpack", "out/moon.face", "-o", &dir]);
        for i in 0..3 {
            let at = pos(&b, 7, i);
            assert_eq!(&b[at..at + 2], &[0x20, 0x41]);
            let image =
                |j| decoded(&lab.path(&format!("{dir}/normal/atlases/{i:04}/{j:03}.png"))).2;
            assert!(image(0).iter().all(|&v| v == 0));
            let visible = image(1);
            match i {
                0 => assert_eq!(visible, FG.repeat(35)),
                1 => assert_eq!(visible, [0xfb, 0xb0, 0x24, 168].repeat(42)),
                _ => assert!(visible.chunks_exact(4).any(|px| px[3] > 0)),
            }
        }
    }
    for (from, to, why) in [
        (r#"Visible_Src="0""#, r#"Visible_Src="1841""#, "冲突"),
        ("mark_RGBA", "mark_rgb", "Visible_Src"),
        ("mark_RGBA", "btn_node[weather]", "Visible_Src"),
        (
            r#"Format="1-2""#,
            r#"Format="{0}" Data_Src_List="0811" v:values="0:1|1:2""#,
            "动态文字",
        ),
        (
            r#"Shape="30" Name="mark_RGBA" Bitmap="图.png""#,
            r#"Shape="32" Digits="2" Name="mark" Value_Src="1011" BitmapList="图.png|alt.png""#,
            "Visible_Src",
        ),
    ] {
        let input = group.replace(from, to);
        lab.write(PROJECT, extended_xml(362, "", &input));
        lab.rejected(ID, why);
    }
}

#[test]
fn progress_and_solid_cells_use_declared_width_for_concatenation() {
    let lab = Lab::new();
    lab.frame("ink.png", 1, 1, FG);
    let group = format!(
        r#"<Widget Shape="39" X="7" Y="-2" Spacing="3" Width="30" Alignment="2" AutoWidth_En="0">
      {PROGRESS}
      <Widget Shape="44" Width="5" Height="7" Color="00ffcc"/>
    </Widget>"#
    );
    let flat = format!(
        r#"{}<Widget Shape="44" Width="5" Height="7" X="32" Y="-2" Color="00ffcc"/>"#,
        PROGRESS.replace("<Widget ", r#"<Widget X="17" Y="-2" "#)
    );
    lab.project(362, "状态", &group);
    let expected = lab.build();
    lab.project(362, "状态", &flat);
    assert_eq!(expected, lab.build());
    lab.project(362, "状态", &group.replace(r#"Width="12""#, ""));
    lab.rejected(ID, "Width");
}

#[test]
fn formatted_fields_use_one_digit_atlas_and_one_layout_cell_across_colors() {
    let lab = Lab::new();
    lab.write("src/line.ttf", synthetic_font());
    lab.set_preview(212, 520);
    let project = r#"<FaceProject DeviceType="466" xmlns:v="urn:velalab:watchface" v:format="i8-rle" v:colors="ff6611|22ff88|6688ff">
      <Screen Title="Row" v:theme="Row" Bitmap="p.png">
      <Widget Shape="39" X="5" Y="9" Spacing="3">
        <Widget Shape="33" Format="{1:D2}-{0:D2}" Data_Src_List="@minute|@hour" MaxLength="5"
                Alignment="1" Width="122" v:font="line.ttf" v:size="20" v:color="{color}"/>
        <Widget Shape="44" Width="7" Height="6" Color="{color}" Alpha="120"/>
      </Widget>
      </Screen>
    </FaceProject>"#;
    lab.write(PROJECT, project);
    let b = lab.build();
    assert_eq!(u32_field(&b, 168 + 12 + 156), 12);
    lab.cmd(&["unpack", "out/moon.face", "-o", "mixed"]);
    let m: Value = serde_json::from_slice(&lab.read("mixed/manifest.json")).unwrap();
    let records = m["pages"][0]["records"].as_array().unwrap();
    let at = |id: u32| records.iter().find(|v| v["id"] == id).unwrap();
    assert_eq!(at(0x0700_0000)["source"], "0811");
    assert_eq!(at(0x0700_0001)["source"], "1011");
    assert_eq!(at(0x0700_0000)["atlas"], at(0x0700_0001)["atlas"]);
    assert_eq!(at(3)["x"], 130);
    let box_id = at(3)["target"].as_u64().unwrap() as u32;
    let path = at(box_id | (2 << 19))["image"]["frames"][0]["path"]
        .as_str()
        .unwrap();
    assert_eq!(
        decoded(&lab.path(&format!("mixed/{path}"))).2,
        [0x66, 0x88, 0xff, 120].repeat(42)
    );
    lab.write(
        PROJECT,
        project.replace("@hour", "0811").replace("@minute", "1011"),
    );
    assert_eq!(b, lab.build());
    lab.write(PROJECT, project.replace("122", "2"));
    lab.build();
    let narrow = lab.details();
    let elements = narrow["pages"][0]["records"].as_array().unwrap();
    let item = |id: u32| elements.iter().find(|v| v["id"] == id).unwrap();
    assert!(item(0)["x"].as_i64().unwrap() < 5);
    assert_eq!(item(3)["x"], 10);
    for (from, to, reason) in [
        ("@hour", "@wrong", "sources"),
        ("{1:D2}", "{2:D2}", "序号"),
        ("D2", "D0", "位数"),
    ] {
        lab.write(PROJECT, project.replace(from, to));
        lab.rejected(ID, reason);
    }
}

#[test]
fn range_bounds_background_and_moving_marker_keep_their_distinct_fields() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="29" Range_Val_Src="@second" Range_Min="20" Range_Max="100"
        Rotate_xc="63" Rotate_yc="64" StartAngle="-60" EndAngle="180" Line_Width="4" Radius="51"
        Background_ImageName="alt.png" Foreground_ImageName="图.png" v:marker="alt.png" v:marker-radius="53"/>"#;
    let project = extended_xml(362, "", body);
    lab.write(PROJECT, &project);
    let b = lab.build();
    let arc = pos(&b, 7, 0);
    assert_eq!(u32_field(&b, arc + 12), 0x0200_0001);
    assert_eq!(u32_field(&b, arc + 20), 20 << 8);
    assert_eq!(u32_field(&b, arc + 24), 80 << 8);
    assert_eq!(u32_field(&b, arc + 40), 0x0200_0002);
    assert_eq!(u32_field(&b, arc + 44), 53);
    let dynamic = project.replace(r#"Range_Max="100""#, r#"Range_Max_Src="@battery""#);
    lab.write(PROJECT, &dynamic);
    let b = lab.build();
    let arc = pos(&b, 7, 0);
    assert_eq!(b[arc + 16], 11);
    assert_eq!(&b[arc + 24..arc + 28], &[8, 65, 0, 0]);
    lab.write(
        PROJECT,
        dynamic.replace("Range_Min=\"20\"", "Range_Min_Src=\"@minute\""),
    );
    let b = lab.build();
    assert_eq!(b[pos(&b, 7, 0) + 16], 15);
}

#[test]
fn firmware_formats_typed_values_in_visual_order_without_a_glyph_atlas() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="33" Format="{1} {0:D2} {2}% {3:F1}km" Data_Src_List="@day|@weekday_en_upper|@battery|@distance_km" v:font="system" v:size="23" Alignment="2" Color="ff8050" Width="260" Height="32"/>
    <Widget Shape="33" Format="农历{0}{1}" Data_Src_List="4812|@lunar_day_text" v:font="system" v:size="22" Radius="100" StartAngle="260" EndAngle="100"/>"#;
    let project = extended_xml(362, "", body);
    lab.write(PROJECT, &project);
    let bytes = lab.build();
    let first = pos(&bytes, 7, 0);
    assert_eq!(u32_field(&bytes, first + 20), 260 << 8 | 32 << 18);
    let m = lab.details();
    let r = &m["pages"][0]["records"];
    assert_eq!(r.as_array().unwrap().len(), 4);
    assert_eq!(r[2]["format"], "%s %02d %d%% %.1fkm");
    assert_eq!(r[2]["sources"], json!(["5B12", "1812", "0841", "1821"]));
    assert_eq!(r[2]["alignment"], "right");
    assert_eq!(r[2]["color"], "ff8050");
    assert_eq!(r[3]["arc"]["sweep_tenths"], -1600);
    assert_eq!(r[3]["format"], "农历%s%s");
    for (src, target, err) in [
        ("{1}", "{1:D2}", "不支持指定的格式"),
        ("@battery", "beef", "类型"),
        ("{3:F1}", "{3:F3}", "不支持指定的格式"),
        ("@day", "@month_cn", "不支持指定的格式"),
        ("ff8050", "ff8050800", "RRGGBB"),
        ("100\" StartAngle", "0\" StartAngle", "Radius"),
    ] {
        lab.write(PROJECT, project.replace(src, target));
        lab.rejected(ID, err);
    }
    let mut broken = bytes;
    broken[first + 45] += 1;
    lab.write("bad.face", broken);
    assert!(lab.err(&["inspect", "bad.face"]).contains("系统文字长度"));
}

#[test]
fn local_curve_keeps_its_baseline_and_maps_the_reversed_lower_arc() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    lab.write("src/line.ttf", synthetic_font());
    let project = extended_xml(
        366,
        "",
        r#"
        <Widget Shape="33" Format="{0}" Data_Src_List="@weekday" v:values="0:10|1:99" Alignment="1" v:font="line.ttf" v:size="20" Radius="50" StartAngle="-70" EndAngle="70"/>
        <Widget Shape="33" Format="89" Alignment="1" v:font="line.ttf" v:size="20" Radius="50" StartAngle="250" EndAngle="110"/>"#,
    );
    lab.write(PROJECT, &project);
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "day"]);
    let bounds = |name: &str| {
        let (w, h, rgba) = decoded(&lab.path(name));
        assert_eq!((w, h), (140, 140));
        let mut rows = rgba
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] != 0)
            .map(|(i, _)| i / 140);
        (rows.next().unwrap(), rows.next_back().unwrap())
    };
    for i in 0..2 {
        assert!(bounds(&format!("day/normal/atlases/0000/{i:03}.png")).1 < 35);
    }
    assert!(bounds("day/normal/images/0000.png").0 > 90);
    lab.write(
        PROJECT,
        project.replace("EndAngle=\"110\"", "EndAngle=\"249\""),
    );
    let short_arc = lab.build();
    let image = pos(&short_arc, 2, 0);
    assert_eq!(&short_arc[image + 4..image + 8], &[140, 0, 140, 0]);
    lab.write(
        PROJECT,
        project
            .replacen("line.ttf", "system", 2)
            .replace(r#" v:values="0:10|1:99""#, ""),
    );
    lab.rejected(ID, "系统弧形文字");
}

#[test]
fn decimal_units_follow_the_displayed_value_in_both_layouts() {
    let lab = Lab::new();
    lab.write("src/face.ttf", synthetic_font());
    let body = r#"<Widget Shape="33" Format="{0:F2}-" Data_Src_List="@distance_km" v:font="face.ttf"
                 MaxLength="6" v:size="24" Alignment="1" Width="156"/>
          <Widget Shape="32" Value_Src="@sleep_duration" Digits="4" v:decimals="1" Alignment="2"
                 v:suffix="图.png" v:font="face.ttf" v:size="24"/>
          <Widget Shape="33" Format="{0:F2} km" Data_Src_List="@distance_km" v:font="system" v:size="24"/>"#;
    for fmt in ["standard", "i8-rle"] {
        let xml = extended_xml(362, &format!(r#"v:format="{fmt}""#), body);
        lab.write(PROJECT, &xml);
        let bytes = lab.build();
        let m = lab.details();
        let p = &m["pages"][0];
        let at = |id: u32| {
            p["records"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == id)
                .unwrap()
        };
        let num = at(0x0700_0000);
        assert_eq!(p["counts"][0], if fmt == "standard" { 5 } else { 3 });
        assert_eq!(at(0)["x"], 78);
        assert_eq!(num["digits"], 5);
        assert_eq!(num["decimals"], 2);
        assert!(num["attachment"].is_number());
        let pos = num["offset"].as_u64().unwrap() as usize;
        assert_eq!(&bytes[pos..pos + 4], &[0x18, 0x21, 0x25, 0x1a]);
        assert_eq!(at(0x07000001)["digits"], 4);
        assert_eq!(at(0x07000002)["format"], "%.2f km");
        lab.write(
            PROJECT,
            xml.replace(r#"Digits="4" v:decimals="1""#, r#"Digits="20""#),
        );
        assert_eq!(lab.build(), bytes);
        for (from, to, why) in [
            ("MaxLength=\"6\"", "MaxLength=\"4\"", "MaxLength"),
            ("@sleep_duration", "@battery", "整数数据源"),
            ("@distance_km", "@day", "小数数据源"),
        ] {
            lab.write(PROJECT, xml.replace(from, to));
            lab.rejected(ID, why);
        }
    }
}

#[test]
fn no_data_has_a_separate_frame_from_a_real_zero() {
    let lab = Lab::new();
    lab.write("src/line.ttf", synthetic_font());
    let body = r#"<Widget Shape="31" Index_Src="@heart_rate" BitmapList="图.png|图.png" v:missing="alt.png"/>
    <Widget Shape="33" Data_Src_List="@heart_rate" Format="{0}" v:font="line.ttf" v:size="20" Width="60" Height="36" v:values="0:0|90:1" v:missing="--"/>"#;
    let doc = extended_xml(362, r#"v:format="i8-rle""#, body);
    lab.write(PROJECT, &doc);
    let b = lab.build();
    for i in 0..2 {
        let at = pos(&b, 7, i);
        assert_eq!(b[at + 13], 6);
        assert_eq!(u32_field(&b, at + 16), 0);
        assert_eq!(u32_field(&b, at + 20), [1, 90][i]);
        assert_eq!(u32_field(&b, at + 24), i32::MAX as usize);
        assert_eq!(b[pos(&b, 3, i) + 1], 3);
    }
    for (a, b, msg) in [
        ("0:0|90:1", "90:1|0:0", "从小到大"),
        ("0:0|90:1", "0:1|2147483647:0", "保留"),
        (r#"v:values="0:0|90:1""#, "", "需要 v:values"),
    ] {
        lab.write(PROJECT, doc.replace(a, b));
        lab.rejected(ID, msg);
    }
}

#[test]
fn weight_and_angle_follow_the_target_even_inside_groups() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let label = r#"<Widget Shape="33" Name="dial_angle[-240]" Spacing="-2" v:font="system" v:size="22" v:weight="bold" Format="SEC {0:D2}" Data_Src_List="@second"/>"#;
    let source = extended_xml(
        466,
        r#"v:format="auto""#,
        &format!(r#"<Widget Shape="34" v:action="timer" Width="134" Height="28">{label}</Widget>"#),
    );
    lab.write(PROJECT, &source);
    let build = |id| {
        velalab_watchface::compile_for_target(
            &lab.request(),
            velalab_watchface::catalog::by_id(id).unwrap(),
        )
    };
    lab.rejected(ID, "--target");
    assert!(build("xmb10").unwrap_err().to_string().contains("旋转"));
    build("xmb11").unwrap();
    let details = lab.details();
    let first = &details["pages"][0]["records"][1];
    assert_eq!(first["weight_code"], 8);
    assert_eq!(first["spacing"], -2);
    assert_eq!(first["bounds"]["angle_tenths"], -240);
    lab.write(PROJECT, source.replace("_angle[-240]", ""));
    let implicit = lab.build();
    build("xmb10").unwrap();
    let data = lab.read("out/moon.face");
    assert_eq!(implicit, data);
    let caption = pos(&data, 7, 0);
    assert_eq!(&data[caption + 13..caption + 16], &[3, 0xfa, 3]);
}

#[test]
fn local_rotation_changes_the_outline_without_requesting_system_rotation() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    lab.write("src/demo.ttf", synthetic_font());
    let normal = extended_xml(
        366,
        "",
        r#"<Widget Shape="33" Name="clock" Format="{0}" Data_Src_List="@second" v:values="0:0000|30:9999" v:font="demo.ttf" v:size="23" Spacing="2"/>"#,
    );
    let size = |source| {
        lab.write(PROJECT, source);
        let bytes = lab.build();
        let atlas = pos(&bytes, 3, 0);
        assert_eq!(bytes[atlas + 1], 2);
        let dims = u32_field(&bytes, atlas + 4);
        (dims & 0xffff, dims >> 16)
    };
    let (w, h) = size(normal.clone());
    assert!(w > h);
    let (w, h) = size(normal.replace("clock", "clock_angle[900]"));
    assert!(w < h);
    lab.write(PROJECT, normal.replace("clock", "clock_angle[9999]"));
    lab.rejected(ID, "_angle");
}

#[test]
fn atlas_rotation_pins_actual_frame_centers_and_custom_pivots() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="31" Name="dial_angle[-900]_RGBA" X="23" Y="12" Width="44" Height="1" Index_Src="@second_ones" BitmapList="图.png|alt.png"/>
      <Widget Shape="31" Name="dial_angle[900]" X="23" Y="12" v:pivot="3,1" Index_Src="@second_ones" BitmapList="(0):图.png|(6):alt.png"/>"#;
    for format in ["standard", "auto"] {
        let project = extended_xml(362, &format!(r#"v:format="{format}""#), body);
        lab.write(PROJECT, &project);
        let b = lab.build();
        let point = |i| {
            let el = pos(&b, 0, i);
            (u32_field(&b, el + 4) & 65535, u32_field(&b, el + 4) >> 16)
        };
        assert_eq!(point(0), (22, 17)); // center=(2,3) in 5 x 7 image
        assert_eq!(point(1), (27, 10));
        let m = lab.details();
        let controls = m["pages"][0]["records"].as_array().unwrap();
        let get = |p: u32| controls.iter().find(|r| r["id"] == 0x07000000 + p).unwrap();
        assert_eq!(get(0)["angle_degrees"], -90);
        assert_eq!(get(1)["angle_degrees"], 90);
        assert_eq!(get(0)["atlas"], get(1)["atlas"]);
        for (word, bad, msg) in [
            ("-900", "-903", "整数度"),
            ("3,1", "3", "v:pivot"),
            ("@second_ones", "0", "数据源为 0"),
            (r#"X="23""#, r#"X="32767""#, "溢出"),
        ] {
            lab.write(PROJECT, project.replace(word, bad));
            lab.rejected(ID, msg);
        }
    }
}

#[test]
fn row_uses_a_full_arc_box_even_when_the_clock_is_several_tiny_atlases() {
    let lab = Lab::new();
    lab.write("src/dial.ttf", synthetic_font());
    for (font, margin) in [("system", 27), ("dial.ttf", 20)] {
        let row = format!(
            r#"<Widget Shape="39" X="11" Y="12" Spacing="3">
            <Widget Shape="33" Format="{{0:D2}}" Data_Src_List="@second" Radius="50"
             v:font="{font}" v:size="20" StartAngle="-70" EndAngle="70" Alignment="1"/>
            <Widget Shape="30" Bitmap="图.png"/></Widget>"#
        );
        lab.write(PROJECT, extended_xml(362, r#"v:format="auto""#, &row));
        lab.build();
        let details = lab.details();
        let marker = details["pages"][0]["records"]
            .as_array()
            .unwrap()
            .iter()
            .rfind(|r| r["type"] == "element")
            .unwrap();
        assert_eq!(marker["x"], 11 + 2 * (50 + margin) + 3);
        assert_eq!(marker["y"], 12);
    }
}

#[test]
fn weight_and_scrolling_are_common_to_the_462_renderers_but_rotation_is_not() {
    let lab = Lab::new();
    let label = r#"<Widget Shape="33" Width="152" Height="36" v:font="system" v:size="22" v:weight="bold" v:overflow="scroll" Format="NEXT {0:D2} SECONDS" Data_Src_List="@second"/>"#;
    let xml = |device, label| extended_xml(device, r#"v:format="auto""#, label);
    lab.write(PROJECT, xml(462, label));
    let common = lab.build();
    let build = |id| {
        velalab_watchface::compile_for_target(
            &lab.request(),
            velalab_watchface::resolve_target(id).unwrap(),
        )
    };
    for id in ["xmws4", "xmws4xring", "xmws441", "xmws541"] {
        let file = build(id).unwrap().path;
        assert!(fs::read(file).unwrap() == common, "{id}");
    }
    let tilted = label.replace("Shape=", r#"Name="caption_angle[-120]" Shape="#);
    lab.write(PROJECT, xml(462, &tilted));
    lab.rejected(ID, "--target");
    assert!(build("xmws441").unwrap_err().to_string().contains("旋转"));
    build("xmws541").unwrap();
    lab.set_preview(480, 480);
    lab.write(PROJECT, xml(562, &tilted));
    build("xmws5").unwrap();
    let info = lab.details();
    let caption = info["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "system_text")
        .unwrap();
    assert_eq!(caption["bounds"]["angle_tenths"], -120);
    assert_eq!(caption["weight_code"], 8);
    assert_eq!(caption["overflow"], "scroll");
}
