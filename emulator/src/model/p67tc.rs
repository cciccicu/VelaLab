use super::*;

pub(super) const PRESET: Model = Model {
    board: "p67tc",
    name: "小米手环 10 Pro TC",
    model_number: "M2553B1",
    astrobox_id: "",
    product: "miwear.watch.p67tc",
    versions: &[
        catalog::P67_4_103_060,
        catalog::P67_4_103_053,
        catalog::P67_3_101_043,
        catalog::P67_3_101_036,
        catalog::P67TC_3_101_028,
        catalog::P67_3_101_021,
    ],
    experimental: true,
    board_id: Some(23),
    ..p67::PRESET
};
