//! Define the import order once. Only the host handles addresses. The
//! firmware task sees an immutable table of typed Thumb function pointers.

#[cfg(target_os = "none")]
#[repr(C)]
pub struct Firmware {
    pub magic: u32,
    pub tag: u32,
    pub image: u32,
    pub flags: u32,
    pub stat_size: u32,
    pub realtime: i32,
    pub priority: u32,
    pub imports: Imports,
    pub offline_log: Option<extern "C" fn(i32, *mut *mut u8) -> i32>,
    pub setlogmask: Option<unsafe extern "C" fn(i32) -> i32>,
    pub setlogmask_main: Option<unsafe extern "C" fn(i32, *mut *mut u8) -> i32>,
    pub pairing_topic: u32,
    pub pairing_br_edr: u32,
    pub pending_reminder: Option<unsafe extern "C" fn(u32) -> *const u8>,
    pub finish_pair_req: Option<unsafe extern "C" fn(bool)>,
    pub bluetooth_create_instance: Option<unsafe extern "C" fn() -> *mut u8>,
    pub bt_device_set_pairing_confirmation:
        Option<unsafe extern "C" fn(*mut u8, *mut u8, u8, bool) -> i32>,
    pub bluetooth_delete_instance: Option<unsafe extern "C" fn(*mut u8)>,
    pub preferences: super::preferences::Bindings,
    pub zone: [u8; super::wire::ZONE_SIZE],
}

/// A few link-time optimized images retain only the kernel-thread
/// specialization of nxthread_create. Their normal user tasks go through
/// task_spawn. Keep the ABI choice here, including for on-demand shells.
#[repr(C, u32)]
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "none", allow(dead_code))] // Instantiated by the host in ROM.
pub enum TaskApi<Create, Spawn> {
    Create(Create) = 0,
    Spawn(Spawn) = 1,
}

#[cfg(target_os = "none")]
mod task {
    use super::TaskApi;
    type Entry = extern "C" fn(i32, *mut *mut u8) -> i32;
    type Args = *const *const u8;
    type Create = unsafe extern "C" fn(*const u8, i32, i32, *mut u8, i32, Entry, Args, Args) -> i32;
    type Spawn = unsafe extern "C" fn(*const u8, Entry, *const u8, *const u32, Args, Args) -> i32;
    pub type Launch = TaskApi<Create, Spawn>;

    impl Launch {
        pub unsafe fn start(
            self,
            name: *const u8,
            priority: u8,
            stack: *mut u8,
            size: i32,
            entry: Entry,
            args: Args,
        ) -> i32 {
            let none = core::ptr::null();
            match self {
                // TCB_FLAG_TTYPE_TASK = 0
                Self::Create(f) => unsafe {
                    f(name, 0, priority.into(), stack, size, entry, args, none)
                },
                Self::Spawn(f) => {
                    // Vela's 32-bit posix_spawnattr_t, no optional actions.
                    // Priority at +1, stack size at +12, address at +16.
                    let mut attr = [0u32; 16];
                    attr[0] = u32::from(priority) << 8;
                    attr[3] = size as u32;
                    attr[4] = stack as u32;
                    unsafe { f(name, entry, core::ptr::null(), attr.as_ptr(), args, none) }
                }
            }
        }
    }
    const _: () = assert!(core::mem::size_of::<Launch>() == 8);
}

macro_rules! bindings {
    ($($name:ident: fn($($arg:ty),*) -> $ret:ty,)+) => {
        #[cfg(target_os = "none")]
        #[repr(C)]
        pub struct Imports {
            pub task: task::Launch,
            $(pub $name: unsafe extern "C" fn($($arg),*) -> $ret,)+
            /// Some Vela builds diagnose every explicit close of stdio.
            /// Keep those descriptors private to the service at task creation.
            pub fcntl: Option<unsafe extern "C" fn(i32,i32,i32) -> i32>,
        }

        #[cfg(not(target_os = "none"))]
        pub struct Imports {
            pub task: TaskApi<u32,u32>,
            $(pub $name: u32,)+
            pub fcntl: Option<u32>,
        }

        #[cfg(not(target_os = "none"))]
        impl Imports {
            pub fn named(&self) -> impl Iterator<Item=(&'static str,u32)> {
                let task = match self.task {
                    TaskApi::Create(addr) => ("nxthread_create",addr),
                    TaskApi::Spawn(addr) => ("task_spawn",addr),
                };
                [task, $((stringify!($name), self.$name),)+].into_iter()
                    .chain(self.fcntl.map(|addr| ("fcntl", addr)))
            }

            pub fn words(&self) -> impl Iterator<Item=u32> {
                let tag = u32::from(matches!(self.task, TaskApi::Spawn(_)));
                std::iter::once(tag)
                    .chain(self.named().map(|(_,addr)| addr | 1))
                    .chain(self.fcntl.is_none().then_some(0))
            }
        }
    }
}

bindings! {
    usleep: fn(u32) -> i32,
    clock_gettime: fn(i32, *mut crate::Clock) -> i32,
    errno: fn() -> *mut i32,
    open: fn(*const u8, i32, u32) -> i32,
    read: fn(i32, *mut u8, usize) -> i32,
    write: fn(i32, *const u8, usize) -> i32,
    close: fn(i32) -> i32,
    lseek: fn(i32, i64, i32) -> i64,
    stat: fn(*const u8, *mut u64) -> i32,
    statfs: fn(*const u8, *mut u64) -> i32,
    opendir: fn(*const u8) -> *mut u8,
    readdir: fn(*mut u8) -> *const u8,
    closedir: fn(*mut u8) -> i32,
    mkdir: fn(*const u8, u32) -> i32,
    rename: fn(*const u8, *const u8) -> i32,
    unlink: fn(*const u8) -> i32,
    rmdir: fn(*const u8) -> i32,
    mkfifo: fn(*const u8, u32) -> i32,
    sh: fn(i32, *mut *mut u8) -> i32,
    property_get: fn(*const u8, *mut u8, *const u8) -> i32,
    property_set: fn(*const u8, *const u8) -> i32,
}
