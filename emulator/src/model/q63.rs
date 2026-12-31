use super::*;

pub(super) const PRESET: Model = Model {
    board: "q63",
    sensors: SensorSet::ENVIRONMENT.with_gnss(GnssReceiver::UartWithFlash),
    name: "小米 Watch S5 41mm",
    model_number: "M2606W1",
    astrobox_id: "xmws541",
    product: "miwear.watch.q63",
    versions: &[
        catalog::Q63_4_101_020,
        catalog::Q63_4_101_038,
        catalog::Q63_4_101_026,
    ],
    platform: Platform::Bes,
    xring: None,
    chip: "best1700",
    screen: [466, 466],
    shape: ScreenShape::Round,
    corner_radius: 233,
    uart: 0,
    buttons: &[Button::Home, Button::Down],
    crown: true,
    board_id: None,
    storage: Storage::Emmc {
        gib: 4,
        sensor_mib: 8,
        modem_nor: false,
        factory_partition: false,
    },
    factory: Factory::LittleFs {
        offset: 0x7800 * 256,
        persist_board_id: false,
    },
    firmware_files: &["vela_ap.bin", "vela_tee.bin", "vela_sensor.bin"],
    boot_seconds: boot_limit(120),
    tcg: Tcg::SINGLE,
    experimental: false,
};
