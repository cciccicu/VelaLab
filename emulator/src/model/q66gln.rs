use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66gln",
    name: "小米手环 11 GLN",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66gln",
    versions: &[catalog::Q66GL_4_200_086],
    experimental: true,
    board_id: Some(4),
    ..q66::PRESET
};
