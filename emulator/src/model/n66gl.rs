use super::*;

pub(super) const PRESET: Model = Model {
    board: "n66gl",
    name: "小米手环 9 国际版",
    model_number: "M2345B1",
    astrobox_id: "",
    product: "miwear.watch.n66gl",
    versions: &[catalog::N66GL_2_3_98],
    experimental: true,
    board_id: Some(3),
    ..n66::PRESET
};
