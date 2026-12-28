//! Rally — a no_std, two-player scoreboard opened from the Canopus Manager.
//! Only the UI callbacks and the ABI descriptor cross the FFI boundary.
#![no_std]

mod score;
use canopus_abi::*;
use canopus_runtime::i18n;
use core::{
    ffi::{CStr, c_void},
    mem::{offset_of, size_of},
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
use score::{LEFT, RESET, RIGHT, START, Score, UNDO, advance};

include!(env!("CANOPUS_STRINGS_RS"));

static GAME: AtomicU32 = AtomicU32::new(START);

// A Supervisor may provide only the prefix of CanopusContext. Read the
// struct_size field before touching the optional UI service.
unsafe fn ui_api(ctx: *const ContextV1) -> *const CanopusUiObj {
    let ctx = ctx.cast::<CanopusContext>();
    let end = offset_of!(CanopusContext, ui) + size_of::<*const CanopusUiObj>();
    if ctx.is_null() || (unsafe { (*ctx).struct_size } as usize) < end {
        return ptr::null();
    }
    unsafe { (*ctx).ui }
}

fn props<T>(v: &T) -> *const c_void {
    ptr::from_ref(v).cast()
}

unsafe fn translated<'a>(
    ctx: *const ContextV1,
    id: u32,
    buf: &'a mut [u8],
    fallback: &'static CStr,
) -> &'a CStr {
    let text = unsafe { i18n::tr(ctx.cast(), id, buf) };
    if text.is_empty() { fallback } else { text }
}

unsafe fn render(ctx: *const ContextV1, ui: *mut c_void) -> i32 {
    let Some(api) = (unsafe { ui_api(ctx).as_ref() }) else {
        return UI_ERR_STATE;
    };
    let word = GAME.load(Ordering::Relaxed);
    let score = Score::read(word);
    let count = score.text();
    let (key, fallback) = match score.winner() {
        Some(LEFT) => (STR_WIN_A, c"A wins"),
        Some(RIGHT) => (STR_WIN_B, c"B wins"),
        _ => (STR_SCORE, c"Score"),
    };

    // These copies stay alive until tree_commit. No retained guest strings.
    let mut title_buf = [0; 32];
    let mut label_buf = [0; 32];
    let mut actions = [[0; 32]; 4];
    let title = unsafe { translated(ctx, STR_TITLE, &mut title_buf, c"Rally") };
    let label = unsafe { translated(ctx, key, &mut label_buf, fallback) };
    let page = UiNavigationPagePropsV1 {
        struct_size: size_of::<UiNavigationPagePropsV1>() as u32,
        title: title.as_ptr(),
        title_len: title.to_bytes().len() as u32,
    };
    let status = UiStatusRowPropsV1 {
        struct_size: size_of::<UiStatusRowPropsV1>() as u32,
        label: label.as_ptr(),
        label_len: label.to_bytes().len() as u32,
        value: count.as_ptr().cast(),
        value_len: (count.len() - 1) as u32,
    };
    let buttons = [
        (LEFT, STR_A, c"Point A"),
        (RIGHT, STR_B, c"Point B"),
        (UNDO, STR_UNDO, c"Undo"),
        (RESET, STR_RESTART, c"New game"),
    ];
    let mut tree = ptr::null_mut();
    unsafe {
        let mut rc = (api.tree_begin)(ui, &mut tree);
        if rc != UI_OK {
            return rc;
        }
        rc = (api.navigation_page)(tree, 1, props(&page));
        if rc == UI_OK {
            rc = (api.status_row)(tree, 2, props(&status))
        }
        for ((event_id, id, key), buf) in buttons.into_iter().zip(actions.iter_mut()) {
            if rc != UI_OK {
                break;
            }
            let text = translated(ctx, id, buf, key);
            let row = UiActionRowPropsV1 {
                struct_size: size_of::<UiActionRowPropsV1>() as u32,
                label: text.as_ptr(),
                label_len: text.to_bytes().len() as u32,
                detail: c"".as_ptr(),
                detail_len: 0,
                event_id,
                enabled: u32::from(advance(word, event_id).is_some()),
            };
            rc = (api.action_row)(tree, 10 + event_id, props(&row));
        }
        if rc == UI_OK {
            rc = (api.end)(tree)
        }
        if rc == UI_OK {
            return (api.tree_commit)(tree);
        }
        (api.tree_abort)(tree);
        rc
    }
}

unsafe extern "C" fn open(ctx: *const ContextV1, ui: *mut c_void, _: *mut c_void) -> i32 {
    unsafe { render(ctx, ui) }
}

unsafe extern "C" fn event(
    ctx: *const ContextV1,
    ui: *mut c_void,
    ev: *const UiEventV1,
    _: *mut c_void,
) -> i32 {
    let Some(ev) = (unsafe { ev.as_ref() }) else {
        return UI_ERR_ARGUMENT;
    };
    if ev.type_ != UI_EVENT_ACTIVATE {
        return UI_OK;
    }
    if GAME
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |w| {
            advance(w, ev.event_id)
        })
        .is_err()
    {
        return UI_ERR_ARGUMENT;
    }
    unsafe { render(ctx, ui) }
}

static ENTRY: UiEntryV1 = UiEntryV1 {
    struct_size: size_of::<UiEntryV1>() as u32,
    label: c"Rally".as_ptr(),
    on_open: Some(open),
    on_event: Some(event),
    on_back: None,
    on_close: None,
    user_data: ptr::null_mut(),
    page_count: 0,
    on_resume: None,
    on_pause: None,
};

extern "C" fn prepare(_: *const ContextV1) -> i32 {
    0
}

extern "C" fn activate(ctx: *const ContextV1) -> i32 {
    // The Supervisor calls lifecycle functions with a live context.
    unsafe {
        let Some(api) = ui_api(ctx).as_ref() else {
            return UI_ERR_STATE;
        };
        let full = ctx.cast::<CanopusContext>();
        if (*full).struct_size as usize >= size_of::<CanopusContext>() {
            if let Some(set) = (*full).set_localized_entry {
                return set(ctx, &ENTRY, STR_TITLE);
            }
        }
        (api.set_entry)(ctx, &ENTRY)
    }
}

#[unsafe(no_mangle)]
extern "C" fn canopus_mod_stop(ctx: *const ContextV1) -> i32 {
    unsafe {
        if let Some(api) = ui_api(ctx).as_ref() {
            (api.set_entry)(ctx, ptr::null());
        }
    }
    0
}

extern "C" fn query(_: *mut StatusWriterV1) -> i32 {
    0
}

const fn field<const N: usize>(text: &str) -> [u8; N] {
    assert!(text.len() < N);
    let mut out = [0; N];
    let mut i = 0;
    while i < text.len() {
        out[i] = text.as_bytes()[i];
        i += 1;
    }
    out
}

#[unsafe(no_mangle)]
pub static canopus_module_descriptor: ModuleDescriptorV1 = ModuleDescriptorV1 {
    struct_size: size_of::<ModuleDescriptorV1>() as u32,
    abi_major: ABI_MAJOR,
    abi_minor: ABI_MINOR,
    flags: 0,
    module_id: field("lab_rally"),
    module_version: field(env!("CARGO_PKG_VERSION")),
    build_id: field(concat!("rally-", env!("CARGO_PKG_VERSION"))),
    target_id: field(env!("CANOPUS_TARGET_ID")),
    prepare: Some(prepare),
    activate: Some(activate),
    deactivate: Some(canopus_mod_stop),
    stop: Some(canopus_mod_stop),
    query: Some(query),
    publish_native_app: None,
    publish_native_app_stage: None,
};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
