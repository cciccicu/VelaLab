use super::*;

#[test]
fn new_profiles_keep_action_and_image_encodings_separate() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="30" Name="btn_[launcher]_RGBA" Width="30" Height="29" Bitmap="图.png"/>
                  <Widget Shape="30" Name="btn_[weather]_RGBA" Width="30" Height="29" Bitmap="图.png"/>"#;
    for (dev, w, h) in [
        (562, 480, 480),
        (565, 432, 514),
        (567, 230, 328),
        (567, 336, 480),
        (362, 464, 464),
        (462, 464, 464),
        (466, 212, 520),
    ] {
        lab.set_preview(w, h);
        lab.project(dev, "按钮", body);
        let b = lab.build();
        let image = pos(&b, 2, 0);
        let button = pos(&b, 9, 0);
        assert_eq!(&b[image..image + 4], &[0, 4, 0, 0]);
        assert_eq!(&b[button..button + 4], b"tap\0");
        assert_eq!(&b[button + 40..button + 44], &[1, 0, 0x13, 0x10]);
        assert_eq!(u32_field(&b, button + 48), 0x0200_0000);
        assert_eq!(&b[button + 52..button + 56], &[29, 0, 30, 0]);
        assert_eq!(u32_field(&b, pos(&b, 9, 1) + 40), 0x1213_0001);
        let thumb = u32_field(&b, 32);
        assert_eq!(&b[thumb..thumb + 2], &[0, 4]);
        assert!(u32_field(&b, image + 8) < 5 * 7 * 4);
    }
    // A 16-bit native image disappears entirely on Band 10 and 11,
    // while Band 9 decodes 32-bit truecolor as noise.
    for (device, w, h, format) in [(366, 192, 490, 6), (466, 212, 520, 0), (567, 336, 480, 0)] {
        lab.set_preview(w, h);
        for (scheme, compression) in [("truecolor-raw", 0), ("truecolor-rle", 4)] {
            lab.write(
                PROJECT,
                extended_xml(device, &format!(r#"v:format="{scheme}""#), STATIC),
            );
            let b = lab.build();
            for off in [pos(&b, 2, 0), u32_field(&b, 32)] {
                assert_eq!(&b[off..off + 2], &[format, compression]);
            }
        }
    }
}

#[test]
fn s5_layout_and_editor_cover_are_distinct_and_must_be_explicit() {
    use velalab_watchface::{compile_for_target, resolve_target, target_capabilities, targets};
    let all = targets().unwrap();
    assert_eq!(all.len(), velalab_watchface::catalog::TARGETS.len());
    for t in velalab_watchface::catalog::TARGETS {
        let caps = target_capabilities(t).unwrap();
        assert_eq!(caps.id, t.id);
        assert_eq!(caps.model_numbers, t.model_numbers);
        assert_eq!(
            caps.declared_layouts.len(),
            usize::from(matches!(t.id, "xmws541" | "xmrw6"))
        );
    }
    let lab = Lab::new();
    lab.set_preview(480, 480);
    let build_for = |id| compile_for_target(&lab.request(), resolve_target(id).unwrap());
    lab.project(562, "Caliber", STATIC);
    let normal = build_for("xmws5").unwrap();
    let reference = fs::read(normal.path).unwrap();
    assert!(
        build_for("xmws541")
            .unwrap_err()
            .to_string()
            .contains("v:canvas")
    );
    let project = extended_xml(562, r#"v:canvas="466x466""#, STATIC);
    lab.write(PROJECT, &project);
    lab.rejected(ID, "--target");
    assert!(build_for("xmws5").is_err());
    let artifact = build_for("xmws541").unwrap();
    assert_eq!(artifact.target.as_deref(), Some("xmws541"));
    assert_eq!(artifact.device_type, Some(562));
    let small = fs::read(artifact.path).unwrap();
    // The compiler must never rescale either the supplied cover or the art.
    assert_eq!(&small[168..], &reference[168..]);
    lab.write("src/AOD/Night.fprj", project.replace("466x466", "480x480"));
    assert!(
        build_for("xmws541")
            .unwrap_err()
            .to_string()
            .contains("v:canvas")
    );
}

#[test]
fn indexed_pages_reserve_overlay_and_name_before_the_first_record() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    let pixels = (0u32..1027)
        .flat_map(|i| {
            let v = if (305..603).contains(&i) {
                97
            } else {
                (i % 256) as u8
            };
            [v, !v, v.wrapping_add(5), v]
        })
        .collect::<Vec<_>>();
    lab.write("src/images/curve.png", png(79, 13, &pixels));
    let body = r#"<Widget Shape="30" Bitmap="curve.png" X="5"/>
        <Widget Shape="31" Index_Src="3031" BitmapList="curve.png|curve.png"/>
        <Widget Shape="31" Index_Src="3031" BitmapList="(0):curve.png|(88):curve.png"/>
        <Widget Shape="32" Digits="2" Value_Src="0811" BitmapList="图.png|alt.png"/>"#;
    lab.write(PROJECT, extended_xml(567, r#"v:format="i8-rle""#, body));
    let b = lab.build();
    let (el, img, list) = (pos(&b, 0, 0), pos(&b, 2, 0), pos(&b, 3, 0));
    assert_eq!(u32_field(&b, 20), 65536);
    assert_eq!(u32_field(&b, 180), 168 + 160);
    assert_eq!(&b[168 + 88..168 + 94], "望月".as_bytes());
    assert_eq!(u32_field(&b, 168 + 152), 0, "no foreground overlay");
    assert_eq!(&b[el + 8..el + 16], &[0; 8]);
    assert_eq!(&b[img..img + 4], &[0x10, 4, 0, 0]);
    assert_eq!(u32_field(&b, img + 16), ((1024 + 1027) << 4) | 1);
    let seq = pos(&b, 7, 0);
    assert_eq!(b[seq + 3], 0x20);
    assert_eq!(u32_field(&b, row(&b, 7, 0) + 12), 16);
    assert!(u32_field(&b, row(&b, 7, 1) + 12) > 16);
    let num = pos(&b, 7, 2);
    assert_eq!(&b[num + 6..num + 8], &1000u16.to_le_bytes());
    lab.cmd(&["unpack", "out/moon.face", "-o", "compact"]);
    for path in [format!("{img:08x}"), format!("{list:08x}/001")] {
        assert_eq!(
            decoded(&lab.path(&format!("compact/media/{path}.png"))).2,
            pixels
        );
    }
    for at in [
        168 + 152,
        168 + 156,
        el + 8,
        el + 12,
        img + 16,
        img + 12,
        list + 12,
    ] {
        let mut bad = b.clone();
        bad[at] ^= 1;
        lab.write("invalid.face", bad);
        assert!(inspect(&lab.path("invalid.face")).is_err(), "offset {at}");
    }
    lab.write("src/AOD/test.fprj", xml(567, "", STATIC));
    lab.write("src/AOD/images/图.png", png(5, 7, &BG.repeat(35)));
    lab.write("src/second.fprj", xml(567, "第二种", STATIC));
    lab.write(
        PROJECT,
        extended_xml(567, r#"v:format="i8-raw" v:themes="second.fprj""#, body),
    );
    let b = lab.build();
    assert_eq!(u32_field(&b, 180), 168 + 4 * 160);
    let m = lab.details();
    assert_eq!(m["page_flags"], 6);
    assert_eq!(m["pages"][1]["mode"], "aod");
    assert_eq!(m["pages"][2]["theme"]["name"], "第二种");
    assert_eq!(m["pages"][2]["theme"]["preview"]["compression"], 0);
    assert_eq!(m["pages"][3]["theme"]["name"], "第二种");
    assert_eq!(m["pages"][3]["theme"]["flags"], 1);
    assert_eq!(
        m["pages"][3]["records"][1]["offset"],
        m["pages"][1]["records"][1]["offset"]
    );
}

#[test]
fn a_sparse_atlas_accepts_an_editor_value_between_ordered_thresholds() {
    let lab = Lab::new();
    let body = r#"<Widget Shape="31" Index_Src="0822" DefaultIndex="100"
        BitmapList="(50):图.png|(95):alt.png|(102):图.png|(200):alt.png"/>"#;
    lab.project(362, "Pulse", body);
    let bytes = lab.build();
    let widget = pos(&bytes, 7, 0);
    assert_eq!(
        (0..4)
            .map(|i| u32_field(&bytes, widget + 16 + 4 * i))
            .collect::<Vec<_>>(),
        vec![50, 95, 102, 200]
    );
    lab.project(362, "Pulse", &body.replace("100", "95"));
    assert_eq!(lab.build(), bytes);
    for bad in [
        body.replace("100", "201"),
        body.replace("100", "48"),
        body.replace("(95)", "(109)"),
    ] {
        lab.project(362, "Pulse", &bad);
        lab.rejected(ID, "DefaultIndex");
    }
}

#[test]
fn indexed_style_tail_is_contiguous_even_when_controls_match() {
    let lab = Lab::new();
    let controls = r#"<Widget Shape="27" X="23" Y="37" Width="68" Height="59" SecondHand_Image="图.png" SecondImage_rotate_xc="3" SecondImage_rotate_yc="7"/>
        <Widget Shape="31" Name="anim_spark[0@250]" BitmapList="图.png|alt.png"/>
        <Widget Shape="30" Name="btn_[timer]" Width="5" Height="7" Bitmap="图.png"/>"#;
    lab.write(
        PROJECT,
        extended_xml(
            362,
            r#"v:version="68097" v:format="i8-rle" v:themes="warm.fprj""#,
            controls,
        ),
    );
    lab.write("src/warm.fprj", xml(362, "暖色", controls));
    let mut req = lab.request();
    req.watchface_id = "009217364401".into();
    let result = compile(&req).unwrap();
    assert_eq!(result.version_code, 68097);
    let data = lab.read("out/moon.face");
    assert_eq!(&data[40..52], b"009217364401");
    let first = pos(&data, 0, 0);
    assert_eq!(&data[first + 4..first + 8], &[54, 0, 59, 0]);
    let table = u32_field(&data, 180 + 160);
    let second = u32_field(&data, table + 8);
    for i in 0..3 {
        assert_eq!(u32_field(&data, table + 16 * i + 8), second + 16 * i);
    }
    assert_ne!(first, second);
    lab.write(
        "src/warm.fprj",
        extended_xml(362, r#"v:version="2""#, controls),
    );
    lab.rejected(ID, "仅主工程");
}

#[test]
fn automatic_textures_keep_gradients_and_pick_one_format_for_an_entire_atlas() {
    let lab = Lab::new();
    // 1024 distinct RGBA values vs. a high-frequency 4-color pattern.
    let full = (0u16..1024)
        .flat_map(|n| [n as u8, (n >> 8) as u8, 62, 218])
        .collect::<Vec<_>>();
    let limited = (0u16..1024)
        .flat_map(|n| [(n % 4) as u8, 40, 96, 200])
        .collect::<Vec<_>>();
    for (name, pixels) in [("many", &full), ("few", &limited)] {
        lab.write(&format!("src/images/{name}.png"), png(32, 32, pixels));
    }
    let body = r#"<Widget Shape="30" Bitmap="many.png"/>
                <Widget Shape="30" Bitmap="few.png"/>
                <Widget Shape="31" Index_Src="@second_ones" BitmapList="few.png|many.png"/>"#;
    for (dev, w, h, native) in [(466, 212, 520, 0), (366, 192, 490, 6)] {
        lab.set_preview(w, h);
        lab.write(PROJECT, extended_xml(dev, r#"v:format="auto""#, body));
        let face = lab.build();
        assert_eq!(face, lab.build());
        let gradient = pos(&face, 2, 0);
        let limited_image = pos(&face, 2, 1);
        let animation = pos(&face, 3, 0);
        // A high-frequency BGRA gradient expands with RLE. The atlas
        // follows the combined cost, even if individual frames differ.
        let compression = if native == 0 { 0 } else { 4 };
        assert_eq!(&face[gradient..gradient + 2], &[native, compression]);
        assert_eq!(&face[limited_image..limited_image + 2], &[16, 4]);
        assert_eq!(
            &face[animation..animation + 4],
            &[native, 2, compression, 0]
        );
        let export = format!("auto-{dev}");
        lab.cmd(&["unpack", "out/moon.face", "-o", &export]);
        let img = |at: usize, suffix: &str| {
            decoded(&lab.path(&format!("{export}/media/{at:08x}{suffix}.png"))).2
        };
        assert_eq!(img(limited_image, ""), limited);
        if native == 0 {
            assert_eq!(img(gradient, ""), full);
            assert_eq!(img(animation, "/000"), limited);
            assert_eq!(img(animation, "/001"), full);
        }
    }
}

#[test]
fn a_hit_area_needs_no_artwork_and_keeps_non_square_bounds() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let hit = r#"<Widget Shape="34" v:action="timer" X="25" Y="308" Width="162" Height="45"/>"#;
    let equivalent = r#"<Widget Shape="44" Name="btn_tap[timer]" Color="000000" Alpha="0" X="25" Y="308" Width="4" Height="4"/>"#;
    for format in ["standard", "auto"] {
        let project = |body| extended_xml(466, &format!(r#"v:format="{format}""#), body);
        lab.write(PROJECT, project(hit));
        let data = lab.build();
        let button = pos(&data, 9, 0);
        assert_eq!(u32_field(&data, button + 40), 0x1263_0001);
        assert_eq!(&data[button + 52..button + 56], &[45, 0, 162, 0]);
        let pixel = pos(&data, 2, 0);
        assert_eq!(&data[pixel + 4..pixel + 8], &[4, 0, 4, 0]);
        lab.write(PROJECT, project(equivalent));
        let mut small = lab.build();
        small[button + 52..button + 56].copy_from_slice(&[45, 0, 162, 0]);
        assert_eq!(data, small);
        lab.write(PROJECT, project(&hit.replace(r#" Height="45""#, "")));
        lab.rejected(ID, "Height");
    }
}

#[test]
fn system_and_workout_shortcuts_use_different_fields_even_in_standard_faces() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let hits = r#"<Widget Shape="34" v:action="workout" Width="40" Height="14"/>
        <Widget Shape="34" v:action="workout:walk" Width="50" Height="15" Y="14"/>"#;
    lab.write(PROJECT, extended_xml(466, "", hits));
    let b = lab.build();
    let (list, walk) = (pos(&b, 9, 0), pos(&b, 9, 1));
    assert_eq!(u32_field(&b, list + 40), 0x10f3_0001);
    assert_eq!(u32_field(&b, walk + 40), 0x30f3_0001);
    assert_eq!(u32_field(&b, walk + 52), 50 << 16 | 15);
    assert_eq!(u32_field(&b, walk + 56), 2);
    assert_eq!(u32_field(&b, row(&b, 9, 1) + 12), 60);
    lab.write(PROJECT, extended_xml(366, "", hits));
    lab.rejected(ID, "运动列表");
    lab.write(
        PROJECT,
        extended_xml(466, "", &hits.replace(":walk", ":abc")),
    );
    lab.rejected(ID, "运动项目");
}

#[test]
fn app_shortcuts_have_a_case_sensitive_padded_name_after_any_other_fields() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let body = r#"<Widget Shape="30" Name="Btn_icon[App:org.vela.KeyTrial]_RGBA" Bitmap="图.png" Width="28" Height="18"/>
        <Widget Shape="34" v:options="1" Y="20">
          <Widget Shape="34" Name="Math" v:thumbnail="图.png" v:layout="row" v:action="app:com.vela.calculator" Width="75" Height="14">
            <Widget Shape="30" Bitmap="图.png"/>
          </Widget>
          <Widget Shape="34" Name="Walk" v:thumbnail="图.png" v:action="workout:walk" Width="75" Height="14">
            <Widget Shape="30" Bitmap="图.png"/>
          </Widget>
        </Widget>"#;
    let project = extended_xml(466, r#"v:format="auto""#, body);
    lab.write(PROJECT, &project);
    lab.rejected(ID, "--target");
    let build_for = |id| compile_for_target(&lab.request(), resolve_target(id).unwrap());
    assert!(
        build_for("xmb10")
            .unwrap_err()
            .to_string()
            .contains("快应用")
    );
    let b = fs::read(build_for("xmb11").unwrap().path).unwrap();
    assert_eq!(u32_field(&b, 16), 0x900);
    let (key, math, walk) = (pos(&b, 9, 0), pos(&b, 9, 1), pos(&b, 9, 2));
    assert_eq!(u32_field(&b, key + 40), 0x1ff3_0001);
    assert_eq!(u32_field(&b, key + 60), 20);
    assert_eq!(&b[key + 64..key + 84], b"org.vela.KeyTrial\0\0\0");
    assert_eq!(u32_field(&b, math + 40), 0x5ff7_0001);
    assert_eq!(u32_field(&b, math + 60), 75 << 16 | 14);
    assert_eq!(u32_field(&b, math + 68), 20);
    assert_eq!(&b[math + 72..math + 92], b"com.vela.calculator\0");
    assert_eq!(u32_field(&b, walk + 40), 0x30f7_0001);
    assert_eq!(u32_field(&b, walk + 64), 2);
    for bad in [
        "app:local",
        "app:org..test",
        "app:org/path.lab",
        &format!("app:test.{}", "a".repeat(251)),
    ] {
        lab.write(PROJECT, project.replace("App:org.vela.KeyTrial", bad));
        lab.rejected(ID, "安装包名");
    }
    lab.write(PROJECT, project.replace("auto", "standard"));
    assert!(
        build_for("xmb11")
            .unwrap_err()
            .to_string()
            .contains("v:format")
    );
}

#[test]
fn a_lua_button_can_own_the_only_entry_and_must_reference_a_script() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/app/lua/00.bin", "opaque");
    lab.write("src/app/lua/Stop.lua", "return 1");
    let hit = r#"<Widget Shape="34" v:action="lua:lua/Stop.lua" Width="132" Height="40" Y="52"/>"#;
    let run = |id| compile_for_target(&lab.request(), resolve_target(id).unwrap());
    for attr in ["", r#"v:format="auto""#] {
        lab.write(PROJECT, extended_xml(466, attr, hit));
        lab.rejected(ID, "--target");
        let reason = run("xmb11").unwrap_err().to_string();
        assert!(reason.contains("Lua"), "{reason}");
        run("xmb10").unwrap();
        let mut bytes = lab.read("out/moon.face");
        run("xmb10nfc").unwrap();
        assert!(lab.read("out/moon.face") == bytes);
        let group = pos(&bytes, 9, 0);
        assert_eq!(u32_field(&bytes, group + 40), 0x3383_0001);
        assert_eq!(u32_field(&bytes, group + 56), 0x0500_0001);
        bytes[group + 56] = 0;
        lab.write("invalid.face", &bytes);
        assert!(lab.err(&["inspect", "invalid.face"]).contains(".lua"));
    }
    lab.write(
        PROJECT,
        extended_xml(466, "", &hit.replace("Stop.lua", "stop.lua")),
    );
    let err = run("xmb10").unwrap_err().to_string();
    assert!(err.contains("找不到入口 lua/stop.lua"), "{err}");
    lab.write(
        PROJECT,
        extended_xml(466, "", &hit.replace("Stop.lua", "../bad.lua")),
    );
    lab.rejected(ID, "路径");
}

#[test]
fn charging_visibility_and_shape_follow_the_declared_profile() {
    use velalab_watchface::{ScreenShape, compile_for_target, resolve_target, target_capabilities};
    for (id, shape) in [
        ("xmb9", ScreenShape::Pill),
        ("xmb10", ScreenShape::Pill),
        ("xmb10nfc", ScreenShape::Pill),
        ("xmb11", ScreenShape::Pill),
        ("xmb11nfc", ScreenShape::Pill),
        ("xmb9p", ScreenShape::RoundedRect),
        ("xmb10p", ScreenShape::RoundedRect),
        ("xmws4", ScreenShape::Round),
    ] {
        let t = resolve_target(id).unwrap();
        let profile = target_capabilities(t).unwrap().profile;
        assert_eq!(profile.shape, shape);
        assert!(profile.charging_visibility);
        let lab = Lab::new();
        let (w, h) = profile.preview_sizes[0];
        lab.set_preview(w.into(), h.into());
        lab.project(
            profile.device_type,
            "Charge",
            r#"<Widget Shape="30" Bitmap="图.png" Visible_Src="@charging"/>"#,
        );
        for built in [
            compile(&lab.request()),
            compile_for_target(&lab.request(), t),
        ] {
            built.unwrap();
            assert!(
                lab.details()["pages"][0]["records"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["source"] == "1041")
            );
        }
    }
}

#[test]
fn explicit_watch6_reuses_the_watch5_editor_but_uses_watch6_lua_capabilities() {
    use velalab_watchface::{compile_for_target, project_targets, resolve_target};
    let lab = Lab::new();
    lab.set_preview(432, 514);
    lab.write("src/app/lua/main.lua", "return 1");
    lab.project(465, "Calendar", LUA);
    let req = lab.request();
    let targets = project_targets(&req.project)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect::<Vec<_>>();
    assert_eq!(targets, ["xmrw5", "xmrw5xring", "xmrw6"]);
    lab.rejected(ID, "--target xmrw6");
    assert!(compile_for_target(&req, resolve_target("xmrw5").unwrap()).is_err());
    let selected = compile_for_target(&req, resolve_target("xmrw6").unwrap()).unwrap();
    assert_eq!(selected.device_type, Some(465));
    let bytes = lab.read("out/moon.face");
    lab.project(565, "Calendar", LUA);
    assert_eq!(lab.build(), bytes);
}

#[test]
fn pro_band_aod_can_share_native_artwork_without_switching_the_output_profile() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    lab.set_preview(230, 328);
    let path = "src/AOD/night.fprj";
    lab.write("src/AOD/images/图.png", png(5, 7, &FG.repeat(35)));
    for (device, id) in [(11, "xmb8p"), (567, "xmb10p")] {
        lab.project(device, "Orbit", STATIC);
        lab.write(path, xml(367, "Night", STATIC));
        compile_for_target(&lab.request(), resolve_target(id).unwrap()).unwrap();
        let shared = lab.read("out/moon.face");
        lab.write(path, xml(device, "Night", STATIC));
        assert_eq!(lab.build(), shared);
        lab.write(path, xml(367, "Night", LUA));
        lab.rejected(ID, "跨机型");
    }
}

#[test]
fn bitmap_buttons_use_the_picture_for_missing_dimensions() {
    let lab = Lab::new();
    lab.project(
        362,
        "按钮",
        r#"<Widget Shape="30" Name="btn_t[timer]" Width="56" Bitmap="图.png"/>"#,
    );
    let b = lab.build();
    let button = pos(&b, 9, 0);
    assert_eq!(&b[button + 52..button + 56], &[7, 0, 56, 0]);
}

#[test]
fn band9_rgb565_rounds_like_firmware_palette_conversion_at_every_level() {
    let lab = Lab::new();
    lab.set_preview(192, 490);
    let ramp: Vec<_> = (0..=u8::MAX)
        .flat_map(|x| [x, 255 - x, x.wrapping_mul(19), x])
        .collect();
    lab.write("src/images/图.png", png(128, 2, &ramp));
    for mode in ["truecolor-raw", "truecolor-rle"] {
        lab.write(
            PROJECT,
            extended_xml(366, &format!(r#"v:format="{mode}""#), STATIC),
        );
        let bytes = lab.build();
        let offset = pos(&bytes, 2, 0);
        assert_eq!(bytes[offset], 6);
        lab.cmd(&["unpack", "out/moon.face", "-o", mode]);
        let (_, _, rgba) = decoded(&lab.path(&format!("{mode}/normal/images/0000.png")));
        for (i, (input, displayed)) in ramp
            .as_chunks::<4>()
            .0
            .iter()
            .zip(rgba.as_chunks::<4>().0)
            .enumerate()
        {
            let level = |v: u8, max: f64| (f64::from(v) * max / 255.).round() as u16;
            let r = level(input[0], 31.);
            let g = level(input[1], 63.);
            let b = level(input[2], 31.);
            if mode == "truecolor-raw" {
                let p = offset + 12 + i * 3;
                assert_eq!(
                    u16::from_le_bytes([bytes[p], bytes[p + 1]]),
                    r << 11 | g << 5 | b
                );
            }
            assert_eq!(level(displayed[0], 31.), r);
            assert_eq!(level(displayed[1], 63.), g);
            assert_eq!(level(displayed[2], 31.), b);
            assert_eq!(displayed[3], input[3]);
        }
        assert_eq!(ramp.len(), rgba.len());
    }
}
