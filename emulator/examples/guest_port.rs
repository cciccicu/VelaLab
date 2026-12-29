//! Offline review aid for two *stock*, already extracted AP images. No
//! instance access. Never writes a profile, changes an image or runs code.
use anyhow::{Context, Result, ensure};
use memchr::memmem;
use sha2::{Digest, Sha256};
use std::{env, fs};
use velalab_emulator::guest::firmware_bindings;

// Compare only a short Thumb entry prefix. Mask BL destinations and
// PC-relative literal offsets that commonly change across relinks. This is
// deliberately not a disassembler or proof of function or ABI equivalence.
// Do not extend ambiguous matches into a neighbouring function.
const PREFIX: usize = 20;
fn normalized(mut bytes: Vec<u8>) -> Vec<u8> {
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let lo = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let hi = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
        if lo & 0xf800 == 0xf000 && hi & 0xd000 == 0xd000 {
            bytes[i..i + 4].copy_from_slice(&0xf800_f000u32.to_le_bytes());
            i += 4;
            continue;
        }
        if matches!(lo & 0xf800, 0x4800 | 0xa000) {
            bytes[i] = 0;
        } else if lo & 0xff7f == 0xf85f {
            bytes[i + 2] = 0;
            bytes[i + 3] &= 0xf0;
        }
        i += 2;
    }
    bytes
}

fn unique(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    let pos = memmem::find(bytes, pattern)?;
    (pos % 2 == 0 && memmem::find(bytes.get(pos + 1..)?, pattern).is_none()).then_some(pos)
}

fn xip(s: &str) -> Result<u32> {
    let addr = u32::from_str_radix(s.strip_prefix("0x").unwrap_or(s), 16)?;
    ensure!(addr & 1 == 0, "AP 装载地址须按半字对齐");
    Ok(addr)
}

fn target(s: &str, ap: &[u8], base: u32) -> Result<Vec<(&'static str, u32)>> {
    let (board, version) = s.split_once('@').context("请指定 board@version")?;
    let bindings = firmware_bindings(board, version, ap)?;
    let end = base
        .checked_add(u32::try_from(ap.len())?)
        .context("AP 末尾越界")?;
    for (name, addr) in &bindings {
        ensure!(
            (base..end).contains(addr),
            "已登记的 {name} 不在 AP 内，请核对 XIP"
        );
    }
    Ok(bindings)
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    ensure!(
        matches!(args.len(), 5 | 6),
        "用法 guest_port 已验证的board@版本 原AP 原XIP 新AP 新XIP [用来复核的board@版本]"
    );
    let old = fs::read(&args[1])?;
    let new = fs::read(&args[3])?;
    let from = xip(&args[2])?;
    let to = xip(&args[4])?;
    let reference = target(&args[0], &old, from)?;
    let check = args.get(5).map(|s| target(s, &new, to)).transpose()?;
    println!("新 AP  {:x}  {} B", Sha256::digest(&new), new.len());
    if old == new && from == to {
        if let Some(bindings) = check {
            ensure!(bindings == reference, "AP 相同但绑定不同，请复核");
        }
        println!(
            "与 {} 的 AP 完全相同。仍需核对机型映射、启动卷和确认界面",
            args[0]
        );
        return Ok(());
    }
    println!("仅供人工复核，候选地址不能直接用于启动");
    let (old, new) = (normalized(old), normalized(new));
    let mut found = 0;
    for (name, addr) in &reference {
        let at = addr.checked_sub(from).context("原 XIP 超过函数地址")? as usize;
        let prefix = old.get(at..at + PREFIX).context("原 AP 的导入地址越界")?;
        let hint = if unique(&old, prefix) == Some(at) {
            unique(&new, prefix).and_then(|off| to.checked_add(u32::try_from(off).ok()?))
        } else {
            None
        };
        if let Some(value) = hint {
            if let Some(bindings) = &check {
                ensure!(
                    bindings.contains(&(*name, value)),
                    "{name} 候选 {value:#x} 与已测记录不符"
                );
            }
            found += 1;
            println!("{name:18} {value:#010x}");
        } else {
            println!("{name:18} 待查");
        }
    }
    println!("唯一候选 {found}/{}", reference.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unaligned_and_ambiguous_even_with_overlap() {
        assert_eq!(unique(b"abcccc", b"ab"), Some(0));
        assert_eq!(unique(b"abcccc", b"bc"), None);
        assert_eq!(unique(b"abcccc", b"ccc"), None);
        assert_eq!(unique(b"abcccc", b"de"), None);
        assert!(xip("0x0c100001").is_err());
        assert_eq!(xip("0xc100000").ok(), Some(0xc100000));
    }

    #[test]
    fn mask_relocation_bits_not_registers() {
        let entry = normalized(vec![0x12, 0xf0, 0x80, 0xf8, 0x21, 0x49, 0x70, 0x47]);
        assert_eq!(
            entry,
            normalized(vec![0x1a, 0xf0, 0x42, 0xdb, 0x3a, 0x49, 0x70, 0x47])
        );
        assert_ne!(
            entry,
            normalized(vec![0x12, 0xf0, 0x80, 0xf8, 0x21, 0x4a, 0x70, 0x47])
        );
    }
}
