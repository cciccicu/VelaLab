//! v9 table 8 may select a group on a data change. Its conditions occupy
//! table 10. Require a final unconditional target and exact subscriptions.
use super::{Detail, Directory, u16_at, u32_at};
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Serialize)]
pub(super) struct Case {
    pub condition: Option<u32>,
    pub mode: u16,
    pub groups: Vec<u32>,
}

#[derive(Debug, Serialize)]
pub(super) struct Term {
    all: bool,
    comparisons: Vec<Comparison>,
}

#[derive(Debug, Serialize)]
struct Comparison {
    source: String,
    operator: &'static str,
    value: i32,
}

/// On N62, realloc_record_slot_data also measures a second span from
/// the low halfwords at 8, 16, ... 8n. It starts at 12 bytes and needs
/// at least one more byte before reading the last halfword. Reserve whole
/// words, leaving every real ID and the decoded panel list unchanged.
/// Call only for a complete switch with at least one panel per branch.
pub(crate) fn slot_storage_len(data: &[u8]) -> usize {
    let count = usize::from(u16_at(data, 0));
    let mut span = 12;
    for i in 1..=count {
        let words = usize::from(u16_at(data, 8 * i));
        span += 4 * words.max(usize::from(i == count));
    }
    data.len().max(span)
}

pub(super) fn switch(dir: &Directory<'_>, count: usize, data: &[u8]) -> Result<Detail> {
    ensure!(count >= 2, "条件组至少需要两个分支");
    let mut cases = Vec::with_capacity(count);
    let mut cursor = 4;
    for i in 0..count {
        ensure!(cursor + 8 <= data.len(), "条件分支头被截断");
        let test = u32_at(data, cursor);
        let n = usize::from(u16_at(data, cursor + 4));
        let mode = u16_at(data, cursor + 6);
        cursor += 8;
        ensure!(
            (test == 0) == (i + 1 == count)
                && (1..=128).contains(&n)
                && mode <= 2
                && cursor + 4 * n <= data.len(),
            "条件分支参数或默认目标无效"
        );
        if test != 0 {
            dir.target(test, &[10])?;
        }
        let mut groups = Vec::with_capacity(n);
        for _ in 0..n {
            let id = u32_at(data, cursor);
            dir.target(id, &[9])?;
            groups.push(id);
            cursor += 4;
        }
        cases.push(Case {
            condition: (test != 0).then_some(test),
            mode,
            groups,
        });
    }
    ensure!(
        cursor == data.len()
            || (data.len() == slot_storage_len(&data[..cursor])
                && data[cursor..].iter().all(|&b| b == 0)),
        "分支数量与记录长度不符"
    );
    Ok(Detail::Switch { cases })
}

pub(super) fn read(data: &[u8]) -> Result<Detail> {
    ensure!(data.len() >= 8, "条件头被截断");
    let sources = u16_at(data, 2) as usize;
    let count = u32_at(data, 4) as usize;
    let mut cursor = 8 + sources * 2;
    ensure!(
        u16_at(data, 0) <= 1
            && (1..=256).contains(&sources)
            && (1..=256).contains(&count)
            && cursor <= data.len(),
        "条件组数或数据源数无效"
    );
    let declared: HashSet<_> = data[8..cursor]
        .chunks_exact(2)
        .map(|s| u16_at(s, 0))
        .collect();
    ensure!(
        declared.len() == sources && !declared.contains(&0),
        "条件订阅重复或为空"
    );
    let mut seen = HashSet::new();
    let mut terms = Vec::with_capacity(count);
    for _ in 0..count {
        ensure!(cursor + 8 <= data.len(), "条件项头被截断");
        let mode = u16_at(data, cursor);
        let n = u16_at(data, cursor + 2) as usize;
        ensure!(
            mode <= 1
                && u32_at(data, cursor + 4) == 0
                && (1..=256).contains(&n)
                && cursor + 8 + 8 * n <= data.len(),
            "条件项类型或长度无效"
        );
        cursor += 8;
        let mut comparisons = Vec::with_capacity(n);
        for row in data[cursor..cursor + n * 8].chunks_exact(8) {
            let operator = match u16_at(row, 0) {
                0 => "==",
                1 => ">",
                2 => ">=",
                3 => "<",
                4 => "<=",
                code => bail!("条件比较运算 {code} 未知"),
            };
            seen.insert(u16_at(row, 2));
            comparisons.push(Comparison {
                source: format!("{:02X}{:02X}", row[2], row[3]),
                operator,
                value: u32_at(row, 4) as i32,
            });
        }
        cursor += n * 8;
        terms.push(Term {
            all: mode == 1,
            comparisons,
        });
    }
    ensure!(
        cursor == data.len() && seen == declared,
        "条件长度或订阅数据源与比较式不符"
    );
    Ok(Detail::Condition {
        all: u16_at(data, 0) == 1,
        terms,
    })
}
