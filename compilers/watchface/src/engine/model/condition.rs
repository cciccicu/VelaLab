//! Table 10 has two levels. Each level independently chooses AND or OR.
//! Try both outer operators, retaining the cheaper exact representation.
use super::{Comparison, Operator};
use anyhow::{Context, Result};

const ROW_WIDTH: usize = 16;
const MAX_ROWS: usize = 128;

pub(in crate::engine) enum Expression {
    Test(Comparison),
    Join { all: bool, parts: Vec<Self> },
}

impl Expression {
    pub(in crate::engine) fn join(all: bool, mut parts: Vec<Self>) -> Self {
        if parts.len() == 1 {
            parts.pop().unwrap()
        } else {
            Self::Join { all, parts }
        }
    }

    // A join matching the outer operator just appends clauses. A join
    // with the other operator distributes over the accumulated clauses.
    // Bound both dimensions before allocating any Cartesian product.
    fn clauses(&self, outer: bool) -> Option<Vec<Vec<Comparison>>> {
        match self {
            Self::Test(test) => Some(vec![vec![*test]]),
            Self::Join { all, parts } if *all == outer => {
                let mut rows = Vec::new();
                for part in parts {
                    rows.extend(part.clauses(outer)?);
                    if rows.len() > MAX_ROWS {
                        return None;
                    }
                }
                Some(rows)
            }
            Self::Join { parts, .. } => {
                let mut rows = vec![vec![]];
                for part in parts {
                    let rhs = part.clauses(outer)?;
                    let count = rows.len() * rhs.len();
                    if count > MAX_ROWS {
                        return None;
                    }
                    let mut next = Vec::with_capacity(count);
                    for left in &rows {
                        for right in &rhs {
                            if left.len() + right.len() > ROW_WIDTH {
                                return None;
                            }
                            let mut row = left.clone();
                            row.extend_from_slice(right);
                            next.push(row);
                        }
                    }
                    rows = next;
                }
                Some(rows)
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Condition {
    pub all: bool,
    pub terms: Vec<Term>,
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Term {
    pub all: bool,
    pub comparisons: Vec<Comparison>,
}

impl Comparison {
    fn matches(self, x: i32) -> bool {
        match self.op {
            Operator::Equal => x == self.value,
            Operator::Less => x < self.value,
            Operator::AtMost => x <= self.value,
            Operator::Greater => x > self.value,
            Operator::AtLeast => x >= self.value,
        }
    }
}

impl Condition {
    pub(in crate::engine) fn compile(expr: &Expression) -> Result<Self> {
        [false, true]
            .into_iter()
            .filter_map(|all| Self::form(expr, all))
            // A row header and a comparison both cost eight bytes.
            .min_by_key(|c| c.terms.len() + c.comparisons().count())
            .context("条件无法排入固件的两层比较表，每行最多 16 个比较，请拆分条件")
    }

    pub(super) fn check_capacity(&self, limit: usize) -> Result<(), String> {
        let sources: std::collections::HashSet<_> =
            self.comparisons().map(|cmp| cmp.source).collect();
        if self.terms.len() > limit || sources.len() > limit {
            return Err(format!(
                "每个原生条件最多 {limit} 行、{limit} 个数据源，当前为 {} 行、{} 个源",
                self.terms.len(),
                sources.len()
            ));
        }
        Ok(())
    }

    pub(super) fn intersect(&self, other: &Self) -> Option<Self> {
        let as_expression = |c: &Self| {
            Expression::join(
                c.all,
                c.terms
                    .iter()
                    .map(|term| {
                        Expression::join(
                            term.all,
                            term.comparisons
                                .iter()
                                .copied()
                                .map(Expression::Test)
                                .collect(),
                        )
                    })
                    .collect(),
            )
        };
        let both = Expression::join(true, vec![as_expression(self), as_expression(other)]);
        Self::compile(&both).ok()
    }

    fn form(expr: &Expression, all: bool) -> Option<Self> {
        let mut terms: Vec<Term> = Vec::new();
        for comparisons in expr.clauses(all)? {
            // Adjacent singletons may use the outer operator again.
            // This also splits long strings of ANDs or ORs at 16.
            let single = comparisons.len() == 1;
            if single
                && let Some(last) = terms.last_mut()
                && last.all == all
                && last.comparisons.len() < ROW_WIDTH
            {
                last.comparisons.extend(comparisons);
            } else {
                terms.push(Term {
                    all: if single { all } else { !all },
                    comparisons,
                });
            }
        }
        Some(Self { all, terms })
    }

    pub(in crate::engine) fn comparisons(&self) -> impl Iterator<Item = &Comparison> {
        self.terms.iter().flat_map(|term| &term.comparisons)
    }

    pub(super) fn matches(&self, value: impl Fn([u8; 2]) -> i32) -> bool {
        fn combine(all: bool, mut results: impl Iterator<Item = bool>) -> bool {
            if all {
                results.all(|x| x)
            } else {
                results.any(|x| x)
            }
        }
        combine(
            self.all,
            self.terms.iter().map(|term| {
                combine(
                    term.all,
                    term.comparisons
                        .iter()
                        .map(|cmp| cmp.matches(value(cmp.source))),
                )
            }),
        )
    }
}
