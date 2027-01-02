use super::*;

pub(super) const SHARED: &[Firmware] = &[
    catalog::R66_5_100_013,
    catalog::R66_5_100_007,
    catalog::R66_5_100_005,
    catalog::R66_5_100_002,
];

pub(super) const PRESET: Model = Model {
    board: "r66",
    sensors: SensorSet::IMU,
    name: "小米手环 12",
    model_number: "M2716B1",
    astrobox_id: "",
    product: "miwear.watch.r66cn",
    versions: SHARED,
    platform: Platform::Bes,
    xring: None,
    chip: "best1503",
    screen: [212, 520],
    shape: ScreenShape::Pill,
    corner_radius: 104,
    uart: 1,
    buttons: &[],
    crown: false,
    board_id: Some(2),
    storage: Storage::Resource { pages: 65536 },
    factory: Factory::LittleFs {
        offset: 32256 * 512,
        persist_board_id: true,
    },
    firmware_files: &["vela_ap.bin"],
    boot_seconds: boot_limit(60),
    tcg: Tcg::Parallel,
    experimental: false,
};
