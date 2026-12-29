//! Which members the list shows, in what order, and which are chosen.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::browse::Category;
use crate::worker::PackInfo;

/// A member, by the number of its pack and its own.
pub type Place = (usize, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// As the pack has them.
    #[default]
    Pack,
    Name,
    Size,
}

#[derive(Default)]
pub struct List {
    /// All of them if `None`.
    pub pack: Option<usize>,
    pub category: Option<Category>,
    pub filter: String,
    pub order: Order,
    pub reversed: bool,
    /// What is shown.
    pub rows: Vec<Place>,
    /// Of the packs shown that match the filter, by category.
    pub counts: [usize; Category::ALL.len()],
    pub chosen: BTreeSet<Place>,
    /// The one in the preview.
    pub current: Option<Place>,
    /// Where a range of rows starts.
    anchor: usize,
}

impl List {
    pub fn update(&mut self, packs: &[PackInfo]) {
        let filter = self.filter.trim().to_lowercase();
        self.rows.clear();
        self.counts = Default::default();
        for (p, pack) in packs.iter().enumerate() {
            if self.pack.is_some_and(|wanted| wanted != p) {
                continue;
            }
            for (m, member) in pack.members.iter().enumerate() {
                if !filter.is_empty() && !member.name.to_lowercase().contains(&filter) {
                    continue;
                }
                self.counts[member.category as usize] += 1;
                if self.category.is_none_or(|c| c == member.category) {
                    self.rows.push((p, m));
                }
            }
        }
        let member = |&(p, m): &Place| &packs[p].members[m];
        match self.order {
            Order::Pack => {}
            Order::Name => self
                .rows
                .sort_by_cached_key(|at| member(at).name.to_lowercase()),
            Order::Size => self.rows.sort_by_key(|at| member(at).size),
        }
        if self.reversed {
            self.rows.reverse();
        }
        let rows: BTreeSet<Place> = self.rows.iter().copied().collect();
        self.chosen.retain(|place| rows.contains(place));
        self.anchor = self.current_row().unwrap_or(0);
    }

    /// Asks for an order, or for its reverse, and then for the pack's again.
    pub fn sort_by(&mut self, order: Order) {
        if self.order != order {
            (self.order, self.reversed) = (order, false);
        } else if !self.reversed {
            self.reversed = true;
        } else {
            (self.order, self.reversed) = (Order::Pack, false);
        }
    }

    pub fn current_row(&self) -> Option<usize> {
        let current = self.current?;
        self.rows.iter().position(|&place| place == current)
    }

    /// A click on a row: alone, added to the others, or up to it.
    pub fn choose(&mut self, row: usize, add: bool, range: bool) {
        let Some(&place) = self.rows.get(row) else {
            return;
        };
        if range {
            let (from, to) = match self.anchor.cmp(&row) {
                Ordering::Greater => (row, self.anchor),
                _ => (self.anchor, row),
            };
            if !add {
                self.chosen.clear();
            }
            let to = to.min(self.rows.len() - 1);
            self.chosen.extend(&self.rows[from.min(to)..=to]);
        } else {
            if !add {
                self.chosen.clear();
                self.chosen.insert(place);
            } else if !self.chosen.remove(&place) {
                self.chosen.insert(place);
            }
            self.anchor = row;
        }
        self.current = Some(place);
    }

    pub fn choose_all(&mut self) {
        self.chosen = self.rows.iter().copied().collect();
    }

    /// The row some places away from the current one.
    pub fn row_after(&self, steps: isize) -> Option<usize> {
        let last = self.rows.len().checked_sub(1)?;
        Some(match self.current_row() {
            Some(row) => row.saturating_add_signed(steps).min(last),
            None => 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Member;

    fn packs() -> Vec<PackInfo> {
        let pack = |name: &str, members: &[(&str, u64, Category)]| PackInfo {
            name: name.to_owned(),
            path: name.into(),
            members: (members.iter())
                .map(|&(name, size, category)| Member {
                    name: name.to_owned(),
                    size,
                    category,
                })
                .collect(),
        };
        vec![
            pack(
                "a",
                &[
                    ("Zed.png", 5, Category::Picture),
                    ("abc.ogg", 9, Category::Sound),
                ],
            ),
            pack("b", &[("bed.png", 7, Category::Picture)]),
        ]
    }

    #[test]
    fn rows_are_filtered_and_sorted() {
        let packs = packs();
        let mut list = List::default();
        list.update(&packs);
        assert_eq!(list.rows, [(0, 0), (0, 1), (1, 0)]);
        list.filter = "ED".to_owned();
        list.sort_by(Order::Name);
        list.update(&packs);
        assert_eq!(list.rows, [(1, 0), (0, 0)]);
        assert_eq!(list.counts, [2, 0, 0, 0, 0]);
        list.filter.clear();
        list.sort_by(Order::Size);
        list.sort_by(Order::Size);
        list.update(&packs);
        assert_eq!(list.rows, [(0, 1), (1, 0), (0, 0)]);
        // The counts are of every category, so that its tab can be chosen.
        list.category = Some(Category::Sound);
        list.update(&packs);
        assert_eq!(list.rows, [(0, 1)]);
        assert_eq!(list.counts, [2, 1, 0, 0, 0]);
        list.sort_by(Order::Size);
        assert_eq!(list.order, Order::Pack);
    }

    #[test]
    fn rows_are_chosen() {
        let packs = packs();
        let mut list = List::default();
        list.update(&packs);
        list.choose(2, false, false);
        list.choose(0, false, true);
        assert_eq!(list.chosen.len(), 3);
        assert_eq!(list.current, Some((0, 0)));
        list.choose(1, true, false);
        assert_eq!(list.chosen.len(), 2);
        list.choose(1, false, false);
        assert_eq!(list.row_after(1), Some(2));
        assert_eq!(list.row_after(9), Some(2));
        assert_eq!(list.row_after(-9), Some(0));
        // What is not shown is not chosen.
        list.category = Some(Category::Picture);
        list.update(&packs);
        assert!(list.chosen.is_empty());
        list.choose(9, false, false);
        assert!(list.chosen.is_empty());
    }
}
