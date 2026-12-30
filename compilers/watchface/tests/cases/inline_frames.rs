//! A frame is a private canvas. The resulting picture must go through
//! exactly the same native selector or playback code as a named bitmap.
use super::*;

#[test]
fn frame_layers_use_local_coordinates_and_keep_one_subscription() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = r##"<watchface name="Gauge">
        <style>.cell {width:50%;height:25%}</style>
        <screen preview="images/p.png">
          <bitmap id="base" style="width:8px;height:4px">
            <rect style="width:100%;height:100%;background-color:#00f"/>
          </bitmap>
          <group style="left:12px;top:35px;width:16px;height:16px">
            <atlas value="{battery}" style="left:3px;top:4px">
              <frame at="0" src="#base"/>
              <frame at="20" class="cell">
                <image src="#base"/>
                <rect style="top:25%;left:25%;width:50%;height:50%;background-color:#f00"/>
                <image src="absent.png" media="(shape:round)"/>
              </frame>
              <frame at="70" class="cell">
                <svg viewBox="0 0 8 4"><path fill="#0f0" d="M0 0H8V4H0Z"/></svg>
              </frame>
              <frame at="90" class="cell" media="(shape:round)"><image src="absent.png"/></frame>
            </atlas>
          </group>
        </screen>
    </watchface>"##;
    let d = build(&lab, xml, "xmb11");
    assert_eq!(records(&d, 0, "element").len(), 1);
    let at = records(&d, 0, "element")[0];
    assert_eq!((&at["x"], &at["y"]), (&json!(15), &json!(39)));
    assert_eq!(records(&d, 0, "selection")[0]["values"], json!([0, 20, 70]));
    assert!(records(&d, 0, "image").is_empty());
    let list = records(&d, 0, "atlas")[0];
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let blue = [0, 0, 255, 255];
    let red = [255, 0, 0, 255];
    assert_eq!(pixels(&lab, list, 0), (8, 4, blue.repeat(32)));
    let (_, _, middle) = pixels(&lab, list, 1);
    for (i, p) in middle.chunks_exact(4).enumerate() {
        let inside = (2..6).contains(&(i % 8)) && (1..3).contains(&(i / 8));
        assert_eq!(p, if inside { red } else { blue });
    }
    assert_eq!(pixels(&lab, list, 2), (8, 4, [0, 255, 0, 255].repeat(32)));
}

#[test]
fn exact_fallback_and_missing_frames_match_named_pictures_byte_for_byte() {
    let lab = Lab::new();
    lab.set_preview(466, 466);
    lab.write(
        "src/icon.svg",
        r##"<svg viewBox="0 0 5 7"><path fill="#f00" d="M0 0H5V7H0Z"/></svg>"##,
    );
    let xml = r##"<watchface name="State">
      <style>frame,default,missing,bitmap {width:5px;height:7px}</style>
      <screen preview="images/p.png">
        <atlas value="{temperature}" refresh-ms="500">
          <frame value="0"><vector src="icon.svg"/></frame>
          <default><image src="images/图.png"/></default>
          <missing><path d="M0 0H5V7H0Z" viewBox="0 0 5 7" style="width:100%;height:100%;fill:#0f0"/></missing>
        </atlas>
      </screen>
    </watchface>"##;
    let d = build(&lab, xml, "xmws3");
    let s = records(&d, 0, "selection")[0];
    assert_eq!(s["interval_ms"], 500);
    assert_eq!(s["values"], json!([i32::MIN, 0, 1, i32::MAX]));
    assert_eq!(s["missing_frame"], 3);
    let expected = lab.read("out/moon.face");
    let named = r##"<watchface name="State">
      <style>bitmap {width:5px;height:7px}</style>
      <screen preview="images/p.png">
        <bitmap id="zero"><vector src="icon.svg"/></bitmap>
        <bitmap id="other"><image src="images/图.png"/></bitmap>
        <bitmap id="none"><path d="M0 0H5V7H0Z" viewBox="0 0 5 7" style="width:100%;height:100%;fill:#0f0"/></bitmap>
        <atlas value="{temperature}" refresh-ms="500">
          <frame value="0" src="#zero"/>
          <default src="#other"/>
          <missing src="#none"/>
        </atlas>
      </screen>
    </watchface>"##;
    build(&lab, named, "xmws3");
    assert_eq!(lab.read("out/moon.face"), expected);
}

#[test]
fn clips_and_digits_share_frames_with_fonts_paths_and_files() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    lab.write("src/dial.ttf", FONT);
    let xml = r##"<watchface name="Flip">
      <style>
        @font-face {font-family:Dial;src:url("dial.ttf")}
        .digit {width:20px;height:24px}
        frame {width:5px;height:7px}
      </style>
      <screen preview="images/p.png">
        <digits value="{hour24_tens}" cells="1" style="font-family:Dial;font-size:16px">
          <frame class="digit"><text>0</text></frame>
          <frame class="digit"><text>1</text></frame>
          <frame class="digit"><text>2</text></frame>
        </digits>
        <animation interval-ms="100" style="top:30px">
          <clip><frame src="images/图.png"/><frame><rect style="width:100%;height:100%;background-color:#0f0"/></frame></clip>
          <clip play="reverse">
            <frame duration-ms="200"><svg viewBox="0 0 5 7"><path fill="#f00" d="M0 0H5V7H0Z"/></svg></frame>
            <frame src="images/alt.png"/>
          </clip>
        </animation>
      </screen>
    </watchface>"##;
    let d = build(&lab, xml, "xmb11");
    assert_eq!(records(&d, 0, "element").len(), 2);
    assert_eq!(records(&d, 0, "digits").len(), 1);
    let a = records(&d, 0, "animation")[0];
    assert_eq!(a["interval_ms"], 100);
    let lists = records(&d, 0, "atlas");
    assert_eq!(lists.len(), 3);
    let clip = |i: usize| {
        *lists
            .iter()
            .find(|l| l["id"] == a["clips"][i]["atlas"])
            .unwrap()
    };
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    assert_eq!(
        pixels(&lab, clip(0), 1),
        (5, 7, [0, 255, 0, 255].repeat(35))
    );
    assert_eq!(pixels(&lab, clip(1), 0).2[3], 0);
    for i in [1, 2] {
        assert_eq!(
            pixels(&lab, clip(1), i),
            (5, 7, [255, 0, 0, 255].repeat(35))
        );
    }
}

#[test]
fn a_frame_cannot_mask_invalid_input_or_discard_a_live_control() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let xml = document(r#"<atlas value="{minute}"><frame src="images/图.png"/>INPUT</atlas>"#);
    for (frame, reason) in [
        ("<frame/>", "需要 src"),
        ("<frame>raw</frame>", "不能写入文字"),
        (
            r#"<frame src="images/图.png" class="size"/>"#,
            "不接受 class",
        ),
        (
            r#"<frame src="images/图.png"><svg/></frame>"#,
            "不能包含子控件",
        ),
        (r#"<frame><image src="images/图.png"/></frame>"#, "明确设置"),
        (
            r#"<frame style="left:1px"><text>X</text></frame>"#,
            "不能设置",
        ),
        (
            r#"<frame style="width:5px;height:7px"><rect media="(shape:round)"/></frame>"#,
            "需要 src",
        ),
        (
            r#"<frame style="width:5px;height:7px"><image src="images/图.png" action="timer"/></frame>"#,
            "frame 只接受静态图层",
        ),
        (
            r#"<frame style="width:5px;height:7px"><text>{minute}</text></frame>"#,
            "frame 只接受静态图层",
        ),
        (
            r#"<frame style="width:5px;height:7px"><image src="images/图.png" visible="{charging}"/></frame>"#,
            "frame 只接受静态图层",
        ),
        (
            r#"<frame style="width:8px;height:7px"><image src="images/图.png"/></frame>"#,
            "首帧为 5×7",
        ),
    ] {
        error(&lab, &xml.replace("INPUT", frame), "xmb11", reason);
    }
    lab.write("src/dial.ttf", FONT);
    for tag in ["frame", "default", "missing"] {
        let text = format!(
            r#"<text value="{{minute}}"><{tag}>X<image src="images/图.png"/></{tag}></text>"#
        );
        let xml = document(&text).replace(
            "</watchface>",
            r#"<style>
            @font-face {font-family:Dial;src:url("dial.ttf")}
            text {font-family:Dial}
        </style></watchface>"#,
        );
        error(&lab, &xml, "xmb11", "不能包含子控件");
    }
    let nested = format!(
        "{}{}{}",
        "<group>".repeat(32),
        r#"<atlas value="{second}"><frame style="width:5px;height:7px"><image src="images/图.png"/></frame></atlas>"#,
        "</group>".repeat(32)
    );
    error(&lab, &document(&nested), "xmb11", "嵌套超过 32");
}
