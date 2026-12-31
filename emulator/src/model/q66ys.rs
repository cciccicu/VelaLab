use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66ys",
    name: "小米手环 11 YS",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66ys",
    versions: &[catalog::Q66_4_100_230],
    experimental: true,
    board_id: Some(7),
    ..q66::PRESET
};
