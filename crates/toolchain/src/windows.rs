//! Windows process and executable helpers.
use std::path::Path;

#[cfg(windows)]
pub(super) struct BuildJob(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl BuildJob {
    pub fn new() -> std::io::Result<Self> {
        use std::{os::windows::io::FromRawHandle, ptr};
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: create an unnamed, non-inheritable job. Its single owned
        // handle lives through wait(), so dropping the future closes the job.
        unsafe {
            let raw = CreateJobObjectW(ptr::null(), ptr::null());
            if raw.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let job = Self(std::os::windows::io::OwnedHandle::from_raw_handle(raw));
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }
    }

    pub fn attach(&self, child: &tokio::process::Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

        let process = child.raw_handle().unwrap();
        // SAFETY: the job and newly spawned child both own their handles.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub(super) fn file_version(_: &Path) -> Option<String> {
    None
}

#[cfg(windows)]
pub(super) fn file_version(path: &Path) -> Option<String> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let root = [b'\\' as u16, 0];
    // SAFETY: both strings are NUL-terminated. The response pointer is owned
    // by the version block and read only while it is alive, after checking size.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        let data = bytes.as_mut_ptr().cast::<c_void>();
        let mut fixed = ptr::null_mut::<c_void>();
        let mut len = 0;
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data) == 0
            || VerQueryValueW(data, root.as_ptr(), &mut fixed, &mut len) == 0
            || fixed.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (hi, lo) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(format!(
            "{}.{}.{}.{}",
            hi >> 16,
            hi & 65535,
            lo >> 16,
            lo & 65535
        ))
    }
}

#[cfg(windows)]
pub(super) fn is_executable(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetBinaryTypeW;
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut kind = 0;
    // SAFETY: name is a NUL-terminated path. The system only writes a DWORD
    // to kind. SCS_32BIT_BINARY (0) and SCS_64BIT_BINARY (6) run on Win64.
    unsafe { GetBinaryTypeW(name.as_ptr(), &mut kind) != 0 && matches!(kind, 0 | 6) }
}
