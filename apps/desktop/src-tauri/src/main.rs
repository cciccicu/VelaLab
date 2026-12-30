#![windows_subsystem = "windows"]

mod devices;
mod diagnostics;
mod files;
mod hardware;
mod inspect;
mod live;
mod phone;
mod preview;
mod resources;
mod skin;
mod terminal;

use emulator::{Device, Host};
use live::session;
use std::sync::OnceLock;

static HOST: OnceLock<Host> = OnceLock::new();

fn message(error: impl std::fmt::Display) -> String {
    format!("{error:#}")
}

fn device(instance: &str) -> Result<Device, String> {
    HOST.get().unwrap().device(instance).map_err(message)
}

fn main() -> anyhow::Result<()> {
    #[cfg(feature = "custom-protocol")]
    let host = emulator::local_host()?;
    // During Vite development the executable is in Cargo's target directory.
    #[cfg(not(feature = "custom-protocol"))]
    let host = Host::at_root(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .canonicalize()?
            .as_path(),
    )?;
    let _ = HOST.set(host);
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            devices::catalogue,
            devices::create_device,
            devices::configure,
            devices::power,
            devices::operate,
            devices::pick_file,
            devices::pick_folder,
            live::bind,
            live::watch_frames,
            live::input,
            skin::skin,
            terminal::terminal_open,
            terminal::terminal_input,
            terminal::terminal_log,
            inspect::widget_tree,
            inspect::cancel_widget_wait,
            diagnostics::diagnostic,
            resources::resource_action,
            files::file_action,
            hardware::hardware_read,
            hardware::hardware_write,
            hardware::device_time,
            hardware::crown_raw,
            phone::phone_action,
            phone::phone_messages,
            phone::phone_stop
        ])
        .on_window_event(|_, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                live::close()
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
