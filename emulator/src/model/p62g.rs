use super::*;

pub(super) const PRESET: Model = Model {
    board: "p62g",
    name: "小米 Watch S5 46mm 国际版",
    astrobox_id: "",
    product: "miwear.watch.p62g",
    versions: &[catalog::P62G_3_222_007],
    experimental: true,
    board_id: Some(3),
    ..p62::PRESET
};
