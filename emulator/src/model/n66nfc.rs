use super::*;

pub(super) const PRESET: Model = Model {
    board: "n66nfc",
    sensors: SensorSet::Imu,
    name: "小米手环 9 NFC",
    model_number: "M2346B1",
    astrobox_id: "xmb9",
    product: "miwear.watch.n66nfc",
    versions: &[
        Firmware {
            version: "3.1.35",
            url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin",
        },
        Firmware {
            version: "3.1.32",
            url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin",
        },
    ],
    platform: Platform::Bes,
    xring: None,
    splash_crc: &[0x0cfa_5b2d],
    chip: "best1503",
    screen: [192, 490],
    shape: ScreenShape::Pill,
    corner_radius: 96,
    uart: 1,
    buttons: &[],
    crown: false,
    wake: WakeMethod::Tap,
    board_id: Some(1),
    storage: Storage::Yaffs {
        pages: 65536,
        magic: "n66",
    },
    factory: Factory::RawInfo,
    firmware_files: &["vela_ap.bin"],
    required_images: &[],
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: false,
    },
    boot_seconds: boot_limit(60),
    boot_gate: panel_gate(BootGate::AnimationEnd),
    single_thread_tcg: false,
    experimental: false,
    quick_app_config: "app/quickapp/config.json",
    quick_app_note: None,
};
