//! LVGL 8/9 on little-endian ARM32. Layouts correspond to the particular
//! OTA revisions in MODELS. Display addresses are always discovered live.
//! See lv_hal_disp.h (8), lv_display_private.h (9), lv_obj[_private].h.
use super::memory::Snapshot;
use crate::{Model, model::WidgetAbi};
use anyhow::{Context, Result, ensure};
use memchr::memmem;

pub(super) type Rect = [i32; 4];

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub panel: Rect,
    raster: Rect,
    pub old: bool,
    pub names: bool,
    pub attr_count: u32,
    pub object_size: u32,
    pub span_size: u32,
    pub span_entry: u32,
}

impl Layout {
    pub fn of(model: &Model) -> Self {
        let [w, h] = model.screen;
        let panel = [0, 0, i32::from(w) - 1, i32::from(h) - 1];
        let mut raster = panel;
        match model.widgets {
            WidgetAbi::V8 { names, wire_width } => {
                if wire_width {
                    raster[2] = i32::from(w.next_multiple_of(16)) - 1;
                }
                Self {
                    panel,
                    raster,
                    old: true,
                    names,
                    attr_count: 4,
                    object_size: 36,
                    span_size: 64,
                    span_entry: 20,
                }
            }
            WidgetAbi::V9 {
                attr_count,
                span_size,
                span_entry,
            } => Self {
                panel,
                raster,
                old: false,
                names: true,
                attr_count,
                object_size: 52,
                span_size,
                span_entry,
            },
        }
    }

    pub fn bounds(self, mem: &Snapshot, addr: u32) -> Result<Rect> {
        let mut out = [0; 4];
        if self.old {
            for (i, bytes) in mem.bytes(addr + 20, 8)?.chunks_exact(2).enumerate() {
                out[i] = i16::from_le_bytes(bytes.try_into()?).into();
            }
        } else {
            for (i, bytes) in mem.bytes(addr + 28, 16)?.chunks_exact(4).enumerate() {
                out[i] = i32::from_le_bytes(bytes.try_into()?);
            }
        }
        Ok(out)
    }

    pub fn class_size(self, mem: &Snapshot, class: u32) -> Result<u32> {
        let field = if !self.names {
            24
        } else if self.old {
            28
        } else {
            32
        };
        mem.bytes(class, field + 4)?;
        Ok((mem.word(class + field as u32)? >> 4) & 0xffff)
    }

    fn signature(self) -> Vec<u8> {
        let mut sig = Vec::new();
        for extent in &self.raster[2..] {
            if self.old {
                sig.extend_from_slice(&((*extent + 1) as u16).to_le_bytes())
            } else {
                sig.extend_from_slice(&(*extent + 1).to_le_bytes())
            }
        }
        // Default physical resolution (-1, -1) and origin (0, 0).
        let len = sig.len();
        sig.resize(2 * len, 0xff);
        sig.resize(3 * len, 0);
        sig
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Locator {
    pub display: u32,
    array_field: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Layers {
    pub active: u32,
    pub top: u32,
    pub system: u32,
    pub base_class: u32,
}

#[derive(Debug)]
pub(super) struct DisplayChanged;

impl std::fmt::Display for DisplayChanged {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("屏幕尺寸或驱动变化")
    }
}
impl std::error::Error for DisplayChanged {}

impl Locator {
    /// LVGL 9 ARM32 with LV_INV_BUF_SIZE=32. Only use these offsets on
    /// the matching screen-array layout and sync-area list stride. Pending
    /// invalidations alone are normal for clocks and background animations.
    pub fn laying_out(self, mem: &Snapshot, layout: Layout, layers: &Layers) -> Result<bool> {
        const INV_COUNT: u32 = 60 + 32 * (16 + 1);
        const LAYOUT_INV: u32 = (1 << 16) | (1 << 18);
        if layout.old
            || self.array_field != self.display + 692
            || mem.word(self.display + INV_COUNT + 8)? != 16
            || !(1..=32).contains(&mem.word(self.display + INV_COUNT)?)
        {
            return Ok(false);
        }
        for root in [layers.active, layers.top, layers.system] {
            if mem.word(root + 48)? & LAYOUT_INV != 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Distinguish the real panel from draw buffers, off-screen displays,
    /// suspended screens and partial copies. Never select by widget count.
    pub fn find(mem: &Snapshot, layout: Layout) -> Result<Option<Self>> {
        let signature = layout.signature();
        let mut found = None;
        let mut trials = 0;
        let mut consider = |candidate: Self| -> Result<()> {
            trials += 1;
            ensure!(trials <= 8192, "屏幕候选过多，无法确认活动显示器");
            if candidate.check(mem, layout).is_ok() {
                ensure!(found.is_none(), "多个显示器同时匹配，无法确认当前页");
                found = Some(candidate);
            }
            Ok(())
        };
        let (base, ram) = mem
            .blocks
            .iter()
            .find(|(b, _)| *b == mem.map.psram.start)
            .context("缺少显示器内存")?;
        let mut drivers = 0;
        for i in memmem::find_iter(ram, &signature).filter(|i| i.is_multiple_of(4)) {
            drivers += 1;
            let addr = base + i as u32;
            if layout.old {
                // In v8 it is the *driver*, not lv_disp_t, that owns the size.
                ensure!(drivers <= 16, "显示驱动候选过多");
                for j in memmem::find_iter(ram, &addr.to_le_bytes()).filter(|j| j.is_multiple_of(4))
                {
                    let display = base + j as u32;
                    consider(Self {
                        display,
                        array_field: display + 12,
                    })?;
                }
            } else {
                // Driver callbacks, draw buffers and invalidation arrays vary.
                // Look for the screens array within the display header.
                for delta in (24..2048).step_by(4) {
                    let field = addr + delta;
                    if mem.word(field + 28).is_ok_and(|n| (4..=256).contains(&n)) {
                        consider(Self {
                            display: addr,
                            array_field: field,
                        })?;
                    }
                }
            }
        }
        // Only a complete absence of the driver signature proves that the
        // current frame predates LVGL. A torn array or an ambiguous match
        // is an error and must not prevent inspection of an idle display.
        ensure!(
            drivers == 0 || found.is_some(),
            "未找到唯一活动屏幕，可能仍在启动、切页或固件布局不匹配"
        );
        Ok(found)
    }

    pub fn check(self, mem: &Snapshot, layout: Layout) -> Result<Layers> {
        let sig = layout.signature();
        let owner = if layout.old {
            mem.word(self.display)?
        } else {
            self.display
        };
        ensure!(
            mem.ram(owner, sig.len() as u32) && mem.bytes(owner, sig.len())? == sig,
            DisplayChanged
        );
        let field = self.array_field;
        let last = if layout.old { 20 } else { 24 };
        let count = mem.word(field + last + 4)?;
        let screens = mem.word(field)?;
        ensure!(
            (3..=256).contains(&count) && mem.ram(screens, count * 4),
            "屏幕列表无效"
        );
        let active = mem.word(field + 4)?;
        ensure!(
            mem.word(field + 8)? == 0 && mem.word(field + 12)? == 0,
            "屏幕切换中"
        );
        let top = mem.word(field + last - 4)?;
        let system = mem.word(field + last)?;
        let mut layers = vec![active, top, system];
        if !layout.old {
            layers.push(mem.word(field + 16)?);
        }
        let mut roots = Vec::with_capacity(count as usize);
        for i in 0..count {
            let p = mem.word(screens + i * 4)?;
            ensure!(
                mem.ram(p, layout.object_size) && mem.word(p + 4)? == 0,
                "屏幕根节点无效"
            );
            roots.push(p);
        }
        roots.sort_unstable();
        ensure!(roots.windows(2).all(|a| a[0] != a[1]), "屏幕根节点重复");
        let base_class = mem.word(active)?;
        ensure!(
            mem.word(base_class)? == 0 && layout.class_size(mem, base_class)? == layout.object_size,
            "屏幕基类不匹配"
        );
        for (i, &root) in layers.iter().enumerate() {
            ensure!(
                !layers[..i].contains(&root)
                    && roots.contains(&root)
                    && mem.word(root)? == base_class
                    && layout.bounds(mem, root)? == layout.raster,
                "图层与当前屏幕不匹配"
            );
        }
        Ok(Layers {
            active,
            top,
            system,
            base_class,
        })
    }
}
