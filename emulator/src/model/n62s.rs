use super::*;

pub(super) const PRESET: Model = Model {
    board: "n62s",
    sensors: SensorSet::ENVIRONMENT.with_gnss(GnssReceiver::Spi("gps/gnss_CM4.bin")),
    name: "小米 Watch S4 Sport",
    model_number: "M2312W1",
    astrobox_id: "xmws4",
    product: "mijia.watch.n62s",
    versions: &[catalog::N62S_3_111_032],
    platform: Platform::Bes,
    xring: None,
    chip: "best1600",
    screen: [466, 466],
    shape: ScreenShape::Round,
    corner_radius: 233,
    uart: 0,
    buttons: &[Button::Home, Button::Down, Button::Sport],
    crown: true,
    wake: WakeMethod::Home,
    board_id: None,
    storage: Storage::DualNorEmmc {
        gib: 4,
        sensor: true,
        recovery: false,
        log_partition: "coredump",
    },
    factory: Factory::LittleFs {
        offset: 0x3bf0 * 256,
        persist_board_id: false,
    },
    firmware_files: &["vela_ap.bin", "vela_tee.bin"],
    boot_seconds: boot_limit(120),
    // 100 Hz compass traffic fills both 8-entry sensor RPMsg rings
    // during a fresh boot with a 62.5 MIPS aggregate CPU budget.
    tcg: Tcg::Single { shift: 3 },
    experimental: false,
};
