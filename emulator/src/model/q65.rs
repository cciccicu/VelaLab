use super::*;

// Verified for the boards that explicitly select this group.
pub(super) const SHARED_4_100: &[Firmware] = &[catalog::Q65_4_100_121, catalog::Q65_4_100_133];

pub(super) const PRESET: Model = Model {
    board: "q65",
    sensors: SensorSet {
        light: true,
        ..SensorSet::NONE
    },
    name: "REDMI Watch 7",
    model_number: "M2611W1",
    // No verified watchface build target.
    astrobox_id: "",
    product: "miwear.watch.q65",
    versions: SHARED_4_100,
    platform: Platform::Bes,
    xring: None,
    chip: "best1502p",
    screen: [432, 514],
    shape: ScreenShape::RoundedRect,
    corner_radius: 80,
    uart: 2,
    buttons: &[Button::Home, Button::Down],
    crown: false,
    wake: WakeMethod::Home,
    board_id: None,
    storage: Storage::Resource { pages: 120320 },
    factory: Factory::LittleFs {
        offset: 0xfe0000,
        persist_board_id: false,
    },
    firmware_files: &["vela_ap.bin", "vela_sensor.bin"],
    boot_seconds: boot_limit(180),
    // Immediate VGLite completion can keep the stock animated face
    // runnable throughout an entire companion exchange.
    tcg: Tcg::VGLITE,
    experimental: true,
};
