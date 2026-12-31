use super::*;

pub(super) const PRESET: Model = Model {
    board: "p65gl",
    name: "REDMI Watch 6 国际版",
    model_number: "M2523W1",
    astrobox_id: "xmrw6",
    product: "miwear.watch.p65gl",
    versions: &[catalog::P65GL_3_200_085, catalog::P65GL_3_200_087],
    board_id: None,
    ..p65::PRESET
};
