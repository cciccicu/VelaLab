//! File descriptors never escape a request. All files go through the
//! running firmware's VFS, including the live reports under procfs.
use crate::{Packet, abi::Imports, wire::*};
use core::ffi::CStr;

type Result<T> = core::result::Result<T, i32>;
const DIRECTORY: u32 = 0x4000;
const REGULAR: u32 = 0x8000;
const RDONLY: i32 = 1;
const WRONLY: i32 = 2;
const CREAT: i32 = 4;
const EXCL: i32 = 8;
const APPEND: i32 = 16;
const SYNC: i32 = 128;
const NOFOLLOW: i32 = 4096;

// The 64-bit st_size is followed by three 16-byte timespecs.
// The fields preceding st_size depend on the NuttX build.
#[repr(C)]
struct Scratch {
    stat: [u64; 20],
    paths: [u8; 512],
}

fn path(s: &[u8], change: bool) -> Result<&[u8]> {
    let name = s.strip_suffix(&[0]).ok_or(22)?;
    if name.len() > 255 {
        return Err(36);
    }
    let rest = name.strip_prefix(b"/").ok_or(22)?;
    if !rest.is_empty()
        && rest
            .split(|b| *b == b'/')
            .any(|s| matches!(s, b"" | b"." | b".."))
    {
        return Err(22);
    }
    if change
        && (rest.is_empty() || matches!(rest.split(|b| *b == b'/').next(), Some(b"dev" | b"proc")))
    {
        return Err(13);
    }
    Ok(s)
}

impl Imports {
    pub(super) fn error(&self) -> i32 {
        let errno = unsafe { *(self.errno)() };
        if errno > 0 { errno } else { 5 }
    }

    pub(super) fn check(&self, rc: i32) -> Result<usize> {
        if rc < 0 {
            Err(self.error())
        } else {
            Ok(rc as usize)
        }
    }

    fn mode(&self, path: &[u8], buf: &mut [u64]) -> Result<u32> {
        buf.fill(0);
        self.check(unsafe { (self.stat)(path.as_ptr(), buf.as_mut_ptr()) })?;
        Ok(buf[1] as u32)
    }

    fn list(&self, path: &[u8], skip: &mut u32, output: &mut [u8]) -> Result<usize> {
        let dir = unsafe { (self.opendir)(path.as_ptr()) };
        if dir.is_null() {
            return Err(self.error());
        }
        let result = self.entries(dir, skip, output);
        let closed = self.check(unsafe { (self.closedir)(dir) });
        result.and_then(|n| closed.map(|_| n))
    }

    fn entries(&self, dir: *mut u8, skip: &mut u32, output: &mut [u8]) -> Result<usize> {
        let mut used = 0;
        loop {
            let errno = unsafe { (self.errno)() };
            unsafe { *errno = 0 };
            let entry = unsafe { (self.readdir)(dir) };
            if entry.is_null() {
                return match unsafe { *errno } {
                    0 => Ok(used),
                    e => Err(e),
                };
            }
            // NuttX dirent starts with d_type followed by a NUL-terminated name.
            let name = unsafe { CStr::from_ptr(entry.add(1).cast()) }.to_bytes_with_nul();
            if matches!(name, b".\0" | b"..\0") {
                continue;
            }
            if *skip != 0 {
                *skip -= 1;
                continue;
            }
            if name.len() > 256 {
                return Err(36);
            }
            let end = used + 1 + name.len();
            if end > output.len() {
                *skip = 1;
                return Ok(used);
            }
            output[used] = unsafe { *entry };
            output[used + 1..end].copy_from_slice(name);
            used = end;
        }
    }

    fn file(
        &self,
        path: &[u8],
        flags: i32,
        action: impl FnOnce(i32) -> Result<usize>,
    ) -> Result<usize> {
        let fd = self.check(unsafe { (self.open)(path.as_ptr(), flags | NOFOLLOW, 0o644) })? as i32;
        let result = action(fd);
        let closed = self.check(unsafe { (self.close)(fd) });
        let result = result.and_then(|n| closed.map(|_| n));
        // Only this exclusive open proves ownership if the first write
        // fails. The host cannot distinguish it from a failed open.
        if flags & EXCL != 0 && result.is_err() {
            unsafe { (self.unlink)(path.as_ptr()) };
        }
        result
    }

    fn read_at(&self, path: &[u8], offset: u32, output: &mut [u8]) -> Result<usize> {
        self.file(path, RDONLY, |fd| {
            if offset > 0 && unsafe { (self.lseek)(fd, offset.into(), 0) } != i64::from(offset) {
                return Err(self.error());
            }
            self.check(unsafe { (self.read)(fd, output.as_mut_ptr(), output.len()) })
        })
    }

    // Read a small group of live reports in one scheduling slice. Keep
    // per-file errno, including a PID disappearing between two reports.
    fn reports(&self, input: &[u8], out: &mut [u8]) -> Result<usize> {
        let mut pos = 0;
        for item in input.split_inclusive(|b| *b == 0) {
            let p = path(item, false)?;
            if !p.starts_with(b"/proc/") {
                return Err(13);
            }
            let data = out.get_mut(pos + 4..).ok_or(27)?;
            let result = match self.read_at(p, 0, data) {
                Ok(n) if n < data.len() => n as i32,
                Ok(_) => return Err(27),
                Err(e) => -e,
            };
            out[pos..pos + 4].copy_from_slice(&result.to_le_bytes());
            pos += 4 + result.max(0) as usize;
        }
        Ok(pos)
    }

    fn write_at(&self, path: &[u8], offset: &mut u32, input: &[u8]) -> Result<usize> {
        let flags = WRONLY | SYNC | if *offset == 0 { CREAT | EXCL } else { APPEND };
        self.file(path, flags, |fd| {
            if *offset != 0 && unsafe { (self.lseek)(fd, 0, 2) } != i64::from(*offset) {
                return Err(5);
            }
            let mut rest = input;
            while !rest.is_empty() {
                let n = self.check(unsafe { (self.write)(fd, rest.as_ptr(), rest.len()) })?;
                if n == 0 {
                    return Err(5);
                }
                rest = &rest[n..];
            }
            *offset = offset.checked_add(input.len() as u32).ok_or(27)?;
            Ok(0)
        })
    }
}

pub(super) fn handle(firmware: &crate::Firmware, packet: &mut Packet) -> Result<usize> {
    let fw = &firmware.imports;
    let op = Op::decode(packet.op)?;
    let n = packet.len as usize - HEADER;
    let change = matches!(op, Op::Mkdir | Op::Rename | Op::Write | Op::Remove);
    // Private to this task, outside both the NuttX heap and the frame buffer.
    let w = unsafe { &mut *(crate::ram(0x5000) as *mut Scratch) };
    let copied = n.min(w.paths.len());
    w.paths[..copied].copy_from_slice(&packet.data[..copied]);
    let input = &w.paths[..copied];
    if op == Op::Reports {
        if copied != n || n == 0 {
            return Err(22);
        }
        return fw.reports(input, &mut packet.data);
    }
    let split = input.iter().position(|b| *b == 0).ok_or(22)? + 1;
    let p = path(&input[..split], change)?;
    match op {
        Op::Storage => {
            // One mount only. Reading procfs/fs/blocks can block on
            // unrelated devices absent from the virtual board.
            w.stat.fill(0);
            fw.check(unsafe { (fw.statfs)(p.as_ptr(), w.stat.as_mut_ptr()) })?;
            for (slot, value) in packet.data.chunks_exact_mut(8).zip(&w.stat[..5]) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
            Ok(40)
        }
        Op::Stat => {
            let size = (firmware.stat_size / 8) as usize;
            let flags = fw.mode(p, &mut w.stat)?;
            packet.data[..4].copy_from_slice(&flags.to_le_bytes());
            packet.data[4..12].copy_from_slice(&w.stat[size].to_le_bytes());
            packet.data[12..20].copy_from_slice(&w.stat[size + 3].to_le_bytes());
            Ok(20)
        }
        Op::Mkdir => fw.check(unsafe { (fw.mkdir)(p.as_ptr(), 0o755) }),
        Op::Rename => {
            let dest = path(&input[split..], true)?;
            if n != copied || dest[..dest.len() - 1].contains(&0) {
                return Err(22);
            }
            match fw.mode(dest, &mut w.stat) {
                Ok(_) if packet.arg == 0 => return Err(17),
                Ok(mode) if mode & 0xf000 != REGULAR => return Err(21),
                Err(2) | Ok(_) => (),
                Err(e) => return Err(e),
            }
            fw.check(unsafe { (fw.rename)(p.as_ptr(), dest.as_ptr()) })
        }
        Op::Remove => match fw.mode(p, &mut w.stat)? & 0xf000 {
            DIRECTORY => fw.check(unsafe { (fw.rmdir)(p.as_ptr()) }),
            REGULAR => fw.check(unsafe { (fw.unlink)(p.as_ptr()) }),
            _ => Err(13),
        },
        Op::List => fw.list(p, &mut packet.arg, &mut packet.data),
        Op::Read => match fw.mode(p, &mut w.stat)? & 0xf000 {
            REGULAR => fw.read_at(p, packet.arg, &mut packet.data),
            DIRECTORY => Err(21),
            _ => Err(13),
        },
        Op::Write => {
            if packet.arg != 0 && fw.mode(p, &mut w.stat)? & 0xf000 != REGULAR {
                return Err(13);
            }
            fw.write_at(p, &mut packet.arg, &packet.data[split..n])
        }
        _ => Err(38),
    }
}
