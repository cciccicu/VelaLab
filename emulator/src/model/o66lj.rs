use super::*;

pub(super) const PRESET: Model = Model {
    board: "o66lj",
    name: "小米手环 10 LJ",
    model_number: "M2456B1",
    astrobox_id: "",
    product: "miwear.watch.o66lj",
    versions: o66nfc::SHARED_3_1,
    experimental: true,
    board_id: Some(7),
    ..o66::PRESET
};
