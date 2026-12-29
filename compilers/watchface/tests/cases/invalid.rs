use super::*;

#[test]
fn bad_requests_and_directories_cannot_replace_a_previous_artifact() {
    let lab = Lab::new();
    let req = lab.request();
    lab.write("out/moon.face", b"previous");
    for id in [
        "",
        "-1",
        "1.0",
        "a123",
        "0123456789123",
        " 17",
        "９９",
        "1\n",
    ] {
        let mut r = req.clone();
        r.watchface_id = id.into();
        let err = compile(&r).unwrap_err().to_string();
        assert!(err.contains("ID") && err.contains("辰.fprj"), "{err}");
    }
    for file in [
        "test.exe",
        "other.bin",
        "noextension",
        "src/app/bad.face",
        "src/images/a/b/c.face",
        "src/aOd/other.face",
        "src/assets/resource.bin",
    ] {
        let mut r = req.clone();
        r.output = lab.path(file);
        assert!(compile(&r).is_err(), "{file}");
        assert!(!r.output.exists());
    }
    assert!(
        lab.err(&[
            "compile",
            "-p",
            PROJECT,
            "--id",
            "33",
            "--output-dir",
            "src/app/build"
        ])
        .contains("资源目录")
    );
    assert!(!lab.path("src/app").exists());
    let mut r = req.clone();
    r.project = PathBuf::from("relative/test.fprj");
    assert!(compile(&r).unwrap_err().to_string().contains("绝对"));
    r = req.clone();
    r.output = lab.path("out/empty.face");
    fs::create_dir(&r.output).unwrap();
    assert!(compile(&r).is_err());
    assert!(r.output.is_dir());
    assert_eq!(lab.read("out/moon.face"), b"previous");
}

#[test]
fn unsupported_semantics_are_located_in_the_project() {
    let lab = Lab::new();
    let req = lab.request();
    let previous = lab.build();
    for (args, reason) in [
        (r#"Shape="51""#, "Shape"),
        (r#"Shape="30" Bitmap="图.png" Rotate="23""#, "Rotate"),
        (r#"Shape="30" Alpha="256" Bitmap="图.png""#, "Alpha"),
        (
            r#"Shape="30" Visible_Src="1111" Bitmap="图.png""#,
            "Visible_Src",
        ),
        (r#"Shape="30" Width="0" Bitmap="图.png""#, "Width"),
        (r#"Shape="30" Bitmap="图.png" X="-32769""#, "X"),
        (r#"Shape="30" Bitmap="lost.png""#, "lost.png"),
        (r#"Shape="30""#, "Bitmap"),
        (
            r#"Shape="32" Digits="1" Value_Src="0811" BitmapList="图.png|unknown.png""#,
            "第 2 帧",
        ),
        (
            r#"Shape="32" Digits="1" Value_Src="0811" BitmapList="图.png|p.png""#,
            "326×326",
        ),
        (
            r#"Shape="32" Digits="1" Value_Src="ws" BitmapList="图.png""#,
            "Value_Src",
        ),
        (
            r#"Shape="32" Digits="1" Value_Src="FFFFFFFF" BitmapList="图.png""#,
            "溢出",
        ),
        (
            r#"Shape="32" Digits="0" Value_Src="0811" BitmapList="图.png""#,
            "Digits",
        ),
        (
            r#"Shape="32" Alignment="3" BitmapList="图.png""#,
            "Alignment",
        ),
        (r#"Shape="32" Spacing="128" BitmapList="图.png""#, "Spacing"),
        (
            r#"Shape="31" Index_Src="1" BitmapList="(1):图.png|alt.png""#,
            "混用",
        ),
        (
            r#"Shape="31" Index_Src="1" BitmapList="图.png" DefaultIndex="1""#,
            "DefaultIndex",
        ),
        (
            r#"Shape="31" Index_Src="1" BitmapList="图.png|""#,
            "第 2 帧",
        ),
        (
            r#"Shape="42" Foreground_ImageName="图.png" Range_Val_Src="0811" Range_Max="1" Range_Min="4""#,
            "Range_Min",
        ),
        (r#"Shape="27" Width="15" Height="25""#, "表针"),
        (r#"Shape="34""#, "空分组"),
    ] {
        lab.project(362, "测试", &format!(r#"<Widget Name="告警" {args}/>"#));
        let msg = compile(&req).unwrap_err().to_string();
        for word in [
            "辰.fprj",
            "DeviceType=362",
            "告警",
            "行 3",
            "Widget[1]",
            reason,
        ] {
            assert!(msg.contains(word), "缺少 {word:?}，错误为 {msg}");
        }
        assert_eq!(lab.read("out/moon.face"), previous);
    }
    for (name, shape, attrs) in [
        (
            "btn_l[unknown]",
            30,
            r#"Width="22" Height="35" Bitmap="图.png""#,
        ),
        ("img_ref[never]", 30, r#"Bitmap="图.png""#),
        ("anim_2[3@0]", 31, r#"BitmapList="图.png""#),
        ("app_..%2fother.lua", 34, ""),
        ("app_bad%zz.lua", 34, ""),
        ("app_main.txt", 34, ""),
    ] {
        lab.project(
            362,
            "测试",
            &format!(r#"<Widget Name="{name}" Shape="{shape}" {attrs}/>"#),
        );
        assert!(compile(&req).unwrap_err().to_string().contains(name));
    }
    assert_eq!(lab.read("out/moon.face"), previous);
}

#[test]
fn invalid_xml_unsupported_devices_and_missing_resources_fail_without_output() {
    let lab = Lab::new();
    let req = lab.request();
    for invalid in [
        b"\xff\xfe<\0F".as_slice(),b"<",b"\x80",b"<FaceProject/>",b"<foreign/>",
        br#"<FaceProject DeviceType="362"><Screen/><Screen/></FaceProject>"#,
        br#"<!DOCTYPE FaceProject [<!ENTITY tag "x">]><FaceProject DeviceType="362"><Screen Bitmap="p.png" Title="&tag;"/></FaceProject>"#,
        br#"<FaceProject DeviceType="362"><Screen Bitmap="p.png">ignore?</Screen></FaceProject>"#,
        br#"<FaceProject DeviceType="362"><Screen Bitmap="p.png"><Unknown/></Screen></FaceProject>"#,
    ]{
        lab.write(PROJECT,invalid);
        assert!(compile(&req).is_err(),"{invalid:?}");
    }
    for (device, title, body, reason) in [
        (999, "x", STATIC, "999"),
        (466, "x", STATIC, "212×520"),
        (362, &"星".repeat(22), STATIC, "64"),
        (362, "x", LUA, "app"),
        (
            362,
            "x",
            r#"<Widget Shape="30" Bitmap="p.png"><Widget Shape="30"/></Widget>"#,
            "子控件",
        ),
    ] {
        lab.project(device, title, body);
        assert!(compile(&req).unwrap_err().to_string().contains(reason));
    }
    lab.project(362, "x", LUA);
    lab.write("src/app/lua/not-main.lua", "return 0");
    assert!(
        compile(&req)
            .unwrap_err()
            .to_string()
            .contains("lua/main.lua")
    );
    lab.project(362, "x", STATIC);
    lab.write("src/images/图.png", b"not a png");
    let err = compile(&req).unwrap_err().to_string();
    assert!(err.contains("图.png") && err.contains("PNG"));
    assert!(!req.output.exists());
}

#[test]
fn aod_conflicts_are_not_silently_dropped() {
    let lab = Lab::new();
    let req = lab.request();
    lab.write("src/AOD/second.fprj", xml(466, "标题", STATIC));
    assert!(compile(&req).unwrap_err().to_string().contains("466"));
    lab.write("src/AOD/second.fprj", xml(362, "标题", LUA));
    let candidate = lab.path("src/AOD/second.fprj");
    assert!(velalab_watchface::is_aod_page(&req.project, &candidate).unwrap());
    assert!(compile(&req).unwrap_err().to_string().contains("AOD"));
    lab.write("src/AOD/another.fprj", xml(362, "标题", ""));
    assert!(!velalab_watchface::is_aod_page(&req.project, &candidate).unwrap());
    assert!(compile(&req).unwrap_err().to_string().contains("唯一"));
    assert!(!req.output.exists());
    fs::remove_file(lab.path("src/AOD/another.fprj")).unwrap();
    lab.write("src/AOD/velalab.json", br#"{"type":"watchface"}"#);
    assert!(!velalab_watchface::is_aod_page(&req.project, &candidate).unwrap());
    compile(&req).unwrap();
}

#[test]
fn neither_input_nor_extraction_can_use_an_unsafe_name() {
    let lab = Lab::new();
    for path in [
        "../p.png",
        r#"..\secret"#,
        "/tmp/x",
        "C:/a",
        "a//b",
        "CON.png",
        "x:ads",
        "a/./b",
        "path./f",
        "com1.ext",
    ] {
        lab.project(
            362,
            "测试",
            &format!(r#"<Widget Shape="30" Bitmap="{path}"/>"#),
        );
        let msg = compile(&lab.request()).unwrap_err().to_string();
        assert!(msg.contains("路径") || msg.contains("保留文件名"), "{msg}");
    }
    lab.project(362, "x", LUA);
    lab.write("src/app/lua/main.lua", b"return 1");
    let b = lab.build();
    let script = pos(&b, 5, 0);
    let mut bad = b.clone();
    bad[script + 20..script + 32].copy_from_slice(b"../../evil.x");
    lab.write("suspect.bin", bad);
    assert!(
        lab.err(&["unpack", "suspect.bin", "-o", "dest"])
            .contains("路径")
    );
    assert!(!lab.path("evil.x").exists());
    assert!(!lab.path("dest").exists());
    assert!(fs::read_dir(lab.0.path()).unwrap().all(|p| {
        !p.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".velalab-")
    }));
}

#[cfg(unix)]
#[test]
fn symlinks_and_case_conflicts_are_rejected() {
    use std::os::unix::fs::symlink;
    let lab = Lab::new();
    let req = lab.request();
    lab.project(362, "x", &STATIC.replace("图.png", "link.png"));
    symlink("alt.png", lab.path("src/images/link.png")).unwrap();
    assert!(compile(&req).unwrap_err().to_string().contains("链接"));
    lab.project(362, "x", STATIC);
    symlink("src/images", lab.path("alias")).unwrap();
    let mut next = req.clone();
    next.output = lab.path("alias/deep/save.face");
    assert!(compile(&next).unwrap_err().to_string().contains("资源目录"));
    lab.write("old.face", b"keep");
    fs::create_dir_all(req.output.parent().unwrap()).unwrap();
    symlink("../old.face", &req.output).unwrap();
    assert!(compile(&req).is_err());
    assert_eq!(lab.read("old.face"), b"keep");
    lab.project(362, "x", LUA);
    lab.write("src/app/lua/main.lua", "return 1");
    lab.write("src/app/lua/MAIN.lua", "return 2");
    assert!(compile(&req).unwrap_err().to_string().contains("大小写"));
    symlink("lua", lab.path("src/app/d")).unwrap();
    assert!(compile(&req).unwrap_err().to_string().contains("链接"));
}

#[test]
fn checker_detects_corruption_beyond_the_header() {
    let lab = Lab::new();
    lab.project(362,"bad bytes",&[STATIC,LUA,r#"<Widget Shape="31" Name="anim_test[1@100]" BitmapList="图.png|alt.png"/><Widget Shape="32" Value_Src="1811" Digits="2" BitmapList="图.png|alt.png"/>"#].concat());
    lab.write("src/app/lua/main.lua", "return 4");
    let b = lab.build();
    let p = lab.path("check.face");
    let reject = |v: &[u8], at: usize| {
        fs::write(&p, v).unwrap();
        assert!(inspect(&p).is_err(), "未检出 0x{at:x} 处的错误");
    };
    let el = pos(&b, 0, 0);
    let img = pos(&b, 2, 0);
    let list = pos(&b, 3, 0);
    let anim = pos(&b, 4, 0);
    let app = pos(&b, 5, 0);
    let digits = pos(&b, 7, 0);
    let preview = u32_field(&b, 32);
    for len in [
        0,
        1,
        4,
        24,
        168,
        255,
        256,
        el,
        img,
        list,
        anim,
        app,
        digits,
        preview,
        preview + 12,
        b.len() - 1,
    ] {
        reject(&b[..len], len);
    }
    for (at, bad) in [
        (0, 0),
        (8, 1),
        (16, 9),
        (28, 3),
        (30, 6),
        (32, 1),
        (40, b'x'),
        (42, 0),
        (50, 1),
        (104, 0xff),
        (168, 77),
        (172, 1),
        (0xb4, 0xff),
        (row(&b, 0, 0), 8),
        (row(&b, 0, 0) + 4, 1),
        (el, 44),
        (el + 3, 3),
        (el + 8, 1),
        (img, 3),
        (img + 1, 99),
        (img + 3, 1),
        (img + 4, 0),
        (img + 8, 1),
        (img + 12, 91),
        (img + 16, 0),
        (img + 20, 0),
        (img + 20, 127),
        (img + 20, 0xff),
        (img + 25, 1),
        (list + 1, 0),
        (list + 12, 0),
        (list + 20, 0),
        (anim, 15),
        (anim + 4, 1),
        (anim + 10, 21),
        (anim + 6, 0),
        (app, 250),
        (app + 3, 255),
        (app + 6, 1),
        (app + 20, 0xff),
        (app + 31, b'x'),
        (digits + 2, 0),
        (digits + 3, 0x19),
        (digits + 4, 1),
        (digits + 8, 32),
        (digits + 12, 3),
        (preview + 12, 77),
    ] {
        let mut v = b.clone();
        assert_ne!(v[at], bad, "mutation at {at}");
        v[at] = bad;
        reject(&v, at);
    }
    for at in [
        32,
        0xb0,
        row(&b, 2, 0) + 8,
        row(&b, 2, 0) + 12,
        list + 8,
        list + 16,
        preview + 8,
    ] {
        let mut v = b.clone();
        v[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        reject(&v, at);
    }
    let mut overlap = b.clone();
    let offset = row(&b, 2, 0) + 8;
    overlap[offset..offset + 4].copy_from_slice(&(el as u32).to_le_bytes());
    reject(&overlap, offset);
    let mut extra = b.clone();
    extra.push(0);
    reject(&extra, b.len());
}

#[test]
fn command_usage_is_reported_as_json_without_compiling() {
    let lab = Lab::new();
    for (args, fragment) in [
        (vec!["compile", "-p", PROJECT, "-o", "a.face"], "--id"),
        (vec!["inspect", "a.face", "--nosuchflag"], "--nosuchflag"),
        (
            vec!["lvgl", "encode", "a.png", "-f", "nonsense", "-o", "a.bin"],
            "nonsense",
        ),
        (
            vec![
                "compile",
                "-p",
                PROJECT,
                "--id",
                "1",
                "-o",
                "a.face",
                "--output-dir",
                "b",
            ],
            "同时",
        ),
    ] {
        let result = lab.invoke(&args);
        assert!(result.stdout.is_empty());
        assert_eq!(result.status.code(), Some(2));
        let json: Value = serde_json::from_slice(&result.stderr).unwrap();
        let error = json["error"].as_str().unwrap();
        assert!(error.contains(fragment), "{error}");
    }
    assert!(!lab.path("a.face").exists());
    assert!(!lab.path("b").exists());
    assert!(lab.invoke(&["--help"]).status.success());
    let b = lab.err(&["glyphs", PROJECT, "--size", "40", "-o", "glyphs"]);
    assert!(b.contains("字体"));
    assert!(!lab.path("glyphs").exists());
}

#[test]
fn redirecting_an_element_to_a_different_valid_image_leaves_an_orphan() {
    let lab = Lab::new();
    lab.project(362, "双星", &STATIC.repeat(2));
    let mut b = lab.build();
    let first = pos(&b, 0, 0);
    b[first] = 1;
    lab.write("swapped.face", b);
    let msg = inspect(&lab.path("swapped.face")).unwrap_err().to_string();
    assert!(msg.contains("0x02000000") && msg.contains("引用"), "{msg}");
}

#[test]
fn unconfirmed_editor_shapes_never_become_empty_widgets() {
    let lab = Lab::new();
    for shape in [35, 36, 37, 38, 40] {
        lab.project(362,"Unknown",&format!(r#"{STATIC}<Widget Shape="{shape}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="Unconfirmed"/>"#));
        lab.rejected(ID, &format!("不支持该 Shape={shape}"));
    }
}
