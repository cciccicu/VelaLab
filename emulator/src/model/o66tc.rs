use super::*;

pub(super) const PRESET: Model = Model {
    board: "o66tc",
    name: "小米手环 10 TC",
    model_number: "M2456B1",
    astrobox_id: "",
    product: "miwear.watch.o66tc",
    versions: o66nfc::SHARED_3_1,
    experimental: true,
    board_id: Some(5),
    ..o66::PRESET
};
