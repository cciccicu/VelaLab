use super::*;

const CLIPS: &str = r#"<animation interval-ms="100">
    <clip pause-frame="1">
        <frame src="images/图.png"/>
        <frame src="images/alt.png"/>
    </clip>
    <clip play="reverse" pause-frame="0">
        <frame src="images/图.png" duration-ms="150"/>
        <frame src="images/alt.png" duration-ms="150"/>
    </clip>
</animation>"#;

#[test]
fn clip_timing_preserves_playback_pause_and_rotation() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = document(&format!(
        r#"<group style="left:60px;top:118px;width:18px;height:30px;rotate:90deg">{CLIPS}</group>
        <animation interval-ms="120" repeat="2"><frame src="images/图.png"/><frame src="images/alt.png"/></animation>
        <choose><when test="{{second_ones}} &lt; 5"><text>A</text></when><otherwise><text>B</text></otherwise></choose>"#
    ));
    let doc = build(&lab, &xml, "xmb11");
    assert_eq!(doc["format_version"], 0x903);
    let anim = records(&doc, 0, "animation");
    assert_eq!(anim.len(), 2);
    assert_eq!(anim[0]["bytes"], 24);
    assert_eq!(anim[0]["repeat"], 1);
    assert_eq!(anim[0]["interval_ms"], 50);
    let atlases = records(&doc, 0, "atlas");
    assert_eq!(
        anim[0]["clips"],
        json!([
            {"atlas":atlases[0]["id"],"pause_frame":2},
            {"atlas":atlases[1]["id"],"pause_frame":3}
        ])
    );
    assert_eq!(
        anim[1]["clips"],
        json!([{"atlas":atlases[2]["id"],"pause_frame":0}])
    );
    assert_eq!(anim[1]["bytes"], 16);
    assert_eq!(anim[1]["repeat"], 2);
    assert_eq!(anim[1]["interval_ms"], 120);
    lab.cmd(&["unpack", "out/moon.face", "-o", "clips"]);
    for (i, expected) in [
        vec![135, 135, 0, 0],
        vec![0, 0, 0, 135, 135, 135],
        vec![135, 0],
    ]
    .iter()
    .enumerate()
    {
        let image = &atlases[i]["image"];
        let frames = image["frames"].as_array().unwrap();
        assert_eq!(frames.len(), expected.len());
        for (f, a) in frames.iter().zip(expected) {
            let (w, h, buf) = decoded(&lab.path("clips").join(f["path"].as_str().unwrap()));
            assert_eq!((w, h), if i == 2 { (5, 7) } else { (7, 5) });
            assert_eq!(buf[3], *a);
        }
    }
    let off = anim[0]["offset"].as_u64().unwrap() as usize;
    let path = lab.path("out/moon.face");
    let bytes = fs::read(&path).unwrap();
    for (index, byte, why) in [
        (0, 3, "长度"),
        (1, 0, "类型"),
        (16, 0xfe, "不存在"),
        (20, 6, "暂停帧"),
        (23, 1, "暂停帧"),
    ] {
        let mut changed = bytes.clone();
        changed[off + index] = byte;
        fs::write(&path, changed).unwrap();
        let msg = inspect(&path).unwrap_err().to_string();
        assert!(msg.contains(why), "{msg}");
    }
}

#[test]
fn clip_capabilities_select_the_actual_directory_layout() {
    let lab = Lab::new();
    let xml = document(&format!(
        r#"{}
        <animation interval-ms="50" media="(lacks: animation_clips)">
            <frame src="images/图.png"/><frame src="images/alt.png"/>
        </animation>"#,
        CLIPS.replace(
            "<animation ",
            r#"<animation media="(supports: animation_clips)" "#
        )
    ));
    let mut enabled = vec![];
    for t in velalab_watchface::targets().unwrap() {
        let (w, h) = t.profile.preview_sizes[0];
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, &xml, t.id);
        let anim = records(&doc, 0, "animation");
        assert_eq!(anim.len(), 1);
        if t.animation_clips {
            enabled.push(t.id);
            assert_eq!(doc["format_version"], 0x903);
            assert_eq!(anim[0]["clips"].as_array().unwrap().len(), 2);
        } else {
            assert_eq!(doc["format_version"], 0x800);
            assert_eq!(anim[0]["bytes"], 12);
            assert_eq!(anim[0]["clips"].as_array().unwrap().len(), 1);
            assert!(anim[0]["clips"][0].get("pause_frame").is_none());
            error(&lab, &document(CLIPS), t.id, "animation_clips");
        }
    }
    enabled.sort();
    assert_eq!(
        enabled,
        [
            "xmb10",
            "xmb10nfc",
            "xmb10p",
            "xmb11",
            "xmb11nfc",
            "xmrw6",
            "xmws441",
            "xmws4xring",
            "xmws5",
            "xmws541"
        ]
    );
}

#[test]
fn clip_errors_reject_ambiguous_timing_mixing_and_overflow() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    for (a, b, why) in [
        ("pause-frame=\"0\"", "pause-frame=\"2\"", "末帧"),
        ("<animation ", r#"<animation src="loop.gif" "#, "src"),
        ("<animation ", r#"<animation pause-frame="0" "#, "各个 clip"),
        (
            "<clip play=",
            r#"<frame src="images/图.png"/><clip play="#,
            "并列",
        ),
        ("150", "173", "255 帧"),
        (r#"<clip play="#, r#"<clip repeat="0" play="#, "repeat"),
        ("images/alt.png", "images/p.png", "首帧"),
    ] {
        error(&lab, &document(&CLIPS.replace(a, b)), "xmb11", why);
    }
    let size = CLIPS
        .replace(r#" play="reverse" pause-frame="0""#, "")
        .replace(
            r#"src="images/图.png" duration"#,
            r#"src="images/p.png" duration"#,
        )
        .replace(
            r#"src="images/alt.png" duration"#,
            r#"src="images/p.png" duration"#,
        );
    error(&lab, &document(&size), "xmb11", "第一段相同");
}

#[test]
fn a_common_tolerated_tick_is_found_before_allocating_holds() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    // Fitting separately gives 170 and 173 with GCD 1 and 340/346 frames.
    // A 171ms shared tick hits all four transitions within 4ms.
    let xml = document(&CLIPS.replace("100", "170").replace("150", "173"));
    let tolerance = |ms| {
        xml.replace(
            "<animation ",
            &format!(r#"<animation tolerance-ms="{ms}" "#),
        )
    };
    error(&lab, &tolerance(0), "xmb11", "255 帧");
    let fine = build(&lab, &tolerance(3), "xmb11");
    assert_eq!(records(&fine, 0, "animation")[0]["interval_ms"], 7);
    for img in records(&fine, 0, "atlas") {
        assert_eq!(img["image"]["frames"].as_array().unwrap().len(), 49);
    }
    let doc = build(&lab, &tolerance(4), "xmb11");
    let anim = records(&doc, 0, "animation")[0];
    assert_eq!(anim["interval_ms"], 171);
    for img in records(&doc, 0, "atlas") {
        assert_eq!(img["image"]["frames"].as_array().unwrap().len(), 2);
    }
}
