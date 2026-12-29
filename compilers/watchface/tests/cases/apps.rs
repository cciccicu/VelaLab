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
