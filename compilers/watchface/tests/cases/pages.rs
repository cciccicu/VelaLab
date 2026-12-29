use super::*;

#[test]
fn library_updates_only_the_intended_fields() {
    let lab = Lab::new();
    let source = lab.read(PROJECT);
    let bytes = lab.build();
    assert_eq!(lab.read(PROJECT), source);
    assert_eq!(fs::read_dir(lab.path("src")).unwrap().count(), 2);
    assert_eq!(&bytes[..8], &[0x5a, 0xa5, 0x34, 0x12, 0, 10, 0, 0]);
    assert_eq!(&bytes[40..50], ID.as_bytes());
    assert_eq!(&bytes[104..110], "新月".as_bytes());
    assert_eq!(&bytes[28..32], &[1, 0, 0, 0]);
    let el = pos(&bytes, 0, 0);
    let img = pos(&bytes, 2, 0);
    assert_eq!((el, img), (288, 304));
    assert_eq!(&bytes[el..el + 8], &[0, 0, 0, 2, 242, 255, 91, 0]);
    assert_eq!(
        &bytes[img..img + 12],
        &[0, 4, 0, 0, 5, 0, 7, 0, 13, 0, 0, 0]
    );
    assert_eq!(
        &bytes[img + 12..img + 25],
        &[224, 33, 165, 90, 196, 8, 0, 0, 35, 42, 11, 128, 135]
    );
    assert_eq!(u32_field(&bytes, 32), 332);
    let mut request = lab.request();
    request.output = lab.path("resource.bin");
    assert_eq!(compile(&request).unwrap().device_type, Some(362));
    assert_eq!(lab.read("resource.bin"), bytes);
    request.watchface_id = "007".into();
    compile(&request).unwrap();
    let second = lab.read("resource.bin");
    assert_eq!(&second[40..50], b"007\0\0\0\0\0\0\0");
    assert_eq!(inspect(&request.output).unwrap().watchface_id, "007");
    assert!(
        changed(&bytes, &second)
            .iter()
            .all(|pos| (40..50).contains(pos))
    );
    lab.project(362, "新月", &STATIC.replace("-14", "-13"));
    assert_eq!(changed(&bytes, &lab.build()), vec![el + 4]);
    lab.project(362, "晨光", STATIC);
    let differences = changed(&bytes, &lab.build());
    assert!(!differences.is_empty() && differences.iter().all(|pos| (104..110).contains(pos)));
    lab.project(362, "新月", STATIC);
    lab.frame("图.png", 5, 7, [128, 11, 41, 135]);
    assert_eq!(changed(&bytes, &lab.build()), vec![img + 21]);
    lab.frame("图.png", 5, 7, FG);
    assert_eq!(lab.build(), bytes);
}

#[test]
fn xml_encodings_entities_and_title_boundaries() {
    let lab = Lab::new();
    let content = xml(362, "雨 &amp; 光 &#x2605;", STATIC);
    let expected = lab.build();
    lab.write(PROJECT, &content);
    let utf8 = lab.build();
    assert_ne!(expected, utf8);
    assert_eq!(
        inspect(&lab.request().output).unwrap().title.as_deref(),
        Some("雨 & 光 ★")
    );
    let le = content
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let be = content
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect::<Vec<_>>();
    let gbk = format!(r#"<?xml version="1.0" encoding="gbk"?>{content}"#);
    let (encoded, _, errors) = encoding_rs::GBK.encode(&gbk);
    assert!(!errors);
    for variant in [
        [b"\xef\xbb\xbf".as_slice(), content.as_bytes()].concat(),
        [b"\xff\xfe".as_slice(), &le].concat(),
        [b"\xfe\xff".as_slice(), &be].concat(),
        le,
        be,
        encoded.to_vec(),
    ] {
        lab.write(PROJECT, variant);
        assert_eq!(lab.build(), utf8);
    }
    for title in [String::new(), "🌗".repeat(16)] {
        lab.project(362, &title, "");
        lab.build();
        assert_eq!(
            inspect(&lab.request().output).unwrap().title,
            (!title.is_empty()).then_some(title)
        );
    }
}

#[test]
fn common_digits_atlas_and_animation_share_frames_but_not_properties() {
    let lab = Lab::new();
    lab.project(362,"轴",r#"
<Widget Shape="34" Name="g" X="31" Y="-6">
  <Widget Shape="34" X="-2" Y="9">
    <Widget Name="n_angle[-125]" Shape="32" X="11" Y="7" Width="90" Digits="3" Alignment="1" Blanking="1" Spacing="-2" Value_Src="1000911" BitmapList="图.png|alt.png|图.png"/>
  </Widget>
  <Widget Name="r" Shape="32" X="2" Y="2" Digits="2" Alignment="2" Value_Src="1011" BitmapList="图.png|alt.png|图.png"/>
</Widget>
<Widget Name="pick" Shape="31" Index_Src="10951" BitmapList="(-8):图.png|(2):alt.png|(90):图.png"/>
<Widget Name="anim_star[7@93]" Shape="31" BitmapList="图.png|alt.png|图.png"/>
<Widget Shape="30" Bitmap="图.png"/>
<Widget Shape="30" Bitmap="图.png" Alpha="33"/>"#);
    let b = lab.build();
    let m = lab.details();
    assert_eq!(
        m["pages"][0]["counts"],
        json!([6, 0, 2, 1, 1, 0, 0, 3, 0, 0])
    );
    let records = m["pages"][0]["records"].as_array().unwrap();
    let prop = |id: u32| records.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(prop(0)["x"], 47); // 31 - 2 + 11 + floor(5*3/2)
    assert_eq!(prop(0)["y"], 10);
    assert_eq!(prop(1)["x"], 43);
    assert_ne!(prop(4)["target"], prop(5)["target"]);
    let n = prop(0x07000000);
    assert_eq!(n["alignment"], "center");
    assert_eq!(n["source"], "0A11");
    assert_eq!(n["spacing"], -2);
    assert_eq!(n["angle"], -125);
    assert_eq!(n["blanking"], true);
    assert_eq!(prop(0x07000001)["alignment"], "right");
    assert_eq!(prop(0x07000002)["source"], "0952");
    assert_eq!(prop(0x07000002)["values"], json!([-8, 2, 90]));
    let anim = prop(0x04000000);
    assert_eq!(anim["repeat"], 7);
    assert_eq!(anim["interval_ms"], 93);
    assert_eq!(anim["clips"], json!([{"atlas":n["atlas"]}]));
    let list = pos(&b, 3, 0);
    assert_eq!(&b[list..list + 8], &[0, 3, 4, 0, 5, 0, 7, 0]);
    assert_eq!(u32_field(&b, list + 8), 39);
    let data = pos(&b, 7, 0);
    assert_eq!(&b[data..data + 4], &[0x0a, 0x11, 3, 0x12]);
    assert_eq!(&b[data + 13..data + 16], &[254, 131, 255]);
    lab.cmd(&["unpack", "out/moon.face", "-o", "split"]);
    for (index, c) in [FG, [4, 202, 12, 0], FG].iter().enumerate() {
        assert_eq!(
            decoded(&lab.path(&format!("split/normal/atlases/0000/{index:03}.png"))),
            (5, 7, c.repeat(35))
        );
    }
    assert_eq!(
        decoded(&lab.path("split/preview.png")),
        (326, 326, BG.repeat(326 * 326))
    );
}

const ARC: &str = r#"<Widget Shape="42" X="-3" Y="8" Range_Val_Src="0841" Range_Min="-321" Range_Max="98563" Radius="45" Line_Width="3" Rotate_xc="13" Rotate_yc="17" StartAngle="-120" EndAngle="125" Foreground_ImageName="图.png" Background_ImageName="alt.png"/>"#;
const HANDS: &str = r#"<Widget Shape="27" Name="sky_smooth[16]" Width="81" Height="63" X="5" Y="-6" HourHand_ImageName="图.png" MinuteHand_Image="alt.png" SecondHand_Image="图.png" HourImage_rotate_xc="2" HourImage_rotate_yc="6" MinuteImage_rotate_yc="5" SecondImage_rotate_yc="4"/>"#;
const BUTTON: &str = r#"<Widget Shape="30" Name="btn_w[weather]" X="10" Y="50" Width="56" Height="70" Bitmap="alt.png"/>"#;

#[test]
fn clock_arc_action_and_aod_have_valid_targets() {
    let lab = Lab::new();
    lab.project(362, "星海", &[HANDS, ARC, BUTTON].concat());
    lab.write(
        "src/AOD/night.fprj",
        r#"<FaceProject DeviceType="362"><Screen>
<Widget Shape="30" Bitmap="night.png"/>
<Widget Shape="32" Digits="1" Value_Src="1811" BitmapList="night.png|night.png"/>
</Screen></FaceProject>"#,
    );
    lab.write("src/AOD/images/night.png", png(3, 2, &BG.repeat(6)));
    let b = lab.build();
    let m = lab.details();
    let pages = &m["pages"];
    assert_eq!(&b[28..32], &[2, 0, 4, 0]);
    assert_eq!(pages[0]["counts"], json!([5, 0, 6, 0, 0, 0, 0, 4, 0, 1]));
    assert_eq!(pages[1]["mode"], "aod");
    let records = pages[0]["records"].as_array().unwrap();
    assert_eq!(
        (records[0]["x"].as_i64(), records[0]["y"].as_i64()),
        (Some(43), Some(19))
    );
    let hands: Vec<_> = records.iter().filter(|r| r["type"] == "pointer").collect();
    assert_eq!(hands.len(), 3);
    assert_eq!(hands[0]["sweep_tenths"], 7200);
    assert_eq!(hands[1]["source"], "1011");
    assert_eq!(hands[2]["interval_ms"], 16);
    let arc = records.iter().find(|r| r["type"] == "progress").unwrap();
    assert_eq!(arc["range"], json!([-321, 98563]));
    assert_eq!(arc["geometry"]["center"], json!([13, 17]));
    assert_eq!(arc["background"], 0x02000004);
    assert_eq!(arc["geometry"]["start_tenths"], -1200);
    assert_eq!(arc["geometry"]["sweep_tenths"], 2450);
    let button = records.last().unwrap();
    assert_eq!(button["key"], "w");
    assert_eq!(button["route"], 0x1213);
    assert_eq!(button["width"], 56);
    assert_eq!(button["height"], 70);
    assert_eq!(pages[1]["records"][0]["target"], 0x02000006);
    assert_eq!(pages[1]["records"][1]["target"], 0x07000004);
    lab.cmd(&["unpack", "out/moon.face", "-o", "pair"]);
    assert_eq!(
        decoded(&lab.path("pair/aod/images/0006.png")),
        (3, 2, BG.repeat(6))
    );
}

#[test]
fn preview_dimensions_compression_and_device_are_not_interchangeable() {
    let lab = Lab::new();
    let mut results = std::collections::HashMap::new();
    for (dev, w, h, format, compression) in [
        (11, 230, 328, 0, 4),
        (362, 326, 326, 0, 4),
        (365, 234, 270, 0, 4),
        (366, 122, 310, 6, 4),
        (367, 230, 328, 0, 4),
        (462, 326, 326, 0, 4),
        (465, 432, 514, 0, 4),
        (466, 212, 520, 0, 4),
    ] {
        lab.project(dev, "周日", STATIC);
        lab.set_preview(w, h);
        let req = lab.request();
        assert_eq!(compile(&req).unwrap().device_type, Some(dev));
        let b = lab.read("out/moon.face");
        let preview = u32_field(&b, 32);
        assert_eq!(&b[preview..preview + 2], &[format, compression]);
        let img = pos(&b, 2, 0);
        if dev == 466 {
            assert_eq!(b[img + 1], 4);
            assert!(u32_field(&b, img + 8) < 5 * 7 * 4);
        }
        if dev == 366 {
            assert_eq!(b[img + 23], 135)
        }
        let dest = format!("device-{dev}");
        lab.cmd(&["unpack", "out/moon.face", "-o", &dest]);
        let (_, _, rgba) = decoded(&lab.path(&format!("{dest}/normal/images/0000.png")));
        if format == 0 {
            assert_eq!(rgba, FG.repeat(35));
        }
        if format == 6 {
            assert_eq!(rgba[3], FG[3]);
        }
        results.insert(dev, b);
    }
    assert_eq!(results[&362], results[&462]);
}

#[test]
fn explicit_attachment_is_bound_by_name_even_before_the_digits() {
    let lab = Lab::new();
    let label = r#"<Widget Shape="30" Name="label_ref[Date]" Bitmap="图.png" X="90" Y="6"/>"#;
    let digit = r#"<Widget Shape="32" Name="date" Value_Src="1812" BitmapList="图.png|alt.png" Digits="2"/>"#;
    let normal = r#"<Widget Shape="30" Name="other" Bitmap="alt.png"/>"#;
    lab.project(362, "date", &[label, normal, digit].concat());
    let b = lab.build();
    // Resources follow the drawing that owns them. Moving a non-drawing
    // unit declaration across either of these layers must not change the file.
    assert_eq!(u32_field(&b, pos(&b, 0, 0)), 0x02000000);
    assert_eq!(u32_field(&b, pos(&b, 7, 0) + 16), 0x02000001);
    lab.project(362, "date", &[normal, digit, label].concat());
    assert_eq!(b, lab.build());
    assert_eq!(&b[pos(&b, 0, 2)..pos(&b, 0, 2) + 16], &[0; 16]);
    let m = lab.details();
    assert_eq!(m["pages"][0]["records"][2]["type"], "reserved_element");
    let mut bad = b.clone();
    bad[pos(&b, 7, 0) + 16..pos(&b, 7, 0) + 20].fill(0);
    lab.write("no-attachment.face", bad);
    assert!(inspect(&lab.path("no-attachment.face")).is_err());
    for body in [
        [normal, label, ""],
        [label, label, digit],
        [digit, digit, label],
    ] {
        lab.project(362, "date", &body.concat());
        assert!(
            compile(&lab.request())
                .unwrap_err()
                .to_string()
                .contains("_ref")
        );
        assert_eq!(lab.read("out/moon.face"), b);
    }
}

#[test]
fn named_unit_measures_like_an_inline_suffix_even_inside_rows_and_groups() {
    let lab = Lab::new();
    lab.frame("unit.png", 9, 6, FG);
    let label = r#"<Widget Shape="30" Name="unit_ref[Batt]" Bitmap="unit.png"/>"#;
    let run = r#"<Widget Shape="32" Name="batt" Value_Src="@battery" BitmapList="图.png|alt.png" Digits="3"/>"#;
    let inline = run.replace("/>", r#" v:suffix="unit.png"/>"#);
    for format in ["standard", "auto"] {
        let row = |contents: &str| {
            format!(
                r#"<Widget Shape="39" X="6" Spacing="2">{contents}<Widget Shape="30" Bitmap="alt.png"/></Widget>"#
            )
        };
        let build = |body: String| {
            lab.write(
                PROJECT,
                extended_xml(362, &format!(r#"v:format="{format}""#), &body),
            );
            lab.build()
        };
        let a = build(row(&inline));
        let next = lab.details()["pages"][0]["records"][1]["x"]
            .as_i64()
            .unwrap();
        assert_eq!(next, 6 + 3 * 5 + 9 + 2);
        assert_eq!(build(format!("{}{label}", row(run))), a);
        assert_eq!(build(row(&format!("{label}{run}"))), a);
        if format == "auto" {
            let panel = |body: &str| {
                format!(
                    r#"<Widget Shape="34" v:layout="row" Width="176" Height="32">{body}</Widget>"#
                )
            };
            assert_eq!(
                build(panel(&inline)),
                build(panel(&format!("{run}{label}")))
            );
        }
    }
}

#[test]
fn wide_previews_and_sparse_index_defaults_follow_actual_device_profiles() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="31" Name="level" BitmapList="(0):图.png|(50):alt.png|(100):图.png"
                     Index_Src="0841" DefaultIndex="50" Alignment="1"/>"#;
    for (dev, w, h) in [
        (11, 336, 480),
        (365, 390, 450),
        (366, 192, 490),
        (367, 336, 480),
    ] {
        lab.set_preview(w, h);
        lab.project(dev, "batt", body);
        let b = lab.build();
        assert_eq!(&b[pos(&b, 0, 0) + 4..pos(&b, 0, 0) + 8], &[0; 4]);
        let values = pos(&b, 7, 0) + 16;
        assert_eq!(u32_field(&b, values + 4), 50);
    }
    for (dev, w, h) in [(367, 337, 480), (466, 192, 490), (562, 466, 466)] {
        lab.set_preview(w, h);
        lab.project(dev, "batt", body);
        assert!(
            compile(&lab.request())
                .unwrap_err()
                .to_string()
                .contains("预览图")
        );
    }
}

#[test]
fn aod_continues_image_atlas_and_widget_ids() {
    let lab = Lab::new();
    let digits = r#"<Widget Shape="32" Digits="2" Value_Src="1011" BitmapList="图.png"/>"#;
    let body = [STATIC, digits].concat();
    lab.write("src/AOD/images/图.png", png(5, 7, &BG.repeat(35)));
    for (dev, w, h, start) in [(366, 122, 310, 1), (466, 212, 520, 1)] {
        lab.project(dev, "归零", &body);
        lab.set_preview(w, h);
        lab.write(
            "src/AOD/night.fprj",
            xml(dev, "夜", &body).replace(" Bitmap=\"P.PNG\"", ""),
        );
        let b = lab.build();
        for kind in [2, 3, 7] {
            let table = u32_field(&b, 0xb0 + 88 + kind * 8 + 4);
            assert_eq!(u32_field(&b, table), (kind << 24) + start);
        }
        let m = lab.details();
        assert_eq!(m["pages"][1]["records"][0]["target"], 0x02000000 + start);
        assert_eq!(m["pages"][1]["records"][1]["target"], 0x07000000 + start);
    }
}

#[test]
fn explicit_themes_follow_main_and_aod_with_page_local_references() {
    let lab = Lab::new();
    let app = r#"<Widget Shape="34" Name="APP_Lua%2FMain.lua"/>"#;
    lab.write("src/app/Lua/Main.lua", b"return 4");
    for i in 0..132 {
        lab.write(&format!("src/app/asset{i:03}.bin"), [i]);
    }
    lab.write("src/B.fprj", xml(362, "b", &[STATIC, app].concat()));
    lab.write("src/A.fprj", xml(362, "a", &[STATIC, STATIC, app].concat()));
    lab.write("src/unrelated.fprj", b"not an XML project");
    lab.project(362, "default", app);
    assert_eq!(lab.build()[28], 1);
    lab.write("src/AOD/images/图.png", png(2, 2, &BG.repeat(4)));
    lab.write(
        "src/AOD/watch.fprj",
        xml(362, "Night", STATIC).replace(" Bitmap=\"P.PNG\"", ""),
    );
    let source = xml(362, "main", &[app, STATIC].concat()).replace(
        "<FaceProject ",
        r#"<FaceProject xmlns:v="urn:velalab:watchface" v:themes="B.fprj|A.fprj" "#,
    );
    lab.write(PROJECT, &source);
    let b = lab.build();
    assert_eq!(&b[28..32], &[4, 0, 6, 0]);
    let m = lab.details();
    let pages = &m["pages"];
    assert_eq!(pages[0]["records"][0]["target"], 0x05000084);
    assert_eq!(pages[1]["mode"], "aod");
    assert_eq!(pages[2]["mode"], "theme-02");
    assert_eq!(pages[2]["records"][0]["target"], 0x02000002);
    assert_eq!(pages[2]["records"][1]["target"], 0x05000084);
    assert_eq!(pages[3]["records"][2]["target"], 0x05000084);
    for i in [2, 3] {
        let shared = u32_field(&b, 180 + 88 * i + 5 * 8);
        assert_eq!(u32_field(&b, shared + 8), pos(&b, 5, 0));
    }
    lab.cmd(&["unpack", "out/moon.face", "-o", "themes"]);
    for d in ["app", "theme-02/app", "theme-03/app"] {
        assert_eq!(lab.read(&format!("themes/{d}/Lua/Main.lua")), b"return 4");
    }
    for invalid in [
        "",
        "辰.fprj",
        "B.fprj|b.fprj",
        "../B.fprj",
        "absent.fprj",
        "AOD/watch.fprj",
        "B.png",
    ] {
        lab.write(PROJECT, source.replace("B.fprj|A.fprj", invalid));
        assert!(compile(&lab.request()).is_err(), "{invalid}");
    }
    lab.write(PROJECT, &source);
    lab.write("src/B.fprj", xml(466, "B", STATIC));
    assert!(
        compile(&lab.request())
            .unwrap_err()
            .to_string()
            .contains("DeviceType=466")
    );
    assert_eq!(lab.read("out/moon.face"), b);
}

#[test]
fn row_limits_apply_to_encoded_tables_independent_of_group_order() {
    let lab = Lab::new();
    let group = |count| {
        format!(
            r#"<Widget Shape="34" Width="64" Height="24" v:action="timer">{}</Widget>"#,
            r#"<Widget Shape="30" Bitmap="图.png"/>"#.repeat(count)
        )
    };
    let prefix = STATIC.repeat(255);
    let pair = group(2);
    for format in ["auto", "standard"] {
        let source = |body: &str| extended_xml(362, &format!(r#"v:format="{format}""#), body);
        for body in [format!("{pair}{prefix}"), format!("{prefix}{pair}")] {
            lab.write(PROJECT, source(&body));
            if format == "standard" {
                lab.rejected(ID, "布局分组需要");
            } else {
                lab.build();
            }
            let flat = body.replace(r#" v:action="timer""#, "");
            lab.write(PROJECT, source(&flat.replacen(STATIC, "", 1)));
            lab.build();
        }
        if format == "auto" {
            lab.write(PROJECT, source(&group(256)));
            lab.build();
            // 256 members use 25 leaf groups, three parents and a root.
            let report = lab.details();
            assert_eq!(report["pages"][0]["counts"][9], 29);
        }
        lab.write(PROJECT, source(&STATIC.repeat(257)));
        if format == "standard" {
            lab.rejected(ID, "256");
        } else {
            lab.build();
        }
    }
}

#[test]
fn resource_indices_can_wrap_between_pages_but_never_repeat_on_one_page() {
    let lab = Lab::new();
    let root = xml(362, "primary", &STATIC.repeat(150)).replace(
        "<FaceProject ",
        r#"<FaceProject xmlns:v="urn:velalab:watchface" v:themes="Blue.fprj" "#,
    );
    lab.write(PROJECT, root);
    lab.write("src/Blue.fprj", xml(362, "blue", &STATIC.repeat(150)));
    let b = lab.build();
    assert_eq!(&b[28..32], &[2, 0, 2, 0]);
    let m = lab.details();
    let rec = &m["pages"][1]["records"];
    assert_eq!(rec[0]["target"], 0x02000096);
    assert_eq!(rec[105]["target"], 0x020000ff);
    assert_eq!(rec[106]["target"], 0x02000000);
    lab.project(362, "ok", &STATIC.repeat(256));
    let good = lab.build();
    lab.project(362, "too many", &STATIC.repeat(257));
    let error = compile(&lab.request()).unwrap_err().to_string();
    assert!(error.contains("256") && error.contains("257"), "{error}");
    assert_eq!(lab.read("out/moon.face"), good);
}

#[test]
fn standard_theme_count_uses_the_whole_byte_and_stops_before_wrap() {
    let lab = Lab::new();
    lab.set_preview(432, 514);
    lab.write("src/AOD/sleep.fprj", xml(565, "AOD", STATIC));
    lab.write("src/AOD/images/图.png", png(5, 7, &FG.repeat(35)));
    let mut names = Vec::new();
    for i in 2..=255 {
        let name = format!("style-{i}.fprj");
        lab.write(
            &format!("src/{name}"),
            xml(565, "Style", &STATIC.replace("-14", &i.to_string())),
        );
        names.push(name);
        if matches!(i, 82 | 254 | 255) {
            lab.write(
                PROJECT,
                extended_xml(565, &format!(r#"v:themes="{}""#, names.join("|")), STATIC),
            );
            if i < 255 {
                let b = lab.build();
                assert_eq!(&b[28..32], &[i as u8 + 1, 0, 6, 0]);
                let row = u32_field(&b, 0xb4 + i * 88);
                let off = u32_field(&b, row + 8);
                assert_eq!(&b[off + 4..off + 6], &(i as u16).to_le_bytes());
            } else {
                lab.rejected(ID, "255 页");
                assert_eq!(lab.read("out/moon.face")[28], 255);
            }
        }
    }
}

#[test]
fn flattened_containers_and_three_clock_hands_advance_one_row_cell_each() {
    let lab = Lab::new();
    let clock = HANDS.replace(r#"X="5""#, r#"X="0""#);
    let group = r#"<Widget Shape="34" Width="29" Y="3"><Widget Shape="30" X="1" Bitmap="图.png"/><Widget Shape="30" X="12" Bitmap="alt.png"/></Widget>"#;
    let row = format!(
        r#"<Widget Shape="39" X="7" Y="6" Spacing="4">{clock}{group}<Widget Shape="30" Bitmap="图.png"/></Widget>"#
    );
    lab.project(362, "Mixed", &row);
    let layered = lab.build();
    let explicit = format!(
        r#"{}{}<Widget Shape="30" Bitmap="图.png" X="125" Y="6"/>"#,
        clock.replace(r#"X="0" Y="-6""#, r#"X="7" Y="0""#),
        group.replace(r#"Y="3""#, r#"X="92" Y="9""#)
    );
    lab.project(362, "Mixed", &explicit);
    assert_eq!(layered, lab.build());
    lab.project(362, "Mixed", &row.replace(r#"Width="29""#, ""));
    lab.rejected(ID, "Width");
}

#[test]
fn easyface_styles_are_discovered_by_title_id_and_device_but_never_by_canvas_alone() {
    let lab = Lab::new();
    let project = |x: &str| xml(362, "Moon", &STATIC.replace("-14", x));
    lab.write(PROJECT, project("0"));
    lab.write("src/B.FPRJ", project("2"));
    lab.write("src/a.fprj", project("1"));
    lab.write("src/other-id.fprj", project("3").replace("0317", "0318"));
    lab.write("src/other-device.fprj", xml(462, "Moon", STATIC));
    lab.write("src/unrelated.fprj", xml(362, "Sun", STATIC));
    lab.write("src/draft.fprj", b"unfinished");
    lab.write("src/AOD/images/图.png", png(2, 2, &BG.repeat(4)));
    lab.write("src/AOD/night.fprj", project("9"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(lab.path(PROJECT), lab.path("src/link.fprj")).unwrap();
    let automatic = lab.build();
    let positions = |m: &Value| {
        m["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["records"][0]["x"].as_i64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(positions(&lab.details()), [0, 9, 1, 2]);
    let with_list = |list: &str| {
        project("0").replace(
            "<FaceProject ",
            &format!(r#"<FaceProject xmlns:v="urn:velalab:watchface" v:themes="{list}" "#),
        )
    };
    lab.write(PROJECT, with_list("a.fprj|B.FPRJ"));
    assert_eq!(lab.build(), automatic);
    lab.write(PROJECT, with_list("B.FPRJ|a.fprj"));
    lab.build();
    assert_eq!(positions(&lab.details()), [0, 9, 2, 1]);
    lab.write(PROJECT, with_list("none"));
    lab.build();
    assert_eq!(positions(&lab.details()), [0, 9]);
    lab.write(PROJECT, project("0"));
    lab.write("src/B.FPRJ", project("2").replace("图.png", "missing.png"));
    lab.rejected(ID, "missing.png");
}
