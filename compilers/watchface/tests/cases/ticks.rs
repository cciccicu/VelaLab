use super::*;

fn pixel(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let offset = (80 * y + x) * 4;
    &frame[offset..offset + 4]
}

#[test]
fn dial_divisions_cover_a_circle_once_and_include_partial_endpoints() {
    let lab = Lab::new();
    let xml = document(
        r##"
        <group style="width:80px;height:80px">
          <ticks count="4" style="STROKE"/>
          <ticks count="3" style="STROKE;start-angle:90deg;sweep-angle:-180deg"/>
          <ticks count="1" style="STROKE;center:50px 48px;start-angle:180deg"/>
        </group>"##,
    )
    .replace(
        "STROKE",
        "radius:35px;tick-length:12.5%;stroke-width:4px;stroke:#ff9900;stroke-linecap:butt",
    );
    let doc = build(&lab, &xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let images = records(&doc, 0, "image");
    // The last mark runs from y=73 to 83. The box clips three rows.
    for (index, area) in [(0, 4 * 40), (1, 3 * 40), (2, 7 * 4)] {
        let (w, h, frame) = pixels(&lab, images[index], 0);
        assert_eq!((w, h), (80, 80));
        assert_eq!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] != 0)
                .count(),
            area
        );
        if index == 2 {
            assert_eq!(pixel(&frame, 50, 78), [255, 153, 0, 255]);
            continue;
        }
        for (x, y) in [(40, 10), (70, 40), (10, 40)] {
            assert_eq!(pixel(&frame, x, y), [255, 153, 0, 255]);
        }
        assert_eq!(pixel(&frame, 40, 70)[3] > 0, index == 0);
    }
}

#[test]
fn step_goal_lights_whole_ticks_without_reserving_one_frame_per_step() {
    let lab = Lab::new();
    let xml = document(r##"
        <bitmap id="pose" style="width:80px;height:80px"><ticks count="4" progress="50%" style="STROKE"/></bitmap>
        <image src="#pose"/>
        <ticks count="4" value="{steps}" max="10001" refresh-ms="1000"
               slices="2x2" hide-missing="true" action="steps"
               style="STROKE;left:10px;top:80px;width:80px;height:80px"/>
        "##).replace("STROKE", "radius:35px;tick-length:10px;stroke-width:4px;stroke:linear-gradient(90deg,#ff0033,#cc0055);background-color:#102030");
    let doc = build(&lab, &xml, "xmws3");
    let selectors = records(&doc, 0, "selection");
    assert_eq!(selectors.len(), 4);
    let mut values = std::collections::BTreeSet::new();
    for sel in &selectors {
        assert_eq!(sel["source"], "0821");
        assert_eq!(sel["interval_ms"], 1000);
        values.extend(
            sel["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap()),
        );
    }
    assert_eq!(
        values.into_iter().collect::<Vec<_>>(),
        [0, 2501, 5001, 7501, 10001, i64::from(i32::MAX)]
    );
    let tap = records(&doc, 0, "group")[0];
    assert_eq!(tap["flags"], 0x1133);
    assert_eq!(tap["width"], 80);
    assert_eq!(tap["height"], 80);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    let (_, _, sample) = pixels(&lab, records(&doc, 0, "image")[0], 0);
    for (value, count) in [
        (0, 0),
        (2500, 0),
        (2501, 1),
        (5000, 1),
        (5001, 2),
        (7501, 3),
        (10000, 3),
        (10001, 4),
    ] {
        let frame = overlay(&lab, &doc, &items[1..5], (10, 80), (80, 80), Some(value));
        if count == 2 {
            assert!(sample == frame);
        }
        for (index, (x, y)) in [(40, 10), (70, 40), (40, 70), (10, 40)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                pixel(&frame, x, y)[0] > 150,
                index < count,
                "{value} / {index}"
            );
        }
    }
    let missing = overlay(&lab, &doc, &items[1..5], (10, 80), (80, 80), None);
    assert!(missing.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
}

#[test]
fn ticks_merge_simultaneous_thresholds_and_validate_the_authoring_box() {
    let lab = Lab::new();
    let xml = document(
        r#"<ticks count="12" value="{second}" min="-1" max="2"
        style="width:80px;height:80px;stroke:#eeccff;tick-length:8px"/>"#,
    );
    let doc = build(&lab, &xml, "xmws3");
    assert_eq!(
        records(&doc, 0, "selection")[0]["values"],
        json!([-1, 0, 1, 2])
    );
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let atlas = records(&doc, 0, "atlas")[0];
    let mut prev = 0;
    for i in 0..=3 {
        let (_, _, data) = pixels(&lab, atlas, i);
        let area = data.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        if i == 0 {
            assert_eq!(area, 0);
        } else {
            assert!(area > prev);
        }
        prev = area;
    }
    for (from, to, reason) in [
        ("count=\"12\"", "count=\"0\"", "count"),
        ("count=\"12\"", "progress=\"25%\"", "progress"),
        ("max=\"2\"", "max=\"{step_target}\"", "固定"),
        ("tick-length:8px", "tick-length:40px", "tick-length"),
        ("tick-length:8px", "sweep-angle:0deg", "sweep-angle"),
        ("stroke:#eeccff", "fill:#000000", "fill"),
        ("stroke:#eeccff", "opacity:0.5", "stroke"),
    ] {
        error(&lab, &xml.replace(from, to), "xmws3", reason)
    }
}
