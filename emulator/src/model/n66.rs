use super::*;

pub(super) const PRESET: Model = Model {
    board: "n66",
    sensors: SensorSet::IMU,
    name: "小米手环 9",
    model_number: "M2345B1",
    astrobox_id: "xmb9",
    product: "miwear.watch.n66cn",
    versions: &[
        catalog::N66_3_1_32,
        catalog::N66_3_1_35,
        catalog::N66_3_1_17,
    ],
    platform: Platform::Bes,
    xring: None,
    chip: "best1503",
    screen: [192, 490],
    shape: ScreenShape::Pill,
    corner_radius: 96,
    uart: 1,
    buttons: &[],
    crown: false,
    board_id: Some(2),
    storage: Storage::Yaffs {
        pages: 65536,
        magic: "n66",
    },
    factory: Factory::RawInfo { fsn_code: None },
    firmware_files: &["vela_ap.bin"],
    boot_seconds: boot_limit(60),
    tcg: Tcg::Parallel,
    experimental: false,
};
