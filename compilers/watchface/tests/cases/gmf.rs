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
