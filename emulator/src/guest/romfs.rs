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

fn find(
    volume: &[u8],
    parent: usize,
    accept: impl Fn(usize, &[u8]) -> bool,
) -> Result<Option<usize>> {
    let mut p = word(volume, parent + 4);
    while p != 0 {
        if accept(p, name(volume, p)?) {
            return Ok(Some(p));
        }
        let next = word(volume, p) & !15;
        ensure!(next == 0 || next > p, "ROMFS 目录顺序异常");
        p = next;
    }
    Ok(None)
}

fn child(volume: &[u8], parent: usize, key: &[u8]) -> Result<usize> {
    find(volume, parent, |_, entry| entry == key)?
        .with_context(|| format!("启动卷缺少 {}", String::from_utf8_lossy(key)))
}

/// Programs may refer directly to property files in XIP flash. Keep the
/// entire area outside init.d at its original address. Move only the
/// directory's self link into spare space after the last record. This
/// yields exactly one 32-byte slot, regardless of the order of entries.
fn grow_directory(
    volume: &[u8],
    dir: usize,
    rc: usize,
    prefix: usize,
    command: &[u8],
) -> Result<Vec<u8>> {
    let len = word(volume, 8);
    let new_len = len + 32;
    let grow = new_len <= volume.len() && volume[len..new_len].iter().all(|&b| b == 0);
    ensure!(
        new_len > volume.len() || grow,
        "启动卷缺少保留文件地址所需的填充"
    );
    let mut p = word(volume, dir + 4);
    let mut out = volume.to_vec();
    let mut dest = p;
    let mut dot = None;
    let mut last = None;
    // Only the flat, contiguous init directory from the verified image
    // is editable. No subdirectories, external links or variable headers.
    while p != 0 {
        ensure!(p >= dir + 32 && p + 32 <= len, "init.d 目录越界");
        let flags = word(volume, p);
        let next = flags & !15;
        let size = word(volume, p + 8);
        let end = p + 32 + size.next_multiple_of(16);
        ensure!(
            end <= len && (next == 0 || next == end),
            "init.d 条目不连续"
        );
        let key = name(volume, p)?;
        ensure!(key.len() < 16, "init.d 文件头超出预期");
        if key == b"." {
            ensure!(
                dot.is_none() && flags & 7 == 0 && size == 0 && word(volume, p + 4) == dir,
                "init.d 自链接错误"
            );
            dot = Some(p);
        } else {
            ensure!(
                flags & 7 == 2
                    || key == b".." && flags & 7 == 0 && size == 0 && word(volume, p + 4) == 32,
                "init.d 类型错误"
            );
            let width = end - p + if p == rc { 32 } else { 0 };
            ensure!(dest + width <= new_len, "init.d 扩展越界");
            if p == rc {
                let inserted = b"# VelaLab Tools\n";
                ensure!(inserted.len() + command.len() == 32, "启动行长度错误");
                let mut dst = &mut out[dest..dest + width];
                use std::io::Write;
                dst.write_all(&volume[p..p + 32 + prefix])?;
                dst.write_all(inserted)?;
                dst.write_all(command)?;
                dst.write_all(&volume[p + 32 + prefix..end])?;
                put(&mut out, dest + 8, size + 32);
            } else {
                out[dest..dest + width].copy_from_slice(&volume[p..end]);
            }
            put(&mut out, dest, (dest + width) | (flags & 15));
            checksum(&mut out[dest..dest + 32]);
            last = Some(dest);
            dest += width;
        }
        if next == 0 {
            ensure!(dest == end, "init.d 大小错误");
        }
        p = next;
    }
    let dot = dot.context("init.d 缺少自链接")?;
    let last = last.context("init.d 为空")?;
    let flags = word(&out, last) & 15;
    if grow {
        put(&mut out, last, len | flags);
        checksum(&mut out[last..last + 32]);
        out[len..new_len].copy_from_slice(&volume[dot..dot + 32]);
        put(&mut out, len, 0);
        checksum(&mut out[len..new_len]);
        put(&mut out, 8, new_len);
    } else {
        put(&mut out, last, flags);
        checksum(&mut out[last..last + 32]);
    }
    checksum(&mut out[..512]);
    Ok(out)
}

/// The caller has already checked the complete AP digest. Only consume
/// zero padding within the existing sector allocation. Never grow the AP.
pub(super) fn extended(ap: &[u8], rom: u32) -> Result<(usize, Vec<u8>)> {
    prepare(ap, rom, true)
}

/// A writable NOR may already contain a packed volume with relocated
/// properties. Accept only an exact reconstruction from the verified AP.
pub(super) fn update(image: &mut [u8], ap: &[u8], rom: u32, enable: bool) -> Result<bool> {
    let (at, volume) = extended(ap, rom)?;
    let original = &ap[at..at + volume.len()];
    let init = image
        .get_mut(at..at + volume.len())
        .context("实例启动卷越界")?;
    ensure!(
        init == original || init == volume || init == prepare(ap, rom, false)?.1,
        "实例启动卷已被修改，保留原状"
    );
    let wanted = if enable { &volume[..] } else { original };
    if init == wanted {
        return Ok(false);
    }
    init.copy_from_slice(wanted);
    Ok(true)
}

fn init_volume(ap: &[u8]) -> Result<(usize, &[u8])> {
    let at = memchr::memmem::find_iter(ap, b"-rom1fs-")
        .find(|&at| matches!(name(ap, at), Ok(b"NSHInitVol" | b"etc")))
        .context("固件没有 NuttX 启动卷")?;
    let len = word(ap, at + 8);
    let volume = ap
        .get(at..at + len.next_multiple_of(512))
        .context("ROMFS 越界")?;
    ensure!(len >= 64 && sum(&volume[..512]) == 0, "ROMFS 校验失败");
    Ok((at, volume))
}

/// Read a regular file from the original init volume root. Names include
/// their trailing zero in the 16-byte alignment. Never read sector padding.
fn root_file<'a>(volume: &'a [u8], key: &[u8]) -> Result<Option<&'a [u8]>> {
    let volume = volume.get(..word(volume, 8)).context("启动卷长度越界")?;
    let Some(entry) = find(volume, 32, |_, name| name == key)? else {
        return Ok(None);
    };
    ensure!(word(volume, entry) & 7 == 2, "启动卷文件类型错误");
    let data = entry + 16 + (key.len() + 1).next_multiple_of(16);
    let bytes = volume
        .get(data..data + word(volume, entry + 8))
        .context("启动卷文件越界")?;
    Ok(Some(bytes))
}

#[cfg(test)]
pub(super) fn product_table(ap: &[u8]) -> Result<Option<&[u8]>> {
    let (_, volume) = init_volume(ap)?;
    root_file(volume, b"miwear_product.json")
}

/// Ignore unrelated AP strings, commented lines, empty values and other
/// files. A release without this key keeps its original setup sequence.
pub(super) fn declares_property(ap: &[u8], key: &std::ffi::CStr) -> Result<bool> {
    let (_, volume) = init_volume(ap)?;
    for file in [b"build.prop" as &[u8], b"build_gl.prop"] {
        let Some(text) = root_file(volume, file)? else {
            continue;
        };
        if text.split(|&b| b == b'\n').any(|line| {
            line.strip_prefix(key.to_bytes())
                .and_then(|s| s.strip_prefix(b"="))
                .is_some_and(|value| !value.trim_ascii().is_empty())
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn prepare(ap: &[u8], rom: u32, preserve_properties: bool) -> Result<(usize, Vec<u8>)> {
    let (at, volume) = init_volume(ap)?;
    let len = word(volume, 8);
    let root = 32;
    let dir = child(volume, root, b"init.d")?;
    let rc = child(volume, dir, b"rcS")?;
    ensure!(
        word(volume, dir) & 7 == 1 && word(volume, rc) & 7 == 2,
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
    if preserve_properties
        && find(volume, root, |p, key| p > rc && key.ends_with(b".prop"))?.is_some()
    {
        return Ok((at, grow_directory(volume, dir, rc, before.len(), start)?));
    }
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
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn sector(script: &[u8]) -> Vec<u8> {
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

    fn with_properties(property: &[u8], dot_first: bool) -> Vec<u8> {
        let mut b = sector(b"set +e\n");
        b[96..512].fill(0);
        let (dot, rc, parent) = if dot_first {
            (96, 128, 176)
        } else {
            (176, 96, 144)
        };
        for (pos, key, link, spec) in [
            (64, b"init.d" as &[u8], 208 | 1, 96),
            (rc, b"rcS", parent | 2, 0),
            (parent, b"..", if dot_first { 0 } else { dot }, 32),
            (dot, b".", if dot_first { rc } else { 0 }, 64),
            (208, property, 2, 0),
        ] {
            put(&mut b, pos, link);
            put(&mut b, pos + 4, spec);
            b[pos + 16..pos + 16 + key.len()].copy_from_slice(key);
        }
        put(&mut b, rc + 8, 7);
        b[rc + 32..rc + 39].copy_from_slice(b"set +e\n");
        put(&mut b, 216, 6);
        b[240..246].copy_from_slice(b"stock\n");
        put(&mut b, 8, 256);
        checksum(&mut b[..512]);
        b
    }

    #[test]
    fn long_root_name_and_data_end_must_fit_the_volume() -> Result<()> {
        let mut b = sector(b"set +e\n");
        let entry = 64;
        let key = b"miwear_product.json";
        b[entry..].fill(0);
        put(&mut b, entry, 2);
        put(&mut b, entry + 8, 2);
        b[entry + 16..entry + 16 + key.len()].copy_from_slice(key);
        b[entry + 48..entry + 50].copy_from_slice(b"{}");
        put(&mut b, 8, entry + 50);
        assert_eq!(root_file(&b, key)?, Some(b"{}" as &[u8]));
        assert!(root_file(&b, b"miwear_product")?.is_none());
        put(&mut b, 8, entry + 49);
        assert!(root_file(&b, key).is_err());
        put(&mut b, 8, entry + 50);
        put(&mut b, entry, 3);
        assert!(root_file(&b, key).is_err());
        Ok(())
    }

    #[test]
    fn property_probe_requires_a_declared_value_in_the_boot_volume() -> Result<()> {
        for file in [b"build.prop" as &[u8], b"build_gl.prop", b"other.prop"] {
            for (line, active) in [
                (&b"ro.type=watch\r\n"[..], true),
                (b"ro.type= \r\n", false),
                (b"ro.type2=watch\n", false),
                (b"#ro.type=watch\n", false),
            ] {
                let mut b = with_properties(file, true);
                put(&mut b, 216, line.len());
                b[240..240 + line.len()].copy_from_slice(line);
                checksum(&mut b[..512]);
                b.extend_from_slice(b"ro.type=elsewhere\n");
                assert_eq!(
                    declares_property(&b, c"ro.type")?,
                    active && file != b"other.prop"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn preserves_xip_properties_and_directory_links_in_both_orders() -> Result<()> {
        for first in [true, false] {
            for key in [b"build.prop" as &[u8], b"build_gl.prop"] {
                let b = with_properties(key, first);
                let (_, out) = extended(&b, 0x0a000000)?;
                assert_eq!(child(&out, 32, key)?, 208);
                assert_eq!(&out[208..256], &b[208..256]);
                assert_eq!(word(&out, 8), 288);
                assert_eq!(sum(&out), 0);
                let rc = child(&out, 64, b"rcS")?;
                let script = &out[rc + 32..rc + 32 + word(&out, rc + 8)];
                assert_eq!(script, b"set +e\n# VelaLab Tools\nexec 0x0a000001\n");
                let dot = child(&out, 64, b".")?;
                let parent = child(&out, 64, b"..")?;
                assert_eq!(
                    (dot, word(&out, dot + 4), word(&out, parent + 4)),
                    (256, 64, 32)
                );
                for p in [rc, dot, parent] {
                    assert_eq!(sum(&out[p..p + 32]), 0);
                }
            }
        }
        Ok(())
    }

    fn exact_sector_volume() -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[..8].copy_from_slice(b"-rom1fs-");
        b[16..19].copy_from_slice(b"etc");
        for (pos, key, next, spec, size) in [
            (32, b"." as &[u8], 64, 32, 0),
            (64, b"..", 96, 32, 0),
            (96, b"init.d", 512, 128, 0),
            (128, b"rcS", 176, 0, 7),
            (176, b"..", 208, 32, 0),
            (208, b".", 240, 96, 0),
            (240, b"rc.sysinit", 0, 0, 7),
            (512, b"build.prop", 0, 0, 480),
        ] {
            let flags = match key {
                b"init.d" => 9,
                b"." if pos == 32 => 9,
                b"." | b".." => 0,
                _ => 2,
            };
            put(&mut b, pos, next | flags);
            put(&mut b, pos + 4, spec);
            put(&mut b, pos + 8, size);
            b[pos + 16..pos + 16 + key.len()].copy_from_slice(key);
        }
        b[160..167].copy_from_slice(b"set +e\n");
        b[272..279].copy_from_slice(b"set +e\n");
        b[544..558].copy_from_slice(b"ro.type=watch\n");
        put(&mut b, 8, 1024);
        for (pos, width) in [(32, 32), (64, 32), (96, 32), (128, 32), (176, 32), (208, 32), (240, 32), (512, 32)] {
            checksum(&mut b[pos..pos + width]);
        }
        checksum(&mut b[..512]);
        b
    }

    #[test]
    fn exact_sector_volume_keeps_property_addresses_without_self_link() -> Result<()> {
        let b = exact_sector_volume();
        let (_, out) = extended(&b, 0x0a000000)?;
        assert_eq!(out.len(), b.len());
        assert_eq!(word(&out, 8), 1024);
        assert_eq!(child(&out, 32, b"build.prop")?, 512);
        assert_eq!(&out[512..], &b[512..]);
        assert_eq!(sum(&out[..512]), 0);
        let rc = child(&out, 96, b"rcS")?;
        assert_eq!(rc, 128);
        let script = &out[rc + 32..rc + 32 + word(&out, rc + 8)];
        assert_eq!(script, b"set +e\n# VelaLab Tools\nexec 0x0a000001\n");
        let parent = child(&out, 96, b"..")?;
        assert_eq!(parent, 208);
        assert_eq!(word(&out, parent + 4), 32);
        assert!(find(&out, 96, |_, key| key == b".")?.is_none());
        assert_eq!(child(&out, 96, b"rc.sysinit")?, 240);
        for p in [rc, parent] {
            assert_eq!(sum(&out[p..p + 32]), 0);
        }
        Ok(())
    }

    #[test]
    fn only_exact_previously_installed_bytes_may_be_replaced() -> Result<()> {
        let ap = with_properties(b"build.prop", false);
        let rom = 0x0a000000;
        let (_, packed) = prepare(&ap, rom, false)?;
        let mut image = ap.clone();
        image[..512].copy_from_slice(&packed);
        let mut foreign = image.clone();
        foreign[248] ^= 1;
        let before = foreign.clone();
        assert!(update(&mut foreign, &ap, rom, true).is_err());
        assert_eq!(foreign, before);
        assert!(update(&mut image, &ap, rom, true)?);
        assert_eq!(&image[208..256], &ap[208..256]);
        assert!(update(&mut image, &ap, rom, false)?);
        assert_eq!(image, ap);
        image[..512].copy_from_slice(&packed);
        assert!(update(&mut image, &ap, rom, false)?);
        assert_eq!(image, ap);
        Ok(())
    }

    #[test]
    fn rejects_mutating_an_unknown_layout() {
        for (offset, value) in [(100, 48), (128, 176), (256, 1)] {
            let mut b = with_properties(b"build.prop", true);
            put(&mut b, offset, value);
            checksum(&mut b[..512]);
            assert!(extended(&b, 0x0a000000).is_err());
        }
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
