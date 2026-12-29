//! Which members the list shows, in what order, and which are chosen.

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
    /// Of any pack, also those that are not shown.
    pub chosen: BTreeSet<Place>,
    /// Every row is chosen.
    pub is_all_chosen: bool,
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
        self.anchor = self.current_row().unwrap_or(0);
        self.check_all();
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

    /// Shows a row in the preview. What is chosen stays.
    pub fn show(&mut self, row: usize) {
        if let Some(&place) = self.rows.get(row) {
            self.current = Some(place);
            self.anchor = row;
        }
    }

    /// Chooses a row, or leaves it out if it was chosen.
    pub fn toggle(&mut self, row: usize) {
        let Some(&place) = self.rows.get(row) else {
            return;
        };
        if !self.chosen.remove(&place) {
            self.chosen.insert(place);
        }
        self.anchor = row;
        self.check_all();
    }

    /// Chooses also the rows from the last one used to this one.
    pub fn choose_to(&mut self, row: usize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let (row, anchor) = (row.min(last), self.anchor.min(last));
        let range = row.min(anchor)..=row.max(anchor);
        self.chosen.extend(&self.rows[range]);
        self.current = Some(self.rows[row]);
        self.check_all();
    }

    /// Chooses every row, or none of them if they all were.
    pub fn toggle_all(&mut self) {
        if self.is_all_chosen {
            for place in &self.rows {
                self.chosen.remove(place);
            }
        } else {
            self.chosen.extend(&self.rows);
        }
        self.check_all();
    }

    fn check_all(&mut self) {
        self.is_all_chosen = !self.rows.is_empty()
            && self.chosen.len() >= self.rows.len()
            && self.rows.iter().all(|place| self.chosen.contains(place));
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
            is_loose: false,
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
        list.show(2);
        assert_eq!(list.current, Some((1, 0)));
        assert!(list.chosen.is_empty());
        list.choose_to(1);
        assert_eq!(list.chosen, BTreeSet::from([(0, 1), (1, 0)]));
        assert_eq!(list.row_after(1), Some(2));
        assert_eq!(list.row_after(9), Some(2));
        assert_eq!(list.row_after(-9), Some(0));
        // To see another file does not change them.
        list.show(0);
        assert_eq!(list.chosen.len(), 2);
        assert!(!list.is_all_chosen);
        list.toggle(0);
        assert!(list.is_all_chosen);
        list.toggle(2);
        assert_eq!(list.chosen, BTreeSet::from([(0, 0), (0, 1)]));
        // What is not shown stays chosen.
        list.category = Some(Category::Picture);
        list.update(&packs);
        assert!(!list.is_all_chosen);
        list.toggle_all();
        assert!(list.is_all_chosen);
        assert_eq!(list.chosen.len(), 3);
        list.toggle_all();
        assert_eq!(list.chosen, BTreeSet::from([(0, 1)]));
        list.toggle(9);
        assert_eq!(list.chosen.len(), 1);
        list.filter = "none".to_owned();
        list.update(&packs);
        list.choose_to(0);
        list.toggle_all();
        assert!(!list.is_all_chosen);
        assert_eq!(list.chosen.len(), 1);
    }
}
