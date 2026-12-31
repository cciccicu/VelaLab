use super::*;

pub(super) const PRESET: Model = Model {
    board: "n66tc",
    name: "小米手环 9 TC",
    model_number: "M2346B1",
    astrobox_id: "",
    product: "miwear.watch.n66tc",
    versions: n66nfc::SHARED_3_1,
    experimental: true,
    board_id: Some(5),
    ..n66::PRESET
};
