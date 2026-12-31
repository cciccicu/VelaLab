use super::*;

pub(super) const PRESET: Model = Model {
    board: "q63gl",
    name: "小米 Watch S5 41mm 国际版",
    astrobox_id: "",
    product: "miwear.watch.q63gl",
    versions: &[catalog::Q63GL_4_201_050],
    experimental: true,
    ..q63::PRESET
};
