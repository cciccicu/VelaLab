//! Construct an extended, unaligned, shared-range format without using our
//! EasyFace writer. All data is synthetic, including the in-stream palette.
use super::*;

fn put(b: &mut [u8], pos: usize, value: u32) {
    b[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
}

fn mini_image(list: bool) -> Vec<u8> {
    let mut compressed = vec![0xe0, 0x21, 0xa5, 0x5a];
    compressed.extend_from_slice(&((1025u32 << 4) | 1).to_le_bytes());
    compressed.extend_from_slice(&[0x84, 0, 0, 255, 255]); // BGRA red at index 0
    compressed.extend_from_slice(&[127, 0].repeat(8));
    compressed.extend_from_slice(&[5, 0]);
    let mut b = if list {
        vec![16, 1, 4, 0]
    } else {
        vec![16, 4, 0, 0]
    };
    b.extend_from_slice(&[1, 0, 1, 0]);
    b.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    if list {
        b.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    }
    b.extend_from_slice(&compressed);
    b
}

fn extended(preview: Vec<u8>, atlas: Vec<u8>) -> (Vec<u8>, usize) {
    const PAGE: usize = 176;
    const TAB: usize = 344;
    let mut b = vec![0; TAB + 16 * 6];
    put(&mut b, 0, 0x1234a55a);
    put(&mut b, 16, 0x800);
    put(&mut b, 20, 0x10000);
    put(&mut b, 24, 2);
    put(&mut b, 28, 0x60001);
    b[40..52].copy_from_slice(b"000000011220");
    b[104..108].copy_from_slice(b"test");
    put(&mut b, 168, 0xff0000);
    put(&mut b, 172, 0x00ff00);
    put(&mut b, PAGE, 0x80000000);
    b[PAGE + 88..PAGE + 92].copy_from_slice(b"day1");
    put(&mut b, PAGE + 156, 8);
    put(&mut b, PAGE + 164, 1);
    let mut el = vec![0; 16];
    put(&mut el, 0, 0x08000002);
    let mut selection = vec![0; 16];
    put(&mut selection, 0, 0x20001220);
    put(&mut selection, 8, 0x03000003);
    let mut options = vec![0; 8];
    put(&mut options, 0, 1);
    put(&mut options, 4, 0x09000007);
    let mut group = vec![0; 56];
    group[..2].copy_from_slice(b"ap");
    put(&mut group, 36, 0x02000009);
    put(&mut group, 40, 0x40001);
    put(&mut group, 52, 0x02000009);
    put(&mut group, 48, 0x07000001);
    let mut rows = vec![
        (0, el),
        (0x02000009, preview),
        (0x03000003, atlas),
        (0x07000001, selection),
        (0x08000002, options),
        (0x09000007, group),
    ]
    .into_iter()
    .peekable();
    let mut cursor = TAB;
    let mut group_offset = 0;
    for kind in 0..10 {
        let field = PAGE + 8 + kind * 8;
        put(&mut b, field + 4, cursor as u32);
        if let Some((id, data)) = rows.next_if(|(id, _)| id >> 24 == kind as u32) {
            put(&mut b, field, 1);
            if kind == 2 {
                b.extend_from_slice(&mini_image(false)); // unlisted alternative
                let off = b.len() as u32;
                put(&mut b, 32, off);
                put(&mut b, PAGE + 4, off); // same bytes as the image record
            }
            let off = b.len();
            if kind == 9 {
                group_offset = off;
            }
            put(&mut b, cursor, id);
            put(&mut b, cursor + 8, off as u32);
            put(&mut b, cursor + 12, data.len() as u32);
            b.extend_from_slice(&data);
            cursor += 16;
        }
    }
    (b, group_offset)
}

#[test]
fn indexed_rle_multitheme_tables_shared_blocks_and_group_cycles() {
    let lab = Lab::new();
    let (b, group) = extended(mini_image(false), mini_image(true));
    lab.write("wide.bin", &b);
    let info = inspect(&lab.path("wide.bin")).unwrap();
    assert_eq!(info.watchface_id, "000000011220");
    assert_eq!(info.title.as_deref(), Some("test"));
    lab.cmd(&["unpack", "wide.bin", "-o", "wide"]);
    let m: Value = serde_json::from_slice(&lab.read("wide/manifest.json")).unwrap();
    assert_eq!(m["pages"][0]["theme"]["name"], "day1");
    assert_eq!(m["pages"][0]["records"][4]["targets"], json!([0x09000007]));
    assert_eq!(
        m["extended"]["unlisted_images"].as_array().unwrap().len(),
        1
    );
    assert_eq!(m["preview"], m["pages"][0]["records"][1]["image"]);
    assert_eq!(
        decoded(&lab.path("wide/preview.png")),
        (1, 1, vec![255, 0, 0, 255])
    );
    for (offset, value) in [
        (24, u32::MAX),
        (176 + 160, 2),
        (group + 48, 0x09000007),
        (group + 36, 0x02000008),
        (group + 52, 0x02000008),
        (344 + 16 + 8, (group + 1) as u32),
        (u32_field(&b, 32) + 16, 17),
    ] {
        let mut bad = b.clone();
        put(&mut bad, offset, value);
        lab.write("wide.bin", bad);
        assert!(inspect(&lab.path("wide.bin")).is_err(), "0x{offset:x}");
    }
}

const COLOR_PROJECT: &str = r#"<FaceProject DeviceType="466" xmlns:v="urn:velalab:watchface" v:format="i8-rle" v:colors="ff8000|64CFFF">
  <Screen Title="环" v:theme="光" Bitmap="p.png">
    <Widget Shape="30" Bitmap="{color}/panel.png"/>
    <Widget Shape="34" X="9" Y="51" v:options="1" v:default="天气" v:focus="alt.png">
      <Widget Shape="34" Name="步数" X="13" Y="12" v:thumbnail="图.png">
        <Widget Shape="34" Name="values" Width="86" Height="24" v:layout="row" v:action="settings" Y="23">
          <Widget Shape="32" Digits="3" Value_Src="0821" BitmapList="图.png|alt.png" Blanking="1"/>
        </Widget>
        <Widget Shape="30" Name="btn_tap[steps]" Bitmap="alt.png" Width="84" Height="40"/>
      </Widget>
      <Widget Shape="34" Name="天气" X="13" Y="12" v:thumbnail="alt.png">
        <Widget Shape="31" Index_Src="3031" BitmapList="(0):{color}/panel.png|(100):{color}/panel.png"/>
      </Widget>
    </Widget>
  </Screen>
  <Screen v:theme="光" v:aod="1">
    <Widget Shape="30" Bitmap="{color}/panel.png" X="-1"/>
  </Screen>
</FaceProject>"#;

fn colors() -> Lab {
    let lab = Lab::new();
    lab.set_preview(134, 328);
    lab.frame("ff8000/panel.png", 3, 4, FG);
    lab.frame("64cfff/panel.png", 3, 4, BG);
    lab.write(PROJECT, COLOR_PROJECT);
    lab
}

#[test]
fn band10_interactive_components_retain_order_colors_and_page_local_links() {
    let lab = colors();
    let b = lab.build();
    assert_eq!(b, lab.build());
    assert_eq!(&b[4..8], &[6, 6, 6, 0]);
    assert_eq!(u32_field(&b, 168), 0xff8000);
    assert_eq!(u32_field(&b, 172), 0x64cfff);
    assert_eq!(u32_field(&b, 28), 0x60002);
    let page = 176;
    assert_eq!(u32_field(&b, page + 4), u32_field(&b, 32));
    assert_eq!(u32_field(&b, page + 168 + 4), 0);
    for (index, flags) in [(0, 8), (1, 9)] {
        assert_eq!(u32_field(&b, page + index * 168 + 156), flags);
        assert_eq!(u32_field(&b, page + index * 168 + 164), 1);
    }
    lab.cmd(&["unpack", "out/moon.face", "-o", "theme"]);
    let m: Value = serde_json::from_slice(&lab.read("theme/manifest.json")).unwrap();
    let records = m["pages"][0]["records"].as_array().unwrap();
    let at = |id: u32| records.iter().find(|v| v["id"] == id).unwrap();
    let by_name = |name: &str| records.iter().find(|v| v["name"] == name).unwrap();
    assert_eq!(m["pages"][1]["mode"], "aod");
    let options = at(0x08000000);
    assert_eq!(at(1)["target"], options["id"]);
    assert_eq!(at(1)["default_index"], 1);
    let mut bad = b.clone();
    put(&mut bad, at(1)["offset"].as_u64().unwrap() as usize + 8, 2);
    lab.write("bounds.face", bad);
    assert!(lab.err(&["inspect", "bounds.face"]).contains("默认选项"));
    assert_eq!(
        options["targets"],
        json!([by_name("步数")["id"], by_name("天气")["id"]])
    );
    let first = by_name("步数");
    assert_eq!(first["children"][0]["x"], 13);
    assert_eq!(first["children"][0]["y"], 35);
    assert_eq!(first["children"][1]["x"], 13);
    assert_eq!(first["children"][1]["y"], 12);
    assert_ne!(first["focus"], first["image"]);
    assert_eq!(first["focus"], by_name("天气")["focus"]);
    let pos = first["offset"].as_u64().unwrap() as usize;
    assert_eq!(u32_field(&b, pos + 44), 35 << 16 | 13);
    assert_eq!(
        u32_field(&b, pos + 60) as u64,
        first["focus"].as_u64().unwrap()
    );
    assert_eq!(by_name("values")["width"], 86);
    assert_eq!(by_name("values")["flags"], 0x5163);
    assert_eq!(by_name("values")["layout"], 0x124);
    assert_eq!(by_name("tap")["flags"], 0x1133);
    assert_eq!(by_name("tap")["children"][0]["x"], 0);
    assert_eq!(by_name("tap")["children"][0]["y"], 0);
    assert_eq!(by_name("tap")["width"], 84);
    assert_eq!(by_name("tap")["height"], 40);
    for (index, col) in [FG, BG].into_iter().enumerate() {
        let image = at(0x02000001 + ((index as u32) << 19));
        // The AOD image and page background each have one ID per color.
        let night = m["pages"][1]["records"].as_array().unwrap();
        let target = night[0]["target"].as_u64().unwrap() | ((index as u64) << 19);
        let counterpart = night.iter().find(|r| r["id"] == target).unwrap();
        assert_eq!(image["offset"], counterpart["offset"]);
        let path = image["image"]["frames"][0]["path"].as_str().unwrap();
        assert_eq!(
            decoded(&lab.path(&format!("theme/{path}"))).2,
            col.repeat(12)
        );
    }
    let images = u32_field(&b, page + 12 + 16);
    let mut malformed = b.clone();
    put(&mut malformed, images, 0x0210_0001);
    lab.write("extra.face", malformed);
    assert!(lab.err(&["inspect", "extra.face"]).contains("配色"));
    lab.frame("64cfff/panel.png", 3, 4, FG);
    let merged = lab.build();
    assert!(merged.len() < b.len());
    let ix = u32_field(&merged, page + 12 + 16);
    let entries = u32_field(&merged, page + 8 + 16);
    let find = |id: usize| {
        (ix..ix + entries * 16)
            .step_by(16)
            .find(|i| u32_field(&merged, *i) == id)
            .unwrap()
    };
    assert_eq!(
        u32_field(&merged, find(0x02000001) + 8),
        u32_field(&merged, find(0x02080001) + 8)
    );
}

#[test]
fn local_palettes_share_colors_but_keep_their_own_order_and_aod() {
    let lab = colors();
    lab.frame("0011aa/panel.png", 3, 4, FG);
    let mixed = COLOR_PROJECT.replace(r#" v:colors="ff8000|64CFFF""#, "")
        .replace(r#"Title="环""#,r#"Title="环" v:colors="ff8000|64CFFF""#)
        .replace("</FaceProject>",r#"
        <Screen v:theme="蓝" Bitmap="p.png" v:colors="0011aa|ff8000|64cfff">
          <Widget Shape="31" Index_Src="@minute" BitmapList="(0):{color}/panel.png|(30):{color}/panel.png"/>
          <Widget Shape="30" Bitmap="图.png"/>
        </Screen>
        <Screen v:theme="白" Bitmap="p.png"><Widget Shape="30" Bitmap="图.png"/></Screen>
        <Screen v:theme="白" v:aod="1"><Widget Shape="30" Bitmap="alt.png"/></Screen>
        <Screen v:theme="蓝" v:aod="1"><Widget Shape="30" Bitmap="{color}/panel.png"/></Screen>
    </FaceProject>"#);
    lab.write(PROJECT, &mixed);
    lab.build();
    let m = lab.details();
    assert_eq!(
        m["extended"]["colors"],
        json!([0xff8000, 0x64cfff, 0x0011aa])
    );
    for (i, expected) in [json!([0, 1]), json!([2, 0, 1]), json!([])]
        .iter()
        .enumerate()
    {
        for mode in 0..2 {
            assert_eq!(
                m["pages"][2 * i + mode]["theme"]["color_indices"],
                *expected
            );
        }
    }
    let atlas = m["pages"][2]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_u64().unwrap() & 0xffff0000 == 0x03100000)
        .unwrap();
    assert_eq!(atlas["image"]["frames"].as_array().unwrap().len(), 2);
    // Different resources keep unique IDs across every style and AOD.
    // Otherwise returning to another style can retain the previous icon.
    let mut ids = std::collections::HashSet::new();
    for page in m["pages"].as_array().unwrap() {
        for r in page["records"].as_array().unwrap() {
            let id = r["id"].as_u64().unwrap();
            if id >> 24 != 0 {
                assert!(ids.insert(id), "ID 0x{id:08X} reused");
            }
        }
    }
    lab.write(
        PROJECT,
        mixed.replace(
            r#"v:theme="蓝" v:aod"#,
            r#"v:theme="蓝" v:colors="ff8000|64cfff" v:aod"#,
        ),
    );
    lab.rejected(ID, "沿用正常页");
}

#[test]
fn invalid_component_or_variant_never_becomes_an_empty_target() {
    let lab = colors();
    for (from, to, why) in [
        ("64CFFF", "ff8000", "重复"),
        ("64CFFF", "green", "RRGGBB"),
        ("64CFFF", "0fff00", "0fff00"),
        ("row", "diagonal", "v:layout"),
        (r#"v:default="天气""#, r#"v:default="雨""#, "未匹配"),
        (r#"Name="步数""#, r#"Name="天气""#, "多个候选项"),
        (
            r#"v:thumbnail="图.png""#,
            r#"v:action="weather""#,
            "v:thumbnail",
        ),
        ("[steps]", "[fiction]", "跳转"),
        (r#"v:aod="1""#, r#"v:aod="0""#, "重复"),
        (r#"v:theme="光" v:aod"#, r#"v:theme="暗" v:aod"#, "同名"),
        ("i8-rle", "truecolor-rle", "内联主题"),
    ] {
        lab.write(PROJECT, COLOR_PROJECT.replace(from, to));
        lab.rejected(ID, why);
    }
    lab.write(PROJECT, COLOR_PROJECT);
    lab.frame("64cfff/panel.png", 4, 3, FG);
    lab.rejected(ID, "尺寸");
    assert!(!lab.request().output.exists());
}

#[test]
fn themed_status_uses_one_transparent_frame_for_equal_size_color_variants() {
    let lab = colors();
    let dynamic = COLOR_PROJECT.replacen(r#"Shape="30""#, r#"Shape="30" Visible_Src="2041""#, 1);
    lab.write(PROJECT, &dynamic);
    let b = lab.build();
    lab.frame("blank.png", 3, 4, [0; 4]);
    let explicit = COLOR_PROJECT.replacen(
        r#"Shape="30" Bitmap="{color}/panel.png""#,
        r#"Shape="31" Index_Src="2041" BitmapList="(0):blank.png|(1):{color}/panel.png""#,
        1,
    );
    lab.write(PROJECT, explicit);
    assert_eq!(b, lab.build());
    lab.write(PROJECT, dynamic);
    lab.frame("64cfff/panel.png", 5, 4, FG);
    lab.rejected(ID, "64cfff/panel.png");
}

#[test]
fn live_layout_preserves_negative_gaps_nested_columns_and_one_hit_area() {
    let lab = Lab::new();
    let project = extended_xml(
        362,
        r#"v:format="i8-rle""#,
        r#"
      <Widget Shape="34" v:action="timer" Name="hit" Width="154" Height="55" X="14" Y="28">
        <Widget Shape="34" v:layout="row" v:align="end" v:cross="start" v:gap="-5"
             Name="row" X="8" Y="2" Width="142" Height="50">
          <Widget Shape="33" Format="{0}" Data_Src_List="@second" v:font="system" v:size="21"/>
          <Widget Shape="34" v:layout="column" Name="sub" Width="32" Height="40" v:gap="2">
            <Widget Shape="30" Bitmap="图.png"/>
            <Widget Shape="30" Bitmap="alt.png"/>
          </Widget>
        </Widget>
      </Widget>"#,
    );
    lab.write(PROJECT, &project);
    lab.build();
    let m = lab.details();
    let groups = m["pages"][0]["records"].as_array().unwrap();
    let group = |name: &str| groups.iter().find(|g| g["name"] == name).unwrap();
    assert_eq!(group("hit")["flags"], 0x1263);
    assert_eq!(group("hit")["children"][0]["x"], 8);
    assert_eq!(group("hit")["children"][0]["target"], group("row")["id"]);
    assert_eq!(group("row")["layout"], 0x102808);
    assert_eq!(group("row")["children"][1]["target"], group("sub")["id"]);
    assert_eq!(group("sub")["layout"], 0x1125);
    for (from, to, why) in [
        ("-5", "-512", "v:gap"),
        ("column", "wrong", "v:layout"),
        ("end", "full", "v:align"),
        (r#"Bitmap="图.png""#, r#"Bitmap="图.png" Y="4""#, "X、Y"),
    ] {
        lab.write(PROJECT, project.replace(from, to));
        lab.rejected(ID, why);
    }
}

#[test]
fn localized_title_and_choices_use_bit_order_and_checked_string_lengths() {
    let lab = colors();
    let project = COLOR_PROJECT
        .replace("Title=\"环\"", "Title=\"Orbit\"")
        .replace(
            "v:colors=",
            r#"v:lang-zh-hk="軌跡" v:lang-zh-cn="轨道" v:colors="#,
        )
        .replace(
            r#"Name="步数""#,
            r#"Name="Steps" v:lang-ja="歩数" v:lang-zh-cn="步数""#,
        );
    lab.write(PROJECT, &project);
    let data = lab.build();
    let title = u32_field(&data, 116);
    assert_eq!(u32_field(&data, 108), 0x06000000);
    assert_eq!(u32_field(&data, title), 0x10000003);
    assert_eq!(&data[title + 20..title + 37], "Orbit轨道軌跡".as_bytes());
    let m = lab.details();
    assert_eq!(m["title"], "Orbit");
    assert_eq!(m["extended"]["localized_title"][2]["language"], "zh-hk");
    let records = m["pages"][0]["records"].as_array().unwrap();
    let item = records.iter().find(|v| v["name"] == "Steps").unwrap();
    let name = item["offset"].as_u64().unwrap() as usize;
    assert_eq!(item["name_ref"], 0x06000001);
    let strings = records
        .iter()
        .find(|v| v["id"] == item["name_ref"])
        .unwrap();
    assert_eq!(strings["values"][1]["value"], "步数");
    assert_eq!(strings["values"][2]["value"], "歩数");
    for (where_, word) in [(116, 168), (title + 8, u32::MAX), (name + 4, 0x06000000)] {
        let mut bad = data.clone();
        put(&mut bad, where_, word);
        lab.write("broken.face", bad);
        assert!(inspect(&lab.path("broken.face")).is_err());
    }
    for (from, to, why) in [
        ("lang-ja", "lang-jp", "lang-jp"),
        ("步数", " ", "lang-zh-cn"),
        ("Orbit", "", "默认"),
    ] {
        lab.write(PROJECT, project.replace(from, to));
        lab.rejected(ID, why);
    }
}

#[test]
fn editable_tile_combines_focus_bounds_route_and_layout() {
    let lab = colors();
    let xml = COLOR_PROJECT
        .replace(
            r#"v:thumbnail="alt.png""#,
            r#"v:thumbnail="alt.png" Width="78" Height="32" v:action="timer" v:layout="row""#,
        )
        .replace(r#"Name="天气" X="13" Y="12""#, r#"Name="天气""#);
    lab.write(PROJECT, xml);
    let b = lab.build();
    let m = lab.details();
    let tile = m["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "天气")
        .unwrap();
    let pos = tile["offset"].as_u64().unwrap() as usize;
    assert_eq!(tile["flags"], 0x5267);
    assert_eq!(
        u32_field(&b, pos + 52),
        tile["focus"].as_u64().unwrap() as usize
    );
    assert_eq!(u32_field(&b, pos + 56), 78 << 16 | 32);
    assert_eq!(u32_field(&b, pos + 60), 0x124);
    assert_eq!(tile["width"], 78);
    assert_eq!(tile["height"], 32);
}

#[test]
fn conditional_pages_are_gated_by_target_and_read_back_their_predicates() {
    use velalab_watchface::compile_for_target;
    let lab = Lab::new();
    let body = r#"<Widget Shape="34" X="7" v:choose="1">
        <Widget Shape="34" v:when="@battery >= 30 and @second &lt; 40 or @second==50">
            <Widget Shape="33" Data_Src_List="@day" Format="{0}" v:font="system" v:size="24" />
        </Widget>
        <Widget Shape="34" v:when="else"><Widget Shape="30" Bitmap="图.png"/></Widget>
    </Widget>"#;
    let project = |device| extended_xml(device, r#"v:format="i8-rle""#, body);
    let compile_as = |id| {
        compile_for_target(
            &lab.request(),
            velalab_watchface::catalog::by_id(id).unwrap(),
        )
    };
    lab.write(PROJECT, project(465));
    lab.set_preview(432, 514);
    lab.rejected(ID, "--target");
    assert!(
        compile_as("xmrw5")
            .unwrap_err()
            .to_string()
            .contains("v:choose")
    );
    compile_as("xmrw5xring").unwrap();

    let doc = project(462);
    lab.write(PROJECT, &doc);
    lab.set_preview(326, 326);
    let common = lab.build();
    for target in ["xmws4", "xmws4xring", "xmws441", "xmws541"] {
        let path = compile_as(target).unwrap().path;
        assert!(fs::read(path).unwrap() == common, "{target}");
    }
    let mut bytes = common;
    assert_eq!(u32_field(&bytes, 16), 0x900);
    let switch = pos(&bytes, 8, 0);
    assert_eq!(u32_field(&bytes, switch), 0x700002);
    assert_eq!(u32_field(&bytes, switch + 4), 0x0a000000);
    assert_eq!(u32_field(&bytes, switch + 16), 0);
    let when = pos(&bytes, 10, 0);
    assert_eq!(
        &bytes[when..when + 12],
        &[0, 0, 2, 0, 2, 0, 0, 0, 8, 0x41, 0x18, 0x11]
    );
    let desc = lab.details();
    let records = desc["pages"][0]["records"].as_array().unwrap();
    let first = records.iter().find_map(|r| r["terms"].as_array()).unwrap();
    assert_eq!(first[0]["comparisons"][1]["operator"], "<");
    assert_eq!(first[1]["comparisons"][0]["value"], 50);
    // (battery != 30 AND second < 40) OR second == 50 fits two OR
    // clauses joined by AND. The exception must be in both clauses.
    lab.write(PROJECT, doc.replace("@battery >= 30", "@battery != 30"));
    compile_as("xmws541").unwrap();
    let desc = lab.details();
    let condition = desc["pages"][0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "condition")
        .unwrap();
    assert_eq!(condition["all"], true);
    let terms = condition["terms"].as_array().unwrap();
    assert_eq!(terms.len(), 2);
    assert_eq!(terms[0]["comparisons"][0]["operator"], "<");
    assert_eq!(terms[0]["comparisons"][1]["operator"], ">");
    assert_eq!(terms[1]["comparisons"][0]["value"], 40);
    for term in terms {
        assert_eq!(term["all"], false);
        let last = term["comparisons"].as_array().unwrap().last().unwrap();
        assert_eq!(last["value"], 50);
    }
    bytes[when + 8] ^= 1;
    lab.write("bad.face", bytes);
    assert!(inspect(&lab.path("bad.face")).is_err());
    for (a, b, msg) in [
        ("@day", "@battery", "可能错误显示为零"),
        ("else", "@second>40", "最后"),
        ("@second==50", "@distance_km>1", "整数"),
        ("@second==50", "@hour=1", "支持 =="),
    ] {
        lab.write(PROJECT, doc.replace(a, b));
        let e = compile_as("xmws541").unwrap_err().to_string();
        assert!(e.contains(msg), "{e}");
    }
}

#[test]
fn repeated_live_layers_stay_bound_outside_the_switch_in_paint_order() {
    use velalab_watchface::compile_for_target;
    let lab = Lab::new();
    let target = velalab_watchface::catalog::by_id("xmws541").unwrap();
    let clock =
        r#"<Widget Shape="33" Data_Src_List="@second" Format="{0}" v:font="system" v:size="24"/>"#;
    let text = r#"<Widget Shape="33" X="4" Y="2" Data_Src_List="@battery" Format="B {0}" v:font="system" v:size="24"/>"#;
    let icon = r#"<Widget Shape="31" X="9" Index_Src="@step_target" BitmapList="图.png|alt.png"/>"#;
    let body = |first: &str, last: &str| {
        format!(
            r#"<Widget Shape="34" X="7" Y="11" v:choose="1">
        <Widget Shape="34" v:when="@minute != 5">{first}{clock}{last}</Widget>
        <Widget Shape="34" v:when="else">{first}{STATIC}{last}</Widget>
    </Widget>"#
        )
    };
    let build = |s: &str| {
        lab.write(PROJECT, extended_xml(462, r#"v:format="auto""#, s));
        compile_for_target(&lab.request(), target).map(|_| lab.read("out/moon.face"))
    };
    let nested = build(&body(text, icon)).unwrap();
    let below = text.replace(r#"X="4" Y="2""#, r#"X="11" Y="13""#);
    let above = icon.replace(r#"X="9""#, r#"X="16" Y="11""#);
    let flat = format!("{below}{}{above}", body("", ""));
    assert_eq!(nested, build(&flat).unwrap());
    let moved = body(text, icon).replacen(r#"X="4""#, r#"X="8""#, 1);
    build(&moved).unwrap();
    // A permanent battery subscriber prevents a fresh battery reading on
    // the next minute transition, regardless of which layer is on top.
    assert!(
        build(&format!("{moved}{below}"))
            .unwrap_err()
            .to_string()
            .contains("可能错误显示为零")
    );
}

#[test]
fn movable_components_keep_position_order_separate_from_the_selected_item() {
    let lab = colors();
    let project = |value: &str| {
        COLOR_PROJECT.replace(
            "v:options=",
            &format!(r#"v:positions="{value}" v:options="#),
        )
    };
    lab.write(PROJECT, project("9,51|33,375|7,119"));
    let mut bytes = lab.build();
    let m = lab.details();
    let records = m["pages"][0]["records"].as_array().unwrap();
    let options = records.iter().find(|r| r["type"] == "options").unwrap();
    assert_eq!(options["positions"], json!([[9, 51], [33, 375], [7, 119]]));
    assert_eq!(records[1]["default_index"], 1);
    let at = options["offset"].as_u64().unwrap() as usize;
    assert_eq!(&bytes[at..at + 4], &[2, 0, 1, 3]);
    assert_eq!(u32_field(&bytes, at + 16), 33 | (375 << 10));
    bytes[at + 3] = 4;
    lab.write("bad.face", &bytes);
    assert!(lab.err(&["inspect", "bad.face"]).contains("位置表"));
    for value in ["7,0|7,0", "7,0", "7,-10|20,3", "99,70|0,1024"] {
        lab.write(PROJECT, project(value));
        lab.rejected(
            ID,
            if value.contains('-') {
                "v:positions"
            } else {
                "位置"
            },
        );
    }
}

#[test]
fn factory_ids_opaque_rgb565_and_inclusive_length_tables() {
    let lab = Lab::new();
    // A packed 3x1 RLE image with a literal packet in little-endian RGB565.
    let preview = vec![
        3, 4, 0, 0, 3, 0, 1, 0, 15, 0, 0, 0, 0xe0, 0x21, 0xa5, 0x5a, 0x62, 0, 0, 0, 0x83, 0, 0xf8,
        0xe0, 0x07, 0x1f, 0,
    ];
    let mut list = mini_image(true);
    let inclusive = list.len() as u32 - 12;
    put(&mut list, 8, inclusive);
    let (mut b, _) = extended(preview, list);
    b[40..52].copy_from_slice(b"004000123\x0000");
    lab.write("factory.face", &b);
    let file = lab.path("factory.face");
    assert_eq!(inspect(&file).unwrap().watchface_id, "004000123");
    lab.cmd(&["unpack", "factory.face", "-o", "factory"]);
    assert_eq!(
        decoded(&lab.path("factory/preview.png")),
        (3, 1, vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255])
    );
    let atlas = u32_field(&b, 344 + 16 * 2 + 8);
    for (index, value) in [
        (50, b'/'),
        (52, b'5'),
        (113, b'Z'),
        (atlas + 8, 0),
        (atlas + 12, 255),
    ] {
        let mut next = b.clone();
        next[index] = value;
        lab.write("factory.face", next);
        assert!(inspect(&file).is_err(), "offset {index}");
    }
}

#[test]
fn v8_name_slot_and_word_aligned_editor_exports_remain_strict() {
    let lab = Lab::new();
    let path = lab.path("editor.face");
    // One unmarked named directory, no swatches. A draw and the preview
    // reference one unaligned-length image.
    let mut b = vec![0; 376];
    put(&mut b, 0, 0x1234a55a);
    put(&mut b, 16, 0x800);
    put(&mut b, 28, 0x10001);
    put(&mut b, 32, 376);
    b[40..43].copy_from_slice(b"019");
    put(&mut b, 172, 376);
    b[256..260].copy_from_slice(b"Card");
    let mut pos = 328;
    for table in 0..10 {
        put(&mut b, 180 + 8 * table, pos);
        if matches!(table, 0 | 2) {
            put(&mut b, 176 + 8 * table, 1);
            pos += 16;
        }
    }
    put(&mut b, 336, 360);
    put(&mut b, 340, 16);
    put(&mut b, 344, 0x02000001);
    put(&mut b, 352, 376);
    let image = mini_image(false);
    put(&mut b, 356, image.len() as u32);
    put(&mut b, 360, 0x02000001);
    b.extend(image);
    lab.write("editor.face", &b);
    assert_eq!(inspect(&path).unwrap().watchface_id, "019");
    let tail = b.len();
    assert_ne!(tail % 4, 0);
    b.resize(tail.next_multiple_of(4), 0);
    lab.write("editor.face", &b);
    assert!(inspect(&path).is_err());
    put(&mut b, 20, 0x10000);
    put(&mut b, 28, 0x200001);
    put(&mut b, 168, 0x80000000);
    lab.write("editor.face", &b);
    inspect(&path).unwrap();
    b[tail] = 1;
    lab.write("editor.face", &b);
    assert!(inspect(&path).is_err());
}
