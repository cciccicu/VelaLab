use super::*;

// Only full packages checked on each board using this list. Keep any
// future single-board release on the corresponding preset.
pub(super) const SHARED_4_100: &[Firmware] = &[
    catalog::Q66_4_100_211,
    catalog::Q66_4_100_179,
    catalog::Q66_4_100_230,
    catalog::Q66_4_100_215,
    catalog::Q66_4_100_188,
    catalog::Q66_4_100_177,
    catalog::Q66_4_100_155,
    catalog::Q66_4_100_139,
];

pub(super) const PRESET: Model = Model {
    board: "q66nfc",
    name: "小米手环 11 NFC",
    model_number: "M2617B1",
    astrobox_id: "xmb11nfc",
    product: "miwear.watch.q66nfc",
    versions: SHARED_4_100,
    board_id: Some(1),
    ..q66::PRESET
};
