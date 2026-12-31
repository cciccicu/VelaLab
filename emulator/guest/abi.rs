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
    pub app_exit: page::Exit,
    pub screen_turn_on: unsafe extern "C" fn(*const u8, u32),
    // Some versions accept only the tag. On AAPCS32 the extra state
    // argument stays in r1 and is ignored by those versions.
    pub screen_turn_off: unsafe extern "C" fn(*const u8, u32),
    pub screen_create: unsafe extern "C" fn(*const u8) -> u32,
    pub screen_start: unsafe extern "C" fn(u32, u32),
    pub screen_keep: unsafe extern "C" fn(u32, u32),
    pub screen_destroy: unsafe extern "C" fn(u32),
    pub zone: [u8; super::wire::ZONE_SIZE],
}

/// QAPP_EVENT_REQ_EXIT. Some releases inline the package resolver into
/// the event handler. Only the firmware looks up a page, on its UI task.
#[repr(C, u32)]
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "none", allow(dead_code))]
pub enum AppExit<Resolve = u32, Service = u32, Finish = u32> {
    Foreground = 0,
    Named {
        resolve: Resolve,
        finish: Finish,
    } = 1,
    Service {
        slot: Service,
        lookup: PageLookup,
        finish: Finish,
    } = 2,
}

/// Index of the stock package lookup function in the service table.
#[repr(u32)]
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "none", allow(dead_code))]
pub enum PageLookup {
    Standard = 21,
    Extended = 22,
}

#[cfg(any(target_os = "none", test))]
pub mod page {
    use super::AppExit;

    type Resolve = unsafe extern "C" fn(*const u8, *mut [u32; 11]);
    type Lookup = Option<unsafe extern "C" fn(*const u8) -> *const u32>;
    type Finish = unsafe extern "C" fn(u32);
    pub type Exit = AppExit<Resolve, *const *const Lookup, Finish>;

    impl Exit {
        /// The service, page pointer and package stay on the same UI turn.
        /// The caller provides a stable, terminated package and a verified
        /// ROM binding. Zero would mean "current page", never request it.
        pub unsafe fn request(self, package: *const u8, exit: bool) -> bool {
            let (id, finish) = match self {
                Self::Foreground => return false,
                Self::Named { resolve, finish } => {
                    let mut request = [0u32; 11];
                    unsafe { resolve(package, &mut request) };
                    (request[1], finish)
                }
                Self::Service {
                    slot,
                    lookup,
                    finish,
                } => {
                    let service = unsafe { slot.read_volatile() };
                    if service.is_null() {
                        return false;
                    }
                    let Some(find) = (unsafe { service.add(lookup as usize).read_volatile() })
                    else {
                        return false;
                    };
                    let page = unsafe { find(package) };
                    if page.is_null() {
                        return false;
                    }
                    // Stock code reads the page ID at byte offset 0x14.
                    (unsafe { page.add(5).read_volatile() }, finish)
                }
            };
            if exit && id != 0 {
                unsafe { finish(id) };
            }
            id != 0
        }
    }

    #[cfg(test)]
    #[test]
    fn service_lookup_never_substitutes_the_current_page() {
        use super::PageLookup;
        use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
        static LAST: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn find(name: *const u8) -> *const u32 {
            static PAGE: [u32; 6] = [11, 12, 13, 14, 15, 42];
            static CURRENT: [u32; 6] = [11, 12, 13, 14, 15, 0];
            match unsafe { *name } {
                b'a' => PAGE.as_ptr(),
                b'b' => CURRENT.as_ptr(),
                _ => core::ptr::null(),
            }
        }
        unsafe extern "C" fn finish(id: u32) {
            LAST.store(id, SeqCst);
        }
        for lookup in [PageLookup::Standard, PageLookup::Extended] {
            LAST.store(1, SeqCst);
            let mut table: [Lookup; 23] = [None; 23];
            let request = |service: *const Lookup, name: &[u8], exit| {
                let route = Exit::Service {
                    slot: &raw const service,
                    lookup,
                    finish,
                };
                unsafe { route.request(name.as_ptr(), exit) }
            };
            assert!(!request(core::ptr::null(), b"a\0", true));
            assert!(!request(table.as_ptr(), b"a\0", true));
            table[lookup as usize] = Some(find);
            let request = |name: &[u8], exit| request(table.as_ptr(), name, exit);
            assert!(!request(b"x\0", true));
            assert!(!request(b"b\0", true));
            assert!(request(b"a\0", false));
            assert_eq!(LAST.load(SeqCst), 1);
            assert!(request(b"a\0", true));
            assert_eq!(LAST.load(SeqCst), 42);
        }
    }
}

/// A few link-time optimized images retain only the kernel-thread
/// specialization of nxthread_create. Their normal user tasks go through
/// task_spawn. Keep the ABI choice here, including for on-demand shells.
#[repr(C, u32)]
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "none", allow(dead_code))] // Instantiated by the host in ROM.
pub enum TaskApi<Create, Spawn, Allocated> {
    Create(Create) = 0,
    Spawn(Spawn) = 1,
    /// nxthread_create specialized for a null stack address. NuttX
    /// allocates the stack. The fourth argument is the size in bytes.
    Allocated(Allocated) = 2,
}

#[cfg(target_os = "none")]
mod task {
    use super::TaskApi;
    type Entry = extern "C" fn(i32, *mut *mut u8) -> i32;
    type Args = *const *const u8;
    type Create = unsafe extern "C" fn(*const u8, i32, i32, *mut u8, i32, Entry, Args, Args) -> i32;
    type Spawn = unsafe extern "C" fn(*const u8, Entry, *const u8, *const u32, Args, Args) -> i32;
    type Allocated = unsafe extern "C" fn(*const u8, i32, i32, i32, Entry, Args, Args) -> i32;
    pub type Launch = TaskApi<Create, Spawn, Allocated>;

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
                Self::Allocated(f) => unsafe {
                    f(name, 0, priority.into(), size, entry, args, none)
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

#[cfg(not(target_os = "none"))]
impl TaskApi<u32, u32, u32> {
    fn binding(self) -> (u32, (&'static str, u32)) {
        match self {
            Self::Create(addr) => (0, ("nxthread_create", addr)),
            Self::Spawn(addr) => (1, ("task_spawn", addr)),
            Self::Allocated(addr) => (2, ("nxthread_create_allocated", addr)),
        }
    }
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
            pub task: TaskApi<u32,u32,u32>,
            $(pub $name: u32,)+
            pub fcntl: Option<u32>,
        }

        #[cfg(not(target_os = "none"))]
        impl Imports {
            pub fn named(&self) -> impl Iterator<Item=(&'static str,u32)> {
                let (_, task) = self.task.binding();
                [task, $((stringify!($name), self.$name),)+].into_iter()
                    .chain(self.fcntl.map(|addr| ("fcntl", addr)))
            }

            pub fn words(&self) -> impl Iterator<Item=u32> {
                let (tag, _) = self.task.binding();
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
