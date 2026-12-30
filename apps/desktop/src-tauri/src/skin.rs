use emulator::Model;
use velalab_device_io::skin::{self, Skin};

#[tauri::command]
pub async fn skin(model: String) -> Result<Option<Skin>, String> {
    skin::load(Model::find(&model).map_err(crate::message)?).map_err(crate::message)
}
