//! Optional, offline evidence for selecting a board. The table describes
//! products known to the AP, not which ones have matching peripherals.
use super::profile;
use crate::{Model, firmware::cache, guest::romfs, provision};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct Table {
    product_info: Vec<Product>,
}

#[derive(Deserialize)]
struct Product {
    miwear_model: String,
    device_model: String,
    board_id: BoardIds,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BoardIds {
    One(u8),
    Group(Vec<u8>),
}

impl Product {
    fn matches(&self, name: &str, number: &str, board_id: Option<u8>) -> bool {
        self.miwear_model == name
            && self.device_model == number
            && board_id.is_none_or(|id| match &self.board_id {
                BoardIds::One(value) => *value == id,
                BoardIds::Group(values) => values.contains(&id),
            })
    }
}

fn check(table: &Table, board: &Model) -> Result<()> {
    ensure!(
        table.product_info.iter().any(|product| product.matches(
            board.product,
            board.model_number,
            board.board_id
        )),
        "产品表缺少 {} {} 对应板号 {:?}",
        board.product,
        board.model_number,
        board.board_id
    );
    Ok(())
}

#[test]
fn table_requires_product_number_and_board_in_the_same_record() -> Result<()> {
    let table: Table = serde_json::from_str(
        r#"{"product_info":[
        {"miwear_model":"band","device_model":"A","board_id":[1,2]},
        {"miwear_model":"band","device_model":"B","board_id":3}
    ]}"#,
    )?;
    let has = |name, number, id| {
        table
            .product_info
            .iter()
            .any(|p| p.matches(name, number, id))
    };
    assert!(has("band", "A", Some(2)));
    assert!(has("band", "B", Some(3)));
    assert!(!has("band", "A", Some(3)));
    assert!(!has("bandgl", "A", Some(2)));
    assert!(!has("band", "C", None));
    Ok(())
}

#[test]
#[ignore = "needs all selected original full OTA packages in the firmware cache"]
fn cached_ap_products() -> Result<()> {
    let dir = velalab_paths::firmware_cache()?;
    let files = cache::inventory(&dir)?.files;
    let mut images = BTreeSet::new();
    let mut tables = BTreeSet::new();
    let mut checked = 0;
    let mut total = 0;
    for (name, entry) in &files {
        ensure!(
            entry.state == cache::State::Present,
            "{name}: {:?}",
            entry.state
        );
        let selections = entry.versions.iter().map(|v| Model::select(v.board, Some(v.version))).collect::<Result<Vec<_>>>()?;
        let fw = selections[0].firmware;
        let file = cache::managed::verified_file(&dir.join(name), fw).with_context(|| *name)?;
        let ap = provision::validated_ap(file, &selections).with_context(|| *name)?;
        let image = profile(selections[0].model.board, fw.version)?;
        image.verify(&ap).with_context(|| *name)?;
        images.insert(image.sha256);
        let table = romfs::product_table(&ap)
            .with_context(|| *name)?
            .map(serde_json::from_slice::<Table>)
            .transpose()
            .with_context(|| format!("{name} miwear_product.json"))?;
        for selected in &selections {
            let board = selected.model;
            let target = format!("{}@{}", board.board, selected.firmware.version);
            let binding = profile(board.board, selected.firmware.version)?;
            ensure!(
                selected.firmware.sha256 == fw.sha256 && binding.sha256 == image.sha256,
                "{target} 同名文件对应的完整包或 AP 摘要不一致"
            );
            if let Some(table) = &table {
                check(table, board).with_context(|| target.clone())?;
                checked += 1;
                tables.insert(image.sha256);
                println!("{target} product={}", board.product);
            } else {
                println!("{target} no product table");
            }
            total += 1;
        }
    }
    println!(
        "{} files, {} APs, {} with tables, {checked}/{total} selections checked against tables",
        files.len(),
        images.len(),
        tables.len()
    );
    Ok(())
}
