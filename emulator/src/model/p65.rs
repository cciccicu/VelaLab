use super::*;

pub(super) const PRESET: Model = Model {
    board: "p65",
    sensors: SensorSet::NINE_AXIS_LIGHT.with_gnss(GnssReceiver::Spi),
    name: "REDMI Watch 6",
    model_number: "M2523W1",
    astrobox_id: "xmrw6",
    product: "miwear.watch.p65",
    versions: &[
        catalog::P65_3_100_043,
        catalog::P65_3_100_039,
        catalog::P65_3_100_031,
        catalog::P65_3_100_023,
        catalog::P65_3_1_225,
        catalog::P65_3_1_221,
        catalog::P65_3_1_209,
    ],
    platform: Platform::Bes,
    xring: None,
    chip: "best1502p",
    screen: [432, 514],
    shape: ScreenShape::RoundedRect,
    corner_radius: 80,
    uart: 1,
    buttons: &[Button::Home, Button::Down],
    crown: true,
    board_id: None,
    storage: Storage::Resource { pages: 112640 },
    factory: Factory::WatchRecord,
    firmware_files: &["vela_ap.bin", "vela_sensor.bin"],
    boot_seconds: boot_limit(120),
    // On macOS avoid charging every best1502p UI instruction to the guest clock.
    tcg: if cfg!(target_os = "macos") {
        Tcg::Parallel
    } else {
        Tcg::SINGLE
    },
    experimental: false,
};
