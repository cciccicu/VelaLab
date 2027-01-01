use super::*;

// Only releases verified for all boards using this list. A new NFC-only
// release belongs on the NFC preset, not in this shared group.
pub(super) const SHARED_3_1: &[Firmware] = &[
    catalog::O66_3_1_33,
    catalog::O66_4_105_002,
    catalog::O66_3_1_28,
    catalog::O66_3_1_26,
    catalog::O66_3_1_23,
    catalog::O66_3_1_16,
];

pub(super) const PRESET: Model = Model {
    board: "o66nfc",
    name: "小米手环 10 NFC",
    model_number: "M2456B1",
    astrobox_id: "xmb10nfc",
    product: "miwear.watch.o66nfc",
    versions: SHARED_3_1,
    board_id: Some(1),
    ..o66::PRESET
};
