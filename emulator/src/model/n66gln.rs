use super::*;

pub(super) const PRESET: Model = Model {
    board: "n66gln",
    name: "小米手环 9 GLN",
    model_number: "M2346B1",
    astrobox_id: "",
    product: "miwear.watch.n66gln",
    versions: &[catalog::N66GL_2_3_98],
    experimental: true,
    board_id: Some(4),
    ..n66::PRESET
};
