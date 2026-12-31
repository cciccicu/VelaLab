use super::*;

pub(super) const PRESET: Model = Model {
    board: "p67glt",
    name: "小米手环 10 Pro GLT",
    model_number: "M2559B1",
    astrobox_id: "",
    product: "miwear.watch.p67glt",
    versions: p67gln::SHARED_3_201,
    experimental: true,
    board_id: Some(24),
    tcg: Tcg::VGLITE,
    ..p67::PRESET
};
