use super::*;

// Only releases verified for all boards using this list. A new NFC-only
// release belongs on the NFC preset, not in this shared group.
pub(super) const SHARED_3_1: &[Firmware] = &[
    catalog::N66_3_1_35,
    catalog::N66_3_1_32,
    catalog::N66_3_1_17,
];

pub(super) const PRESET: Model = Model {
    board: "n66nfc",
    name: "小米手环 9 NFC",
    model_number: "M2346B1",
    astrobox_id: "xmb9",
    product: "miwear.watch.n66nfc",
    versions: SHARED_3_1,
    board_id: Some(1),
    ..n66::PRESET
};
