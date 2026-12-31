//! Read logical NAND bytes without exposing the spare area. Both embedded
//! programs and full ROMFS images use offsets within this logical view.
use super::{PAGE, STRIDE};
use std::io::{Read, Seek, SeekFrom};

pub(crate) struct NandData<R> {
    flash: R,
    pos: u64,
    size: u64,
}

impl<R: Seek> NandData<R> {
    pub(crate) fn size(&self) -> u64 {
        self.size
    }

    pub(crate) fn new(mut flash: R, pages: u32) -> std::io::Result<Self> {
        let available = flash.seek(SeekFrom::End(0))? / STRIDE as u64;
        Ok(Self {
            flash,
            pos: 0,
            size: u64::from(pages).min(available) * PAGE as u64,
        })
    }
}

impl<R> Seek for NandData<R> {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::Current(off) => self.pos.checked_add_signed(off),
            SeekFrom::End(off) => self.size.checked_add_signed(off),
        }
        .ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

impl<R: Read + Seek> Read for NandData<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let page = self.pos / PAGE as u64;
        let column = self.pos % PAGE as u64;
        self.flash
            .seek(SeekFrom::Start(page * STRIDE as u64 + column))?;
        let n = buf.len().min(PAGE - column as usize);
        let n = self.flash.read(&mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn logical_reads_skip_spare_bytes_and_stop_at_the_page_limit() -> std::io::Result<()> {
        let mut physical = vec![0xa5; STRIDE * 3];
        physical[..PAGE].fill(0x12);
        physical[STRIDE..STRIDE + PAGE].fill(0x34);
        let mut data = NandData::new(Cursor::new(physical), 2)?;
        assert_eq!(data.size(), (2 * PAGE) as u64);
        data.seek(SeekFrom::Start((PAGE - 2) as u64))?;
        let mut bytes = [0; 4];
        data.read_exact(&mut bytes)?;
        assert_eq!(bytes, [0x12, 0x12, 0x34, 0x34]);
        assert!(data.seek(SeekFrom::Current(-(PAGE as i64 + 3))).is_err());
        data.seek(SeekFrom::End(-1))?;
        assert_eq!(data.read(&mut bytes)?, 1);
        assert_eq!(bytes[0], 0x34);
        assert_eq!(data.read(&mut bytes)?, 0);
        Ok(())
    }
}
