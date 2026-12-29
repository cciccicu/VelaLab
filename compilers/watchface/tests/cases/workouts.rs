use super::*;

const LANES: &str = include_str!("../../fixtures/workouts.xml");

#[test]
fn registered_sports_match_the_renderer_and_drive_the_same_source_and_css() {
    let lab = Lab::new();
    let all = lab.cmd(&["workouts"]);
    let entries = all.as_array().unwrap();
    assert_eq!(entries.len(), 164);
    assert!(
        entries
            .windows(2)
            .all(|p| p[0]["id"].as_u64() < p[1]["id"].as_u64())
    );
    let names: std::collections::HashSet<_> = entries
        .iter()
        .map(|w| w["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), entries.len());
    assert!(!names.contains("free_diving") && !names.contains("trekking"));
    assert!(!lab.err(&["workouts", "--target", "o66"]).is_empty());

    for target in velalab_watchface::targets().unwrap() {
        let id = target.id;
        let direct = !matches!(id, "xmb8p" | "xmrw4" | "xmb9" | "xmb9p");
        let outdoor = !matches!(id, "xmb10" | "xmb10nfc" | "xmb11" | "xmb11nfc");
        let track = matches!(id, "xmb10p" | "xmws5" | "xmws541");
        let expected = entries
            .iter()
            .filter(|w| {
                direct
                    && match w["id"].as_u64().unwrap() {
                        10 | 17 => outdoor,
                        112 => id != "xmws541",
                        208 => track,
                        812 => !outdoor || matches!(id, "xmb10p" | "xmrw6" | "xmws541"),
                        813 => id == "xmws5",
                        _ => true,
                    }
            })
            .collect::<Vec<_>>();
        assert_eq!(target.workout_shortcuts, direct);
        assert_eq!(
            lab.cmd(&["workouts", "--target", id]),
            json!(expected),
            "{id}"
        );
        let (w, h) = target.profile.canvas;
        lab.set_preview(w.into(), h.into());
        let doc = build(&lab, &LANES.replace("{canvas}.jpg", "p.png"), id);
        let groups = records(&doc, 0, "group");
        assert_eq!(groups.len(), if direct { 3 } else { 1 }, "{id}");
        if direct {
            assert_eq!(groups[0]["parameter"], if track { 208 } else { 1 });
            assert_eq!(groups[1]["parameter"], if outdoor { 10 } else { 9 });
            assert!(groups[..2].iter().all(|g| g["flags"] == 0x30f3));
        }
        assert_eq!(groups.last().unwrap()["flags"], 0x10f3);
        assert_eq!(
            records(&doc, 0, "element").last().unwrap()["y"],
            if direct { 270 } else { 199 }
        );
    }
}

#[test]
fn workout_ids_and_names_use_one_check_in_actions_and_media() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = |name: &str| {
        document(&format!(
            r#"<tap action="workout:{name}" style="width:92px;height:42px"/>"#
        ))
    };
    for (name, id) in [
        ("climbing", 4),
        ("HIKING", 15),
        ("indoor_cycling", 7),
        ("jump_rope", 14),
        ("diving", 110),
        ("snorkeling", 112),
        ("badminton", 608),
        ("equestrian", 10000),
    ] {
        let named = build(&lab, &xml(name), "xmb11");
        let raw = build(&lab, &xml(&id.to_string()), "xmb11");
        let group = records(&named, 0, "group")[0];
        assert_eq!(group["parameter"], id);
        assert_eq!(group, records(&raw, 0, "group")[0]);
    }
    for (name, why) in [
        ("open_water_swim", "10"),
        ("17", "triathlon"),
        ("116", "116"),
        ("track_run", "208"),
        ("trekking", "运动项目"),
        ("free_diving", "运动项目"),
    ] {
        error(&lab, &xml(name), "xmb11", why);
    }
    error(
        &lab,
        &document(r#"<text media="(target: xmws5) and (workout: spelling)">A</text>"#),
        "xmb11",
        "运动项目",
    );
    let doc = build(
        &lab,
        &document(
            r#"<text media="(workout: 9)">YES</text><text media="(lacks-workout: 9)">NO</text>"#,
        ),
        "xmb11",
    );
    assert_eq!(records(&doc, 0, "system_text").len(), 1);
    lab.write(
        PROJECT,
        extended_xml(
            466,
            "",
            r#"<Widget Shape="34" v:action="workout:10" Width="70" Height="44"/>"#,
        ),
    );
    lab.rejected(ID, "open_water_swim");
}
