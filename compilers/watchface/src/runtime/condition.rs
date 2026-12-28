//! v9 table 8 may select a group on a data change. Its conditions occupy
//! table 10. Require a final unconditional target and exact subscriptions.
use super::{Detail, Directory, u16_at, u32_at};
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Serialize)]
pub(super) struct Case {
    pub condition: Option<u32>,
    pub group: u32,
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

pub(super) fn switch(dir: &Directory<'_>, count: usize, data: &[u8]) -> Result<Detail> {
    ensure!(
        count >= 2 && data.len() == 4 + count * 12,
        "分支数量与记录长度不符"
    );
    let mut cases = Vec::with_capacity(count);
    for (i, row) in data[4..].chunks_exact(12).enumerate() {
        let test = u32_at(row, 0);
        let group = u32_at(row, 8);
        ensure!(
            (test == 0) == (i + 1 == count) && u32_at(row, 4) == 1,
            "条件分支参数或默认目标无效"
        );
        if test != 0 {
            dir.target(test, &[10])?;
        }
        dir.target(group, &[9])?;
        cases.push(Case {
            condition: (test != 0).then_some(test),
            group,
        });
    }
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
