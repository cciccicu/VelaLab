use super::*;
use velalab_watchface::{compile_for_target, resolve_target};

fn project(lab: &Lab, d: Value) -> CompileRequest {
    let entry = "src/wfDef.json";
    lab.write(entry, serde_json::to_vec(&d).unwrap());
    CompileRequest {
        project: lab.path(entry),
        ..lab.request()
    }
}

#[test]
fn gmf_uses_typed_controls_and_page_local_images() {
    let lab = Lab::new();
    lab.write("src/images_aod/图.png", png(8, 4, &BG.repeat(32)));
    let input = json!({
        "name":"Night", "id":"123", "previewImg":"p", "version":70000,
        "elementsNormal":[
            {"x":1,"y":2,"type":"widge_dignum","dataSrc":"082105","showCount":2,
             "imageList":vec!["图";10],"align":2,"spacing":254,"image":"alt.png",
             "jumpName":"steps","jumpCode":"00003301","prop7Raw":"00000000"},
            {"x":3,"y":4,"type":"element_anim","imageList":["alt","图"],"animInterval":80},
            {"x":5,"y":6,"type":"widge_imagelist","dataSrc":"0841","imageList":["图","alt"],"imageIndexList":[0,50]},
            {"x":7,"y":8,"type":"widge_process","dataSrc":"1811","image":"alt","maximum":59}
        ],
        "elementsAod":[{"type":"element","x":1,"y":2,"image":"图"}]
    });
    let req = project(&lab, input);
    assert!(compile(&req).unwrap_err().to_string().contains("--target"));
    let result = compile_for_target(&req, resolve_target("xmws3").unwrap()).unwrap();
    assert_eq!(result.device_type, None);
    assert_eq!(result.version_code, 70000);
    assert_eq!(result.watchface_id, ID);
    let doc = lab.details();
    let pages = &doc["pages"];
    let rows = pages[0]["records"].as_array().unwrap();
    let find = |name: &str| rows.iter().find(|r| r["type"] == name).unwrap();
    let digits = find("digits");
    assert_eq!(digits["source"], "0821");
    assert_eq!(digits["digits"], 5);
    assert_eq!(digits["spacing"], -2);
    assert_eq!(digits["alignment"], "center");
    assert!(digits["attachment"].is_number());
    assert_eq!(find("animation")["interval_ms"], 80);
    assert_eq!(find("selection")["values"], json!([0, 50]));
    assert_eq!(find("progress")["source"], "1811");
    let night = pages[1]["records"].as_array().unwrap();
    assert!(
        night
            .iter()
            .any(|r| r["type"] == "image" && r["image"]["width"] == 8)
    );
}

#[test]
fn gmf_rejects_incomplete_or_opaque_edits_before_publication() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    fs::rename(lab.path("src/images"), lab.path("src/images_aod_blue")).unwrap();
    let target = resolve_target("xmb11").unwrap();
    let mut input = json!({"name":"Time","id":"000000000","previewImg":"p","faces":[
        {"name":"A","imageDir":"images_aod_blue","elements":[{"type":"widge_dignum","x":10,"y":3,
        "dataSrc":"0A11","showCount":1,"imageList":["图","alt","图"]}]}
    ]});
    let req = project(&lab, input.clone());
    compile_for_target(&req, target).unwrap();
    let before = fs::read(&req.output).unwrap();
    for (key, val, reason) in [
        ("dataSrc", json!("0811"), "数字图集"),
        ("imageList", json!(["图", "alt", "../file"]), "资源路径"),
        ("jumpRaw", json!("000001"), "jumpRaw"),
        ("spacing", json!(256), "spacing"),
        ("unknown", json!(true), "unknown"),
    ] {
        let mut bad = input.clone();
        bad["faces"][0]["elements"][0][key] = val;
        let edited = project(&lab, bad);
        velalab_watchface::validate_project(&edited.project).unwrap();
        velalab_watchface::project_targets(&edited.project).unwrap();
        let err = compile_for_target(&edited, target).unwrap_err().to_string();
        assert!(err.contains(reason), "{err}");
    }
    input["deviceType"] = json!("xiaomi_band_10");
    assert!(
        compile_for_target(&project(&lab, input), target)
            .unwrap_err()
            .to_string()
            .contains("xmb11")
    );
    assert_eq!(fs::read(req.output).unwrap(), before);
}

#[test]
fn gmf_dense_day_night_indices_use_only_the_three_active_ranges() {
    let lab = Lab::new();
    lab.frame("alt.png", 5, 7, BG);
    let target = resolve_target("xmws3").unwrap();
    let make = |frames: Value, indices: Value| {
        project(
            &lab,
            json!({
                "name":"Day", "id":"123", "previewImg":"p",
                "elementsNormal":[{"type":"widge_imagelist","x":0,"y":0,"dataSrc":"0811",
                    "imageList":frames, "imageIndexList":indices}]
            }),
        )
    };
    let frames = json!(["图", "alt"]);
    let hours: Vec<_> = (0..24).map(|h| u8::from(!(6..18).contains(&h))).collect();
    let req = make(frames.clone(), json!(hours));
    compile_for_target(&req, target).unwrap();
    let actual = fs::read(&req.output).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let selection = rows.iter().find(|r| r["type"] == "selection").unwrap();
    assert_eq!(selection["values"], json!([0, 6, 18]));
    let explicit = make(json!(["alt", "图", "alt"]), json!([0, 6, 18]));
    compile_for_target(&explicit, target).unwrap();
    assert_eq!(fs::read(&req.output).unwrap(), actual);
    for bad in [json!([0]), json!([0, 2, 1]), json!([0, -1, 1])] {
        let err = compile_for_target(&make(frames.clone(), bad), target).unwrap_err();
        assert!(err.to_string().contains("imageIndexList"), "{err}");
    }
    assert_eq!(fs::read(req.output).unwrap(), actual);
}

#[test]
fn gmf_discovery_is_independent_of_editor_control_versions() {
    use velalab_watchface::{project_targets, validate_project};
    let lab = Lab::new();
    let mut doc = json!({"id":"01","name":"V","previewImg":"absent","deviceType":"q66cn",
        "elementsNormal":[{"type":"future_control","x":1,"y":2,"custom":{"unknown":[1,2]}}]});
    let req = project(&lab, doc.clone());
    validate_project(&req.project).unwrap();
    let targets = project_targets(&req.project).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].id, "xmb11");
    assert!(
        compile_for_target(&req, resolve_target("xmb11").unwrap())
            .unwrap_err()
            .to_string()
            .contains("future_control")
    );
    for (code, id) in [("M67", "xmb8p"), ("n65gl", "xmrw4")] {
        doc["deviceType"] = json!(code);
        let entry = project(&lab, doc.clone()).project;
        let devices = project_targets(&entry).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, id);
    }
    doc["elementsNormal"] = json!([]);
    assert!(validate_project(&project(&lab, doc).project).is_err());
}

#[test]
fn relay_rebinds_gmf_members_and_keeps_distinct_choice_actions() {
    let lab = Lab::new();
    let entry = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/watchface/relay/wfDef.json");
    let req = CompileRequest {
        project: entry,
        ..lab.request()
    };
    compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let by_id = |id: &Value| rows.iter().find(|r| r["id"] == *id).unwrap();
    let lookup = |kind: &str| rows.iter().find(|r| r["type"] == kind).unwrap();
    let console = rows.iter().find(|r| r["name"] == "Console").unwrap();
    assert_eq!(console["flags"], 0x1263);
    let members = &console["children"];
    let clock = by_id(&members[1]["target"]);
    assert_eq!(clock["name"], "Time");
    assert_eq!(clock["layout"], 0x124);
    assert_eq!(by_id(&clock["children"][2]["target"])["source"], "1011");
    let dial = by_id(&members[2]["target"]);
    assert_eq!(by_id(&dial["children"][1]["target"])["sweep_tenths"], 3600);
    assert_eq!(
        by_id(&dial["children"][0]["target"])["geometry"]["radius"],
        50
    );
    let track = &by_id(&members[3]["target"])["geometry"];
    assert_eq!(track["end"], json!([152, 12]));
    assert_eq!(by_id(&track["marker"]["image"])["image"]["width"], 13);
    assert_eq!(by_id(&members[4]["target"])["values"], json!([0, 3, 6, 9]));
    let ids = &lookup("options")["targets"];
    let a = by_id(&ids[0]);
    let b = by_id(&ids[1]);
    assert_eq!(
        (a["name"].as_str(), b["name"].as_str()),
        (Some("Seconds"), Some("Power"))
    );
    assert_eq!(a["flags"], 0x1207);
    assert_eq!(b["flags"], 0x1167);
    assert_eq!(by_id(&b["children"][2]["target"])["source"], "0841");
}

fn one_child(id: u32, flags: u16, tail: &[u8]) -> String {
    let mut b = vec![0u8; 44];
    b[40] = 1;
    b[42..44].copy_from_slice(&flags.to_le_bytes());
    b.extend_from_slice(&[5, 0, 0xff, 0xff]);
    b.extend_from_slice(&id.to_le_bytes());
    b.extend_from_slice(tail);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

#[test]
fn gmf_forward_references_use_the_edited_element_and_detect_cycles() {
    let lab = Lab::new();
    let raw = one_child(0x09000042, 0, &[]);
    let def = json!({"name":"Edited","id":"123","previewImg":"p",
        "elementsNormal":[
            {"type":"element","x":25,"y":12,"prop9Raw":raw,"prop9Index":19},
            {"type":"widge_imagelist","x":20,"y":25,"prop7Index":11,"prop7Raw":"stale",
                "dataSrc":"1911","imageList":["图","alt"],"imageIndexList":[0,6]}],
        "extraProp7Normal":[{"idx":99,"raw":"stale"}],
        "extraProp9Normal":[{"idx":66,"raw":one_child(0x0700000b,0,&[])}]
    });
    let target = resolve_target("xmws3").unwrap();
    let req = project(&lab, def.clone());
    compile_for_target(&req, target).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let lists = rows
        .iter()
        .filter(|v| v["type"] == "selection")
        .collect::<Vec<_>>();
    assert_eq!(lists.len(), 2);
    assert!(lists.iter().all(|v| v["values"] == json!([0, 6])));
    assert_eq!(lists[0]["atlas"], lists[1]["atlas"]);
    // The two -1 y offsets move into the signed top-level position.
    // A negative member would be silently discarded by stock firmware.
    let groups = rows
        .iter()
        .filter(|r| r["type"] == "group")
        .collect::<Vec<_>>();
    assert_eq!(groups.len(), 2);
    assert!(
        groups
            .iter()
            .all(|g| g["children"][0]["y"] == 0 && g["children"][0]["x"] == 5)
    );
    let top = rows
        .iter()
        .find(|r| r["type"] == "element" && r["target"] == groups[1]["id"])
        .unwrap();
    assert_eq!(top["y"], 10);
    assert_eq!(top["x"], 25);
    let before = fs::read(req.output).unwrap();
    for (bad, why) in [
        (0x09000013, "循环引用"),
        (0x09000017, "extraProp9[23]"),
        (0x07000003, "extraProp7[3]"),
        (0x05000000, "成员引用"),
    ] {
        let mut invalid = def.clone();
        invalid["extraProp9Normal"][0]["raw"] = json!(one_child(bad, 0, &[]));
        let err = compile_for_target(&project(&lab, invalid), target)
            .unwrap_err()
            .to_string();
        assert!(err.contains(why) && err.contains("第 1 个控件"), "{err}");
    }
    assert_eq!(before, lab.read("out/moon.face"));
}

#[test]
fn gmf_direct_workouts_obey_target_sport_ids() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.frame("image_0002.png", 7, 5, FG);
    let compile = |id: u32| {
        let mut tail = vec![52, 0, 88, 0];
        tail.extend_from_slice(&id.to_le_bytes());
        let req = project(
            &lab,
            json!({
                "name": "Race", "id": "123", "previewImg": "p",
                "elementsNormal": [{"type":"element", "x":4, "y":22,
                    "jumpRaw": one_child(0x02000002, 0x30f3, &tail), "prop9Index":0}]
            }),
        );
        compile_for_target(&req, resolve_target("xmb11").unwrap())
    };
    compile(9).unwrap();
    let doc = lab.details();
    let group = doc["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "group")
        .unwrap();
    assert_eq!(group["parameter"], 9);
    assert_eq!(group["flags"], 0x30f3);
    assert!(
        compile(10)
            .unwrap_err()
            .to_string()
            .contains("open_water_swim")
    );
    assert!(compile(116).unwrap_err().to_string().contains("116"));
}

#[test]
fn gmf_imports_wide_groups_and_keeps_package_names_case_sensitive() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.frame("image_0002.png", 7, 5, FG);
    let pkg = b"org.Vela.Clock\0\0";
    let mut tail = vec![0, 0, 0, 0, 62, 0, 128, 0];
    tail.extend_from_slice(&(pkg.len() as u32).to_le_bytes());
    tail.extend_from_slice(pkg);
    let def = json!({"name":"Launch","id":"123","previewImg":"p",
        "elementsNormal":[
            {"type":"element","x":4,"y":22,"jumpRaw":one_child(0x02000002,0x1ff3,&tail),"prop9Index":0}]});
    let req = project(&lab, def);
    compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let group = rows.iter().find(|r| r["type"] == "group").unwrap();
    assert_eq!(group["app_name"], "org.Vela.Clock");
    assert_eq!(group["width"], 128);
    assert!(
        compile_for_target(&req, resolve_target("xmb10").unwrap())
            .unwrap_err()
            .to_string()
            .contains("快应用")
    );
}

#[test]
fn exporter_words_are_signed_and_raw_track_geometry_survives_edits() {
    let lab = Lab::new();
    lab.frame("image_0004.png", 8, 5, FG);
    let doc = json!({"name":"Crossing","id":"87010010","previewImg":"p","elementsNormal":[
        {"x":65533,"y":12,"prop7Index":0,"prop7Length":52,"prop7Raw":"181100500000E80303000002000000000300000000000000003B000007000C0098000C0000000500040000020000000000000000",
            "type":"widge_process","image":"图","dataSrc":"1011"},
        {"x":55,"y":80,"prop7Index":1,"prop7Length":40,"prop7Raw":"084100400000E8030500000200000000010000000000000000640000360036000000100E32000500",
            "type":"widge_process","image":"alt","dataSrc":"0841"},
        {"x":114,"y":141,"type":"widge_pointer","dataSrc":"1811","image":"图","interval":60,"maxValue":60,
            "imageRotateX":65535,"imageRotateY":3,"allAngle":61936}
    ]});
    let target = resolve_target("xmws3").unwrap();
    compile_for_target(&project(&lab, doc.clone()), target).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let element = rows.iter().find(|r| r["type"] == "element").unwrap();
    assert_eq!(element["x"], -3);
    let tracks = rows
        .iter()
        .filter(|r| r["type"] == "progress")
        .collect::<Vec<_>>();
    assert_eq!(tracks[0]["source"], "1011");
    assert_eq!(tracks[0]["range"], json!([0, 59]));
    assert_eq!(tracks[0]["geometry"]["end"], json!([152, 12]));
    assert_eq!(tracks[1]["geometry"]["sweep_tenths"], 3600);
    let hand = rows.iter().find(|r| r["type"] == "pointer").unwrap();
    assert_eq!(hand["pivot"], json!([-1, 3]));
    assert_eq!(hand["sweep_tenths"], -3600);
    let mut tick = doc.clone();
    tick["elementsNormal"][2]["interval"] = json!(0);
    compile_for_target(&project(&lab, tick), target).unwrap();
    let updated = lab.details();
    let pointer = updated["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "pointer")
        .unwrap();
    assert_eq!(pointer["interval_ms"], 1000);
    let mut bad = doc;
    bad["elementsNormal"][0]["prop7Length"] = json!(40);
    let err = compile_for_target(&project(&lab, bad), target)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("prop7Raw") && err.contains("第 1 个控件"),
        "{err}"
    );
}

#[test]
fn gmf_rebuilds_exported_native_text_in_groups_and_on_the_page() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    // Actual Mi8WfBinTool export: the catch-all type is widge_process.
    // Color and three sources are part of a label, not a progress record.
    let raw = "0000000000000000DEFFC0001C4300000900000000D4A00000000000000000000000000000000000000000000E030000253032643A253032643A25303264081110111811";
    let mut d = json!({"name":"Live","id":"123","previewImg":"p",
        "elementsNormal":[
            {"type":"widge_process","x":0,"y":34,"prop7Length":68,"prop7Raw":raw,"dataSrc":"0000"},
            {"type":"element","x":5,"y":96,"prop9Raw":one_child(0x0700000a,0,&[])}],
        "extraProp7Normal":[{"idx":10,"raw":raw.replacen("0000DEFFC0001C43", "FA00DEFFC0001C45", 1)}]
    });
    let target = resolve_target("xmb11").unwrap();
    compile_for_target(&project(&lab, d.clone()), target).unwrap();
    let doc = lab.details();
    let texts = doc["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["type"] == "system_text")
        .collect::<Vec<_>>();
    assert_eq!(texts.len(), 2);
    // The nested editor label uses Noto Sans and requests 250 ms.
    assert!(
        texts
            .iter()
            .any(|t| t["font_id"] == 5 && t["interval_ms"] == 250)
    );
    assert!(
        texts
            .iter()
            .any(|t| t["font_id"] == 3 && t["interval_ms"] == 0)
    );
    for t in texts {
        assert_eq!(t["sources"], json!(["0811", "1011", "1811"]));
        assert_eq!(t["format"], "%02d:%02d:%02d");
        assert_eq!(t["color"], "c0ffde");
        assert_eq!(t["alignment"], "center");
        assert_eq!(t["bounds"]["width"], 212);
    }
    let mut taps = d.clone();
    taps["elementsNormal"][0]["jumpName"] = json!("alarm");
    taps["elementsNormal"][1] = json!({
        "type":"widge_pointer","x":102,"y":173,"dataSrc":"1811","image":"hand",
        "maxValue":60,"interval":1000,"imageRotateX":4,"imageRotateY":81,
        "allAngle":3600,"jumpName":"timer"
    });
    lab.frame("hand.png", 9, 86, FG);
    compile_for_target(&project(&lab, taps), target).unwrap();
    let doc = lab.details();
    let records = doc["pages"][0]["records"].as_array().unwrap();
    for (i, (width, height, x, y)) in [(212, 40, 0, 34), (164, 164, 102, 173)]
        .into_iter()
        .enumerate()
    {
        let elem = &records[i];
        let hit = records.iter().find(|r| r["id"] == elem["target"]).unwrap();
        let content = &hit["children"][0];
        assert_eq!(hit["width"], width);
        assert_eq!(hit["height"], height);
        let pos = |k: &str| elem[k].as_i64().unwrap() + content[k].as_i64().unwrap();
        assert_eq!((pos("x"), pos("y")), (x, y));
    }

    d["extraProp7Normal"][0]["raw"] = json!(raw.replace("25303264", "25303273"));
    let err = compile_for_target(&project(&lab, d), target)
        .unwrap_err()
        .to_string();
    assert!(err.contains("prop7[10]") && err.contains("整数"), "{err}");
}

#[test]
fn gmf_recovers_full_ranges_missing_frames_and_keeps_user_overrides() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    let mut d = json!({"name":"Span","id":"123","previewImg":"p",
        "elementsNormal":[
          {"type":"widge_pointer","x":55,"y":105,"prop7Index":0,
           "dataSrc":"2021","image":"图","maxValue":16,"interval":1000,
           "imageRotateX":4,"imageRotateY":42,"pointerUnknow25":124,"pointerUnknow26":252,"allAngle":1800,
           "prop7Raw":"202100300000E80300000002000000000010270004002A007CFC080700000000"},
          {"type":"widge_imagelist","x":166,"y":114,"prop7Index":3,"dataSrc":"1911",
           "imageList": ["图","alt","图","alt","图","alt"],"imageIndexList":[0,0,1,5,6,65535],
           "prop7Raw":"191100200000000003000003000600000000008000000000010000000500000006000000FFFFFF7F"},
          {"type":"widge_dignum","x":92,"y":126,"imageList":vec!["图";12],
           "prop7Raw":"082814120000e80306000003fbfc000000000000","dataSrc":"082814","spacing":1}]
    });
    for (maximum, reading, expected) in [(16, 5, 10000), (12000, 4, 12000)] {
        d["elementsNormal"][0]["maxValue"] = json!(maximum);
        d["elementsNormal"][1]["imageIndexList"][3] = json!(reading);
        compile_for_target(&project(&lab, d.clone()), resolve_target("xmb11").unwrap()).unwrap();
        let doc = lab.details();
        let rows = doc["pages"][0]["records"].as_array().unwrap();
        let find = |ty: &str| rows.iter().find(|v| v["type"] == ty).unwrap();
        assert_eq!(find("pointer")["range"], json!([0, expected]));
        assert_eq!(
            find("selection")["values"],
            json!([i32::MIN, 0, 1, reading, 6, i32::MAX])
        );
        assert_eq!(find("selection")["missing_frame"], 5);
        assert_eq!(find("digits")["point_spacing"], -5);
        assert_eq!(find("digits")["spacing"], 1);
    }
}

#[test]
fn gmf_named_pages_distinguish_style_flags_from_counts_and_share_only_the_cover() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    let target = resolve_target("xmb11").unwrap();
    let page = |name: &str, dir: &str, width: u32| {
        lab.write(
            &format!("src/{dir}/item.png"),
            png(width, 4, &BG.repeat((width * 4) as usize)),
        );
        json!({"name":name,"imageDir":dir,"elements":[{"x":5,"y":6,"type":"element","image":"item"}]})
    };
    let mut d = json!({"name":"Mint","id":"123","previewImg":"p","faceStyleCount":4,
        "faces":[page("Mint","images",6),page("Mint","images_face_01",7)]
    });
    compile_for_target(&project(&lab, d.clone()), target).unwrap();
    let info = lab.details();
    assert_eq!(info["pages"][1]["mode"], "aod");
    d["faceStyleCount"] = json!(6);
    d["faces"].as_array_mut().unwrap().extend([
        page("Cloud", "images_face_02", 8),
        page("Cloud", "images_face_03", 9),
    ]);
    compile_for_target(&project(&lab, d.clone()), target).unwrap();
    let info = lab.details();
    let pages = info["pages"].as_array().unwrap();
    assert_eq!(
        pages[0]["theme"]["preview_offset"],
        pages[2]["theme"]["preview_offset"]
    );
    for (i, p) in pages.iter().enumerate() {
        assert_eq!(p["mode"], if i % 2 == 1 { "aod" } else { "normal" });
        let image = p["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["type"] == "image")
            .unwrap();
        assert_eq!(image["image"]["width"], 6 + i);
    }
    d["faces"][2]["previewImg"] = json!("other");
    lab.write(
        "src/images_face_02/other.png",
        png(134, 328, &FG.repeat(134 * 328)),
    );
    compile_for_target(&project(&lab, d.clone()), target).unwrap();
    let pages = &lab.details()["pages"];
    assert_ne!(
        pages[0]["theme"]["preview_offset"],
        pages[2]["theme"]["preview_offset"]
    );
    d["faces"].as_array_mut().unwrap().pop();
    let err = compile_for_target(&project(&lab, d), target)
        .unwrap_err()
        .to_string();
    assert!(err.contains("成对"), "{err}");
}

#[test]
fn gmf_nested_references_keep_the_same_edits_as_the_top_level_group() {
    let lab = Lab::new();
    // Image 82 is gone. Both the outer reference and the top-level
    // placement must resolve its replacement and the edited child offset.
    let d = json!({"name":"Edited","id":"123","previewImg":"p",
        "elementsNormal":[
            {"type":"element","x":20,"y":20,"prop9Index":8},
            {"type":"element","x":32,"y":75,"prop9Index":6,
                "jumpRaw":one_child(0x02000052,0,&[]),"image":"图","jumpName":"New",
                "targetPairs":[{"groupId":2,"groupIndex":82,"x":9,"y":15}]}],
        "extraProp9Normal":[{"idx":8,"raw":one_child(0x09000006,0,&[])}]
    });
    compile_for_target(&project(&lab, d), resolve_target("xmws3").unwrap()).unwrap();
    let info = lab.details();
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let edited: Vec<_> = rows.iter().filter(|v| v["name"] == "New").collect();
    assert_eq!(edited.len(), 2);
    for panel in edited {
        let child = &panel["children"][0];
        assert_eq!(child["x"], 9);
        assert_eq!(child["y"], 15);
        let image = rows
            .iter()
            .find(|row| row["id"] == child["target"])
            .unwrap();
        assert_eq!(image["image"]["width"], 5);
    }
}

#[test]
fn linked_prop8_keeps_gmf_selection_order_even_with_localized_names() {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    for dir in ["images", "images_aod"] {
        for id in [1, 2] {
            lab.write(
                &format!("src/{dir}/image_{id:04}.png"),
                png(4, 4, &FG.repeat(16)),
            );
        }
    }
    let choice = |letter: &str| {
        let mut raw = one_child(0x02000001, 4, &0x02000002u32.to_le_bytes());
        raw.replace_range(0..2, letter);
        raw.replace_range(72..80, "02000002");
        raw
    };
    let slot = |a: &str, b: &str| {
        json!({
          "type":"element_editable","x":35,"y":90,
          "prop8Length":20,"prop8Raw":"020002000b0000090c0000090400000031000000",
          "editableConfigs":[{"idx":11,"raw":choice(a)},{"idx":12,"raw":choice(b)}]
        })
    };
    let req = project(
        &lab,
        json!({
          "id":"123","name":"Local","previewImg":"p",
          "elementsNormal":[slot("62","61")],"elementsAod":[slot("43","44")]
        }),
    );
    compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    let info = lab.details();
    for (index, name) in ["b", "C"].iter().enumerate() {
        let rows = info["pages"][index]["records"].as_array().unwrap();
        let options = rows.iter().find(|r| r["type"] == "options").unwrap();
        assert_eq!(options["link"], 1);
        let first = rows
            .iter()
            .find(|r| r["id"] == options["targets"][0])
            .unwrap();
        assert_eq!(&first["name"], name);
    }
}

#[test]
fn exported_numeric_clock_retains_the_same_face_and_fields_in_all_inputs() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let target = resolve_target("xmb11").unwrap();
    let xml = extended_xml(
        466,
        "",
        r#"<Widget Shape="33" X="0" Y="34" Width="212" Height="40"
        Format="{0:D2}:{1:D2}:{2:D2}" Data_Src_List="@hour|@minute|@second"
        v:font="system-digits" v:size="28" Alignment="1"/>"#,
    );
    // Mi8WfBinTool prop7Raw populated from the numeric clock.
    let raw = "0000000000000000DEFFC0001C4400000900000000D4A00000000000000000000000000000000000000000000E030000253032643A253032643A25303264081110111811";
    let gmf = project(
        &lab,
        json!({"name":"Scope","id":"123","previewImg":"p",
            "elementsNormal":[{"type":"widge_process","prop7Raw":raw,"dataSrc":"0000","x":0,"y":34}]
        }),
    );
    lab.write(PROJECT, xml);
    lab.write("src/watchface.xml", r#"<watchface name="Scope"><screen preview="images/p.png">
       <text style="top:34px;font-family:system-digits;font-size:28px;height:40px;text-align:center">{hour:D2}:{minute:D2}:{second:D2}</text>
    </screen></watchface>"#);
    lab.write("src/manifest.xml", r#"<Watchface name="Scope" id="87010041" width="212" height="520">
      <Resources>
        <Image name="cover" src="images/p.png"/>
        <DataItemText name="clock" fontId="4" fontSize="28" w="212" h="40" align="center" string="%02d:%02d:%02d">
          <Content source="timeHour"/><Content source="timeMinute"/><Content source="timeSecond"/>
        </DataItemText>
      </Resources><Theme type="normal" preview="@cover"><Layout ref="@clock" y="34"/></Theme></Watchface>"#);
    for entry in [
        PROJECT,
        "src/wfDef.json",
        "src/manifest.xml",
        "src/watchface.xml",
    ] {
        let req = CompileRequest {
            project: lab.path(entry),
            ..gmf.clone()
        };
        compile_for_target(&req, target).unwrap();
        let doc = lab.details();
        let clock = doc["pages"][0]["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["type"] == "system_text")
            .unwrap();
        assert_eq!(clock["font_id"], 4);
        assert_eq!(clock["format"], "%02d:%02d:%02d");
        assert_eq!(clock["sources"], json!(["0811", "1011", "1811"]));
    }
}

#[test]
fn timezone_roundtrips_the_single_panel_slot_without_editor_artwork() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/images/image_0001.png", png(4, 4, &FG.repeat(16)));
    let mut raw = one_child(0x02000001, 0x1000, &[60, 0, 30, 0]);
    raw.replace_range(92..96, "0000");
    let req = project(
        &lab,
        json!({"id":"123","name":"City","previewImg":"p","elementsNormal":[{
        "type":"element_editable","x":35,"y":90,"prop8Length":8,"prop8Raw":"010060000b000009",
        "editableConfigs":[{"idx":11,"raw":raw}]}]}),
    );
    compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    let info = lab.details();
    assert_eq!(info["page_flags"], 0);
    let rows = info["pages"][0]["records"].as_array().unwrap();
    let opt = rows.iter().find(|r| r["type"] == "options").unwrap();
    assert_eq!(opt["mode"], 0x60);
    let group = rows.iter().find(|r| r["id"] == opt["targets"][0]).unwrap();
    assert_eq!(group["flags"], 0x1000);
    assert_eq!(group["width"], 30);
}

#[test]
fn timezone_and_plain_panel_share_gmf_positions_without_choice_images() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/images/image_0001.png", png(4, 4, &FG.repeat(16)));
    let mut raw = one_child(0x02000001, 0x1000, &[60, 0, 30, 0]);
    raw.replace_range(92..96, "0000");
    let slot = |idx: u8, mode: u8| {
        json!({
        "type":"element_editable","x":4,"y":90,"prop8Length":16,
        "prop8Raw":format!("0100{mode:02x}02{idx:02x}0000090400010008000200"),
        "editableConfigs":[{"idx":idx,"raw":raw}]})
    };
    let req = project(
        &lab,
        json!({"id":"123","name":"Position","previewImg":"p","elementsNormal":[slot(11,0x61),slot(12,1)]}),
    );
    compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    let info = lab.details();
    assert_eq!(info["page_flags"], 2);
    let slots = info["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "options")
        .collect::<Vec<_>>();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0]["mode"], 0x261);
    assert_eq!(slots[1]["mode"], 0x201);
    for slot in slots {
        assert_eq!(slot["positions"], json!([[4, 64], [8, 128]]));
    }
}
