use anyhow::Result;
use emulator::{Model, ScreenShape};
use serde_json::json;

fn canopus(model: &Model) -> String {
    let support = model.canopus_support();
    if !support.supported {
        return "不支持".into();
    }
    let versions = support.versions.join(", ");
    if support.default_supported {
        format!("支持 {versions}")
    } else {
        format!("默认不支持，仅支持 {versions}")
    }
}

pub(super) fn show(id: Option<&str>, details: bool, as_json: bool) -> Result<()> {
    let selected = id.map(Model::resolve).transpose()?;
    let models: Vec<_> = match selected {
        Some(m) => vec![m],
        None => Model::presets(details).collect(),
    };
    let expand = selected.is_some() || details;
    if as_json {
        let rows: Vec<_> = models.iter().map(|m| {
            let mut row = json!({
                "model": m.board, "model_name": m.name, "default_version": m.versions[0].version,
                "canopus": m.canopus_support(),
                "screen": m.screen, "variant_count": m.variants().count(),
                "experimental": m.experimental, "astrobox_id": (!m.astrobox_id.is_empty()).then_some(m.astrobox_id),
                "local_firmware_only": m.requires_local_firmware(),
            });
            if expand {
                row["primary"] = json!(m.variant().primary);
                row["alias"] = json!(m.alias());
                row["shape"] = json!(m.shape);
                row["corner_radius"] = json!(m.corner_radius);
                row["versions"] = json!(m.versions.iter().map(|f| f.version).collect::<Vec<_>>());
                row["quick_app_notes"] = json!(m.quick_app_notes());
            }
            if selected.is_some() {
                row["variants"] = json!(m.variants().map(|v| json!({
                    "model": v.board, "variant": v.variant().label,
                    "default_version": v.versions[0].version, "canopus": v.canopus_support(),
                })).collect::<Vec<_>>());
            }
            if details {
                row["downloads"] = json!(if m.requires_local_firmware() {
                    std::collections::BTreeMap::new()
                } else {
                    m.versions.iter().map(|f| (f.version, f.url))
                        .collect::<std::collections::BTreeMap<_, _>>()
                });
            }
            row
        }).collect();
        return crate::json(&rows);
    }

    let mut headers = vec!["板型", "设备", "AstroBox ID", "屏幕", "变体数"];
    if expand {
        headers.extend(["标准版", "可用别名", "固件（首项为默认）"]);
    } else {
        headers.push("默认固件");
    }
    headers.push("Canopus");
    let rows = models
        .iter()
        .map(|m| {
            let mut screen = format!("{}×{}", m.screen[0], m.screen[1]);
            if expand {
                let shape = match m.shape {
                    ScreenShape::Pill => "胶囊",
                    ScreenShape::RoundedRect => "圆角矩形",
                    ScreenShape::Round => "圆形",
                };
                screen.push_str(&format!(" {shape} R{}", m.corner_radius));
            }
            let mut row = vec![
                m.board.into(),
                format!("{}{}", m.name, if m.experimental { "（实验）" } else { "" }),
                if m.astrobox_id.is_empty() {
                    "—"
                } else {
                    m.astrobox_id
                }
                .into(),
                screen,
                m.variants().count().to_string(),
            ];
            if expand {
                row.push(m.variant().primary.into());
                row.push(m.alias().unwrap_or("—").into());
                row.push(
                    m.versions
                        .iter()
                        .map(|v| v.version)
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            } else {
                row.push(m.versions[0].version.into());
            }
            row.push(canopus(m));
            row
        })
        .collect();
    crate::table(&headers, rows)?;
    for m in models {
        if expand {
            for (version, note) in m.quick_app_notes() {
                println!("{}@{version}  {note}", m.board);
            }
        }
        if details {
            if m.requires_local_firmware() {
                for f in m.versions {
                    println!("{}@{}  仅支持本地导入全量固件", m.board, f.version);
                }
            } else {
                for f in m.versions {
                    println!("{}@{}  {}", m.board, f.version, f.url);
                }
            }
        }
    }
    if let Some(m) = selected {
        println!();
        crate::table(
            &["同系列板型", "设备版本", "默认固件", "Canopus"],
            m.variants()
                .map(|v| {
                    vec![
                        v.board.into(),
                        v.variant().label.into(),
                        v.versions[0].version.into(),
                        canopus(v),
                    ]
                })
                .collect(),
        )?;
    }
    Ok(())
}
