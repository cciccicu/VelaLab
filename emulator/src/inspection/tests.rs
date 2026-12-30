//! Small synthetic ARM32 structures exercise validation independent of OTAs.
//! None of this data is compiled into a worker.
use super::{
    display::Layout,
    memory::{Map, MissingPages, Snapshot},
    tree::{Observation, Sample},
};
use crate::Model;
use anyhow::Result;
use std::sync::Arc;

#[test]
fn pending_layout_survives_the_worker_boundary() -> Result<()> {
    use crate::{ErrorCode, OperationError};
    let e = super::pending("活动页面仍为空或正在排版");
    let wire = OperationError::new(anyhow::Error::new(e), ErrorCode::DeviceOperationFailed);
    let decoded: OperationError = serde_json::from_slice(&serde_json::to_vec(&wire)?)?;
    let e = anyhow::Error::new(decoded).context("读取控件树失败");
    assert_eq!(
        crate::OperationError::classify(&e).code,
        crate::ErrorCode::WidgetPending
    );
    let failed = OperationError::new(
        anyhow::anyhow!("活动页面仍为空或正在排版"),
        ErrorCode::DeviceOperationFailed,
    );
    assert_eq!(failed.code, ErrorCode::DeviceOperationFailed);
    Ok(())
}

impl Sample {
    fn read(mem: Snapshot, layout: Layout, hint: Option<super::Locator>) -> Result<Self> {
        match Observation::read(mem, layout, hint)? {
            Observation::NoDisplay => anyhow::bail!("driver not registered"),
            Observation::Complete(sample) => Ok(sample),
            Observation::Building(..) => anyhow::bail!("layout pending"),
        }
    }
}

const RAM: u32 = 0x10000;
const DISPLAY: u32 = 0x11000;
const ACTIVE: u32 = 0x11400;
const SYSTEM: u32 = 0x11600;
const OBJECT: u32 = 0x12000;
const ATTR: u32 = 0x13000;
const CHILDREN: u32 = 0x14000;
const CHILD: u32 = 0x18000;
const NAME: u32 = 0x12100;

#[derive(Clone)]
struct Image(Vec<u8>);
impl Image {
    fn put(&mut self, addr: u32, data: &[u8]) {
        let start = (addr - RAM) as usize;
        self.0[start..start + data.len()].copy_from_slice(data);
    }
    fn write(&mut self, addr: u32, words: &[u32]) {
        for (i, w) in words.iter().enumerate() {
            self.put(addr + i as u32 * 4, &w.to_le_bytes());
        }
    }
    fn object(&mut self, addr: u32, parent: u32, bounds: [i32; 4]) {
        self.write(addr, &[OBJECT, parent]);
        self.write(addr + 28, &bounds.map(|n| n as u32));
    }
    fn new() -> Self {
        let mut img = Self(vec![0; Map::test_map().psram.len()]);
        img.write(DISPLAY, &[212, 520, u32::MAX, u32::MAX, 0, 0]);
        img.write(
            DISPLAY + 128,
            &[0x11200, ACTIVE, 0, 0, 0x11300, 0x11500, SYSTEM, 4],
        );
        img.write(0x11200, &[0x11300, ACTIVE, 0x11500, SYSTEM]);
        for a in [0x11300, ACTIVE, 0x11500, SYSTEM] {
            img.object(a, 0, [0, 0, 211, 519]);
        }
        img.write(OBJECT + 32, &[52 << 4]);
        img.write(ACTIVE + 8, &[ATTR]);
        img.write(ATTR, &[CHILDREN]);
        img.write(ATTR + 44, &[1]);
        img.write(CHILDREN, &[CHILD]);
        img.object(CHILD, ACTIVE, [-8, 8, 21, 30]);
        img
    }
    fn read(&self) -> Result<Sample> {
        let snap = Snapshot::new(Arc::new(Map::test_map()), vec![(RAM, self.0.clone())]);
        Sample::read(snap, board_layout("o66")?, None)
    }
    fn sparse(&self, s: &Sample) -> Result<Sample> {
        let blocks = s
            .ranges
            .iter()
            .map(|r| {
                let start = (r.start - RAM) as usize;
                (r.start, self.0[start..start + r.len()].to_vec())
            })
            .collect();
        let snap = Snapshot::new(Arc::new(Map::test_map()), blocks);
        Sample::read(snap, board_layout("o66")?, Some(s.locator))
    }
}

#[test]
fn interaction_state_and_clipping_belong_to_the_observation() -> Result<()> {
    use super::{Page, WidgetLayer, WidgetProperty::*};
    let mut img = Image::new();
    img.write(CHILD + 44, &[0x400a, 0xdead0021]);
    let one = img.read()?;
    assert_eq!(one.layer, WidgetLayer::Active);
    let button = &one.nodes[1];
    assert_eq!(button.unclipped_bounds, Some([-8, 8, 21, 30]));
    assert_eq!(
        button.properties,
        [Clickable, Checkable, EventBubble, Checked, Pressed]
    );
    let mut page = Page {
        layer: one.layer,
        nodes: one.nodes.clone(),
    };
    let old = page.revision("boot")?;
    assert_eq!(old, page.revision("boot")?);
    assert_ne!(old, page.revision("other")?);
    img.write(CHILD + 48, &[0x8080]);
    let two = img.sparse(&one)?;
    assert!(!one.agrees(&two));
    page.nodes = two.nodes;
    assert_eq!(
        page.nodes[1].properties,
        [Clickable, Checkable, EventBubble, Disabled]
    );
    assert_ne!(old, page.revision("boot")?);
    Ok(())
}

#[test]
fn changed_display_or_transition_invalidates_hint() -> Result<()> {
    let mut img = Image::new();
    let one = img.read()?;
    assert_eq!(one.nodes[1].bounds, [0, 8, 21, 30]);
    assert_eq!(one.nodes[1].visible, None);
    assert!(one.agrees(&img.sparse(&one)?));
    img.write(DISPLAY + 136, &[ACTIVE]);
    assert!(img.sparse(&one).is_err());
    assert!(img.read().is_err());
    img.write(DISPLAY + 136, &[0]);
    let off = (DISPLAY - RAM) as usize;
    img.0.copy_within(off..off + 256, off + 0x14000);
    // Ambiguous until the old driver is detached.
    assert!(img.read().is_err());
    img.write(DISPLAY, &[0]);
    assert!(img.sparse(&one).is_err());
    let two = img.read()?;
    assert_ne!(one.locator, two.locator);
    assert!(!one.agrees(&two));
    Ok(())
}

#[test]
fn moved_text_expands_addresses_and_requires_fresh_agreement() -> Result<()> {
    let mut img = Image::new();
    let class = OBJECT + 64;
    img.write(class, &[OBJECT]);
    img.write(class + 20, &[NAME, 0, 0, 112 << 4]);
    img.put(NAME, b"label\0");
    img.write(CHILD, &[class]);
    img.write(CHILD + 52, &[NAME + 64]);
    img.put(NAME + 64, b"first\0");
    let mut first = img.read()?;
    assert_eq!(first.nodes[1].text.as_deref(), Some("first"));
    // The old bytes are still present. Only the live pointer changed.
    img.write(CHILD + 52, &[0x38001]);
    img.put(0x38001, b"second\0");
    let miss = img.sparse(&first).err().expect("new page");
    Map::test_map().expand(
        &mut first.ranges,
        miss.downcast_ref::<MissingPages>().unwrap(),
    )?;
    let second = img.sparse(&first)?;
    assert!(!first.agrees(&second));
    assert_eq!(second.nodes[1].text.as_deref(), Some("second"));
    assert!(second.agrees(&img.sparse(&second)?));
    img.put(0x38001, b"third\0");
    assert!(!second.agrees(&img.sparse(&second)?));
    Ok(())
}

#[test]
fn plan_growth_respects_banks_and_distinguishes_bad_pointers() -> Result<()> {
    let map = Arc::new(Map::test_map());
    let snap = Snapshot::new(map.clone(), Vec::new());
    let mut plan = vec![0x10000..0x17000, 0x26000..0x30000];
    let miss = snap.bytes(0x20ffc, 8).unwrap_err();
    map.expand(&mut plan, miss.downcast_ref::<MissingPages>().unwrap())?;
    assert_eq!(plan, [0x10000..0x17000, 0x18c00..0x30000]);
    assert!(
        miss.downcast_ref::<MissingPages>()
            .unwrap()
            .covered_by(&plan)
    );
    let tail = snap.bytes(0x3fff8, 8).unwrap_err();
    let tail = tail.downcast_ref::<MissingPages>().unwrap();
    assert!(!tail.covered_by(&plan));
    map.expand(&mut plan, tail)?;
    assert!(tail.covered_by(&plan));
    assert_eq!(plan, [0x10000..0x17000, 0x18c00..0x30000, 0x37c00..0x40000]);
    let miss = snap.bytes(0x80ff8, 8).unwrap_err();
    map.expand(&mut plan, miss.downcast_ref::<MissingPages>().unwrap())?;
    assert_eq!(
        plan,
        [
            0x10000..0x17000,
            0x18c00..0x30000,
            0x37c00..0x40000,
            0x80000..0x81000
        ]
    );
    for at in [0x3fffc, 0x80ffc, 0x5000_0000, u32::MAX] {
        assert!(!snap.bytes(at, 8).unwrap_err().is::<MissingPages>());
    }
    Ok(())
}

#[test]
fn unaligned_utf8_multiple_spans_and_corrupt_links() -> Result<()> {
    let mut img = Image::new();
    let class = OBJECT + 64;
    img.write(class, &[OBJECT]);
    img.write(class + 20, &[NAME, 0, 0, 84 << 4]);
    img.put(NAME, b"span\0");
    img.write(CHILD, &[class]);
    img.write(CHILD + 68, &[24, 0x19000, 0x19100]);
    img.write(0x19000, &[0x1ffff, CHILD, 0, 0, 0, 0, 0, 0x19100]);
    img.write(0x19100, &[0x20103, CHILD, 0, 0, 0, 0, 0x19000, 0]);
    img.put(0x1ffff, "跨页\0".as_bytes());
    img.put(0x20103, b" !\0");
    let first = img.read()?;
    assert_eq!(first.nodes[1].text.as_deref(), Some("跨页 !"));
    img.put(0x20103, b" 2\0");
    let second = img.sparse(&first)?;
    assert_eq!(second.nodes[1].text.as_deref(), Some("跨页 2"));
    assert!(!first.agrees(&second));
    img.put(0x20103, b"\xff\0");
    assert!(img.sparse(&first)?.nodes[1].text.is_none());
    img.write(0x19100 + 28, &[0x19000]);
    assert!(img.read().is_err());
    Ok(())
}

#[test]
fn system_page_covers_old_tree_without_exposing_it() -> Result<()> {
    let mut img = Image::new();
    let first = img.read()?;
    let label = CHILD + 256;
    let class = OBJECT + 64;
    img.write(class, &[OBJECT]);
    img.write(class + 20, &[NAME, 0, 0, 112 << 4]);
    img.put(NAME, b"label\0");
    img.write(SYSTEM + 8, &[ATTR + 128]);
    img.write(ATTR + 128, &[CHILDREN + 128]);
    img.write(ATTR + 128 + 44, &[1]);
    img.write(CHILDREN + 128, &[label]);
    img.object(label, SYSTEM, [3, 4, 6, 8]);
    img.write(label, &[class]);
    img.write(label + 52, &[NAME + 32]);
    img.put(NAME + 32, "跳过\0".as_bytes());
    let overlay = img.read()?;
    assert_eq!(overlay.nodes.len(), 2);
    assert_eq!(overlay.nodes[1].text.as_deref(), Some("跳过"));
    assert!(!first.agrees(&overlay));
    img.write(label + 44, &[1]);
    assert!(first.agrees(&img.read()?));
    Ok(())
}

#[test]
fn large_page_preserves_order_and_rejects_torn_or_hostile_data() -> Result<()> {
    let mut img = Image::new();
    let count = 2048;
    img.write(ATTR + 44, &[count]);
    for i in 0..count {
        let addr = CHILD + 64 * (count - i - 1);
        img.write(CHILDREN + i * 4, &[addr]);
        let x = (i % 212) as i32;
        img.object(addr, ACTIVE, [x, 0, x, 2]);
    }
    let s = img.read()?;
    assert_eq!(s.nodes.len(), 2049);
    for (i, n) in s.nodes.iter().skip(1).enumerate() {
        assert_eq!(n.parent, Some(1));
        assert_eq!(n.id, i as u32 + 2);
        assert_eq!(n.bounds[0], (i % 212) as i32);
    }
    assert!(s.agrees(&img.sparse(&s)?));
    img.write(CHILD + 44, &[1]);
    img.object(CHILD + 64, ACTIVE, [212, 0, 240, 6]);
    assert_eq!(img.read()?.nodes.len(), 2047);
    img.write(CHILDREN, &[CHILD]);
    assert!(img.read().is_err());
    img.write(CHILDREN, &[u32::MAX]);
    assert!(img.read().is_err());
    img.write(CHILDREN, &[CHILD + 128]);
    img.write(CHILD + 128 + 4, &[SYSTEM]);
    assert!(img.read().is_err());
    img.write(ATTR + 44, &[65535]);
    assert!(img.read().is_err());
    Ok(())
}

#[test]
fn v8_driver_reference_and_signed_16_bit_bounds() -> Result<()> {
    let mut img = Image::new();
    img.write(DISPLAY + 128, &[0; 8]);
    img.write(
        DISPLAY,
        &[0x10c00, 0, 0, 0x11200, ACTIVE, 0, 0, 0x11500, SYSTEM, 3],
    );
    img.write(0x10c00, &[192 | (490 << 16), u32::MAX, 0]);
    img.write(0x11200, &[ACTIVE, 0x11500, SYSTEM]);
    img.write(OBJECT + 24, &[36 << 4]);
    for a in [ACTIVE, 0x11500, SYSTEM] {
        img.write(a + 20, &[0, 191 | (489 << 16), 0, 0]);
    }
    img.write(ATTR + 4, &[1]);
    img.write(CHILD + 20, &[0xfffb | (90 << 16), 10 | (120 << 16), 0, 0]);
    let snap = Snapshot::new(Arc::new(Map::test_map()), vec![(RAM, img.0)]);
    let s = Sample::read(snap, board_layout("n66")?, None)?;
    assert_eq!(s.nodes[1].bounds, [0, 90, 10, 120]);
    Ok(())
}

#[test]
fn lvgl8_wire_width_is_not_a_touch_target() -> Result<()> {
    let mut img = Image::new();
    img.write(DISPLAY + 128, &[0; 8]);
    img.write(
        DISPLAY,
        &[0x10c00, 0, 0, 0x11200, ACTIVE, 0, 0, 0x11500, SYSTEM, 3],
    );
    img.write(0x10c00, &[480 | (466 << 16), u32::MAX, 0]);
    img.write(0x11200, &[ACTIVE, 0x11500, SYSTEM]);
    img.write(OBJECT + 24, &[36 << 4]);
    for a in [ACTIVE, 0x11500, SYSTEM] {
        img.write(a + 20, &[0, 479 | (465 << 16), 0, 0]);
    }
    img.write(ATTR + 4, &[2]);
    img.write(CHILDREN, &[CHILD, CHILD + 64]);
    for (obj, left) in [(CHILD, 460), (CHILD + 64, 466)] {
        img.write(obj, &[OBJECT, ACTIVE]);
        img.write(obj + 20, &[left, 479 | (10 << 16), 0, 0]);
    }
    let snap = Snapshot::new(Arc::new(Map::test_map()), vec![(RAM, img.0)]);
    let s = Sample::read(snap, board_layout("n62w")?, None)?;
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(s.nodes[0].bounds, [0, 0, 465, 465]);
    assert_eq!(s.nodes[1].bounds, [460, 0, 465, 10]);
    Ok(())
}

#[test]
fn clipped_overflow_text_does_not_mask_the_foreground() -> Result<()> {
    let mut img = Image::new();
    let page = img.read()?;
    let label = CHILD + 256;
    let class = OBJECT + 64;
    img.write(class, &[OBJECT]);
    img.write(class + 20, &[NAME, 0, 0, 112 << 4]);
    img.put(NAME, b"label\0");
    img.write(SYSTEM + 8, &[ATTR + 128]);
    img.write(ATTR + 128, &[CHILDREN + 128]);
    img.write(ATTR + 128 + 44, &[1]);
    img.write(CHILDREN + 128, &[label]);
    img.object(label, SYSTEM, [-42, 0, -1, 8]);
    img.write(label, &[class]);
    img.write(label + 44, &[1 << 20]); // LV_OBJ_FLAG_OVERFLOW_VISIBLE
    img.write(label + 52, &[NAME + 32]);
    img.put(NAME + 32, b"outside\0");
    assert!(page.agrees(&img.read()?));

    // An overflow container can still bring a real child into view.
    img.write(label + 8, &[ATTR + 256]);
    img.write(ATTR + 256, &[CHILDREN + 256]);
    img.write(ATTR + 256 + 44, &[1]);
    img.write(CHILDREN + 256, &[label + 256]);
    img.object(label + 256, label, [-3, 2, 10, 8]);
    img.write(label + 256, &[class]);
    img.write(label + 256 + 52, &[NAME + 48]);
    img.put(NAME + 48, b"inside\0");
    let overlay = img.read()?;
    assert_eq!(overlay.nodes.len(), 3);
    assert_eq!(overlay.nodes[1].visible, Some(false));
    assert_eq!(overlay.nodes[2].parent, Some(overlay.nodes[1].id));
    assert_eq!(overlay.nodes[2].text.as_deref(), Some("inside"));
    assert_eq!(overlay.nodes[2].bounds, [0, 2, 10, 8]);
    Ok(())
}

#[test]
fn image_only_overlay_does_not_leak_a_covered_page() -> Result<()> {
    let mut img = Image::new();
    let first = img.read()?;
    let image = CHILD + 256;
    let class = OBJECT + 64;
    img.write(class, &[OBJECT]);
    img.write(class + 20, &[NAME, 0, 0, 112 << 4]);
    img.put(NAME, b"image\0");
    img.write(SYSTEM + 8, &[ATTR + 128]);
    img.write(ATTR + 128, &[CHILDREN + 128]);
    img.write(ATTR + 128 + 44, &[1]);
    img.write(CHILDREN + 128, &[image]);
    img.object(image, SYSTEM, [0, 0, 211, 519]);
    img.write(image, &[class]);
    let overlay = img.read()?;
    assert!(!overlay.agrees(&first));
    assert_eq!(overlay.nodes[1].kind, "image");
    assert_eq!(overlay.nodes[1].visible, None);
    img.object(image, SYSTEM, [0, 0, 15, 15]);
    img.write(image, &[class]);
    // A permanent indicator image must not mask an entire page.
    assert!(first.agrees(&img.read()?));
    Ok(())
}

#[test]
fn widget_tree_keeps_session_order_clipped_bounds_and_unknown_visibility() -> Result<()> {
    let encoded = serde_json::json!({
        "instance":"dev", "session":"970-15", "screen":[192,490],
        "revision":"a".repeat(64), "layer":"active",
        "nodes":[
            {"id":7, "parent":null, "kind":"view", "text":null, "bounds":[0,0,191,489], "visible":true,
              "unclipped_bounds":null,"properties":["scrollable"]},
            {"id":2, "parent":7, "kind":"text", "text":"测试", "bounds":[0,3,7,11], "visible":null,
              "unclipped_bounds":[-1,3,7,11],"properties":["clickable","pressed"]}
        ]
    });
    let mut tree: super::WidgetTree = serde_json::from_value(encoded.clone())?;
    assert_eq!(serde_json::to_value(&tree)?, encoded);
    assert!(tree.retain_at([192, 0]).is_err());
    tree.retain_at([7, 11])?;
    assert_eq!(tree.nodes.len(), 2);
    tree.retain_at([7, 12])?;
    assert_eq!(tree.nodes[0].id, 7);
    assert_eq!(tree.nodes.len(), 1);
    assert_eq!(tree.revision, "a".repeat(64));
    tree.nodes[0].visible = Some(false);
    tree.retain_at([0, 0])?;
    assert!(tree.nodes.is_empty());
    Ok(())
}

#[test]
fn learned_pages_are_bounded_and_contain_no_widget_values() -> Result<()> {
    let map = Map::test_map();
    let img = Image::new();
    let mut page = img.read()?;
    let recent_addr = 0x38000..0x39000;
    page.ranges.push(recent_addr.clone());
    let prev = super::Hint::learned(&map, &page, None);
    page.ranges.pop();
    let plan = super::Hint::learned(&map, &page, Some(prev));
    assert_eq!(plan.current, page.ranges);
    assert!(plan.nearby.contains(&recent_addr));
    assert!(!plan.current.contains(&recent_addr));

    // A larger bank must not turn old addresses into an unbounded cache.
    let mut big = Map::test_map();
    big.psram = RAM..RAM + 2 * 1024 * 1024;
    page.ranges = vec![big.psram.clone()];
    let plan = super::Hint::learned(&big, &page, Some(plan));
    assert!(plan.nearby.is_empty());
    assert_eq!(plan.current, page.ranges);

    let mut ranges = vec![
        0x20000..0x22000,
        0x21000..0x24000,
        0x10000..0x20000,
        0x80000..0x81000,
    ];
    map.coalesce(&mut ranges);
    assert_eq!(ranges, vec![0x10000..0x24000, 0x80000..0x81000]);
    Ok(())
}

#[test]
fn do_not_walk_while_the_active_screen_needs_layout() -> Result<()> {
    let mut img = Image::new();
    // Match the real display ABI. Do not overlap the list of screens.
    img.write(DISPLAY + 128, &[0; 8]);
    img.write(
        DISPLAY + 692,
        &[0x11900, ACTIVE, 0, 0, 0x11300, 0x11500, SYSTEM, 4],
    );
    img.write(0x11900, &[0x11300, ACTIVE, 0x11500, SYSTEM]);
    img.write(DISPLAY + 604, &[1, 1, 16]);
    let first = img.read()?;
    img.write(ACTIVE + 48, &[1 << 18]);
    img.write(CHILD + 4, &[SYSTEM]);
    assert_eq!(
        img.sparse(&first).err().unwrap().to_string(),
        "layout pending"
    );
    img.write(ACTIVE + 48, &[0]);
    let changing = img.sparse(&first).err().unwrap();
    assert_eq!(
        crate::OperationError::classify(&changing).code,
        crate::ErrorCode::WidgetPending
    );
    img.write(CHILD + 4, &[0xffff_fffc]);
    let invalid = img.sparse(&first).err().unwrap();
    assert_eq!(
        crate::OperationError::classify(&invalid).code,
        crate::ErrorCode::DeviceOperationFailed
    );
    assert!(invalid.to_string().contains("父地址无效"));
    img.write(CHILD + 4, &[ACTIVE]);
    assert!(first.agrees(&img.sparse(&first)?));
    // A laid-out, full-screen child can be the app's only control.
    img.object(CHILD, ACTIVE, [0, 0, 211, 519]);
    img.write(CHILD + 44, &[1 << 1]);
    let full = img.sparse(&first)?;
    assert_eq!(full.nodes[1].bounds, full.nodes[0].bounds);
    assert!(
        full.nodes[1]
            .properties
            .contains(&crate::WidgetProperty::Clickable)
    );
    Ok(())
}

#[test]
fn page_change_collects_sibling_addresses_without_hiding_damage() -> Result<()> {
    let mut img = Image::new();
    let mut sample = img.read()?;
    let children = [0x21200, 0x31200, 0x3b400];
    img.write(ATTR + 44, &[children.len() as u32]);
    img.write(CHILDREN, &children);
    for ptr in children {
        img.object(ptr, ACTIVE, [4, 8, 24, 32]);
    }

    // All three siblings moved outside the old observation. One expansion
    // must reach all of them.
    let miss = img
        .sparse(&sample)
        .err()
        .expect("sparse view missed new RAM");
    let pages = miss.downcast_ref::<MissingPages>().unwrap();
    let old = sample.ranges.clone();
    Map::test_map().expand(&mut sample.ranges, pages)?;
    assert!(pages.covered_by(&sample.ranges));
    assert_eq!(img.sparse(&sample)?.nodes.len(), 4);
    // Preserve the reason a sparse observation was incomplete over RPC.
    let pending = miss.context(super::pending("控件树观测范围仍在变化"));
    let wire = crate::OperationError::new(pending, crate::ErrorCode::DeviceOperationFailed);
    assert_eq!(wire.code, crate::ErrorCode::WidgetPending);
    assert!(wire.message.contains("控件已移动到新的内存页"));

    // Structural errors still win over legitimate earlier misses.
    sample.ranges = old;
    img.write(CHILDREN + 8, &[u32::MAX]);
    let invalid = img.sparse(&sample).err().expect("invalid child pointer");
    assert!(!invalid.is::<MissingPages>(), "{invalid:#}");
    Ok(())
}

#[test]
fn missing_display_is_distinct_from_a_transition_or_torn_screen_list() -> Result<()> {
    let mut image = Image::new();
    let layout = board_layout("o66")?;
    let observe = |img: &Image| {
        let snapshot = Snapshot::new(Arc::new(Map::test_map()), vec![(RAM, img.0.clone())]);
        Observation::read(snapshot, layout, None)
    };
    assert!(matches!(observe(&image)?, Observation::Complete(_)));
    image.write(DISPLAY + 136, &[ACTIVE]);
    assert!(observe(&image).is_err());
    image.write(DISPLAY, &[0; 6]);
    assert!(matches!(observe(&image)?, Observation::NoDisplay));
    Ok(())
}

fn board_layout(board: &str) -> anyhow::Result<Layout> {
    let selected = Model::select(board, None)?;
    Ok(Layout::of(
        selected.model.screen,
        selected.firmware.layout.widgets,
    ))
}
