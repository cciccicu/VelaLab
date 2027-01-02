use super::*;

pub(super) const PRESET: Model = Model {
    board: "r66nfc",
    name: "小米手环 12 NFC",
    model_number: "M2717B1",
    astrobox_id: "",
    product: "miwear.watch.r66nfc",
    versions: r66::SHARED,
    board_id: Some(1),
    ..r66::PRESET
};
