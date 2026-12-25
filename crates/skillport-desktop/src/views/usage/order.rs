//! What a table is sorted by, and what a click on a header makes of it.

use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ascending,
    Descending,
}

/// A column a table can be sorted by.
pub trait SortKey: Copy + PartialEq {
    /// The direction its first click gives.
    fn first(self) -> Direction;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order<K> {
    pub key: K,
    pub direction: Direction,
}

impl<K: SortKey> Order<K> {
    pub fn by(key: K) -> Self {
        Self {
            key,
            direction: key.first(),
        }
    }

    /// The order after a click on the header of `key`: the column in use turns
    /// round, any other starts in its own first direction.
    pub fn click(self, key: K) -> Self {
        if self.key != key {
            return Self::by(key);
        }
        Self {
            key,
            direction: match self.direction {
                Direction::Ascending => Direction::Descending,
                Direction::Descending => Direction::Ascending,
            },
        }
    }

    /// `ascending` in the chosen direction. Ties are for the caller to break
    /// after this, so that they look the same both ways round.
    pub fn apply(self, ascending: Ordering) -> Ordering {
        match self.direction {
            Direction::Ascending => ascending,
            Direction::Descending => ascending.reverse(),
        }
    }
}

/// A to Z whatever the case; names that differ in nothing else stay apart.
pub fn by_name(a: &str, b: &str) -> Ordering {
    let lower = |s| str::chars(s).flat_map(char::to_lowercase);
    lower(a).cmp(lower(b)).then_with(|| a.cmp(b))
}

/// `1234567` as `1,234,567`.
pub fn grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Key {
        Name,
        Count,
    }

    impl SortKey for Key {
        fn first(self) -> Direction {
            match self {
                Key::Name => Direction::Ascending,
                Key::Count => Direction::Descending,
            }
        }
    }

    #[test]
    fn every_column_starts_in_its_own_direction_each_time_it_is_chosen() {
        use Direction::{Ascending, Descending};
        let mut order = Order::by(Key::Count);
        let mut seen = vec![(order.key, order.direction)];
        for key in [
            Key::Count,
            Key::Count,
            Key::Count,
            Key::Name,
            Key::Name,
            Key::Count,
        ] {
            order = order.click(key);
            seen.push((order.key, order.direction));
        }
        assert_eq!(
            seen,
            [
                (Key::Count, Descending),
                (Key::Count, Ascending),
                (Key::Count, Descending),
                (Key::Count, Ascending),
                (Key::Name, Ascending),
                (Key::Name, Descending),
                (Key::Count, Descending),
            ]
        );
    }

    #[test]
    fn capitals_do_not_come_before_the_other_names() {
        let mut names = ["beta", "Zeta", "alpha", "Beta", "中文"];
        names.sort_by(|a, b| by_name(a, b));
        assert_eq!(names, ["alpha", "Beta", "beta", "Zeta", "中文"]);
    }

    #[test]
    fn large_numbers_are_grouped_by_thousands() {
        for (n, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (6141, "6,141"),
            (12_345, "12,345"),
            (123_456, "123,456"),
            (1_234_567, "1,234,567"),
            (-1000, "-1,000"),
        ] {
            assert_eq!(grouped(n), text);
        }
    }
}
