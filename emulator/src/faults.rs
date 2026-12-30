//! Host-only evidence. A live CPU sample may be *after* a firmware reset.
//! Keep it separate from the fault registers printed on the previous boot.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Registers {
    pub pc: u32,
    pub lr: u32,
    pub sp: u32,
    pub xpsr: u32,
    /// IPSR. 0 is thread mode, 3 is HardFault, 16 and above are external IRQs.
    pub exception: u16,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct CpuSample {
    pub qmp: String,
    pub registers: Registers,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct FirmwareFault {
    pub reason: String,
    pub registers: Option<Registers>,
}

/// QMP reset classification, not a diagnosis of why the firmware reset.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Reset {
    pub generation: u64,
    pub at: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct FaultReport {
    pub instance: String,
    pub session: String,
    pub last_reset: Option<Reset>,
    pub live: Option<CpuSample>,
    pub live_error: Option<crate::OperationError>,
    pub uart: VecDeque<FirmwareFault>,
}

fn hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value.trim_start_matches("0x"), 16).ok()
}

impl Registers {
    fn new(pc: u32, lr: u32, sp: u32, xpsr: u32) -> Self {
        Self {
            pc,
            lr,
            sp,
            xpsr,
            exception: (xpsr & 0x1ff) as u16,
        }
    }

    pub(crate) fn from_monitor(text: &str) -> Result<Self> {
        let word = |key| {
            text.split_ascii_whitespace()
                .find_map(|field| hex(field.strip_prefix(key)?))
                .with_context(|| format!("QEMU 未报告有效的 {key} 寄存器值"))
        };
        Ok(Self::new(
            word("R15=")?,
            word("R14=")?,
            word("R13=")?,
            word("XPSR=")?,
        ))
    }
}

fn dump(lines: &[&str]) -> Option<Registers> {
    let word = |key: &str| {
        lines.iter().find_map(|line| {
            let (_, fields) = line.split_once("up_dump_register:")?;
            let mut fields = fields.split_ascii_whitespace();
            fields.find(|value| *value == key)?;
            hex(fields.next()?)
        })
    };
    Some(Registers::new(
        word("PC:")?,
        word("LR:")?,
        word("SP:")?,
        word("xPSR:")?,
    ))
}

pub(crate) const EXCEPTION: &str = "### EXCEPTION ###";

pub(crate) fn is_fault(line: &str) -> bool {
    line.trim() == EXCEPTION
        || line.contains("PANIC!!!")
        || line.contains("_assert: Assertion failed")
        || line.contains("Assertion failed panic:")
        || line.contains("Reset board on recursive assert:")
}

// BES prints the interrupted context before FaultInfo and the raw stack.
// Its saved IPSR may differ from the exception the CPU is now handling.
fn bes_dump(lines: &[&str]) -> Option<Registers> {
    let word = |key| {
        lines
            .iter()
            .take_while(|line| !line.trim_start().starts_with("Stack:"))
            .find_map(|line| {
                let mut fields = line.split([' ', '\t', '=', ',']).filter(|v| !v.is_empty());
                fields.find(|v| *v == key)?;
                hex(fields.next()?)
            })
    };
    Some(Registers::new(
        word("PC")?,
        word("LR")?,
        word("SP")?,
        word("XPSR")?,
    ))
}

/// Parse a saved UART transcript without replaying it or booting a device.
/// Return the eight most recent exceptions or assertions, never raw stack data.
pub fn uart_faults(text: &str) -> VecDeque<FirmwareFault> {
    let mut reports = VecDeque::new();
    let mut after = VecDeque::<&str>::new();
    for line in text.lines().rev() {
        if is_fault(line) {
            let lines = after.make_contiguous();
            let mut reason: String = line
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(320)
                .collect();
            let registers = if line.trim() == EXCEPTION {
                if let Some(name) = lines.iter().find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    (key.trim() == "FaultInfo").then_some(value.trim())
                }) {
                    reason.push(' ');
                    reason.extend(name.chars().filter(|c| !c.is_control()).take(64));
                }
                bes_dump(lines)
            } else {
                dump(lines)
            };
            reports.push_front(FirmwareFault { reason, registers });
            if reports.len() == 8 {
                break;
            }
            after.clear();
        } else {
            if after.len() == 24 {
                after.pop_back();
            }
            after.push_front(line);
        }
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_only_the_cpu_control_state() -> Result<()> {
        let regs = Registers::from_monitor(
            "CPU#0\r\nR13=2003a0cc R14=ffffffff R15=0a000008\r\nXPSR=21000103 N--- T",
        )?;
        assert_eq!(regs.exception, 259);
        assert_eq!(regs.pc, 0x0a000008);
        assert!(Registers::from_monitor("R15=0a000008").is_err());
        Ok(())
    }

    #[test]
    fn never_attach_a_later_dump_to_an_earlier_panic() {
        let reports = uart_faults(
            "PANIC!!!\n[3] [ap] _assert: Assertion failed false: at file: driver:2\r\n\
            [3] [ap] up_dump_register: IP: 20082d20 SP: 20082db8 LR: 0c0bf059  PC: 0c0bf059\n\
            [3] [ap] up_dump_register: xPSR: 800b0032 BASEPRI: 00000000\n",
        );
        assert_eq!(reports.len(), 2);
        assert!(reports[0].registers.is_none());
        assert_eq!(reports[1].registers.as_ref().unwrap().exception, 50);
    }

    #[test]
    fn bes_exception_uses_the_interrupted_frame_and_stops_before_stack_data() {
        let log = "### EXCEPTION ###\r\nPC =2C34B396, ExceptionNumber=D'-14, EXC_RETURN=FFFFFFA0\n\
                   R12=FFFFFE01, SP =20015BB0, LR =2C34B391\nMSP   =20015B48, PSP   =3C38B748\n\
                   XPSR=4100000B, APSR=nZcvq, EPSR=01000000, IPSR=00B\n\
                   FaultInfo    : (NMI)\nStack:\n20015B70: 00000001\n\
                   ### EXCEPTION ###\nPC =1234\nStack:\nSP =12, LR =34, XPSR=56\n";
        let reports = uart_faults(log);
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].reason, "### EXCEPTION ### (NMI)");
        let regs = reports[0].registers.as_ref().unwrap();
        assert_eq!(
            (regs.pc, regs.lr, regs.sp),
            (0x2c34b396, 0x2c34b391, 0x20015bb0)
        );
        assert_eq!(regs.exception, 11);
        assert!(reports[1].registers.is_none());
    }
}
