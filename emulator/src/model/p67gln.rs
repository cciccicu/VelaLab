use super::*;

// Only full packages checked on each board using this list. Keep any
// future single-board release on the corresponding preset.
pub(super) const SHARED_3_201: &[Firmware] = &[catalog::P67GL_3_201_026, catalog::P67GLN_3_201_016];

pub(super) const PRESET: Model = Model {
    board: "p67gln",
    name: "小米手环 10 Pro GLN",
    model_number: "M2558B1",
    astrobox_id: "",
    product: "miwear.watch.p67gln",
    versions: SHARED_3_201,
    experimental: true,
    board_id: Some(22),
    tcg: Tcg::VGLITE,
    ..p67::PRESET
};
