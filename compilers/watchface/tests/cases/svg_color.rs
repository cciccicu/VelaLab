use super::*;

#[test]
fn current_color_is_explicit_and_obeys_svg_local_styles_in_inline_and_file_instances() {
    let lab = Lab::new();
    let art = r##"<svg viewBox="0 0 4 1" fill="currentColor">
      <style>.local {color:#a0b}</style>
      <rect width="1" height="1"/>
      <rect x="1" width="1" height="1" class="local"/>
      <g color="#ef0"><rect x="2" width="1" height="1"/></g>
      <rect x="3" width="1" height="1" fill="#fff"/>
    </svg>"##;
    lab.write("src/art.svg", art);
    let vwf = r##"<watchface name="Ink">
        <vector id="badge">ART</vector>
        <screen preview="images/p.png">
          <group style="width:4px;height:1px;color:#fff">
            ART
            <vector>ART</vector>
            <vector src="#badge" class="ink"/>
            <vector src="art.svg" class="ink"/>
            <vector class="ink" style="color:#00f">ART</vector>
            <vector class="ink" style="opacity:0.5">ART</vector>
            <vector class="ink">ROOT</vector>
          </group>
        </screen>
        <style>.local{color:#f00} .ink {color:#0c9}</style>
      </watchface>"##
        .replace("ART", art)
        .replace("ROOT", &art.replace("<svg ", r##"<svg color="#00f" "##));
    let doc = build(&lab, &vwf, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let items = records(&doc, 0, "element");
    let imgs = records(&doc, 0, "image");
    assert_eq!(imgs.len(), 4);
    assert_eq!(items[0]["target"], items[1]["target"]);
    assert_eq!(items[2]["target"], items[3]["target"]);
    assert_eq!(items[4]["target"], items[6]["target"]);
    for (i, first) in [[0, 0, 0], [0, 204, 153], [0, 0, 255], [0, 204, 153]]
        .into_iter()
        .enumerate()
    {
        let (w, h, data) = pixels(&lab, imgs[i], 0);
        assert_eq!((w, h), (4, 1));
        for (p, c) in
            data.chunks_exact(4)
                .zip([first, [170, 0, 187], [238, 255, 0], [255, 255, 255]])
        {
            assert_eq!(p[..3], c);
            assert_eq!(p[3], if i == 3 { 128 } else { 255 });
        }
    }
}

const MIX: &str = r##"<watchface name="Colors">
    <screen preview="images/p.png" colors="#f00 #28a #0f0">
        <vector src="badges.svg" symbol="#emblem" style="width:40px;height:8px;color:palette" action="timer"/>
    </screen></watchface>"##;

const BADGES: &str = r##"<svg xmlns="http://www.w3.org/2000/svg">
    <defs><rect width="10" height="8" id="tile"/></defs>
    <symbol id="emblem" viewBox="0 0 40 8">
        <use fill="currentColor" href="#tile"/>
        <rect x="10" width="10" height="8" fill="#fff"/>
        <g style="color:#b30"><use x="20" href="#tile" fill="currentColor"/></g>
        <path d="M30 4 H40" stroke="currentColor" stroke-width="6" stroke-opacity=".5"/>
    </symbol></svg>"##;

#[test]
fn swatches_repaint_the_symbol_preserve_fixed_paint_and_keep_one_action() {
    let lab = Lab::new();
    lab.write("src/badges.svg", BADGES);
    let doc = build(&lab, MIX, "xmws3");
    assert_eq!(records(&doc, 0, "group").len(), 1);
    assert_eq!(records(&doc, 0, "element").len(), 1);
    let images = layer_images(&doc, 0);
    assert_eq!(images.len(), 3);
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    for (img, color) in images
        .iter()
        .zip([[255, 0, 0], [34, 136, 170], [0, 255, 0]])
    {
        let (w, h, data) = pixels(&lab, img, 0);
        assert_eq!((w, h), (40, 8));
        let at = |x: usize| &data[(4 * 40 + x) * 4..(4 * 40 + x + 1) * 4];
        assert_eq!(at(6)[..3], color);
        assert_eq!(at(14), [255; 4]);
        assert_eq!(at(24), [187, 51, 0, 255]);
        assert!((127..=128).contains(&at(35)[3]));
        assert!(
            at(35)[..3]
                .iter()
                .zip(color)
                .all(|(&a, b)| a.abs_diff(b) <= 1)
        );
    }
    error(
        &lab,
        &MIX.replace(r##" colors="#f00 #28a #0f0""##, ""),
        "xmws3",
        "colors",
    );
}

#[test]
fn global_tint_accepts_masks_but_never_recolors_even_white_fixed_details() {
    let lab = Lab::new();
    lab.set_preview(230, 328);
    let xml = MIX.replace(r#" action="timer""#, "");
    lab.write("src/badges.svg", BADGES);
    error(&lab, &xml, "xmb8p", "单色 SVG");
    lab.write(
        "src/badges.svg",
        r##"<svg><symbol id="emblem" viewBox="0 0 40 8">
        <circle cx="7" cy="4" r="3.75" fill="currentColor" opacity=".65"/>
    </symbol></svg>"##,
    );
    let doc = build(&lab, &xml, "xmb8p");
    let marked = doc["pages"][0]["theme"]["recolor_images"]
        .as_array()
        .unwrap();
    assert_eq!(marked.len(), 1);
    assert_eq!(records(&doc, 0, "image")[0]["id"], marked[0]);
}

#[test]
fn changing_svg_ink_preserves_the_overlay_source_hit_box_and_opaque_ink() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Trace">
      <screen preview="images/p.png" colors="#f00 #0f0">
        <vector foreground="#flag" style="width:60px;height:16px;color:palette;opacity:0.5">
          <svg viewBox="0 0 60 16">
            <path id="rail" d="M3 8H57" stroke="currentColor" stroke-width="6"/>
            <rect id="flag" x="26" y="0" width="8" height="16" fill="#fff"/>
          </svg>
          <path href="#rail" value="{second_ones}" max="9" action="timer" style="stroke:#00f;stroke-width:2px"/>
        </vector>
      </screen>
    </watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    assert_eq!(records(&doc, 0, "group").len(), 1);
    let selection = records(&doc, 0, "selection");
    assert_eq!(selection.len(), 1);
    assert_eq!(selection[0]["source"], "1911");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let atlases = records(&doc, 0, "atlas");
    assert_eq!(atlases.len(), 2);
    assert_eq!(atlases[0]["image"]["frames"], atlases[1]["image"]["frames"]);
    assert!(
        pixels(&lab, atlases[0], 9)
            .2
            .chunks_exact(4)
            .any(|p| p == [0, 0, 255, 255])
    );
    let images = layer_images(&doc, 0);
    assert_eq!(images.len(), 6);
    for img in images {
        let (width, height, data) = pixels(&lab, img, 0);
        // The only fully transparent image is the 4x4 native hit target.
        let alpha = if (width, height) == (4, 4) { 0 } else { 128 };
        assert_eq!(data.chunks_exact(4).map(|p| p[3]).max(), Some(alpha));
    }
}

#[test]
fn swatches_retain_page_order_and_rotate_with_visibility_and_local_gradients() {
    let lab = Lab::new();
    let vwf = r##"<watchface name="Harbor">
      <vector id="art">
        <svg viewBox="0 0 24 8">
          <linearGradient id="dawn">
            <stop stop-color="currentColor"/>
            <stop offset="1" stop-color="#fff"/>
          </linearGradient>
          <rect width="24" height="8" fill="url(#dawn)"/>
        </svg>
      </vector>
      <screen theme="Light" colors="#f00 #0f0" preview="images/p.png">
        <group style="width:24px;height:8px;rotate:90deg">
          <vector src="#art" visible="{charging}" style="color:palette"/>
        </group>
      </screen>
      <screen theme="Dark" colors="#0f0 #f00" preview="images/p.png">
        <vector src="#art" style="width:24px;height:8px;color:palette"/>
      </screen>
    </watchface>"##;
    let doc = build(&lab, vwf, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    assert_eq!(records(&doc, 0, "selection")[0]["source"], "1041");
    let atlases = records(&doc, 0, "atlas");
    let still = layer_images(&doc, 1);
    assert_eq!(atlases.len(), 2);
    assert_eq!(still.len(), 2);
    for (i, atlas) in atlases.iter().enumerate() {
        let (w, h, clear) = pixels(&lab, atlas, 0);
        assert_eq!((w, h), (8, 24));
        assert!(clear.chunks_exact(4).all(|p| p[3] == 0));
        let stripe = pixels(&lab, atlas, 1).2;
        // The entries are sorted by global color ID. The page index
        // table, not the physical order, reverses the two choices.
        assert_eq!(doc["pages"][1]["theme"]["color_indices"], json!([1, 0]));
        let src = pixels(&lab, still[i], 0).2;
        assert_eq!(src[i], 255);
        assert!(src[2] < 16 && src[23 * 4 + 2] > 240);
        for x in 0..24 {
            assert_eq!(src[x * 4..x * 4 + 4], stripe[x * 32..x * 32 + 4]);
        }
    }
}

#[test]
fn an_instance_selected_by_its_color_cannot_change_the_native_geometry() {
    let lab = Lab::new();
    lab.write(
        "src/shift.svg",
        r##"<svg viewBox="0 0 12 4">
        <style>svg[color="#00ff00"] #track { transform:translate(1 0) }</style>
        <path id="track" d="M2 2H9" stroke="currentColor"/>
    </svg>"##,
    );
    let vwf = r##"<watchface name="Moving">
        <screen preview="images/p.png" colors="#f00 #0f0">
           <vector src="shift.svg" style="color:palette;width:120px;height:40px">
              <path href="#track" value="{battery}" step="5" style="stroke:#abc"/>
           </vector>
        </screen>
      </watchface>"##;
    for message in ["shift.svg", "#track", "配色"] {
        error(&lab, vwf, "xmws3", message);
    }
}

#[test]
fn foreground_crop_unites_all_swatches_in_one_coordinate_system() {
    let lab = Lab::new();
    let xml = r##"<watchface name="Buoy">
      <screen preview="images/p.png" colors="#f00 #0f0">
        <vector foreground="#island" style="width:60px;height:24px;color:palette">
          <svg viewBox="0 0 60 24">
            <style>svg[color="#ff0000"] #star { display:none }</style>
            <path id="track" d="M3 8H57" stroke="#bbb" stroke-width="3"/>
            <rect id="island" x="12" y="8" width="4" height="6" fill="currentColor"/>
            <rect id="star" x="40" y="4" width="4" height="6" fill="#fff"/>
          </svg>
          <path href="#track" value="{second_ones}" max="9" style="stroke:#00f"/>
        </vector>
      </screen>
    </watchface>"##;
    let doc = build(&lab, xml, "xmws3");
    lab.cmd(&["unpack", "out/moon.face", "-o", "render"]);
    let elements = records(&doc, 0, "element");
    let front = elements.last().unwrap();
    assert_eq!(
        (front["x"].as_u64(), front["y"].as_u64()),
        (Some(12), Some(4))
    );
    let images: Vec<_> = records(&doc, 0, "image")
        .into_iter()
        .filter(|img| img["image"]["width"] == 32)
        .collect();
    assert_eq!(images.len(), 2);
    assert_eq!(front["target"], images[0]["id"]);
    for (i, img) in images.iter().enumerate() {
        let (w, h, data) = pixels(&lab, img, 0);
        assert_eq!((w, h), (32, 10));
        let pixels = data.as_chunks::<4>().0;
        assert_eq!(pixels[6 * 32 + 2], [[255, 0, 0, 255], [0, 255, 0, 255]][i]);
        assert_eq!(pixels[30], [[0; 4], [255; 4]][i]);
    }
}
