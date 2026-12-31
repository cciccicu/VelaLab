use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66gl",
    name: "小米手环 11 国际版",
    model_number: "M2616B1",
    astrobox_id: "",
    product: "miwear.watch.q66gl",
    versions: &[catalog::Q66GL_4_200_086],
    experimental: true,
    board_id: Some(3),
    ..q66::PRESET
};

#[test]
fn global_firmware_keeps_each_product_identity() -> anyhow::Result<()> {
    let expected = &PRESET.versions[0];
    for (board, id) in [("q66gl", 3), ("q66gln", 4), ("q66glt", 8), ("q66glu", 10)] {
        let selected = Model::select(board, Some(expected.version))?;
        assert_eq!(selected.model.board_id, Some(id));
        assert_eq!(selected.model.product, format!("miwear.watch.{board}"));
        assert_eq!(selected.firmware.sha256, expected.sha256);
        assert_eq!(selected.firmware.filename(), expected.filename());
        assert!(Model::select(board, Some("4.100.211")).is_err());
    }
    Ok(())
}
