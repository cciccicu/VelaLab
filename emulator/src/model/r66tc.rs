use super::*;

pub(super) const PRESET: Model = Model {
    board: "r66tc",
    name: "小米手环 12 TC",
    model_number: "M2717B1",
    astrobox_id: "",
    product: "miwear.watch.r66tc",
    versions: r66::SHARED,
    experimental: true,
    board_id: Some(5),
    ..r66::PRESET
};
