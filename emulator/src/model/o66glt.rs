use super::*;

pub(super) const PRESET: Model = Model {
    board: "o66glt",
    name: "小米手环 10 GLT",
    product: "miwear.watch.o66glt",
    versions: o66gl::SHARED_3_2,
    factory: Factory::RawInfo {
        fsn_code: Some(*b"T8"),
    },
    ..o66gl::PRESET
};
