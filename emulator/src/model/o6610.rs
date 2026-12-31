use super::*;

pub(super) const PRESET: Model = Model {
    board: "o6610",
    name: "小米手环 10 O6610",
    model_number: "M2507B1",
    astrobox_id: "",
    product: "miwear.watch.o6610",
    versions: o66nfc::SHARED_3_1,
    experimental: true,
    board_id: Some(6),
    ..o66::PRESET
};
