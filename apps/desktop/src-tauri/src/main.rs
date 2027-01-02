#![windows_subsystem = "windows"]

mod devices;
mod diagnostics;
mod files;
mod hardware;
mod inspect;
mod live;
mod logs;
mod maintenance;
mod phone;
mod preview;
mod resources;
mod sdk;
mod settings;
mod skin;
mod terminal;

use emulator::{Device, Host};
use live::session;
use std::sync::{Arc, OnceLock, RwLock};

static HOST: OnceLock<RwLock<Arc<Host>>> = OnceLock::new();

fn build_host() -> anyhow::Result<Host> {
    #[cfg(feature = "custom-protocol")]
    return emulator::local_host();
    // During Vite development the executable is in Cargo's target directory.
    #[cfg(not(feature = "custom-protocol"))]
    Host::at_root(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .canonicalize()?
            .as_path(),
    )
}

pub(crate) fn host() -> Arc<Host> {
    let lock = HOST.get().unwrap();
    if let Ok(expected) = velalab_paths::instances() {
        let current = lock.read().unwrap().clone();
        if current.instances_dir() == expected.as_path() {
            return current;
        }
        if let Ok(next) = build_host() {
            let next = Arc::new(next);
            *lock.write().unwrap() = next.clone();
            return next;
        }
    }
    lock.read().unwrap().clone()
}

pub(crate) fn reload_host() -> anyhow::Result<()> {
    let next = Arc::new(build_host()?);
    *HOST.get().unwrap().write().unwrap() = next;
    Ok(())
}

fn message(error: impl std::fmt::Display) -> String {
    format!("{error:#}")
}

fn device(instance: &str) -> Result<Device, String> {
    host().device(instance).map_err(message)
}

fn main() -> anyhow::Result<()> {
    let _ = HOST.set(RwLock::new(Arc::new(build_host()?)));
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            devices::catalogue,
            sdk::official_manage,
            sdk::official_action,
            devices::create_device,
            devices::configure,
            devices::power,
            devices::operate,
            maintenance::clone_device,
            maintenance::reset_device,
            maintenance::firmware_cache,
            maintenance::remove_firmware,
            maintenance::offline_files,
            maintenance::data_dir_status,
            maintenance::move_data_dir,
            maintenance::check_update,
            devices::pick_file,
            devices::pick_folder,
            live::bind,
            live::watch_frames,
            live::input,
            skin::skin,
            terminal::terminal_open,
            terminal::terminal_input,
            logs::read_log,
            logs::host_logs,
            logs::export_log,
            inspect::widget_tree,
            inspect::cancel_widget_wait,
            diagnostics::diagnostic,
            resources::resource_action,
            files::file_action,
            hardware::hardware_read,
            hardware::hardware_write,
            hardware::hardware_peripherals,
            hardware::hardware_status,
            hardware::hardware_optical,
            hardware::hardware_audio,
            settings::settings_catalog,
            settings::read_setting,
            settings::write_setting,
            settings::system_info,
            settings::device_time,
            hardware::crown_raw,
            phone::phone_action,
            phone::phone_messages,
            phone::phone_stop
        ])
        .on_window_event(|_, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                live::close();
                terminal::finish_shutdown();
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
