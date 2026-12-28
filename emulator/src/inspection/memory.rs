//! Byte-addressed view of the board RAM and the immutable application flash.
//! All addresses below are *guest physical* addresses from qemu-miwear's
//! hw/arm/best{1503,1600,1700}.c. Never follow an object into MMIO.
use crate::Model;
use anyhow::{Context, Result, ensure};
use memchr::{memchr, memmem};
use std::{cell::RefCell, collections::BTreeSet, fs, ops::Range, path::Path, sync::Arc};

pub(super) type Span = Range<u32>;
// A scatter read can address sub-pages. A 1 KiB unit keeps scattered
// widget heaps and the pages they move to in one monitor request.
const PAGE: u32 = 1024;

/// Valid RAM references beyond a sparse plan. A move can affect dozens
/// of siblings at once. Gather them without admitting invalid addresses,
/// MMIO or transport errors as reasons to widen the plan.
#[derive(Debug)]
pub(super) struct MissingPages(Vec<Span>);

impl std::fmt::Display for MissingPages {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "控件已移动到新的内存页 ({:#x} 等 {} 处)",
            self.0[0].start,
            self.0.len()
        )
    }
}
impl std::error::Error for MissingPages {}

impl MissingPages {
    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub fn covered_by(&self, plan: &[Span]) -> bool {
        self.0.iter().all(|page| {
            let i = plan.partition_point(|r| r.end <= page.start);
            plan.get(i)
                .is_some_and(|r| r.start <= page.start && page.end <= r.end)
        })
    }
}

pub(super) struct Map {
    pub psram: Span,
    pub sram: Span,
    flash: [u32; 2],
    ap: Vec<u8>,
}

impl Map {
    pub fn load(model: &Model, path: &Path) -> Result<Self> {
        if model.is_xring() {
            let (psram, sram) = crate::xring::display_memory(path)?;
            return Ok(Self {
                psram,
                sram,
                flash: [0; 2],
                ap: Vec::new(),
            });
        }
        let (psram, sram_size) = match model.chip {
            "best1600" => (0x3c00_0000..0x3e00_0000, 2 << 20),
            "best1700" => (0x1800_0000..0x1c00_0000, 4 << 20),
            "best1502x" | "best1502p" => (0x3c00_0000..0x3e00_0000, 2 << 20),
            "best1503" => (0x3c00_0000..0x3e00_0000, 0x16_0000),
            chip => anyhow::bail!("未支持的内存布局 {chip}"),
        };
        ensure!(fs::metadata(path)?.len() <= 64 << 20, "AP 映像过大");
        let ap = fs::read(path)?;
        // The AP trailer is a list of key/value lines. Executable and
        // noncached aliases differ even between chips of the same family.
        // BEST1600 S4 pads the last 256 KiB erase block after the
        // metadata. The cacheable alias is the only one listed there.
        let window = if model.chip == "best1600" {
            256 << 10
        } else {
            4096
        };
        let trailer = &ap[ap.len().saturating_sub(window)..];
        let field = |key: &str| -> Result<u32> {
            let pos = memmem::rfind(trailer, key.as_bytes())
                .with_context(|| format!("AP 映像缺少 {}", key.trim()))?
                + key.len();
            let rest = &trailer[pos..];
            let end = rest.iter().take_while(|x| x.is_ascii_hexdigit()).count();
            Ok(u32::from_str_radix(std::str::from_utf8(&rest[..end])?, 16)?)
        };
        let offset = field("\nOTA_CODE_OFFSET=0x")?;
        let base = |key| field(key)?.checked_add(offset).context("AP 地址溢出");
        let cached = base("\nFLASH_BASE=0x")?;
        let uncached = if model.chip == "best1600" {
            ensure!(cached >> 24 == 0x28, "BEST1600 SYS NOR 地址无效");
            cached + 0x0400_0000
        } else {
            base("\nFLASH_NC_BASE=0x")?
        };
        let flash = [cached, uncached];
        let sram = 0x2000_0000..0x2000_0000 + sram_size;
        for start in flash {
            let end = start.checked_add(ap.len() as u32).context("AP 映射溢出")?;
            ensure!(
                start != 0
                    && end < 0x8000_0000
                    && [&sram, &psram]
                        .iter()
                        .all(|r| end <= r.start || start >= r.end),
                "AP 映射无效"
            );
        }
        Ok(Self {
            psram,
            sram,
            flash,
            ap,
        })
    }

    pub fn full(&self) -> Vec<Span> {
        vec![self.psram.clone(), self.sram.clone()]
    }

    fn in_ram(&self, address: u32, end: u32) -> bool {
        [&self.psram, &self.sram]
            .iter()
            .any(|r| address >= r.start && end <= r.end)
    }

    /// Extend the current observation around a newly referenced allocation.
    /// No contents of an earlier acquisition are retained.
    pub fn expand(&self, ranges: &mut Vec<Span>, miss: &MissingPages) -> Result<()> {
        // Reserve the pages themselves before spending the remaining
        // scatter budget on neighbouring allocations. Count each moved
        // region once even if many siblings point into it.
        let mut moved = Vec::with_capacity(miss.0.len());
        for field in &miss.0 {
            ensure!(self.in_ram(field.start, field.end), "新增观测范围不在 RAM");
            moved.push(field.start / PAGE * PAGE..field.end.next_multiple_of(PAGE));
        }
        self.coalesce(&mut moved);
        let required = ranges.iter().chain(&moved).map(Span::len).sum();
        let budget = super::transport::CHUNK.saturating_sub(required);
        let margin = (budget / (2 * moved.len())).min(32 << 10) as u32 / PAGE * PAGE;
        for field in moved {
            let bank = if self.psram.contains(&field.start) {
                &self.psram
            } else {
                &self.sram
            };
            let start = field.start.saturating_sub(margin);
            let end = field.end.saturating_add(margin);
            ranges.push(start.max(bank.start)..end.min(bank.end));
        }
        self.coalesce(ranges);
        Ok(())
    }

    /// Combine addresses only, without spanning distinct banks.
    pub fn coalesce(&self, ranges: &mut Vec<Span>) {
        ranges.sort_unstable_by_key(|r| r.start);
        ranges.dedup_by(|next, prev| {
            if next.start <= prev.end && self.in_ram(prev.start, next.end) {
                prev.end = prev.end.max(next.end);
                true
            } else {
                false
            }
        });
    }

    #[cfg(test)]
    pub fn test_map() -> Self {
        Self {
            psram: 0x10000..0x40000,
            sram: 0x80000..0x81000,
            flash: [0x90000, 0xa0000],
            ap: vec![],
        }
    }
}

/// Ranges are filled afresh on each sample. Only page ranges and the display
/// locator survive an inspection, never RAM, widget nodes, strings or frames.
pub(super) struct Snapshot {
    pub map: Arc<Map>,
    pub blocks: Vec<(u32, Vec<u8>)>,
    // Bounded by the number of pages, even on long lists of spans.
    touched: RefCell<BTreeSet<u32>>,
}

impl Snapshot {
    pub fn new(map: Arc<Map>, blocks: Vec<(u32, Vec<u8>)>) -> Self {
        Self {
            map,
            blocks,
            touched: RefCell::default(),
        }
    }
    pub fn ram(&self, address: u32, count: u32) -> bool {
        address.is_multiple_of(4)
            && address
                .checked_add(count)
                .is_some_and(|e| self.map.in_ram(address, e))
    }

    pub fn bytes(&self, addr: u32, n: usize) -> Result<&[u8]> {
        let end = addr
            .checked_add(u32::try_from(n)?)
            .context("控件地址溢出")?;
        if !self.map.in_ram(addr, end) {
            for base in self.map.flash {
                if let Some(off) = addr.checked_sub(base)
                    && let Some(slice) = self.map.ap.get(off as usize..off as usize + n)
                {
                    return Ok(slice);
                }
            }
            anyhow::bail!("控件字段超出 RAM 和 AP 映射");
        }
        let i = self.blocks.partition_point(|(base, _)| *base <= addr);
        if let Some((base, data)) = i.checked_sub(1).map(|j| &self.blocks[j])
            && let Some(slice) = data.get((addr - base) as usize..(end - base) as usize)
        {
            self.touched
                .borrow_mut()
                .extend(addr / PAGE..end.div_ceil(PAGE));
            return Ok(slice);
        }
        Err(MissingPages(std::iter::once(addr..end).collect()).into())
    }

    pub fn word(&self, addr: u32) -> Result<u32> {
        ensure!(addr.is_multiple_of(4), "控件指针未对齐");
        Ok(u32::from_le_bytes(self.bytes(addr, 4)?.try_into()?))
    }

    pub fn string(&self, addr: u32, limit: usize) -> Result<Option<String>> {
        // Text can be unaligned or span pages. Unknown storage, invalid UTF-8
        // and unterminated strings aren't evidence of any particular text.
        if addr == 0 {
            return Ok(None);
        }
        let mut data = Vec::new();
        while data.len() < limit {
            let Some(p) = addr.checked_add(data.len() as u32) else {
                return Ok(None);
            };
            let n = (limit - data.len()).min((PAGE - p % PAGE) as usize);
            let bytes = match self.bytes(p, n) {
                Ok(b) => b,
                Err(e) if self.map.in_ram(p, p.saturating_add(1)) => return Err(e),
                Err(_) => {
                    let Some(bytes) = self
                        .map
                        .flash
                        .iter()
                        .find_map(|&start| self.map.ap.get(p.checked_sub(start)? as usize..))
                    else {
                        return Ok(None);
                    };
                    &bytes[..n.min(bytes.len())]
                }
            };
            if let Some(i) = memchr(0, bytes) {
                data.extend_from_slice(&bytes[..i]);
                return Ok(String::from_utf8(data).ok());
            }
            if bytes.len() < n {
                return Ok(None);
            }
            data.extend_from_slice(bytes);
        }
        Ok(None)
    }

    pub fn reset_tracking(&self) {
        self.touched.borrow_mut().clear()
    }

    pub fn plan(self) -> Vec<Span> {
        let mut plan: Vec<Span> = Vec::new();
        // Keep the scatter list short by bridging single-page gaps. Do not
        // merge across different banks, even if a future board puts them near.
        for page in self.touched.into_inner() {
            let r = page * PAGE..(page + 1) * PAGE;
            if let Some(prev) = plan.last_mut()
                && r.start <= prev.end + PAGE
                && self.map.in_ram(prev.start, r.end)
            {
                prev.end = r.end;
            } else {
                plan.push(r);
            }
        }
        plan
    }
}
