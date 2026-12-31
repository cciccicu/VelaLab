use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66glt",
    name: "小米手环 11 GLT",
    model_number: "M2617B1",
    astrobox_id: "",
    product: "miwear.watch.q66glt",
    versions: &[catalog::Q66GL_4_200_086],
    experimental: true,
    board_id: Some(8),
    ..q66::PRESET
};
