use super::*;

pub(super) const PRESET: Model = Model {
    board: "q66",
    sensors: SensorSet::IMU,
    name: "小米手环 11",
    model_number: "M2616B1",
    astrobox_id: "xmb11",
    product: "miwear.watch.q66cn",
    versions: &[
        catalog::Q66_4_100_179,
        catalog::Q66_4_100_211,
        catalog::Q66_4_100_230,
        catalog::Q66_4_100_215,
        catalog::Q66_4_100_188,
        catalog::Q66_4_100_177,
        catalog::Q66_4_100_155,
        catalog::Q66_4_100_139,
    ],
    platform: Platform::Bes,
    xring: None,
    chip: "best1503",
    screen: [212, 520],
    shape: ScreenShape::Pill,
    corner_radius: 104,
    uart: 1,
    buttons: &[],
    crown: false,
    wake: WakeMethod::Tap,
    board_id: Some(2),
    storage: Storage::Resource { pages: 65536 },
    factory: Factory::LittleFs {
        offset: 32256 * 512,
        persist_board_id: true,
    },
    firmware_files: &["vela_ap.bin"],
    boot_seconds: boot_limit(60),
    tcg: Tcg::Parallel,
    experimental: false,
};

#[test]
fn mainland_packages_do_not_select_the_factory_identity() -> anyhow::Result<()> {
    let regular = Model::find("q66")?;
    let nfc = Model::find("q66nfc")?;
    assert_ne!(regular.board_id, nfc.board_id);
    assert_ne!(regular.product, nfc.product);
    assert_eq!(regular.versions[0].version, "4.100.179");
    assert_eq!(nfc.versions[0].version, "4.100.211");
    assert_eq!(regular.versions.len(), nfc.versions.len());
    for fw in regular.versions {
        let other = Model::select("q66nfc", Some(fw.version))?;
        assert_eq!(fw.sha256, other.firmware.sha256);
        assert_eq!(fw.filename(), other.firmware.filename());
        assert_eq!(other.model.board_id, nfc.board_id);
    }
    assert!(Model::select("q66", Some("4.200.086")).is_err());
    Ok(())
}
