use super::*;
use image::{
    ExtendedColorType,
    codecs::{bmp::BmpEncoder, jpeg::JpegEncoder},
};

const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [9, 42, 57, 0];

fn convert(lab: &Lab, format: &str) -> (Vec<u8>, Vec<u8>) {
    let result = lab.cmd(&[
        "lvgl",
        "encode",
        "frame.png",
        "--format",
        format,
        "-o",
        "frame.bin",
    ]);
    let info = lab.cmd(&["lvgl", "inspect", "frame.bin"]);
    assert_eq!(result["image"], info);
    let bytes = lab.read("frame.bin");
    assert_eq!(info["bytes"], bytes.len());
    let decoded_result = lab.cmd(&["lvgl", "decode", "frame.bin", "-o", "recovered.png"]);
    assert_eq!(decoded_result["image"], info);
    let (w, h, pixels) = decoded(&lab.path("recovered.png"));
    assert_eq!(w, info["width"].as_u64().unwrap() as u32);
    assert_eq!(h, info["height"].as_u64().unwrap() as u32);
    (bytes, pixels)
}

#[test]
fn msb_first_rows_transparency_color_order_and_all_v8_formats() {
    let lab = Lab::new();
    let input = [RED, CLEAR, RED, CLEAR, RED, CLEAR].concat();
    lab.write("frame.png", png(3, 2, &input));
    for (format, code, size) in [
        ("auto", 7, 14),
        ("i1", 7, 14),
        ("i2", 8, 22),
        ("i4", 9, 72),
        ("i8", 10, 1034),
        ("a1", 11, 6),
        ("a2", 12, 6),
        ("a4", 13, 8),
        ("a8", 14, 10),
        ("l8", 6, 10),
        ("rgb888", 15, 22),
        ("argb8888", 16, 28),
        ("xrgb8888", 17, 28),
        ("rgb565", 18, 16),
        ("argb8565", 19, 22),
        ("rgb565a8", 20, 22),
        ("al88", 21, 16),
        ("argb8888-premultiplied", 26, 28),
        ("rgb565-swapped", 27, 16),
    ] {
        let (b, p) = convert(&lab, format);
        assert_eq!(b.len(), size, "{format}");
        assert_eq!(u32_field(&b, 0), code | (3 << 10) | (2 << 21));
        if (7..=10).contains(&code) || code == 16 {
            assert_eq!(p, input, "{format}");
        }
        match code {
            7 => {
                assert_eq!(&b[4..12], &[0, 0, 255, 255, 57, 42, 9, 0]);
                assert_eq!(&b[12..], &[0x40, 0xa0]);
            }
            11 => assert_eq!(&b[4..], &[0xa0, 0x40]),
            12 => assert_eq!(&b[4..], &[0xcc, 0x30]),
            13 => assert_eq!(&b[4..], &[0xf0, 0xf0, 0x0f, 0]),
            14 => assert_eq!(&b[4..], &[255, 0, 255, 0, 255, 0]),
            16 => assert_eq!(&b[4..12], &[0, 0, 255, 255, 57, 42, 9, 0]),
            18 => assert_eq!(&b[4..8], &[0, 0xf8, 0, 0]),
            19 => assert_eq!(&b[4..7], &[0, 0xf8, 255]),
            20 => assert_eq!(&b[16..], &[255, 0, 255, 0, 255, 0]),
            26 => assert_eq!(&b[4..12], &[0, 0, 255, 255, 0, 0, 0, 0]),
            27 => assert_eq!(&b[4..8], &[0xf8, 0, 0, 0]),
            _ => {}
        }
        if matches!(code,11..=14|19..=21) {
            assert!(
                p.iter()
                    .skip(3)
                    .step_by(4)
                    .eq(input.iter().skip(3).step_by(4))
            );
        }
    }
}

#[test]
fn original_plte_and_trns_keep_indices_even_when_rgb_is_duplicated() {
    let lab = Lab::new();
    let mut bytes = vec![];
    let mut enc = png::Encoder::new(&mut bytes, 5, 2);
    enc.set_color(png::ColorType::Indexed);
    enc.set_depth(png::BitDepth::Two);
    enc.set_palette([20, 10, 0, 20, 10, 0, 1, 2, 3].as_slice());
    enc.set_trns([0, 127].as_slice());
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&[0b00011001, 0b10000000, 0b10000100, 0b01000000])
        .unwrap();
    w.finish().unwrap();
    lab.write("frame.png", bytes);
    let (v, p) = convert(&lab, "auto");
    assert_eq!(v[0], 8);
    assert_eq!(
        &v[4..20],
        &[0, 10, 20, 0, 0, 10, 20, 127, 3, 2, 1, 255, 255, 255, 255, 0]
    );
    assert_eq!(&v[20..], &[0x19, 0x80, 0x84, 0x40]);
    assert_eq!(&p[..12], &[20, 10, 0, 0, 20, 10, 0, 127, 1, 2, 3, 255]);
}

#[test]
fn nested_batch_high_color_input_is_deterministic_and_strict() {
    let lab = Lab::new();
    let colors = (0u32..37 * 23)
        .flat_map(|v| [(v * 31) as u8, (v / 5) as u8, (v / 9) as u8, (v * 7) as u8])
        .collect::<Vec<_>>();
    lab.write("frames/nested/sun.PNG", png(37, 23, &colors));
    lab.write("frames/a.png", png(3, 1, &[RED, FG, BG].concat()));
    lab.write("frames/note.txt", b"ignore");
    for dir in ["first", "again"] {
        let m = lab.cmd(&["lvgl", "encode", "frames", "-o", dir, "--details"]);
        assert_eq!(m["images"].as_array().unwrap().len(), 2);
    }
    let b = lab.read("first/nested/sun.bin");
    assert_eq!(b.len(), 4 + 1024 + 37 * 23);
    assert_eq!(b, lab.read("again/nested/sun.bin"));
    let values = b[1028..].iter().collect::<std::collections::HashSet<_>>();
    assert!(values.len() > 220);
    let mut bad = b.clone();
    bad[0] |= 0x80;
    for frame in [vec![], b[..3].to_vec(), b[..b.len() - 1].to_vec(), bad] {
        lab.write("bad.bin", frame);
        lab.err(&["lvgl", "decode", "bad.bin", "-o", "unwritten.png"]);
        assert!(!lab.path("unwritten.png").exists());
    }
    lab.write("frames/failure.png", png(2048, 1, &BG.repeat(2048)));
    assert!(
        lab.err(&["lvgl", "encode", "frames", "-o", "incomplete"])
            .contains("2047")
    );
    assert!(!lab.path("incomplete").exists());
}

#[test]
fn lua_indexed_rle_preserves_unused_palette_slots_and_all_row_data() {
    let lab = Lab::new();
    let header = (10u32 | (17 << 10) | (2 << 21)).to_le_bytes();
    let mut raw = header.to_vec();
    raw.extend_from_slice(&[0, 0, 255, 255, 22, 33, 44, 55]);
    raw.extend_from_slice(&[0; 1016]);
    raw.extend_from_slice(&[1; 17]);
    raw.extend_from_slice(&[0; 17]);
    lab.write("input.bin", &raw);
    let meta = lab.cmd(&["lvgl", "transcode", "input.bin", "-o", "output.rle"]);
    assert_eq!(meta["image"]["compression"], "rle");
    let rle = lab.read("output.rle");
    assert_eq!(&rle[..4], &header);
    assert_eq!(u32_field(&rle, 4), 0x5aa521e0);
    assert_eq!(u32_field(&rle, 8), ((1024 + 34) << 4) | 1);
    assert_eq!(rle[12], 0x89);
    lab.cmd(&["lvgl", "transcode", "output.rle", "-o", "second.bin"]);
    assert_eq!(lab.read("second.bin"), raw);
    lab.cmd(&["lvgl", "decode", "output.rle", "-o", "output.png"]);
    assert_eq!(
        decoded(&lab.path("output.png")),
        (
            17,
            2,
            [[44, 33, 22, 55].repeat(17), RED.repeat(17)].concat()
        )
    );
    lab.cmd(&[
        "lvgl",
        "encode",
        "output.png",
        "--rle",
        "-o",
        "from-png.rle",
    ]);
    lab.cmd(&["lvgl", "decode", "from-png.rle", "-o", "restored.png"]);
    assert_eq!(
        decoded(&lab.path("output.png")),
        decoded(&lab.path("restored.png"))
    );
    for i in [4, 8, 12] {
        let mut changed = rle.clone();
        changed[i] = 0;
        lab.write("bad.rle", changed);
        lab.err(&["lvgl", "inspect", "bad.rle"]);
    }
    lab.err(&[
        "lvgl",
        "encode",
        "output.png",
        "--rle",
        "-f",
        "i4",
        "-o",
        "invalid.rle",
    ]);
    lab.write("frame.png", png(1, 1, &FG));
    let (bytes, pixels) = convert(&lab, "true-color-alpha32");
    assert_eq!(&bytes, &[5, 4, 32, 0, 42, 11, 128, 135]);
    assert_eq!(pixels, FG);
}

#[test]
fn true_sixteen_bit_png_scales_color_and_alpha_instead_of_discarding_the_low_byte() {
    let lab = Lab::new();
    let mut data = vec![];
    let samples: [u16; 12] = [
        129, 255, 128, 65535, 511, 1023, 65400, 255, 65535, 0, 32768, 0,
    ];
    {
        let mut encoder = png::Encoder::new(&mut data, 3, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(
                &samples
                    .into_iter()
                    .flat_map(u16::to_be_bytes)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        writer.finish().unwrap();
    }
    lab.write("src/images/图.png", data);
    lab.set_preview(212, 520);
    lab.project(466, "16", STATIC);
    let b = lab.build();
    let start = pos(&b, 2, 0) + 12;
    assert_eq!(
        &b[start..start + 12],
        &[0, 1, 1, 255, 254, 4, 2, 1, 128, 0, 255, 0]
    );
    lab.cmd(&["unpack", "out/moon.face", "-o", "sixteen"]);
    assert_eq!(
        decoded(&lab.path("sixteen/normal/images/0000.png")).2,
        [1, 1, 0, 255, 2, 4, 254, 1, 255, 0, 128, 0]
    );
}

#[test]
fn helper_palette_is_opt_in_and_handles_transparent_bins_and_partial_rows() {
    let lab = Lab::new();
    let render = |format: &str| {
        lab.cmd(&[
            "lvgl",
            "encode",
            "frame.png",
            "-o",
            "out.bin",
            "-f",
            format,
            "--helper-palette",
        ]);
        lab.read("out.bin")
    };
    lab.write("frame.png", png(3, 2, &[RED, CLEAR].concat().repeat(3)));
    let bytes = render("auto");
    assert_eq!(bytes[0], 10);
    assert_eq!(&bytes[4..12], &[57, 42, 9, 0, 0, 0, 255, 255]);
    assert!(bytes[12..1028].iter().all(|&b| b == 0));
    assert_eq!(&bytes[1028..], &[1, 0, 1, 0, 1, 0]);
    let colors = [
        RED,
        [128, 77, 99, 128],
        [3, 4, 5, 31],
        [0, 255, 0, 255],
        CLEAR,
    ]
    .concat()
    .repeat(3);
    lab.write("frame.png", png(5, 3, &colors));
    let bytes = render("i1");
    assert_eq!(&bytes[4..], &[31, 23, 6, 15, 0, 255, 0, 255, 16, 16, 16]);
    let gradient = (0u32..37 * 23)
        .flat_map(|v| [(v * 31) as u8, (v / 5) as u8, (v / 9) as u8, (v * 7) as u8])
        .collect::<Vec<_>>();
    lab.write("frame.png", png(37, 23, &gradient));
    let bytes = render("i8");
    assert_eq!(
        &bytes[4..16],
        &[21, 39, 156, 163, 18, 34, 92, 162, 17, 32, 154, 227]
    );
    assert_eq!(
        &bytes[bytes.len() - 8..],
        &[26, 26, 18, 137, 21, 21, 23, 23]
    );
    lab.err(&[
        "lvgl",
        "encode",
        "frame.png",
        "-o",
        "out.bin",
        "-f",
        "l8",
        "--helper-palette",
    ]);
    assert_eq!(lab.read("out.bin"), bytes);
}

#[test]
fn v9_padded_rows_planes_and_compression_keep_pixel_values() {
    let lab = Lab::new();
    let input = [RED, CLEAR, RED, CLEAR, RED, CLEAR].concat();
    lab.write("frame.png", png(3, 2, &input));
    // The two rows have opposite bit patterns. A tight decoder will read
    // the padding as row two. RGB565A8 needs independent alpha padding.
    for format in [
        "i1",
        "i8",
        "argb8888",
        "rgb565a8",
        "rgb888",
        "argb8888-premultiplied",
    ] {
        let (_, expected) = convert(&lab, format);
        for (ext, flag, method) in [("rle", "--rle", "rle"), ("bin", "--lz4", "lz4")] {
            let file = format!("packed.{ext}");
            let info = lab.cmd(&[
                "lvgl",
                "encode",
                "frame.png",
                "--v9",
                "--details",
                "-f",
                format,
                flag,
                "-o",
                &file,
            ]);
            let img = &info["image"];
            assert_eq!(img["version"], 9);
            assert_eq!(img["compression"], method);
            assert_eq!(img["stride"], if format == "rgb888" { 12 } else { 16 });
            assert_eq!(img["premultiplied"], format.ends_with("premultiplied"));
            let packed = lab.read(&file);
            assert_eq!(packed[0], 0x19);
            assert_eq!(packed[12], if method == "rle" { 1 } else { 2 });
            assert_eq!(u32_field(&packed, 16), packed.len() - 24);
            lab.cmd(&["lvgl", "decode", &file, "-o", "check.png"]);
            assert_eq!(
                decoded(&lab.path("check.png")).2,
                expected,
                "{format}/{flag}"
            );
            lab.cmd(&["lvgl", "transcode", &file, "-o", "unpacked.bin"]);
            let raw = lab.read("unpacked.bin");
            assert_eq!(raw.len(), 12 + u32_field(&packed, 20));
            if format == "rgb565a8" {
                assert_eq!(&raw[44..47], &[255, 0, 255]);
                assert_eq!(&raw[52..55], &[0, 255, 0]);
            }
            lab.cmd(&["lvgl", "decode", "unpacked.bin", "-o", "raw.png"]);
            assert_eq!(decoded(&lab.path("raw.png")).2, expected);
        }
    }
}

#[test]
fn v9_native_row_alignment_user_flags_and_extra_stock_rle_unit() {
    let lab = Lab::new();
    // A two-entry BGRA palette, stride 3, two rows and an app flag.
    let indexed = [
        25, 7, 0, 1, 3, 0, 2, 0, 3, 0, 0, 0, 0, 0, 255, 255, 57, 42, 9, 0, 0x40, 73, 81, 0xa0, 39,
        6,
    ];
    lab.write("stock.bin", indexed);
    lab.cmd(&["lvgl", "transcode", "stock.bin", "-o", "same.rle"]);
    let decoded_info = lab.cmd(&["lvgl", "decode", "same.rle", "-o", "pic.png", "--details"]);
    assert_eq!(decoded_info["image"]["user_flags"], 256);
    assert_eq!(
        decoded(&lab.path("pic.png")).2,
        [RED, CLEAR, RED, CLEAR, RED, CLEAR].concat()
    );
    lab.cmd(&["lvgl", "transcode", "same.rle", "-o", "same.bin"]);
    assert_eq!(lab.read("same.bin"), indexed);
    // One additional complete unit after a 2x1 ARGB row appears in
    // shipped resources. Consume it without writing a spurious pixel.
    let extra = [
        25, 16, 8, 0, 2, 0, 1, 0, 8, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 12, 0, 0, 0, 3, 0, 0, 255,
        255,
    ];
    lab.write("extra.bin", extra);
    lab.cmd(&["lvgl", "decode", "extra.bin", "-o", "extra.png"]);
    assert_eq!(decoded(&lab.path("extra.png")).2, RED.repeat(2));
    for (at, value) in [
        (2, 10),
        (8, 7),
        (10, 1),
        (12, 2),
        (12, 3),
        (16, 4),
        (20, 16),
        (24, 4),
    ] {
        let mut bad = extra;
        bad[at] = value;
        lab.write("invalid.bin", bad);
        assert!(
            lab.err(&["lvgl", "inspect", "invalid.bin"])
                .contains("LVGL v9")
        );
    }
}

// Uniform grey is exact in JPEG and lets us compare complete .face files.
fn grey_jpeg(w: u32, h: u32) -> Vec<u8> {
    let mut data = vec![];
    JpegEncoder::new(&mut data)
        .encode(&vec![128; (w * h) as usize], w, h, ExtendedColorType::L8)
        .unwrap();
    data
}

fn bitmap(w: u32, h: u32, pixels: &[u8]) -> Vec<u8> {
    let mut data = vec![];
    BmpEncoder::new(&mut data)
        .encode(pixels, w, h, ExtendedColorType::Rgba8)
        .unwrap();
    data
}

#[test]
fn mixed_bitmap_and_jpeg_sources_match_rgba_png_in_all_frontends() {
    use velalab_watchface::{compile_for_target, resolve_target};
    let lab = Lab::new();
    let jpeg = grey_jpeg(212, 520);
    let pixels = [RED, CLEAR, FG, BG, RED, FG].concat();
    let bmp = bitmap(3, 2, &pixels);
    lab.write("src/images/sky.JPEG", &jpeg);
    lab.write("src/images/mark.BMP", &bmp);
    lab.write("src/images/image_0001.BMP", &bmp);
    lab.frame("sky.png", 212, 520, [128, 128, 128, 255]);
    lab.write("src/images/mark.png", png(3, 2, &pixels));
    let target = resolve_target("xmb10").unwrap();
    for (entry, mixed) in [
        (
            "src/main.vwf",
            r#"<watchface name="Sky"><screen preview="images/sky.jpeg">
          <image src="images/mark.bmp" style="left:50%; translate:-50% 0"/>
          <atlas value="{second_ones}"><frame at="0" src="images/mark.bmp"/><frame at="5" src="images/mark.png"/></atlas>
        </screen></watchface>"#,
        ),
        (
            PROJECT,
            r#"<FaceProject DeviceType="466"><Screen Title="Sky" Bitmap="sky.jpeg">
          <Widget Shape="30" Bitmap="mark.bmp"/>
        </Screen></FaceProject>"#,
        ),
        (
            "src/manifest.xml",
            r#"<Watchface name="Sky" id="87010041" width="212" height="520">
          <Resources><Image name="cover" src="images/sky.jpeg"/><Image name="tile" src="images/mark.bmp"/></Resources>
          <Theme type="normal" preview="@cover"><Layout ref="@tile"/></Theme></Watchface>"#,
        ),
        (
            "src/wfDef.json",
            r#"{"id":"123","name":"Sky","previewImg":"sky.jpeg","elementsNormal":[
          {"type":"element","x":0,"y":0,"image":"mark.bmp"}]}"#,
        ),
    ] {
        let req = CompileRequest {
            project: lab.path(entry),
            ..lab.request()
        };
        let build = |text: &str| {
            lab.write(entry, text);
            compile_for_target(&req, target).unwrap();
            fs::read(&req.output).unwrap()
        };
        let normal = build(&mixed.replace(".jpeg", ".png").replace(".bmp", ".png"));
        assert!(normal == build(mixed), "{entry} image decode mismatch");
        if entry.ends_with(".json") {
            let by_id = mixed.replace("mark.bmp", "image_0001");
            assert!(normal == build(&by_id));
            lab.write("src/images/image_0001.jpg", &jpeg);
            assert!(
                compile_for_target(&req, target)
                    .unwrap_err()
                    .to_string()
                    .contains("多个文件")
            );
            assert!(normal == fs::read(&req.output).unwrap());
        }
    }
}

#[test]
fn jpeg_and_bmp_lua_conversion_keeps_names_pixels_and_collision_checks() {
    let lab = Lab::new();
    let jpeg = grey_jpeg(1, 1);
    let bmp = bitmap(1, 1, &FG);
    lab.write("src/app/lua/sky.JPEG", &jpeg);
    lab.write("src/app/lua/dot.bmp", &bmp);
    lab.write("src/app/lua/main.lua", "return 1");
    lab.write(PROJECT, extended_xml(362, r#"v:lua-images="i8""#, LUA));
    lab.build();
    lab.cmd(&["unpack", "out/moon.face", "-o", "unpacked"]);
    lab.cmd(&["lvgl", "encode", "src/app", "-o", "converted"]);
    for (name, expected) in [("sky", [128, 128, 128, 255]), ("dot", FG)] {
        let file = format!("lua/{name}.bin");
        let bytes = lab.read(&format!("unpacked/app/{file}"));
        assert_eq!(bytes, lab.read(&format!("converted/{file}")));
        lab.cmd(&[
            "lvgl",
            "decode",
            &format!("converted/{file}"),
            "-o",
            "check.png",
        ]);
        assert_eq!(decoded(&lab.path("check.png")).2, expected);
    }
    lab.write("src/app/lua/dot.jpg", &jpeg);
    lab.rejected(ID, "重名");
}

#[test]
fn oversized_bmp_rejected_before_pixel_allocation() {
    let lab = Lab::new();
    let mut bmp = bitmap(1, 1, &FG);
    bmp[18..22].copy_from_slice(&4096i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&4096i32.to_le_bytes());
    lab.write("src/images/big.bmp", bmp);
    lab.project(362, "Bad", &STATIC.replace("图.png", "big.bmp"));
    lab.rejected(ID, "4096×4096");
}
