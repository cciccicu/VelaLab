//! Fixed, non-secret Vela preferences exposed to the host.
//! Use the same property client as the firmware's getprop and setprop.
use crate::{Firmware, Packet, wire::SETUP};
use core::ffi::CStr;

const GUIDE: &CStr = c"persist.system_novice_guidance";
const LOCALE: &CStr = c"persist.locale";
const ZONE: &CStr = c"persist.system_tz";
const OFFSET: &CStr = c"persist.system_tz_offset";

impl Firmware {
    pub(super) fn enable_app_events(&self) -> Result<(), i32> {
        if let Some(mask) = self.setlogmask {
            // Vela setlogmask(0) writes zero. Exchange once, retaining
            // any existing DEBUG or non-contiguous selection.
            const INFO: i32 = 1 << 6;
            const THROUGH_INFO: i32 = (INFO << 1) - 1;
            let wanted = unsafe { mask(THROUGH_INFO) } | INFO;
            if wanted != THROUGH_INFO {
                unsafe { mask(wanted) };
            }
            return Ok(());
        }
        // LTO can leave only the built-in command. This is the exact
        // argument vector for "setlogmask i", with no console or shell.
        let command = self.setlogmask_main.ok_or(38)?;
        let mut name = *b"setlogmask\0";
        let mut level = *b"i\0";
        let mut args = [name.as_mut_ptr(), level.as_mut_ptr(), core::ptr::null_mut()];
        if unsafe { command(2, args.as_mut_ptr()) } != 0 {
            return Err(5);
        }
        Ok(())
    }

    fn property(&self, key: &CStr, data: &mut [u8]) -> Result<usize, i32> {
        let buf = &mut data[..256];
        buf.fill(0);
        let rc = unsafe {
            (self.imports.property_get)(key.as_ptr().cast(), buf.as_mut_ptr(), c"".as_ptr().cast())
        };
        // Vela's two-argument property reader returns -ENOENT for
        // an unset key. The three-argument reader copies our empty default.
        if rc == -2 {
            return Ok(0);
        }
        if rc < 0 {
            return Err(-rc);
        }
        buf.iter().position(|v| *v == 0).ok_or(5)
    }

    fn default_property(&self, key: &CStr, value: &CStr) -> Result<(), i32> {
        if self.property(key, &mut [0; 256])? != 0 {
            return Ok(());
        }
        let rc = unsafe { (self.imports.property_set)(key.as_ptr().cast(), value.as_ptr().cast()) };
        if rc < 0 {
            return Err(-rc);
        }
        Ok(())
    }

    pub(super) fn initialize(&self) -> Result<(), i32> {
        if self.flags & SETUP == 0 {
            return Ok(());
        }
        self.default_property(GUIDE, c"false")?;
        // Set the initial name before the product daemons read it. Some
        // builds do not reload TZ if the numeric offset stays at zero.
        let zone = CStr::from_bytes_until_nul(&self.zone).map_err(|_| 22)?;
        self.default_property(ZONE, zone)
    }

    pub(super) fn preferences(&self, packet: &mut Packet, setup_errno: i32) -> Result<usize, i32> {
        let mut end = 0;
        for key in [LOCALE, GUIDE, ZONE, OFFSET] {
            end += self.property(key, &mut packet.data[end..])? + 1;
        }
        packet.arg = setup_errno as u32;
        Ok(end - 1)
    }
}
