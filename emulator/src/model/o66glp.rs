use super::*;

pub(super) const PRESET: Model = Model {
    board: "o66glp",
    name: "小米手环 10 GLP",
    product: "miwear.watch.o66glp",
    versions: o66gl::SHARED_3_2,
    factory: Factory::RawInfo {
        fsn_code: Some(*b"T9"),
    },
    ..o66gl::PRESET
};
