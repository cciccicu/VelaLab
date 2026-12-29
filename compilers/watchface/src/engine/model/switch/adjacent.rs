//! Adjacent panels can release a shared subscription together. For
//! different predicates the first matching pair must win, including
//! either side's default. Keep the original child order and positions.
use super::{
    Arm, Branch, GroupStyle, Kind, Page, PanelRole, Subscriptions, Widget, fits, reading,
    same_sequence, validate,
};
use crate::{engine::model::subscriptions::shared_displays, sources, typography::Overflow};
use anyhow::{Context, Result, bail};
use std::collections::BTreeSet;

fn restartable(w: &Widget) -> bool {
    match &w.kind {
        Kind::Group { children, .. } => children.iter().all(restartable),
        Kind::Animation(_) | Kind::Entry(_) => false,
        Kind::SystemText(label) => !matches!(
            label.overflow,
            Some(Overflow::Scroll | Overflow::ScrollCircular)
        ),
        _ => true,
    }
}

// If each card already keeps its shared readings in the same place, leave
// the two switches independent. A second trigger could otherwise prevent
// a battery-driven card from sampling its own value.
fn independent(left: &[Widget], right: &[Widget]) -> bool {
    let shared = shared_displays(left, right);
    let pinned = |w: &&Widget| reading(w, &shared).is_some();
    let stable = |arms: &[Widget]| {
        let (_, first) = arms[0].kind.branch().unwrap();
        arms[1..].iter().all(|panel| {
            let (_, items) = panel.kind.branch().unwrap();
            same_sequence(first.iter().filter(pinned), items.iter().filter(pinned))
        })
    };
    stable(left) && stable(right)
}

// A pair of tests on the same clock field often has very few reachable
// outcomes. Evaluate just that bounded integer domain, keeping the
// original priority order and always reserving a default entry.
fn clock_pairs(left: &[Arm<'_>], right: &[Arm<'_>]) -> Option<BTreeSet<(usize, usize)>> {
    let mut fields = left
        .iter()
        .chain(right)
        .filter_map(|a| a.test)
        .flat_map(|t| t.comparisons())
        .map(|c| c.source);
    let field = fields.next()?;
    if !sources::clock(field) || fields.any(|code| code != field) {
        return None;
    }
    let last = sources::last_index(field)?;
    let mut pairs = BTreeSet::from([(left.len() - 1, right.len() - 1)]);
    for value in 0..=last {
        let first = |arms: &[Arm<'_>]| {
            arms.iter().position(|arm| {
                arm.test
                    .is_none_or(|test| test.matches(|_| i32::from(value)))
            })
        };
        pairs.insert((first(left)?, first(right)?));
    }
    // An unreachable user branch still has to pass backend validation.
    if (0..left.len()).any(|i| !pairs.iter().any(|p| p.0 == i))
        || (0..right.len()).any(|i| !pairs.iter().any(|p| p.1 == i))
    {
        return None;
    }
    Some(pairs)
}

struct Pair {
    left: usize,
    right: usize,
    branch: Branch,
}

// With A/else next to B/else, try A&&B, A, B, else in that
// order. No negation is required, including for a missing reading.
fn pairs(left: &[Arm<'_>], right: &[Arm<'_>], limit: usize) -> Option<Vec<Pair>> {
    let reachable = clock_pairs(left, right);
    let count = reachable
        .as_ref()
        .map_or(left.len() * right.len(), BTreeSet::len);
    if count > limit {
        return None;
    }
    let mut result = Vec::with_capacity(count);
    for (i, a) in left.iter().enumerate() {
        for (j, b) in right.iter().enumerate() {
            if reachable.as_ref().is_some_and(|set| !set.contains(&(i, j))) {
                continue;
            }
            let branch = match (a.test, b.test) {
                (Some(x), Some(y)) => {
                    let both = x.intersect(y)?;
                    both.check_capacity(limit).ok()?;
                    Branch::When(both)
                }
                (Some(c), None) | (None, Some(c)) => Branch::When(c.clone()),
                (None, None) => Branch::Otherwise,
            };
            result.push(Pair {
                left: i,
                right: j,
                branch,
            });
        }
    }
    Some(result)
}

fn append(left: &mut Widget, right: Widget, test: Option<Branch>) -> Result<()> {
    let (
        Kind::Group {
            style: GroupStyle::Panel(panel),
            children: l,
        },
        Kind::Group { children: r, .. },
    ) = (&mut left.kind, right.kind)
    else {
        bail!("{} 需要条件分支", left.location);
    };
    if let Some(branch) = test {
        panel.role = PanelRole::Branch(branch);
    }
    left.size = (left.size.0.max(right.size.0), left.size.1.max(right.size.1));
    l.extend(r);
    Ok(())
}

impl Page {
    pub(super) fn join_adjacent(
        &mut self,
        a: &mut Widget,
        b: &mut Widget,
        page: &Subscriptions,
        capacity: usize,
    ) -> Result<bool> {
        if !a.kind.is_switch() || !(page.shares_sample(a) || page.shares_sample(b)) {
            return Ok(false);
        }
        let (
            Kind::Group {
                children: first, ..
            },
            Kind::Group { children: next, .. },
        ) = (&mut a.kind, &mut b.kind)
        else {
            return Ok(false);
        };
        let arms = Arm::collect(first)?;
        let other = Arm::collect(next)?;
        // Never reset cycle counters or consume a slot's layer fallback.
        if arms.len() != first.len()
            || other.len() != next.len()
            || fits(&arms, capacity).is_err()
            || fits(&other, capacity).is_err()
        {
            return Ok(false);
        }
        validate(&arms).with_context(|| a.location.clone())?;
        validate(&other).with_context(|| b.location.clone())?;
        let plan = if arms.iter().map(|a| a.test).eq(other.iter().map(|a| a.test)) {
            None
        } else {
            if independent(first, next) || !first.iter().chain(next.iter()).all(restartable) {
                return Ok(false);
            }
            let Some(rows) = pairs(&arms, &other, capacity) else {
                return Ok(false);
            };
            Some(rows)
        };

        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        let delta = |u: i16, v: i16| (i32::from(u) - i32::from(x), i32::from(v) - i32::from(y));
        // Move once before copying so even a flex panel keeps its own box.
        for (list, offset) in [
            (&mut *first, delta(a.x, a.y)),
            (&mut *next, delta(b.x, b.y)),
        ] {
            for w in list {
                self.move_contents(w, offset)
                    .with_context(|| w.location.clone())?;
            }
        }
        if let Some(plan) = plan {
            let mut joined = Vec::with_capacity(plan.len());
            for pair in plan {
                let mut row = first[pair.left].clone();
                append(&mut row, next[pair.right].clone(), Some(pair.branch))?;
                joined.push(row);
            }
            *first = joined;
        } else {
            for (left, right) in first.iter_mut().zip(next.drain(..)) {
                append(left, right, None)?;
            }
        }
        (a.x, a.y) = (x, y);
        Ok(true)
    }
}
