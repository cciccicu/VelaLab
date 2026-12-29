//! Watchface resource targets, including two compile-only layouts (M67/N65).
//! One resource can cover multiple firmware variants and emulator presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Bes,
    Xring,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub id: &'static str,
    pub name: &'static str,
    pub platform: Platform,
    pub model_numbers: &'static [&'static str],
}
pub static TARGETS: &[Target] = &[
    Target {
        id: "xmb10",
        name: "Xiaomi Smart Band 10",
        platform: Platform::Bes,
        model_numbers: &["M2457B1"],
    },
    Target {
        id: "xmb10nfc",
        name: "Xiaomi Smart Band 10 NFC",
        platform: Platform::Bes,
        model_numbers: &["M2456B1"],
    },
    Target {
        id: "xmb10p",
        name: "Xiaomi Smart Band 10 Pro",
        platform: Platform::Bes,
        model_numbers: &["M2551B1", "M2553B1"],
    },
    Target {
        id: "xmb11",
        name: "Xiaomi Smart Band 11",
        platform: Platform::Bes,
        model_numbers: &["M2616B1"],
    },
    Target {
        id: "xmb11nfc",
        name: "Xiaomi Smart Band 11 NFC",
        platform: Platform::Bes,
        model_numbers: &["M2617B1"],
    },
    Target {
        id: "xmb8p",
        name: "Xiaomi Smart Band 8 Pro",
        platform: Platform::Bes,
        model_numbers: &["M2303B1", "M2333B1"],
    },
    Target {
        id: "xmb9",
        name: "Xiaomi Smart Band 9",
        platform: Platform::Bes,
        model_numbers: &["M2345B1", "M2346B1"],
    },
    Target {
        id: "xmb9p",
        name: "Xiaomi Smart Band 9 Pro",
        platform: Platform::Bes,
        model_numbers: &["M2401B1", "M2402B1"],
    },
    Target {
        id: "xmrw4",
        name: "REDMI Watch 4",
        platform: Platform::Bes,
        model_numbers: &["M2314W1", "M2315W1"],
    },
    Target {
        id: "xmrw5",
        name: "REDMI Watch 5",
        platform: Platform::Bes,
        model_numbers: &["M2427W1"],
    },
    Target {
        id: "xmrw5xring",
        name: "REDMI Watch 5 eSIM",
        platform: Platform::Xring,
        model_numbers: &["M2428W1"],
    },
    Target {
        id: "xmrw6",
        name: "REDMI Watch 6",
        platform: Platform::Bes,
        model_numbers: &["M2523W1"],
    },
    Target {
        id: "xmws3",
        name: "Xiaomi Watch S3 系列",
        platform: Platform::Bes,
        model_numbers: &["M2313W1", "M2311W1", "M2323W1"],
    },
    Target {
        id: "xmws4",
        name: "Xiaomi Watch S4 系列",
        platform: Platform::Bes,
        model_numbers: &["M2425W1", "M2424W1", "M2312W1"],
    },
    Target {
        id: "xmws441",
        name: "Xiaomi Watch S4 41mm",
        platform: Platform::Bes,
        model_numbers: &["M2502W1"],
    },
    Target {
        id: "xmws4xring",
        name: "Xiaomi Watch S4 15周年纪念版",
        platform: Platform::Xring,
        model_numbers: &["M2426W1"],
    },
    Target {
        id: "xmws5",
        name: "Xiaomi Watch S5 系列",
        platform: Platform::Bes,
        model_numbers: &["M2530W1", "M2517W1"],
    },
    Target {
        id: "xmws541",
        name: "Xiaomi Watch S5 41mm",
        platform: Platform::Bes,
        model_numbers: &["M2606W1", "M2607W1"],
    },
];

pub fn by_id(id: &str) -> Option<&'static Target> {
    TARGETS.iter().find(|target| target.id == id)
}

pub fn by_model_number(number: &str) -> Option<&'static Target> {
    TARGETS
        .iter()
        .find(|target| target.model_numbers.contains(&number))
}
