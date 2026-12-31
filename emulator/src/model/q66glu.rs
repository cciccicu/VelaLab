use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66glu",
    name: "小米手环 11 GLU",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66glu",
    versions: &[catalog::Q66GL_4_200_086],
    experimental: true,
    board_id: Some(10),
    ..q66::PRESET
};
