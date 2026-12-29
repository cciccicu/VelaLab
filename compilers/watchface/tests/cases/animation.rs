use super::*;
use gif::{DisposalMethod, Frame, Repeat};
use png::{BlendOp, DisposeOp};

fn animation(lab: &Lab, spec: &str) -> Vec<u8> {
    lab.write(
        PROJECT,
        extended_xml(466, "", &format!(r#"<Widget Shape="41" {spec}/>"#)),
    );
    lab.build()
}

#[test]
fn gif_partial_frames_and_repeat_count_match_an_explicit_sequence() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let mut gif = vec![];
    {
        let mut w =
            gif::Encoder::new(&mut gif, 3, 1, &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]).unwrap();
        w.set_repeat(Repeat::Finite(1)).unwrap();
        for (left, delay, dispose, pixels) in [
            (0, 10, DisposalMethod::Keep, vec![1, 1, 0]),
            (1, 20, DisposalMethod::Previous, vec![0, 2]),
            (0, 10, DisposalMethod::Background, vec![3]),
            (2, 10, DisposalMethod::Keep, vec![2]),
        ] {
            w.write_frame(&Frame {
                left,
                delay,
                dispose,
                width: pixels.len() as u16,
                height: 1,
                transparent: Some(0),
                buffer: pixels.into(),
                ..Frame::default()
            })
            .unwrap();
        }
    }
    lab.write("src/images/strip.gif", gif);
    let b = animation(&lab, r#"v:animation="strip.gif""#);
    let r = [255, 0, 0, 255];
    let g = [0, 255, 0, 255];
    let a = [0; 4];
    for (j, pixels) in [[r, r, a], [r, r, g], [[0, 0, 255, 255], r, a], [a, r, g]]
        .iter()
        .enumerate()
    {
        lab.write(&format!("src/images/f{j}.png"), png(3, 1, &pixels.concat()));
    }
    assert_eq!(
        b,
        animation(
            &lab,
            r#"Name="anim_ref[2@100]" BitmapList="f0.png|f1.png|f1.png|f2.png|f3.png""#
        )
    );
    assert_eq!(
        animation(
            &lab,
            r#"v:animation="strip.gif" v:interval-ms="80" v:play="ping-pong" v:repeat="0""#
        ),
        animation(
            &lab,
            r#"Name="anim_[0@80]_RGBA_logo" Index_Src="0" DefaultIndex="0" BitmapList="(0):f0.png|(1):f1.png|(2):f2.png|(3):f3.png|(4):f2.png|(5):f1.png""#
        )
    );
    // The explicit budget can fold 100,200,100,100 ms into four
    // equal slots without changing the cycle or losing any frame.
    assert_eq!(
        animation(&lab, r#"v:animation="strip.gif" v:tolerance-ms="50""#),
        animation(
            &lab,
            r#"Name="anim_fit[2@125]" BitmapList="f0.png|f1.png|f2.png|f3.png""#
        )
    );
    let at = pos(&b, 4, 0);
    let mut explicit = b;
    explicit[at + 4] = 5;
    lab.write("explicit.face", explicit);
    inspect(&lab.path("explicit.face")).unwrap();
}

#[test]
fn apng_separate_poster_is_not_a_frame_or_background() {
    let lab = Lab::new();
    lab.set_preview(212, 520);
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_animated(3, 1).unwrap();
    encoder.set_sep_def_img(true).unwrap();
    let mut w = encoder.write_header().unwrap();
    w.write_image_data(&[255; 8]).unwrap();
    w.set_frame_dimension(1, 1).unwrap();
    w.set_frame_delay(1, 10).unwrap();
    w.set_blend_op(BlendOp::Over).unwrap();
    w.write_image_data(&[255, 0, 0, 128]).unwrap();
    w.set_frame_delay(2, 10).unwrap();
    w.set_dispose_op(DisposeOp::Background).unwrap();
    w.write_image_data(&[0, 0, 255, 128]).unwrap();
    w.set_frame_position(1, 0).unwrap();
    w.set_frame_delay(1, 10).unwrap();
    w.write_image_data(&[0, 255, 0, 128]).unwrap();
    w.finish().unwrap();
    lab.write("src/images/p.apng", bytes);
    let b = animation(&lab, r#"v:animation="p.apng" v:play="reverse""#);
    let at = pos(&b, 4, 0);
    assert_eq!(&b[at + 6..at + 10], &[100, 0, 1, 0]);
    lab.cmd(&["unpack", "out/moon.face", "-o", "dump"]);
    for (i, expected) in [
        [0, 0, 0, 0, 0, 255, 0, 128],
        [85, 0, 170, 192, 0, 0, 0, 0],
        [85, 0, 170, 192, 0, 0, 0, 0],
        [255, 0, 0, 128, 0, 0, 0, 0],
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            &decoded(&lab.path(&format!("dump/normal/atlases/0000/{i:03}.png"))).2,
            expected
        );
    }
    for (attr, why) in [
        (
            r#"v:animation="p.apng" BitmapList="图.png|alt.png""#,
            "BitmapList",
        ),
        (r#"v:animation="P.PNG""#, "APNG"),
        (r#"v:animation="p.apng" Index_Src="@day""#, "Index_Src"),
        (
            r#"v:interval-ms="30" BitmapList="a{1,129}.png" v:play="ping-pong""#,
            "255",
        ),
        (
            r#"Name="anim_t[1@50]" v:repeat="2" BitmapList="图.png|alt.png""#,
            "v:repeat",
        ),
    ] {
        lab.write(
            PROJECT,
            extended_xml(466, "", &format!(r#"<Widget Shape="41" {attr}/>"#)),
        );
        lab.rejected(ID, why);
    }
}
