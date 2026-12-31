use super::*;

// Verified for the boards that explicitly select this group.
pub(super) const SHARED_3_2: &[Firmware] = &[catalog::O66GL_3_2_7];

pub(super) const PRESET: Model = Model {
    board: "o66gl",
    name: "小米手环 10 国际版",
    model_number: "M2459B1",
    astrobox_id: "",
    product: "miwear.watch.o66gl",
    versions: SHARED_3_2,
    experimental: true,
    board_id: Some(3),
    ..o66::PRESET
};
