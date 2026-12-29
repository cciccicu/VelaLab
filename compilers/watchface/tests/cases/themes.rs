use super::*;

const TWO: &str = r#"<watchface name="Twin">
    <screen themes="Amber|Blue" preview="images/p.png">
        <text id="time" class="clock">{hour:D2}</text>
        <text media="(theme: Amber)">{battery}%</text>
        <text media="(theme: Blue)">{steps}</text>
        <image media="(theme: Other)" src="absent.png"/>
    </screen>
    <screen media="(target: xmws441)" theme="Other" preview="absent.png"/>
    <aod>
        <text class="clock">{minute:D2}</text>
        <text media="(theme: Blue)">{day}</text>
        <text media="(lacks: per_theme_aod)">{month}</text>
    </aod>
    <style>
        .clock { left:3px; }
        @media (theme: Blue) and (page: screen) { .clock { left:31px; } }
        @media (page: aod) {
            .clock { left:15px; }
            @media (theme: Blue) { .clock { left:25px; } }
        }
    </style>
</watchface>"#;

#[test]
fn page_and_theme_are_evaluated_after_ordering_the_pairs() {
    let lab = Lab::new();
    for (target, w, h, per_theme) in [
        ("xmb10", 212, 520, true),
        ("xmws3", 466, 466, true),
        ("xmb8p", 336, 480, false),
        ("xmrw4", 390, 450, false),
    ] {
        lab.set_preview(w, h);
        let doc = build(&lab, TWO, target);
        let pages = doc["pages"].as_array().unwrap();
        assert_eq!(pages.len(), if per_theme { 4 } else { 3 });
        let check = |i: usize, x, fields: &[&str]| {
            assert_eq!(records(&doc, i, "element")[0]["x"], json!(x));
            let labels = records(&doc, i, "system_text");
            assert_eq!(labels.len(), fields.len());
            for (label, field) in labels.iter().zip(fields) {
                assert_eq!(label["sources"], json!([field]));
            }
        };
        check(0, 3, &["0811", "0841"]);
        check(2, 31, &["0811", "0821"]);
        if per_theme {
            check(1, 15, &["1011"]);
            check(3, 25, &["1011", "1812"]);
        } else {
            check(1, 15, &["1011", "1012"]);
        }
    }
}

#[test]
fn theme_filters_keep_fonts_and_resources_local_and_diagnose_typos() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/one.ttf", FONT);
    lab.write("src/two.ttf", FONT);
    let xml = TWO.replace(
        "<style>",
        r#"<style>
        @media (theme: Amber) { @font-face { font-family:D; src:url(one.ttf); } }
        @media (theme: Blue) { @font-face { font-family:D; src:url(two.ttf); } }
        @media (theme: Other) { @font-face { font-family:D; src:url(no.ttf); } }
        #time {font-family:D;}"#,
    );
    let doc = build(&lab, &xml, "xmb10");
    for page in [0, 2] {
        assert_eq!(records(&doc, page, "digits")[0]["source"], "0811");
    }
    for (from, to, reason) in [
        ("(theme: Amber)", "(theme: Ambr)", "Ambr"),
        ("(page: aod)", "(page: dim)", "dim"),
        ("(target: xmws441)", "(theme: Other)", "子元素"),
        ("(theme: Other)", "(theme: Other) and (bad: field)", "bad"),
        ("(page: screen)", "(theme: Ble)", "Ble"),
        (
            r#"<text media="(theme: Amber)""#,
            r#"<text id="time" media="(theme: Amber)""#,
            "重复",
        ),
    ] {
        error(&lab, &TWO.replace(from, to), "xmb10", reason);
    }
}
