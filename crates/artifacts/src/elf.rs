// SPDX-License-Identifier: AGPL-3.0-only
//! SDK-independent preflight of the bytes that will actually reach StageWrite.
//! Layout: sdk/c/canopus_abi.h, runtime/module/canopus_module.c. This checks
//! static data and relocations; the loader still owns registration and execution.
use super::{ABI_MAJOR, ABI_MINOR};
use anyhow::{Context, Result, ensure};
use object::{
    Architecture, FileFlags, Object, ObjectKind, ObjectSection, ObjectSymbol, RelocationFlags,
    RelocationTarget, SectionFlags, SectionKind, SymbolKind, elf, read::elf::ElfFile32,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const DESCRIPTOR: usize = 152;
const PREPARE: usize = 124;

#[derive(Debug, Serialize, Deserialize)]
pub struct Elf {
    pub bytes: usize,
    pub resident_bytes: u64,
    pub constructors: usize,
    #[serde(flatten)]
    pub descriptor: Option<Descriptor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_warning: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Descriptor {
    pub abi_major: u16,
    pub abi_minor: u16,
    pub flags: u32,
    pub module_id: String,
    pub module_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_warning: Option<String>,
    pub build_id: String,
    pub target_id: String,
}

fn string(bytes: &[u8]) -> Result<String> {
    let end = bytes
        .iter()
        .position(|b| *b == 0)
        .context("模块描述符字符串未终止")?;
    Ok(std::str::from_utf8(&bytes[..end])?.to_owned())
}

fn descriptor(data: &[u8]) -> Result<Descriptor> {
    ensure!(
        data.len() == DESCRIPTOR && u32::from_le_bytes(data[..4].try_into()?) == DESCRIPTOR as u32,
        "Canopus ABI 2 描述符长度不符"
    );
    let major = u16::from_le_bytes(data[4..6].try_into()?);
    let minor = u16::from_le_bytes(data[6..8].try_into()?);
    ensure!(
        major == ABI_MAJOR && minor == ABI_MINOR,
        "模块 ELF 的 ABI {major}.{minor} 不兼容 {ABI_MAJOR}.{ABI_MINOR}"
    );
    let flags = u32::from_le_bytes(data[8..12].try_into()?);
    ensure!(flags & !0x7f == 0, "模块描述符标志包含未知位 {flags:#x}");
    Ok(Descriptor {
        abi_major: major,
        abi_minor: minor,
        flags,
        module_id: string(&data[12..44])?,
        module_version: string(&data[44..60])?,
        version_warning: None,
        build_id: string(&data[60..92])?,
        target_id: string(&data[92..124])?,
    })
}

pub(super) fn inspect(bytes: &[u8], id: &str, target: &str, version: Option<&str>) -> Result<Elf> {
    let file = ElfFile32::<object::LittleEndian>::parse(bytes).context("需要 32 位小端 ELF")?;
    ensure!(
        file.architecture() == Architecture::Arm && file.kind() == ObjectKind::Relocatable,
        "Canopus 需要 ARM ET_REL 模块"
    );
    if let FileFlags::Elf { e_flags, .. } = file.flags() {
        ensure!(
            e_flags & elf::EF_ARM_ABI_FLOAT_HARD == 0,
            "模块使用了硬浮点 ABI"
        );
    }
    // Some native modules populate the public SDK object in their constructor.
    // Accept only ABI-sized, writable .bss storage linked from constructor code.
    // We cannot derive any of its eventual identity or function pointers here.
    let mut storage = None;
    for sym in file.symbols() {
        if sym.name_bytes()? == b"canopus_module_descriptor"
            && sym.kind() == SymbolKind::Data
            && sym.is_global()
            && sym.size() == DESCRIPTOR as u64
            && let Some(index) = sym.section_index()
        {
            let sec = file.section_by_index(index)?;
            let flags = u64::from(elf::SHF_ALLOC | elf::SHF_WRITE);
            if sec.kind() == SectionKind::UninitializedData
                && matches!(sec.flags(), SectionFlags::Elf { sh_flags } if sh_flags & flags == flags)
                && sym.address().is_multiple_of(4)
                && sym.address() + sym.size() <= sec.size()
            {
                ensure!(
                    storage.replace(sym.index()).is_none(),
                    "重复的 Canopus 描述符存储"
                );
            }
        }
        if sym.is_undefined() {
            ensure!(
                sym.name_bytes()?.is_empty(),
                "ELF 存在未解析符号 {}",
                sym.name()?
            );
        }
    }
    let mut resident = 0u64;
    let mut constructors = 0usize;
    let mut found = None;
    let mut init_code = HashSet::new();
    let mut writers = HashSet::new();
    for sec in file.sections() {
        let SectionFlags::Elf { sh_flags } = sec.flags() else {
            continue;
        };
        if sh_flags & u64::from(elf::SHF_ALLOC) == 0 {
            continue;
        }
        resident = resident
            .checked_add(sec.size())
            .context("ELF 驻留大小溢出")?;
        if sh_flags & u64::from(elf::SHF_EXECINSTR) != 0 {
            ensure!(
                sh_flags & u64::from(elf::SHF_WRITE) == 0,
                "ELF 存在可写的可执行段"
            );
            if let Some(storage) = storage
                && sec.relocations().any(|(offset, r)| {
                    offset + 4 <= sec.size()
                        && r.target() == RelocationTarget::Symbol(storage)
                        && matches!(
                            r.flags(),
                            RelocationFlags::Elf {
                                r_type: elf::R_ARM_ABS32
                                    | elf::R_ARM_TARGET1
                                    | elf::R_ARM_THM_MOVW_ABS_NC
                                    | elf::R_ARM_THM_MOVT_ABS
                            }
                        )
                })
            {
                writers.insert(sec.index());
            }
            continue;
        }
        let init = matches!(sec.name()?, ".init_array" | ".preinit_array");
        let mut functions = HashSet::new();
        for (offset, reloc) in sec.relocations() {
            if !matches!(
                reloc.flags(),
                RelocationFlags::Elf {
                    r_type: elf::R_ARM_ABS32 | elf::R_ARM_TARGET1
                }
            ) {
                continue;
            }
            let RelocationTarget::Symbol(index) = reloc.target() else {
                continue;
            };
            let symbol = file.symbol_by_index(index)?;
            let Some(code) = symbol.section_index() else {
                continue;
            };
            let section = file.section_by_index(code)?;
            let code_flags = u64::from(elf::SHF_ALLOC | elf::SHF_EXECINSTR);
            if !matches!(section.flags(), SectionFlags::Elf { sh_flags } if sh_flags & code_flags == code_flags)
            {
                continue;
            }
            ensure!(
                offset % 4 == 0 && offset + 4 <= sec.size(),
                "ELF 函数重定位越界"
            );
            if init {
                init_code.insert(code);
            }
            functions.insert(offset as usize);
        }
        if init {
            constructors += functions.len();
            continue;
        }
        if functions.len() < 5 {
            continue;
        }
        let data = sec.data()?;
        // C names this object freely, Rust may merge its .rodata. Identify it
        // by the ABI's five consecutive, required callback relocations.
        for &first in &functions {
            let Some(start) = first.checked_sub(PREPARE) else {
                continue;
            };
            let Some(raw) = data.get(start..start + DESCRIPTOR) else {
                continue;
            };
            if raw[..4] != (DESCRIPTOR as u32).to_le_bytes()
                || !(1..5).all(|n| functions.contains(&(first + 4 * n)))
            {
                continue;
            }
            let desc = descriptor(raw)?;
            ensure!(found.replace(desc).is_none(), "出现多个 Canopus 模块描述符");
        }
    }
    ensure!(constructors > 0, "模块没有可重定位的初始化入口");
    let mut info = Elf {
        bytes: bytes.len(),
        resident_bytes: resident,
        constructors,
        descriptor: found,
        registration_warning: None,
    };
    let Some(out) = info.descriptor.as_mut() else {
        ensure!(
            !init_code.is_disjoint(&writers),
            "缺少 ABI 2 模块描述符或五个生命周期回调"
        );
        info.registration_warning = Some(
            "构造器所在代码段引用了运行时描述符，静态检查无法确认其 ABI、模块标识、目标和回调，请核对激活后的 Supervisor 状态".into()
        );
        return Ok(info);
    };
    ensure!(
        out.module_id == id,
        "ELF 模块 ID {} 与清单 {id} 不符",
        out.module_id
    );
    // module.schema.json marks version as display only. Supervisor
    // validates version_code in CMI2, not the descriptor's display label.
    if let Some(label) = version
        && label != out.module_version
    {
        out.version_warning = Some(format!(
            "ELF 显示版本 {:?} 与清单 {:?} 不同，设备按 CMI2 版本码管理更新",
            out.module_version, label
        ));
    }
    ensure!(
        out.target_id == target || out.target_id == "portable-thumbv8m",
        "ELF 模块目标 {} 与收据目标 {target} 不符",
        out.target_id
    );
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor_rejects_unknown_abi_flags_and_unterminated_fields() {
        let mut d = [0u8; DESCRIPTOR];
        d[0] = DESCRIPTOR as u8;
        d[4] = 2;
        d[12..16].copy_from_slice(b"demo");
        assert_eq!(descriptor(&d).unwrap().module_id, "demo");
        for index in [0, 4, 6, 9] {
            let mut bad = d;
            bad[index] += 1;
            assert!(descriptor(&bad).is_err());
        }
        d[92..124].fill(b'x');
        assert!(descriptor(&d).is_err());
        assert!(inspect(b"\x7fELF", "demo", "test", None).is_err());
    }
}
