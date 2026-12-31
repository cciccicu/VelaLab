//! Windows does not create holes on seek unless the file is marked sparse.
use std::{fs::File, os::windows::io::AsRawHandle, ptr};
use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_SPARSE};

/// Request sparse allocation on a new, private output. Some volumes and
/// compressed files do not support the hint. The same seeks, writes and final
/// length checks are required regardless of the driver response.
pub(crate) fn enable_if_supported(file: &File) {
    let mut bytes = 0;
    // SAFETY: the caller owns a synchronous file through the call. SET_SPARSE
    // with no input buffer sets the flag and never writes output data.
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut bytes,
            ptr::null_mut(),
        );
    }
}
