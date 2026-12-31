use super::*;

pub(super) const PRESET: Model = Model {
    board: "o66gln",
    name: "小米手环 10 GLN",
    model_number: "M2458B1",
    astrobox_id: "",
    product: "miwear.watch.o66gln",
    versions: o66gl::SHARED_3_2,
    experimental: true,
    board_id: Some(4),
    ..o66::PRESET
};
