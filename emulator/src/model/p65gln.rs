use super::*;

pub(super) const PRESET: Model = Model {
    board: "p65gln",
    name: "REDMI Watch 6 GLN",
    model_number: "M2560W1",
    astrobox_id: "",
    product: "miwear.watch.p65gln",
    versions: &[catalog::P65GL_3_200_087, catalog::P65GL_3_200_085],
    experimental: true,
    ..p65::PRESET
};
