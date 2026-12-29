//! The public catalogue, filtered target queries and compiled records
//! must agree for named and numeric inputs.
use super::*;

#[test]
fn target_source_lists_media_and_numeric_bindings_agree() {
    let lab = Lab::new();
    let all = lab.cmd(&["sources"]);
    assert!(!lab.err(&["sources", "--target", "wrong"]).is_empty());
    for target in velalab_watchface::targets().unwrap() {
        let id = target.id;
        let has = |code: &str| match code {
            "6042" | "6842" => matches!(id, "xmws5" | "xmws541"),
            "082E" | "102E" => id == "xmws541",
            "1034" | "2034" => id == "xmws5",
            "2852" | "3052" | "3852" => matches!(id, "xmws5" | "xmws541" | "xmb11" | "xmb11nfc"),
            "4014" => target.timezone_picker,
            "7832" => target.weather_icon,
            _ => true,
        };
        let listed = lab.cmd(&["sources", "--target", id]);
        let fields = all
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| has(f["code"].as_str().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(listed, json!(fields), "{id}");
        assert_eq!(target.training_metrics, has("2852"));
        assert_eq!(target.wrist_attitude, has("6042"));
        assert_eq!(target.uv_exposure, has("082E"));
        assert_eq!(target.solar_hours_12, has("1034"));
    }
    let xml = document(
        r#"
        <text media="(supports: wrist_attitude)">{wrist_roll} {wrist_pitch}</text>
        <text media="(supports: uv_exposure)">{uva_today} {uvb_today}</text>
        <text media="(supports: solar_hours_12)">{sunrise_hour12} {sunset_hour12}</text>
        <text media="(lacks: wrist_attitude)">{second}</text>"#,
    );
    for (id, second_row) in [
        ("xmws541", json!(["082E", "102E"])),
        ("xmws5", json!(["1034", "2034"])),
    ] {
        if id == "xmws5" {
            lab.set_preview(480, 480);
        }
        let doc = build(&lab, &xml, id);
        let text = records(&doc, 0, "system_text");
        assert_eq!(text.len(), 2);
        assert_eq!(text[0]["sources"], json!(["6042", "6842"]));
        assert_eq!(text[1]["sources"], second_row);
    }
    lab.set_preview(466, 466);
    let d = build(&lab, &xml, "xmws4");
    assert_eq!(records(&d, 0, "system_text")[0]["sources"], json!(["1811"]));
    for (key, field) in [
        ("wrist_attitude", "wrist_roll"),
        ("uv_exposure", "uvb_today"),
        ("solar_hours_12", "sunset_hour12"),
        ("training_metrics", "training_load_level"),
    ] {
        error(
            &lab,
            &document(&format!("<text>{{{field}}}</text>")),
            "xmws4",
            key,
        );
    }
    error(
        &lab,
        &document(r#"<line value="{battery}" max="{wrist_pitch}" style="width:80px;height:5px"/>"#),
        "xmws4",
        "wrist_attitude",
    );
    error(
        &lab,
        &document(
            r#"<choose><when test="{uva_today} &lt; 3"><text>A</text></when><otherwise><text>B</text></otherwise></choose>"#,
        ),
        "xmws4",
        "uv_exposure",
    );
    // Project type 462 contains both S4 and S5 41mm. A raw input cannot
    // borrow one renderer's feature without selecting the actual target.
    let raw = extended_xml(
        462,
        "",
        r#"<Widget Shape="31" Index_Src="6842" BitmapList="0:图.png|10:alt.png"/>"#,
    );
    lab.write(PROJECT, &raw);
    lab.rejected(ID, "xmws541");
    compile_for_target(&lab.request(), resolve_target("xmws541").unwrap()).unwrap();
    assert_eq!(records(&lab.details(), 0, "selection")[0]["source"], "6842");
}

#[test]
fn training_card_keeps_zero_distinct_from_missing_and_recovery_hours_decimal() {
    let lab = Lab::new();
    lab.write("src/fonts/Dial.ttf", FONT);
    let xml = include_str!("../../fixtures/recovery.xml").replace("{canvas}.jpg", "p.png");
    for target in velalab_watchface::targets().unwrap() {
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, &xml, target.id);
        let labels = records(&doc, 0, "system_text");
        let state = records(&doc, 0, "selection");
        if !target.training_metrics {
            assert!(state.is_empty());
            assert!(records(&doc, 0, "group").is_empty());
            assert_eq!(labels[1]["sources"], json!(["0821"]));
            continue;
        }
        assert_eq!(records(&doc, 0, "group")[0]["flags"], 0x1393);
        assert_eq!(labels[1]["sources"], json!(["2852", "3052"]));
        assert_eq!(labels[2]["format"], "R %.1f H");
        assert_eq!(labels[2]["sources"], json!(["3852"]));
        for (r, code, missing) in [(state[0], "2852", 5), (state[1], "3052", 4)] {
            assert_eq!(r["source"], code);
            assert_eq!(r["missing_frame"], missing);
        }
        let digit = records(&doc, 0, "digits")[0];
        assert_eq!(digit["source"], "3852");
        assert_eq!(digit["decimals"], 1);
    }

    // A numeric project field must pass the same target gate, including
    // when it is attached to a static placeholder rather than a reading.
    lab.set_preview(466, 466);
    let raw = extended_xml(
        462,
        "",
        r#"<Widget Shape="30" Bitmap="图.png" Visible_Src="3" v:health-source="2852"/>"#,
    );
    lab.write(PROJECT, &raw);
    lab.rejected(ID, "training_metrics");
    compile_for_target(&lab.request(), resolve_target("xmws541").unwrap()).unwrap();
    assert_eq!(records(&lab.details(), 0, "selection")[0]["source"], "2852");
}

#[test]
fn fresh_solar_hours_and_event_driven_wrist_readings_have_different_lifetimes() {
    let lab = Lab::new();
    lab.set_preview(480, 480);
    let xml = document(
        r#"
        <text>{sunrise_hour12} {sunset_hour12}</text>
        <choose><when test="{second_ones} &lt; 5"><text>A {sunrise_hour12}</text></when>
                <otherwise><text>B {sunset_hour12}</text></otherwise></choose>
        <choose><when test="{wrist_pitch} &lt; 0"><text>C {sunset_hour12}</text></when>
                <otherwise><text>D {sunrise_hour12}</text></otherwise></choose>"#,
    );
    let doc = build(&lab, &xml, "xmws5");
    assert_eq!(records(&doc, 0, "switch").len(), 2);
    for (name, code) in [("wrist_pitch", "6842"), ("wrist_roll", "6042")] {
        // Even a permanent second subscriber cannot prevent a visible
        // zero before the next motion event reaches a recreated widget.
        error(&lab, &xml.replace("sunrise_hour12", name), "xmws5", code);
        let lifted = document(&format!(
            r#"<choose><when test="{{second_ones}} &lt; 5"><text>{{{name}}}</text><text>A</text></when>
               <otherwise><text>{{{name}}}</text><text>B</text></otherwise></choose>"#
        ));
        let doc = build(&lab, &lifted, "xmws5");
        assert_eq!(records(&doc, 0, "system_text").len(), 3);
    }
}

#[test]
fn signed_readings_need_a_minus_before_any_missing_mask_in_every_input() {
    let lab = Lab::new();
    let target = resolve_target("xmws3").unwrap();
    for count in [10, 11] {
        let files = vec!["图.png"; count].join("|");
        lab.write(
            PROJECT,
            extended_xml(
                362,
                "",
                &format!(
                    r#"<Widget Shape="32" Digits="4" Value_Src="@altitude" BitmapList="{files}"/>"#
                ),
            ),
        );
        let frames = r#"<frame src="images/图.png"/>"#.repeat(count);
        lab.write(
            ENTRY,
            document(&format!(
                r#"<panel><digits value="{{temperature}}" cells="3">{frames}</digits></panel>"#
            )),
        );
        lab.write(
            "src/wfDef.json",
            json!({"name":"Fall", "id":"123", "previewImg":"p",
            "elementsNormal":[{"x":8,"y":20,"type":"widge_dignum","dataSrc":"203103",
              "imageList":vec!["图";count]}]})
            .to_string(),
        );
        let images = r#"<Image src="images/图.png"/>"#.repeat(count);
        lab.write("src/manifest.xml",format!(r#"<Watchface name="Fall" id="87010041" width="466" height="466">
        <Resources><Image name="cover" src="images/p.png"/>
          <ImageArray name="d">{images}</ImageArray>
          <DataItemImageNumber name="alt" ref="@d" source="systemSensorFusionAltitude" totalDigits="4"/>
        </Resources><Theme type="normal" preview="@cover"><Layout ref="@alt"/></Theme></Watchface>"#));
        for entry in [PROJECT, ENTRY, "src/wfDef.json", "src/manifest.xml"] {
            let req = CompileRequest {
                project: lab.path(entry),
                ..lab.request()
            };
            let result = compile_for_target(&req, target);
            if count == 10 {
                let e = result.unwrap_err().to_string();
                assert!(e.contains("minus"), "{entry}: {e}");
            } else {
                result.unwrap();
            }
        }
    }
    lab.set_preview(480, 480);
    let frames = r#"<frame src="images/图.png"/>"#.repeat(10);
    for name in [
        "wrist_roll",
        "wrist_pitch",
        "feels_like",
        "temperature_f",
        "tomorrow_low",
    ] {
        let xml = document(&format!(
            r#"<digits value="{{{name}}}" cells="4" hide-missing="true">{frames}</digits>"#
        ));
        error(&lab, &xml, "xmws5", "minus");
        let doc = build(
            &lab,
            &xml.replace("</digits>", r#"<frame src="images/图.png"/></digits>"#),
            "xmws5",
        );
        assert!(records(&doc, 0, "selection")[0]["missing_frame"].is_number());
    }
}

#[test]
fn health_visibility_uses_the_exact_declared_field_and_inherits_it() {
    let lab = Lab::new();
    lab.write("src/Dial.ttf", FONT);
    let paths = (0..10)
        .map(|i| {
            let name = format!("{i}.png");
            lab.frame(&name, 5, 7, [i * 20, 50, 80, 255]);
            name
        })
        .collect::<Vec<_>>();
    let body = format!(
        r#"
        <Widget Shape="34" Visible_Src="3" v:health-source="@spo2">
          <Widget Shape="30" Bitmap="图.png"/>
        </Widget>
        <Widget Shape="31" Index_Src="@heart_zone" Value_Src="0" Visible_Src="6"
                BitmapList="0:0.png|4:1.png"/>
        <Widget Shape="34" Visible_Src="6" v:health-source="0821">
          <Widget Shape="32" Digits="3" BitmapList="{}" Value_Src="@steps" Visible_Src="6" Blanking="1"/>
        </Widget>
        <Widget Shape="33" Visible_Src="6" Width="466" Height="42" Format="V{{0:D3}}"
                v:font="Dial.ttf" v:size="26" Data_Src_List="@stress"/>"#,
        paths.join("|")
    );
    let fprj = extended_xml(362, r#"v:format="auto""#, &body).replace("望月", "Test");
    lab.write(PROJECT, &fprj);
    lab.build();
    let reference = lab.details();
    let xml = document(r#"
        <image src="images/图.png" unavailable="{spo2}"/>
        <atlas value="{heart_zone}" hide-missing="true">
            <frame at="0" src="images/0.png"/>
            <frame at="4" src="images/1.png"/>
        </atlas>
        <digits value="{steps}" cells="3" src="images/{digit}.png" hide-missing="true"/>
        <text hide-missing="true" style="font-family:Dial;font-size:26px;height:42px">V{stress:D3}</text>"#)
        .replace("</watchface>", r#"<style>@font-face {font-family:Dial;src:url("Dial.ttf");}</style></watchface>"#);
    let doc = build(&lab, &xml, "xmws3");
    for kind in ["digits", "selection", "element", "atlas"] {
        assert_eq!(
            records(&doc, 0, kind),
            records(&reference, 0, kind),
            "{kind}"
        );
    }
    for (a, b, why) in [
        (r#"v:health-source="@spo2""#, "", "未指定健康数据源"),
        (r#"Visible_Src="3""#, "", "同一控件"),
        ("@spo2", "@temperature", "健康数据源"),
        ("@spo2", "f021", "健康数据源"),
        ("0821", "@heart_rate", "冲突"),
        ("@heart_zone", "@battery", "健康数据源"),
        ("@stress", "@stress|@step_target", "单个健康数据源"),
        ("@stress", r#"@stress" v:health-source="@spo2"#, "冲突"),
    ] {
        lab.write(PROJECT, fprj.replace(a, b));
        lab.rejected(ID, why);
    }
}
