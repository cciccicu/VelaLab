use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66tc",
    name: "小米手环 11 TC",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66tc",
    versions: q66nfc::SHARED_4_100,
    experimental: true,
    board_id: Some(5),
    ..q66::PRESET
};
