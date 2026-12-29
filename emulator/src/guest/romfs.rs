//! Prepare the read-only NuttX init volume offline. ROMFS offsets include
//! the type in their low bits. File checksums cover the header and name,
//! while the volume checksum covers its first 512 bytes.
use anyhow::{Context, Result, ensure};

fn word(b: &[u8], p: usize) -> usize {
    u32::from_be_bytes(b[p..p + 4].try_into().unwrap()) as usize
}

fn put(b: &mut [u8], p: usize, value: usize) {
    b[p..p + 4].copy_from_slice(&(value as u32).to_be_bytes());
}

fn sum(b: &[u8]) -> u32 {
    b.chunks_exact(4)
        .map(|v| u32::from_be_bytes(v.try_into().unwrap()))
        .fold(0, u32::wrapping_add)
}

fn checksum(b: &mut [u8]) {
    put(b, 12, 0);
    put(b, 12, sum(b).wrapping_neg() as usize);
}

fn name(volume: &[u8], entry: usize) -> Result<&[u8]> {
    let s = volume.get(entry + 16..).context("ROMFS 目录越界")?;
    Ok(&s[..memchr::memchr(0, s).context("ROMFS 名称无终止符")?])
}

fn child(volume: &[u8], parent: usize, key: &[u8]) -> Result<usize> {
    let mut p = word(volume, parent + 4);
    while p != 0 {
        if name(volume, p)? == key {
            return Ok(p);
        }
        let next = word(volume, p) & !15;
        ensure!(next == 0 || next > p, "ROMFS 目录顺序异常");
        p = next;
    }
    anyhow::bail!("启动卷缺少 {}", String::from_utf8_lossy(key))
}

/// The caller has already checked the complete AP digest. Only consume
/// zero padding within the existing sector allocation. Never grow the AP.
pub(super) fn extended(ap: &[u8], rom: u32) -> Result<(usize, Vec<u8>)> {
    let at = memchr::memmem::find_iter(ap, b"-rom1fs-")
        .find(|&at| matches!(name(ap, at), Ok(b"NSHInitVol" | b"etc")))
        .context("固件没有 NuttX 启动卷")?;
    let len = word(ap, at + 8);
    let volume = ap
        .get(at..at + len.next_multiple_of(512))
        .context("ROMFS 越界")?;
    ensure!(len >= 64 && sum(&volume[..512]) == 0, "ROMFS 校验失败");
    let root = 32;
    let init = child(volume, root, b"init.d")?;
    let rc = child(volume, init, b"rcS")?;
    ensure!(
        word(volume, init) & 7 == 1 && word(volume, rc) & 7 == 2,
        "rcS 类型错误"
    );
    let size = word(volume, rc + 8);
    let data = rc + 32;
    let script = volume.get(data..data + size).context("rcS 越界")?;
    ensure!(script.ends_with(b"\n"), "rcS 缺少换行");
    // The common, non-fatal part of rcS precedes the product daemons.
    // The tail may already have exited, or remain inside an if block.
    let mut lines = script.split_inclusive(|&c| c == b'\n');
    let first = lines.next().context("rcS 为空")?;
    let prefix = if first.starts_with(b"echo ") {
        first.len()
    } else {
        0
    };
    let init = b"set +e\n";
    ensure!(
        script[prefix..].starts_with(init),
        "rcS 缺少已验证的启动位置"
    );
    let before = &script[..prefix + init.len()];
    let end = (data + size).next_multiple_of(16);
    let command = format!("exec 0x{:08x}\n", rom | 1);
    let start = command.as_bytes();
    let growth = (size + start.len()).next_multiple_of(16) - size.next_multiple_of(16);
    ensure!(
        end <= len
            && len + growth <= volume.len()
            && volume[len..len + growth].iter().all(|&x| x == 0),
        "ROMFS 没有可用填充空间"
    );
    let mut out = volume.to_vec();
    out.copy_within(end..len, end + growth);
    let pos = data + before.len();
    out[pos..pos + start.len()].copy_from_slice(start);
    out[pos + start.len()..data + size + start.len()].copy_from_slice(&script[before.len()..]);
    out[data + size + start.len()..end + growth].fill(0);
    let relocate = |p| if p >= end { p + growth } else { p };
    let mut p = root;
    while p < len {
        let header = 16 + (name(volume, p)?.len() + 1).next_multiple_of(16);
        let next = word(volume, p);
        let q = relocate(p);
        ensure!(p + header <= len, "ROMFS 头部越界");
        put(&mut out, q, relocate(next));
        if next & 7 <= 1 {
            // directory or hard link
            put(&mut out, q + 4, relocate(word(volume, p + 4)));
        }
        if p == rc {
            put(&mut out, q + 8, size + start.len());
        }
        checksum(&mut out[q..q + header]);
        p += header + word(volume, p + 8).next_multiple_of(16);
    }
    ensure!(p == len, "ROMFS 文件边界异常");
    put(&mut out, 8, len + growth);
    checksum(&mut out[..512]);
    Ok((at, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sector(script: &[u8]) -> Vec<u8> {
        let mut b = vec![0; 1024];
        b[..8].copy_from_slice(b"-rom1fs-");
        b[16..19].copy_from_slice(b"etc");
        let tail = (128 + script.len()).next_multiple_of(16);
        for (pos, key, link, spec) in [
            (32, ".", 65, 32),
            (64, "init.d", 1, 96),
            (96, "rcS", tail | 2, 0),
            (tail, "other", 0, tail),
        ] {
            put(&mut b, pos, link);
            put(&mut b, pos + 4, spec);
            b[pos + 16..pos + 16 + key.len()].copy_from_slice(key.as_bytes());
        }
        put(&mut b, 104, script.len());
        b[128..128 + script.len()].copy_from_slice(script);
        put(&mut b, 8, tail + 32);
        checksum(&mut b[..512]);
        b[512..].fill(0x5a);
        b
    }

    #[test]
    fn launches_before_daemons_and_relinks_later_headers() -> Result<()> {
        for (prefix, end) in [
            ("set +e\n", "miwear &\n"),
            ("echo init\nset +e\n", "if [ -d /data ]; then\nexit\nfi\n"),
            ("set +e\n", "set -e\nmiwear &\nexit\n"),
        ] {
            let input = sector(format!("{prefix}{end}").as_bytes());
            let (p, out) = extended(&input, 0x0a000000)?;
            assert_eq!((p, out.len(), sum(&out)), (0, 512, 0));
            let script = &out[128..128 + word(&out, 104)];
            assert_eq!(
                script,
                [prefix.as_bytes(), b"exec 0x0a000001\n", end.as_bytes()].concat()
            );
            let other = child(&out, 64, b"other")?;
            assert_eq!(other, word(&out, other + 4));
            assert_eq!(sum(&out[other..other + 32]), 0);
        }
        Ok(())
    }

    #[test]
    fn rejects_bad_checksum_and_growth_outside_sector() {
        let mut b = sector(b"set +e\n");
        b[50] ^= 1;
        assert!(extended(&b, 0x0a000000).is_err());
        assert!(extended(&sector(b"set -e\nexit\n"), 0x0a000000).is_err());
        let mut full = [b'\n'; 352];
        full[..7].copy_from_slice(b"set +e\n");
        assert!(extended(&sector(&full), 0x0a000000).is_err());
    }
}
