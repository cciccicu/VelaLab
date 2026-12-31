//! Host-only ELF loading and source-level debugging. QEMU sees only the
//! two read-only load segments and the instance's firmware import table.
use super::{Device, wire::*};
use anyhow::{Context, Result, ensure};
use object::{Architecture, LittleEndian, Object, ObjectKind, ObjectSegment, read::elf::ElfFile32};
use std::{fs, path::PathBuf};

pub(super) fn code(d: &Device) -> Result<(PathBuf, Vec<u8>)> {
    let path = d.host.executable.with_file_name("velalab-guest.elf");
    let bytes =
        fs::read(&path).with_context(|| format!("请先构建设备端程序 {}", path.display()))?;
    let elf = ElfFile32::<LittleEndian>::parse(bytes.as_slice()).context("Guest Tools ELF 无效")?;
    ensure!(
        elf.architecture() == Architecture::Arm
            && elf.kind() == ObjectKind::Executable
            && elf.entry() % ROM_SIZE as u64 == 1,
        "Guest Tools 需要以 Thumb 入口起始的 ARM ELF"
    );
    let base = elf.entry() - 1;
    let mut rom = Vec::new();
    for seg in elf.segments() {
        let offset = seg
            .address()
            .checked_sub(base)
            .context("Guest Tools 段起点无效")?;
        let data = seg.data()?;
        ensure!(
            (!rom.is_empty() || (offset == 0 && !data.is_empty()))
                && offset >= rom.len() as u64
                && offset.saturating_add(seg.size()) <= ABI_OFFSET as u64
                && seg.size() == data.len() as u64,
            "Guest Tools 段重叠、越界或包含未初始化内存"
        );
        rom.resize(offset as usize, 0);
        rom.extend_from_slice(data);
    }
    ensure!(
        rom.ends_with(&[MAGIC.to_le_bytes(), ABI_TAG.to_le_bytes()].concat()),
        "Guest Tools 程序与宿主接口不符，请一起重新构建"
    );
    rom.resize(ABI_OFFSET, 0);
    Ok((path, rom))
}

impl crate::Session {
    /// A debugger command file, not an attach. No guest response required.
    /// vl-header reads only RAM. MMIO reads would claim pending commands.
    pub fn gdb_script(&self) -> Result<String> {
        let run = self.active()?;
        let debug = run
            .endpoints
            .debug
            .ok_or_else(crate::OperationError::debug_required)?;
        ensure!(run.endpoints.guest_tools, super::LinkError::Disabled);
        let profile = self.device.guest_profile()?;
        let (elf, code) = code(&self.device)?;
        let image = fs::read(self.device.path.join(super::ROM))?;
        self.active()?;
        ensure!(
            image.len() == ROM_SIZE && image.starts_with(&code),
            "运行中的 Guest Tools 与调试符号不匹配"
        );
        let path = dunce::canonicalize(elf)?;
        let path = path.to_str().context("调试文件路径不是 UTF-8")?;
        ensure!(
            !path.chars().any(char::is_control),
            "调试文件路径不能包含控制字符"
        );
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.replace('\\', "\\\\")
        };
        let path = path.replace('"', "\\\"");
        let (rom, ram) = (profile.layout.rom, profile.layout.ram);
        let gdb = debug.gdb;
        Ok(format!(
            "set architecture arm\n\
            add-symbol-file \"{path}\" {rom:#x}\n\
            define vl-header\n\
            echo len magic id op status arg\\n\n\
            x/6wx {ram:#x}\n\
            end\n\
            target remote 127.0.0.1:{gdb}\n"
        ))
    }
}
