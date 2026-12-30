use super::*;

fn button(name: &str) -> String {
    format!(r#"<tap action="app:{name}" style="width:80px;height:44px"/>"#)
}

#[test]
fn app_launch_capabilities_separate_short_routes_from_general_package_lookup() {
    let lab = Lab::new();
    let wx = "com.tencent.wechatrtos";
    let calc = "com.vela.calculator";
    let xml = document(&format!(
        r#"
        <group media="(app: {wx})">{}</group>
        <group media="(app: {calc})">{}</group>
        <group media="(app: micar)">{}</group>
        <group media="(app: appsMarket)">{}</group>
        <group media="(app: watchfaceMarket)">{}</group>
        <tap media="(lacks-app: wechat)" action="timer" style="width:80px;height:40px"/>
    "#,
        button(wx),
        button(calc),
        button("micar"),
        button("appsMarket"),
        button("watchfaceMarket")
    ));
    for t in velalab_watchface::targets().unwrap() {
        let id = t.id;
        let generic = matches!(
            id,
            "xmb10p" | "xmb11" | "xmb11nfc" | "xmrw6" | "xmws5" | "xmws541"
        );
        let wechat = generic || id == "xmws441";
        let car = generic && id != "xmrw6";
        let market = id == "xmws541";
        assert_eq!(t.quick_app_shortcuts, generic);
        for (name, allowed) in [
            (wx, wechat),
            ("wechat", wechat),
            (calc, generic),
            ("micar", car),
            ("appsMarket", market),
            ("watchfaceMarket", market),
        ] {
            assert_eq!(t.opens_app(name).unwrap(), allowed, "{id} {name}");
        }
        assert!(t.opens_app("org..missing").is_err());
        if car {
            let name = t
                .quick_app_routes
                .iter()
                .find(|r| r.name == "micar")
                .unwrap();
            assert_eq!(
                name.package,
                if market {
                    "com.xiaomi.miwear.car"
                } else {
                    "com.mi.car.mobile"
                }
            );
        }
        let (w, h) = t.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, &xml, id);
        let groups = records(&doc, 0, "group");
        let apps = groups
            .iter()
            .filter_map(|g| g["app_name"].as_str())
            .collect::<Vec<_>>();
        let mut expected = t
            .quick_app_routes
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>();
        if generic {
            expected.insert(1, calc);
        }
        assert_eq!(apps, expected, "{id}");
        if !wechat {
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0]["flags"], 0x1263);
            assert_eq!(doc["format_version"], 0x800);
        } else {
            assert!(groups.iter().all(|g| g["flags"] == 0x1ff3));
            assert_eq!(doc["format_version"], 0x900);
        }
    }
}

#[test]
fn s4_41mm_package_resolution_preserves_the_distinct_system_pay_action() {
    let lab = Lab::new();
    let xml = document(
        r#"
        <tap action="app:wechat" style="width:36px;height:35px"/>
        <tap action="app:com.tencent.wechatrtos" style="left:52px;width:36px;height:35px"/>
        <tap action="wechat" style="left:104px;width:36px;height:35px"/>
    "#,
    );
    let doc = build(&lab, &xml, "xmws441");
    let groups = records(&doc, 0, "group");
    assert_eq!(groups.len(), 3);
    for g in &groups[..2] {
        assert_eq!(g["app_name"], "wechat");
        assert_eq!(g["flags"], 0x1ff3);
    }
    assert_eq!(groups[2]["flags"], 0x1253);
    assert!(groups[2]["app_name"].is_null());
    for name in ["com.vela.calculator", "com.tencent.Wechatrtos", "micar"] {
        error(&lab, &document(&button(name)), "xmws441", "快应用");
    }
    error(
        &lab,
        &document(r#"<text media="(app: badName)">a</text>"#),
        "xmws541",
        "安装包名",
    );
    let raw = extended_xml(
        462,
        r#"v:format="auto""#,
        r#"<Widget Shape="34" v:action="app:com.tencent.wechatrtos" Width="80" Height="50"/>"#,
    );
    lab.write(PROJECT, &raw);
    compile_for_target(&lab.request(), resolve_target("xmws441").unwrap()).unwrap();
    assert_eq!(records(&lab.details(), 0, "group")[0]["app_name"], "wechat");
}

#[test]
fn pinned_firmware_projects_share_one_lua_decision_with_their_query_and_style() {
    let lab = Lab::new();
    let template = r##"<watchface name="Portal" PIN>
    <screen preview="#preview">
      <bitmap id="preview" style="width:100%;height:100%"/>
      <tap action="lua:lua/guide.lua" media="(supports:lua_shortcuts)" class="key"/>
      <tap action="timer" media="(lacks:lua_shortcuts)" class="key"/>
    </screen>
    <style>
      .key {width:90px;height:35px}
      @media (supports:lua_shortcuts) { .key {width:140px} }
    </style>
    </watchface>"##;
    let pinned = |key: &str| template.replace("PIN", &format!(r#"firmware="{key}""#));
    let generic = template.replace("PIN", "");
    let cn = pinned("M2401B1@3.1.190");
    let gl = pinned("M2402B1@2.1.59");
    for (xml, model, shortcut) in [(&cn, "M2401B1", false), (&gl, "M2402B1", true)] {
        // No script present yet. Candidate discovery is a header operation.
        let options = project_targets(&source(&lab, xml).project).unwrap();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].id, "xmb9p");
        assert_eq!(options[0].model_numbers, [model]);
        assert!(options[0].lua_entry);
        assert_eq!(options[0].lua_shortcuts, shortcut);
        assert!(!options[0].quick_app_shortcuts);
    }
    let generic_caps = project_targets(&source(&lab, &generic).project).unwrap();
    let shared = generic_caps.iter().find(|x| x.id == "xmb9p").unwrap();
    assert_eq!(shared.model_numbers, ["M2401B1", "M2402B1"]);
    assert!(shared.lua_entry && !shared.lua_shortcuts);
    for xml in [&generic, &cn] {
        let info = build(&lab, xml, "xmb9p");
        let hits = records(&info, 0, "group");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["flags"], 0x1263);
        assert_eq!(hits[0]["width"], 90);
    }
    lab.write("src/lua/guide.lua", "return 'Hello'");
    let info = build(&lab, &gl, "xmb9p");
    let hits = records(&info, 0, "group");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["flags"], 0x3383);
    assert_eq!(hits[0]["width"], 140);
    assert!(hits[0]["parameter"].is_number());
    let only = gl.replace("<screen ", r#"<screen media="(supports:lua_shortcuts)" "#);
    assert_eq!(
        project_targets(&source(&lab, &only).project).unwrap().len(),
        1
    );
    let disabled = only.replace("M2402B1@2.1.59", "M2401B1@3.1.190");
    assert!(project_targets(&source(&lab, &disabled).project).is_err());
    for xml in [&generic, &cn] {
        let direct = xml.replace(r#"media="(supports:lua_shortcuts)""#, "");
        error(&lab, &direct, "xmb9p", "点击区域打开内置 Lua 页面");
    }
    for key in ["", "n67gl", "M2402B1", "M2401B1@2.1.59", "M2402B1@2.1.60"] {
        assert!(project_targets(&source(&lab, &pinned(key)).project).is_err());
        error(&lab, &pinned(key), "xmb9p", "未验证的 firmware");
    }
    let cross = compile_for_target(&source(&lab, &gl), resolve_target("xmb10").unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        cross.contains("M2402B1@2.1.59") && cross.contains("需要资源目标 xmb9p"),
        "{cross}"
    );
}
