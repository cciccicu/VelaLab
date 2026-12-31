use super::*;
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::FileOptions};

#[test]
fn two_entry_points_and_an_opaque_resource_are_rebuilt_sorted_and_extractable() {
    let lab = Lab::new();
    let body = [
        STATIC,
        LUA,
        r#"<Widget Shape="34" Name="app_lua%2F%C3%A9.lua" Y="16"/>"#,
    ]
    .concat();
    lab.project(362, "月与潮", &body);
    let script = "local t = 30\nreturn t\n";
    lab.write("src/app/lua/é.lua", "return '星'");
    lab.write("src/app/lua/main.lua", script);
    lab.write("src/app/a/光.bin", [0, 255, 0, 4, 18, 67, 5]);
    lab.write("src/ignored.txt", "not an app asset");
    let b = lab.build();
    assert_eq!(u32_field(&b, pos(&b, 0, 1)), 0x05000001);
    assert_eq!(u32_field(&b, pos(&b, 0, 2)), 0x05000002);
    let asset = pos(&b, 5, 0);
    assert_eq!(&b[asset..asset + 4], &[7, 0, 0, 9]);
    assert_eq!(&b[asset + 20..asset + 29], "a/光.bin".as_bytes());
    let main = pos(&b, 5, 1);
    assert_eq!(&b[main + 20..main + 32], b"lua/main.lua");
    assert_eq!(&b[main + 32..main + 32 + script.len()], script.as_bytes());
    let m = lab.details();
    assert_eq!(
        m["pages"][0]["counts"],
        json!([3, 0, 1, 0, 0, 3, 0, 0, 0, 0])
    );
    assert_eq!(m["pages"][0]["records"][1]["y"], -8);

    let output = lab.cmd(&[
        "compile",
        "--project",
        PROJECT,
        "--id",
        ID,
        "--output-dir",
        "pair",
        "--pretty",
    ]);
    assert_eq!(output["face"]["bytes"], b.len());
    assert_eq!(output["face"]["device_type"], 362);
    assert_eq!(lab.read("pair/辰.face"), b);
    assert_eq!(lab.read("pair/resource.bin"), b);
    assert!(
        lab.err(&["compile", "-p", PROJECT, "--id", ID, "--output-dir", "pair"])
            .contains("已存在")
    );
    assert_eq!(lab.read("pair/resource.bin"), b);
    lab.cmd(&["unpack", "pair/resource.bin", "-o", "files"]);
    let manifest: Value = serde_json::from_slice(&lab.read("files/manifest.json")).unwrap();
    assert_eq!(m, manifest);
    for name in ["lua/main.lua", "lua/é.lua", "a/光.bin"] {
        assert_eq!(
            lab.read(&format!("src/app/{name}")),
            lab.read(&format!("files/app/{name}"))
        );
    }
    assert!(!lab.path("files/ignored.txt").exists());
    assert!(
        lab.err(&["unpack", "out/moon.face", "-o", "files"])
            .contains("已存在")
    );

    lab.write("src/app/lua/main.lua", script.replace("30", "37"));
    let revised = lab.build();
    assert_eq!(
        changed(&b, &revised),
        vec![main + 32 + script.find("30").unwrap() + 1]
    );
    lab.write("src/app/lua/main.lua", "-- 长度改变\nreturn '下一页'\n");
    let larger = lab.build();
    assert!(u32_field(&larger, 32) > u32_field(&b, 32));
    assert!(pos(&larger, 5, 2) > pos(&b, 5, 2));
    lab.write("src/app/lua/main.lua", script);
    assert_eq!(lab.build(), b);
}

#[test]
fn rive_entry_needs_a_compatible_target_and_header_and_keeps_the_app_bytes() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    let animation = r#"<Widget Shape="34" Name="app_wave.riv"/>"#;
    lab.project(462, "Wave", &format!("{animation}{LUA}"));
    lab.write("src/app/lua/main.lua", "return 1");
    // Header validation and lossless embedding only. The actual animation
    // in the Drift project exercises playback on the watch.
    let bytes = b"RIVE\x07\x01\x00\x00\x01\x00\x00\x00";
    lab.write("src/app/wave.riv", bytes);
    lab.rejected(ID, "--target");
    let build_for = |id| compile_for_target(&lab.request(), resolve_target(id).unwrap());
    assert!(build_for("xmws4").unwrap_err().to_string().contains("Rive"));
    build_for("xmws541").unwrap();
    lab.cmd(&["unpack", "out/moon.face", "-o", "files"]);
    assert_eq!(lab.read("files/app/wave.riv"), bytes);
    assert_eq!(lab.read("files/app/lua/main.lua"), b"return 1");
    let compiled = lab.read("out/moon.face");
    lab.write("src/app/wave.riv", b"RIVE\x07\x02\x00\x00\x01\x00\x00\x00");
    let error = build_for("xmws541").unwrap_err().to_string();
    assert!(
        error.contains("wave.riv") && error.contains("7.1"),
        "{error}"
    );
    assert_eq!(lab.read("out/moon.face"), compiled);
}

#[test]
fn app_order_is_independent_of_file_creation_order() {
    let a = Lab::new();
    let b = Lab::new();
    let files = [
        "z.bin",
        "lua/main.lua",
        "B.txt",
        "a/large.bin",
        "other/script.lua",
    ];
    for lab in [&a, &b] {
        lab.project(362, "稳定", LUA);
    }
    for f in files {
        a.write(&format!("src/app/{f}"), f);
    }
    for f in files.into_iter().rev() {
        b.write(&format!("src/app/{f}"), f);
    }
    let large = (0..70001).map(|i| (i * 17) as u8).collect::<Vec<_>>();
    for lab in [&a, &b] {
        lab.write("src/app/a/large.bin", &large);
    }
    let out = a.build();
    assert_eq!(out, b.build());
    let pos = pos(&out, 5, 2);
    assert_eq!(u32_field(&out, pos) & 0xff_ffff, large.len());
    let m = a.details();
    let order = m["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["path"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            "B.txt",
            "z.bin",
            "a/large.bin",
            "lua/main.lua",
            "other/script.lua",
        ]
    );
}

pub(super) fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (i, &(name, data)) in entries.iter().enumerate() {
        let method = if i % 2 == 0 {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        writer
            .start_file(name, FileOptions::default().compression_method(method))
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn distribution_layer_is_explicit_and_ignored_members_are_never_written() {
    let lab = Lab::new();
    let b = lab.build();
    let desc = format!("<theme><_id>{ID}</_id></theme>");
    let manifest = format!(r#"<manifest id="{ID}"/>"#);
    for (i, (meta, body, file)) in [
        ("description.xml", desc.as_bytes(), "resource.bin"),
        (
            "resources/manifest.xml",
            manifest.as_bytes(),
            "resources/resource.bin",
        ),
    ]
    .iter()
    .copied()
    .enumerate()
    {
        let dst = format!("album{i}");
        lab.write(
            "album.zip",
            zip(&[(file, &b), (meta, body), ("extra.bin", b"ignore")]),
        );
        assert!(
            inspect(&lab.path("album.zip"))
                .unwrap_err()
                .to_string()
                .contains("ZIP")
        );
        let m = lab.cmd(&["inspect", "album.zip", "--package", "--details"]);
        assert_eq!(m["kind"], "distribution");
        assert_eq!(m["runtime"]["watchface_id"], ID);
        assert_eq!(m["package"]["runtime_path"], file);
        lab.cmd(&["unpack", "album.zip", "--package", "-o", &dst]);
        assert_eq!(lab.read(&format!("{dst}/resource.bin")), b);
        assert!(!lab.path(&format!("{dst}/extra.bin")).exists());
    }
    assert!(
        lab.err(&["inspect", "out/moon.face", "--package"])
            .contains("ZIP")
    );
    for archive in [
        zip(&[("resource.bin", &b)]),
        zip(&[("description.xml", desc.as_bytes())]),
        zip(&[
            ("resource.bin", &b),
            ("description.xml", b"<t><id>2</id></t>"),
        ]),
        zip(&[
            ("resource.bin", &b),
            ("resources/manifest.xml", b"<m id='4'/>"),
        ]),
        zip(&[
            ("resource.bin", &b),
            ("description.xml", b"<t/>"),
            ("resources/resource.bin", &b),
        ]),
        zip(&[
            ("resource.bin", &b),
            ("description.xml", b"<t/>"),
            ("../bad", b"bad"),
        ]),
        zip(&[
            ("resource.bin", &b),
            ("description.xml", b"<t"),
            ("else", b"bad"),
        ]),
        zip(&[
            ("resource.bin", &b),
            ("description.xml", b"<t/>"),
            ("RESOURCE.BIN", &b),
        ]),
    ] {
        lab.write("bad.zip", archive);
        lab.err(&["unpack", "bad.zip", "--package", "-o", "partial"]);
        assert!(!lab.path("partial").exists());
        assert!(!lab.path("bad").exists());
    }
}

#[test]
fn xml_namespace_utf8_export_rejects_unreferenced_gaps() {
    let lab = Lab::new();
    lab.project(362, "天文", LUA);
    lab.write("src/app/lua/main.lua", b"return 99");
    let b = lab.build();
    let source=format!(r#"<?xml version="1.0" encoding="utf-16" ?>{}"#,xml(362,"天文",LUA))
        .replace("<Widget ",r#"<Widget xmlns:p3="http://www.w3.org/2001/XMLSchema-instance" p3:type="FaceWidgetContainer" "#);
    lab.write(PROJECT, &source);
    assert_eq!(lab.build(), b);
    lab.write(
        PROJECT,
        source.replace("FaceWidgetContainer", "FaceWidgetImage"),
    );
    assert!(
        compile(&lab.request())
            .unwrap_err()
            .to_string()
            .contains("xsi:type")
    );
    let at = pos(&b, 5, 0);
    let mut padded = b.clone();
    padded.splice(at..at, [0; 16]);
    for i in [32, 172, row(&b, 5, 0) + 8] {
        padded[i..i + 4].copy_from_slice(&((u32_field(&b, i) + 16) as u32).to_le_bytes());
    }
    lab.write("padded.face", &padded);
    assert!(inspect(&lab.path("padded.face")).is_err());
}

#[test]
fn distribution_named_payload_and_manifest_ids_must_agree() {
    let lab = Lab::new();
    let mut runtime = lab.build();
    runtime[40..52].copy_from_slice(b"979800034301");
    let meta = br#"<Watchface id="979800034301"/>"#;
    let description = b"<watch><_id>979800034301</_id></watch>";
    let archive = zip(&[
        ("preview/cover.bin", b"unused"),
        ("manifest.xml", meta),
        ("description.xml", description),
        ("979800034301.bin", &runtime),
    ]);
    lab.write("watch.mwz", archive);
    let m = lab.cmd(&["inspect", "watch.mwz", "--package", "--details"]);
    assert_eq!(m["package"]["runtime_path"], "979800034301.bin");
    assert_eq!(m["runtime"]["watchface_id"], "979800034301");
    assert_eq!(m["package"]["manifest_id"], "979800034301");
    lab.write(
        "face.zip",
        zip(&[
            ("resources/manifest.xml", br#"<watchface name="Image"/>"#),
            ("uidmap.map", b""),
            ("preview/", b""),
            ("face.bin", &runtime),
        ]),
    );
    lab.cmd(&["unpack", "face.zip", "--package", "-o", "result"]);
    assert_eq!(lab.read("result/resource.bin"), runtime);
    for bad in [
        zip(&[("manifest.xml", meta), ("123456.bin", &runtime)]),
        zip(&[
            ("manifest.xml", meta),
            ("face.bin", &runtime),
            ("979800034301.bin", &runtime),
        ]),
        zip(&[
            ("manifest.xml", meta),
            ("face.bin", &runtime),
            ("manifest-watch.json", b"{}"),
        ]),
        zip(&[
            ("manifest.xml", meta),
            ("face.bin", &runtime),
            ("../folder/", b""),
        ]),
        zip(&[
            (
                "description.xml",
                b"<watch><_id>979800034301</_id><id>1</id></watch>",
            ),
            ("resource.bin", &runtime),
        ]),
        zip(&[
            ("manifest.xml", meta),
            ("resources/manifest.xml", b"<manifest id='5'/>"),
            ("face.bin", &runtime),
        ]),
    ] {
        lab.write("conflict.mwz", bad);
        lab.err(&["inspect", "conflict.mwz", "--package"]);
    }
    // The native writer can preserve the entire published ID.
    let mut req = lab.request();
    req.watchface_id = "979800034301".into();
    compile(&req).unwrap();
    assert_eq!(lab.read("out/moon.face"), runtime);
}

#[test]
fn lua_file_indices_keep_high_entry_bits_and_allow_shared_aod() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    for i in 0..256u16 {
        lab.write(&format!("src/app/lua/asset{i:03}.bin"), i.to_le_bytes());
    }
    lab.write("src/app/lua/main.lua", "print('late')");
    lab.project(466, "Wide", LUA);
    let wide = lab.build();
    let entry = u32_field(&wide, 256 + 8);
    let table = u32_field(&wide, 180 + 5 * 8);
    assert_eq!(u32_field(&wide, 176 + 5 * 8), 257);
    assert_eq!(u32_field(&wide, table + 255 * 16), 0x0500_00ff);
    assert_eq!(u32_field(&wide, table + 256 * 16), 0x0500_0100);
    assert_eq!(u32_field(&wide, entry), 0x0500_0100);
    lab.cmd(&["unpack", "out/moon.face", "-o", "extracted"]);
    assert_eq!(lab.read("extracted/app/lua/main.lua"), b"print('late')");
    assert_eq!(
        lab.read("extracted/app/lua/asset254.bin"),
        254u16.to_le_bytes()
    );
    let mut wrapped = wide.clone();
    wrapped[table + 256 * 16 + 1] = 0;
    lab.write("bad.face", wrapped);
    assert!(inspect(&lab.path("bad.face")).is_err());
    let mut bad = wide;
    bad[entry + 1] = 0;
    lab.write("bad.face", bad);
    assert!(inspect(&lab.path("bad.face")).is_err());
    lab.frame("../AOD/images/图.png", 5, 7, FG);
    lab.write("src/AOD/a.fprj", xml(466, "Dim", STATIC));
    let out = lab.build();
    assert_eq!(u32_field(&out, 28), 0x0004_0002);
    lab.write("src/app/中文.png", "x");
    lab.write("src/app/lua/night.lua", "print('dim')");
    lab.write(
        "src/AOD/a.fprj",
        xml(466, "Dim", &LUA.replace("main.lua", "night.lua")),
    );
    let shared = lab.build();
    let table = u32_field(&shared, 180 + 5 * 8);
    let dim_table = u32_field(&shared, 180 + 88 + 5 * 8);
    assert_eq!(
        &shared[table..table + 259 * 16],
        &shared[dim_table..dim_table + 259 * 16]
    );
    assert_eq!(u32_field(&shared, pos(&shared, 0, 0)), 0x0500_0101);
    let el = u32_field(&shared, 180 + 88);
    assert_eq!(u32_field(&shared, u32_field(&shared, el + 8)), 0x0500_0102);
    lab.write("src/AOD/app/lua/night.lua", b"return 42");
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "local"]);
    assert_eq!(lab.read("local/aod/app/_aod/lua/night.lua"), b"return 42");
}

#[test]
fn lua_styles_share_files_and_dispatch_rectangular_buttons_in_device_order() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/app/lua/main.lua", "return 3");
    lab.write("src/app/lua/mode.lua", "return 4");
    let main = r#"<Widget Shape="34" Name="app_lua%2Fmain.lua"/>
        <Widget Shape="44" Name="btn_hit[stress]" Color="000000" Alpha="0" X="28" Y="248" Width="156" Height="48"/>"#;
    let mode = main
        .replace("main.lua", "mode.lua")
        .replace("stress", "alarm");
    lab.write("src/Blue.fprj", xml(466, "Blue", &mode));
    let project = extended_xml(
        466,
        r#"v:format="truecolor-rle" v:themes="Blue.fprj""#,
        main,
    );
    lab.write(PROJECT, &project);
    let b = lab.build();
    let second = |kind: usize| u32_field(&b, 180 + 8 * kind + 88);
    let app = row(&b, 5, 0);
    assert_eq!(&b[app..app + 32], &b[second(5)..second(5) + 32]);
    assert_eq!(u32_field(&b, pos(&b, 0, 0)), 0x05000000);
    assert_eq!(u32_field(&b, u32_field(&b, second(0) + 8)), 0x05000001);
    for (offset, dispatch) in [
        (pos(&b, 9, 0), 0x1033_0001),
        (u32_field(&b, second(9) + 8), 0x1283_0001),
    ] {
        assert_eq!(u32_field(&b, offset + 40), dispatch);
        assert_eq!(u32_field(&b, offset + 52), 156 << 16 | 48);
    }
    let m = lab.details();
    let button = m["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["type"] == "button")
        .unwrap();
    assert_eq!(button["width"], 156);
    assert_eq!(button["height"], 48);
    lab.cmd(&["unpack", "out/moon.face", "-o", "parsed"]);
    assert_eq!(lab.read("parsed/app/lua/mode.lua"), b"return 4");
    for (from, to, reason) in [
        ("main.lua", "missing.lua", "missing.lua"),
        ("stress", "unknown", "unknown"),
        ("156", "0", "Width"),
    ] {
        lab.write(PROJECT, project.replace(from, to));
        lab.rejected(ID, reason);
    }
    assert_eq!(lab.read("out/moon.face"), b);
}

#[test]
fn lua_assets_follow_native_depth_or_indexed_output_without_touching_sources() {
    let lab = Lab::new();
    let script = "return SCRIPT_PATH .. 'icon.bin'";
    lab.write("src/app/lua/main.lua", script);
    let icon = png(1, 1, &FG);
    lab.write("src/app/lua/icon.PNG", &icon);
    for (target, device, w, h, depth, expected) in [
        ("xmb11", 466, 212, 520, 16, &[0x45, 0x80, 135][..]),
        ("xmb10p", 567, 336, 480, 32, &[42, 11, 128, 135][..]),
        ("xmws5", 562, 480, 480, 32, &[42, 11, 128, 135][..]),
        ("xmrw4", 365, 390, 450, 32, &[42, 11, 128, 135][..]),
    ] {
        lab.set_preview(w, h);
        lab.write(
            PROJECT,
            extended_xml(device, r#"v:lua-images="native""#, LUA),
        );
        lab.build();
        lab.cmd(&["unpack", "out/moon.face", "-o", target]);
        let generated = lab.read(&format!("{target}/app/lua/icon.bin"));
        assert_eq!(&generated[..4], &[5, 4, 32, 0]);
        assert_eq!(&generated[4..], expected);
        assert_eq!(
            lab.read(&format!("{target}/app/lua/main.lua")),
            script.as_bytes()
        );
        assert!(!lab.path(&format!("{target}/app/lua/icon.PNG")).exists());
        let encoded = lab.cmd(&[
            "lvgl",
            "encode",
            "src/app/lua/icon.PNG",
            "--target",
            target,
            "-o",
            "temp.bin",
        ]);
        assert_eq!(
            encoded["image"]["format"],
            format!("TRUE_COLOR_ALPHA{depth}")
        );
        assert_eq!(lab.read("temp.bin"), generated);
        assert_eq!(lab.read("src/app/lua/icon.PNG"), icon);
    }
    lab.set_preview(336, 480);
    lab.write("src/app/lua/main.lua", "return SCRIPT_PATH .. 'icon.rle'");
    lab.write(
        PROJECT,
        extended_xml(567, r#"v:lua-images="i8-rle" v:format="i8-raw""#, LUA),
    );
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "compressed"]);
    let res = lab.cmd(&[
        "lvgl",
        "decode",
        "compressed/app/lua/icon.rle",
        "-o",
        "out.png",
    ]);
    assert_eq!(res["image"]["compression"], "rle");
    assert_eq!(decoded(&lab.path("out.png")).2, FG);
    lab.write("src/app/lua/ICON.rle", b"already here");
    lab.rejected(ID, "重名");
    lab.set_preview(212, 520);
    lab.write("src/app/lua/prebuilt.bin", lab.read("temp.bin"));
    lab.project(466, "Band", LUA);
    lab.rejected(ID, "原生色深");
}

#[test]
fn later_lua_styles_share_the_first_actual_app_without_requiring_lua_on_the_main_style() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/app/lua/main.lua", "return 42");
    lab.write("src/two.fprj", xml(466, "La", LUA));
    lab.write("src/three.fprj", xml(466, "Lu", LUA));
    for (fmt, stride) in [("", 88), (r#"v:format="i8-rle""#, 160)] {
        lab.write(
            PROJECT,
            extended_xml(
                466,
                &format!(r#"{fmt} v:themes="two.fprj|three.fprj""#),
                STATIC,
            ),
        );
        let b = lab.build();
        assert_eq!(u32_field(&b, 176 + 5 * 8), 0);
        let row = |i: usize| u32_field(&b, 180 + stride * i + 5 * 8);
        let a = row(1);
        let z = row(2);
        assert_eq!(&b[a..a + 16], &b[z..z + 16]);
        assert_eq!(u32_field(&b, a), 0x0500_0000);
    }
}

#[test]
fn lua_updates_and_aod_have_distinct_installed_paths_but_unchanged_scripts() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/AOD/dim.fprj", xml(466, "Dim", LUA));
    let day = "return SCRIPT_PATH .. 'digit.bin'";
    lab.write("src/app/lua/main.lua", day);
    lab.write("src/AOD/app/lua/main.lua", "return 42");
    lab.write("src/app/lua/digit.bin", b"bright");
    lab.write("src/AOD/app/lua/digit.bin", b"dim");
    let xml = extended_xml(466, r#"v:version="75515" v:format="auto""#, LUA);
    lab.write(PROJECT, &xml);
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "before"]);
    assert_eq!(lab.read("before/app/v75515/lua/main.lua"), day.as_bytes());
    assert_eq!(lab.read("before/app/v75515/lua/digit.bin"), b"bright");
    assert_eq!(lab.read("before/aod/app/a75515/lua/main.lua"), b"return 42");
    assert_eq!(lab.read("before/aod/app/a75515/lua/digit.bin"), b"dim");
    lab.write("src/app/lua/main.lua", "return 1");
    lab.write(PROJECT, xml.replace("75515", "75516"));
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "after"]);
    assert!(!lab.path("after/app/v75515").exists());
    assert_eq!(lab.read("after/app/v75516/lua/main.lua"), b"return 1");
    lab.write(
        PROJECT,
        xml.replace("v:format", r#"v:app-paths="fixed" v:format"#),
    );
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "fixed"]);
    assert_eq!(lab.read("fixed/app/lua/main.lua"), b"return 1");
    assert_eq!(lab.read("fixed/aod/app/_aod/lua/main.lua"), b"return 42");
    lab.write(
        PROJECT,
        extended_xml(466, r#"v:app-paths="versioned""#, LUA),
    );
    lab.rejected(ID, "v:version");
    lab.write(PROJECT, xml);
    lab.write(&format!("src/app/lua/{}.bin", "a".repeat(244)), b"x");
    lab.rejected(ID, "255");
}

#[test]
fn v9_codecs_are_checked_for_generated_and_existing_lua_images() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    let build_for = |id| compile_for_target(&lab.request(), resolve_target(id).unwrap());
    lab.set_preview(466, 466);
    lab.write("src/app/lua/main.lua", "return SCRIPT_PATH .. 'tile.bin'");
    lab.write("src/app/lua/tile.png", png(5, 7, &FG.repeat(35)));
    lab.write(
        PROJECT,
        extended_xml(462, r#"v:lua-images="v9-i8-lz4""#, LUA),
    );
    lab.rejected(ID, "--target");
    assert!(build_for("xmws4").unwrap_err().to_string().contains("LZ4"));
    build_for("xmws541").unwrap();
    lab.cmd(&["unpack", "out/moon.face", "-o", "s5"]);
    let raw = lab.read("s5/app/lua/tile.bin");
    assert_eq!(&raw[..4], &[25, 10, 8, 0]);
    assert_eq!(raw[12], 2);
    lab.write("src/app/lua/tile.bin", &raw);
    lab.project(462, "Time", LUA);
    assert!(
        build_for("xmws4")
            .unwrap_err()
            .to_string()
            .contains("tile.bin")
    );
    build_for("xmws541").unwrap();
    lab.cmd(&["lvgl", "transcode", "s5/app/lua/tile.bin", "-o", "tile.rle"]);
    lab.write("src/app/lua/tile.bin", lab.read("tile.rle"));
    lab.project(466, "Day", LUA);
    lab.set_preview(212, 520);
    build_for("xmb11").unwrap(); // V9 RLE works even with a .bin extension.
    lab.project(366, "Day", LUA);
    lab.set_preview(192, 490);
    lab.rejected(ID, "LVGL v9");
    lab.write(
        PROJECT,
        extended_xml(366, r#"v:lua-images="v9-argb8888-rle""#, LUA),
    );
    lab.rejected(ID, "LVGL v9");
}

#[test]
fn early_lua_export_allows_one_empty_slot_only_after_the_single_entry() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    lab.project(
        11,
        "Analog",
        r#"<Widget Name="app_lua%2fmain.lua" Shape="34"/>"#,
    );
    lab.write("src/app/lua/main.lua", "return 123");
    let mut bytes = lab.build();
    bytes[4..8].fill(0); // unversioned, origin-aligned script entry
    let at = pos(&bytes, 5, 0);
    let preview = u32_field(&bytes, 32);
    let offset = row(&bytes, 5, 0) + 8;
    assert_eq!(pos(&bytes, 0, 0) + 16, at);
    for (pos, new) in [(offset, at + 16), (32, preview + 16), (172, preview + 16)] {
        bytes[pos..pos + 4].copy_from_slice(&(new as u32).to_le_bytes());
    }
    bytes.splice(at..at, [0; 16]);
    lab.write("early.face", &bytes);
    inspect(&lab.path("early.face")).unwrap();
    bytes[at + 15] = 1;
    lab.write("early.face", &bytes);
    assert!(inspect(&lab.path("early.face")).is_err());
}
