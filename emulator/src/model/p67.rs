use super::*;

pub(super) const PRESET: Model = Model {
    board: "p67",
    sensors: SensorSet::IMU.with_gnss(GnssReceiver::UartWithChip {
        chip: "AG3335M",
        program: "gps/ag3335m_firmware/gnss_demo.bin",
    }),
    name: "小米手环 10 Pro",
    model_number: "M2551B1",
    astrobox_id: "xmb10p",
    product: "miwear.watch.p67cn",
    versions: &[catalog::P67_3_101_043],
    platform: Platform::Bes,
    xring: None,
    chip: "best1503",
    screen: [336, 480],
    shape: ScreenShape::RoundedRect,
    corner_radius: 40,
    uart: 2,
    buttons: &[],
    crown: false,
    wake: WakeMethod::DoubleTap,
    board_id: Some(20),
    storage: Storage::Resource { pages: 102400 },
    factory: Factory::LittleFs {
        offset: 32512 * 512,
        persist_board_id: false,
    },
    firmware_files: &["vela_ap.bin"],
    boot_seconds: boot_limit(60),
    tcg: Tcg::Parallel,
    experimental: false,
};
