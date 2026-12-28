use super::*;
use velalab_watchface::{compile_for_target, resolve_target};

const ENTRY: &str = "resources/manifest.xml";
const SOURCE: &str = r##"<Watchface id="012345678901" name="@title" width="212" height="520">
  <Resources>
    <Translation name="title">
      <Item language="pt_PT" str="Comboio"/>
      <Item language="en_US" str="Train"/>
      <Item language="pt_BR" str="Trem"/>
    </Translation>
    <Image name="preview" src="cover.png"/>
    <Image name="panel" src="label.png" format="indexed8"/>
    <Image name="point" src="label.png" format="RGBA32" compressMethod="none"/>
    <Widget name="stop" jumpApp="timer" w="142" h="60">
      <Item ref="@line" y="37"/>
      <Item ref="@label"/>
    </Widget>
    <DataItemText name="label" string="%s %02d %d%%" opacity="50" fontSize="21" fontWeight="bold"
       w="142" h="38" letterSpace="-1" longMode="wrap" lineSpace="4">
      <Content source="dateWeekStringShortUpperEN"/>
      <Content source="1108"/>
      <Content source="systemStatusBattery"/>
    </DataItemText>
    <DataItemLineProgressBar name="line" ref="@panel" source="timeSecond" valueRange="59"
        startX="4" endX="137" barWidth="3" indicatorImage="@point" offsetX="-7" offsetY="1"/>
  </Resources>
  <Theme type="normal" preview="@preview"><Layout ref="@stop" x="31" y="180"/></Theme>
  <Theme type="AOD"><Layout ref="@label" x="31" y="202"/></Theme>
</Watchface>"##;

fn manifest() -> (Lab, CompileRequest) {
    let lab = Lab::new();
    lab.write(ENTRY, SOURCE);
    lab.write(
        "description.xml",
        "<watch><deviceType>Q66</deviceType><size>212x520</size><version>2.4.6</version></watch>",
    );
    lab.write("resources/cover.png", png(212, 520, &BG.repeat(212 * 520)));
    lab.write("resources/label.png", png(142, 12, &FG.repeat(142 * 12)));
    let req = CompileRequest {
        project: lab.path(ENTRY),
        ..lab.request()
    };
    (lab, req)
}

#[test]
fn named_resources_compile_to_native_pages_and_typed_labels() {
    let (lab, req) = manifest();
    assert!(compile(&req).unwrap_err().to_string().contains("--target"));
    // Neither the matching screen size nor the manifest's own id overrides the request.
    let error = compile_for_target(&req, resolve_target("xmb10").unwrap()).unwrap_err();
    assert!(error.to_string().contains("Q66"));
    let result = compile_for_target(&req, resolve_target("xmb11").unwrap()).unwrap();
    assert_eq!(result.version_code, 0x020406);
    assert_eq!(result.device_type, None);
    assert_eq!(result.watchface_id, ID);
    let doc = lab.details();
    assert_eq!(doc["title"], "Train");
    let languages = &doc["extended"]["localized_title"];
    assert_eq!(
        languages[1],
        json!({"slot":8,"language":"pt-br","value":"Trem"})
    );
    assert_eq!(
        languages[2],
        json!({"slot":9,"language":"pt-pt","value":"Comboio"})
    );
    let pages = doc["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    let mut labels = vec![];
    for page in pages {
        let rows = page["records"].as_array().unwrap();
        let label = rows.iter().find(|r| r["type"] == "system_text").unwrap();
        assert_eq!(label["format"], "%s %02d %d%%");
        assert_eq!(label["sources"][1], "0811");
        assert_eq!(label["sources"][2], "0841");
        assert_eq!(label["alpha"], 128);
        assert_eq!(label["bounds"]["line_gap"], 4);
        assert_eq!(label["spacing"], -1);
        assert_eq!(label["weight_code"], 8);
        labels.push(label["id"].clone());
    }
    let rows = pages[0]["records"].as_array().unwrap();
    let line = rows.iter().find(|r| r["type"] == "progress").unwrap();
    assert_eq!(line["marker_offset"], json!([-7, 1]));
    assert_eq!(line["source"], "1811");
    let texture = |field: &str| &rows.iter().find(|r| r["id"] == line[field]).unwrap()["image"];
    assert_eq!(texture("image")["format"], 16);
    assert_eq!(texture("marker")["format"], 0);
    let group = rows.iter().find(|r| r["type"] == "group").unwrap();
    assert_eq!(group["children"][0]["target"], line["id"]);
    assert_eq!(group["children"][1]["target"], labels[0]);
    assert_eq!(pages[1]["records"][0]["target"], labels[1]);
}

#[test]
fn invalid_manifests_keep_last_good_output_and_do_not_consume_input_assets() {
    let (lab, mut req) = manifest();
    let t = resolve_target("xmb11").unwrap();
    compile_for_target(&req, t).unwrap();
    let good = lab.read("out/moon.face");
    for (a, b, message) in [
        ("@line", "@stop", "循环"),
        ("@point", "@missing", "missing"),
        ("1108", "NoSuchSource", "NoSuchSource"),
        ("%02d", "%s", "整数"),
        ("%02d", "%99999999d", "整数"),
        ("%d%%", "%d%", "占位符"),
        ("wrap", "clip", "行距"),
        ("label.png", "../cover.png", "路径"),
        ("endX", "endxx", "endxx"),
        ("pt_PT", "pt_BR", "重复"),
        ("RGBA32", "RGB565A8", "RGBA32"),
        ("height=\"520\"", "height=\"512\"", "画布"),
    ] {
        lab.write(ENTRY, SOURCE.replace(a, b));
        let error = compile_for_target(&req, t).unwrap_err().to_string();
        assert!(error.contains(message), "{error}");
        assert_eq!(lab.read("out/moon.face"), good);
    }
    let source=SOURCE.replace("</Resources>",
        r#"<File name="entry" filename="main.lua"/><File name="cfg" filename="resource.bin"/></Resources>"#)
        .replace("<Layout ref=\"@stop\"",r#"<Layout ref="@entry"/><Layout ref="@stop""#);
    lab.write("resources/main.lua", "print('train')");
    lab.write("resources/resource.bin", b"0123");
    lab.write(ENTRY, source);
    compile_for_target(&req, t).unwrap();
    req.output = lab.path("resources/resource.bin");
    let error = compile_for_target(&req, t).unwrap_err().to_string();
    assert!(error.contains("覆盖工程输入"), "{error}");
    assert_eq!(lab.read("resources/resource.bin"), b"0123");
}

#[test]
fn precision_is_separate_from_padding_and_unit_visibility() {
    let (lab, req) = manifest();
    let target = resolve_target("xmb11").unwrap();
    // The same atlas can serve a padded number and one with trailing
    // zeros removed. Both preserve the decimal cells when inspected.
    let atlas = r#"<Image src="label.png"/>"#.repeat(12);
    let resources = format!(
        r#"
     <ImageArray name="d">{atlas}</ImageArray>
     <DataItemImageNumber name="compact" ref="@d" source="@distance_km"
         totalDigits="6" decimalDigits="2" decimalOffsetX="-3"/>
     <DataItemImageNumber name="fixed" ref="@d" source="healthStepKiloMeter"
         totalDigits="6" decimalDigits="2" trailingZero="true"/>
     <DataItemImageNumber name="fahrenheit" ref="@d" source="weatherCurrentTemperatureFahrenheit"
         renderRule="hideWhenUnitMismatch" totalDigits="3"/>
     <DataItemImageValues name="ticks" ref="@d" source="timeCentiSecondHigh" parameter="33"/>
     </Resources>"#
    );
    let src=SOURCE.replace("</Resources>",&resources)
        .replace(r#"<Layout ref="@stop""#, r#"<Layout ref="@compact"/><Layout ref="@fixed"/><Layout ref="@fahrenheit"/><Layout ref="@ticks"/><Layout ref="@stop""#)
        .replace("source=\"timeSecond\"", "source=\"timeSecond\" parameter=\"50\"")
        .replace("dateWeekStringShortUpperEN", "dateLunarStringYear")
        .replace("1108", "@hour12")
        .replace("systemStatusBattery","healthStepTarget");
    lab.write(ENTRY, &src);
    compile_for_target(&req, target).unwrap();
    let doc = lab.details();
    let rows = doc["pages"][0]["records"].as_array().unwrap();
    let get = |source: &str| rows.iter().find(|r| r["source"] == source).unwrap();
    let numbers = rows
        .iter()
        .filter(|r| r["source"] == "1821")
        .collect::<Vec<_>>();
    assert_eq!(numbers.len(), 2);
    assert_eq!(numbers[0]["atlas"], numbers[1]["atlas"]);
    for (n, padded) in numbers.into_iter().zip([false, true]) {
        assert_eq!(n["decimals"], 2);
        assert_eq!(n["digits"], 6);
        assert_eq!(n["trailing_zero"], padded);
        assert_eq!(n["match_unit"], false);
    }
    assert_eq!(get("D031")["match_unit"], true);
    assert_eq!(get("2211")["interval_ms"], 33);
    assert_eq!(get("1811")["interval_ms"], 50);
    let label = rows.iter().find(|r| r["type"] == "system_text").unwrap();
    assert_eq!(label["sources"], json!(["4012", "2811", "2021"]));
    for (field, bad) in [
        ("weatherCurrentTemperatureFahrenheit", "systemStatusBattery"),
        ("parameter=\"33\"", "parameter=\"1\""),
        ("totalDigits=\"6\"", "totalDigits=\"17\""),
    ] {
        lab.write(ENTRY, src.replace(field, bad));
        assert!(compile_for_target(&req, target).is_err());
    }
}

#[test]
fn declared_files_share_the_lua_conversion_and_upgrade_rules() {
    let (lab, req) = manifest();
    let target = resolve_target("xmb11").unwrap();
    let script = "return SCRIPT_PATH .. 'icon.rle'";
    lab.write("resources/lua/main.lua", script);
    lab.write("resources/lua/icon.PNG", png(1, 1, &FG));
    let project = SOURCE
        .replace(
            "<Watchface ",
            r#"<Watchface xmlns:v="urn:velalab:watchface" v:lua-images="i8-rle" "#,
        )
        .replace(
            "</Resources>",
            r#"<File name="main" filename="lua/main.lua"/>
          <File name="face" filename="lua/icon.PNG"/></Resources>"#,
        )
        .replace(
            r#"<Layout ref="@stop""#,
            r#"<Layout ref="@main"/><Layout ref="@stop""#,
        );
    lab.write(ENTRY, &project);
    let result = compile_for_target(&req, target).unwrap();
    assert_eq!(result.version_code, 0x20406);
    lab.cmd(&["unpack", "out/moon.face", "-o", "after"]);
    let prefix = format!("after/app/v{}/lua", result.version_code);
    assert_eq!(lab.read(&format!("{prefix}/main.lua")), script.as_bytes());
    let info = lab.cmd(&[
        "lvgl",
        "decode",
        &format!("{prefix}/icon.rle"),
        "-o",
        "image.png",
    ]);
    assert_eq!(info["image"]["compression"], "rle");
    assert_eq!(decoded(&lab.path("image.png")).2, FG);
    assert_eq!(lab.read("resources/lua/icon.PNG"), png(1, 1, &FG));
    lab.write("resources/lua/Icon.rle", "old");
    lab.write(
        ENTRY,
        project.replace(
            "</Resources>",
            r#"<File name="old" filename="lua/Icon.rle"/></Resources>"#,
        ),
    );
    let error = compile_for_target(&req, target).unwrap_err();
    assert!(error.to_string().contains("重名"), "{error}");
}

#[test]
fn each_preset_keeps_fixed_slots_in_place_on_the_same_page() {
    let (lab, req) = manifest();
    let doc = SOURCE
        .replace(
            "</Resources>",
            r#"
      <Widget name="clock" preview="@panel"><Item ref="@label"/></Widget>
      <Widget name="route" preview="@panel"><Item ref="@line"/></Widget>
      <Slot type="widget" name="fixed">
        <Item ref="@clock"/><Item ref="@route"/>
      </Slot>
      <Slot type="widget" name="moving" movable="true">
        <Item ref="@clock"/>
        <Position x="9" y="124"/><Position x="9" y="390"/>
      </Slot>
    </Resources>"#,
        )
        .replace(
            r#"<Layout ref="@stop" x="31" y="180"/>"#,
            r#"<Layout ref="@fixed" x="31" y="180"/><Layout ref="@moving"/>"#,
        );
    let build = |source: &str| {
        lab.write(ENTRY, source);
        compile_for_target(&req, resolve_target("xmb11").unwrap())
    };
    build(&doc).unwrap();
    let data = lab.details();
    let choices: Vec<_> = data["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r.get("positions"))
        .collect();
    assert_eq!(
        choices,
        [&json!([[31, 180], [31, 180]]), &json!([[9, 124], [9, 390]])]
    );

    let static_first = doc.replace(
        "<Theme type=\"normal\"",
        r#"
      <Theme type="normal" preview="@preview"><Layout ref="@fixed"/></Theme>
      <Theme type="normal""#,
    );
    assert!(
        build(&static_first)
            .unwrap_err()
            .to_string()
            .contains("首位")
    );
    let mismatch = doc.replace(
        r#"name="fixed">"#,
        r#"name="fixed" movable="true">
      <Position x="7" y="15"/><Position x="17" y="15"/><Position x="27" y="15"/>"#,
    );
    assert!(build(&mismatch).unwrap_err().to_string().contains("位置数"));
}
