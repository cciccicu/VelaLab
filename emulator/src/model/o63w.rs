use super::*;

pub(super) const PRESET: Model = Model {
    board: "o63w",
    name: "小米 Watch S4 41mm 国际版",
    astrobox_id: "",
    product: "miwear.watch.o63w",
    versions: &[catalog::O63W_3_2_76],
    experimental: true,
    ..o63::PRESET
};
