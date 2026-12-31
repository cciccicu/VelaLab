use super::*;

pub(super) const PRESET: Model = Model {
    board: "p67gl",
    name: "小米手环 10 Pro 国际版",
    model_number: "M2552B1",
    astrobox_id: "",
    product: "miwear.watch.p67gl",
    versions: p67gln::SHARED_3_201,
    experimental: true,
    board_id: Some(21),
    tcg: Tcg::VGLITE,
    ..p67::PRESET
};
