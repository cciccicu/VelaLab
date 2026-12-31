use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66u",
    name: "小米手环 11 U",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66u",
    versions: q66nfc::SHARED_4_100,
    experimental: true,
    board_id: Some(9),
    ..q66::PRESET
};
