//! How far a command is, told line by line to a program that runs it.

use std::sync::atomic::{AtomicBool, Ordering};

/// What the lines start with: `PREFIX`, the files done and the total.
pub const PREFIX: &str = "\u{1}progress ";

static IS_ON: AtomicBool = AtomicBool::new(false);

/// Commands write lines of progress in their output from now on.
pub fn turn_on() {
    IS_ON.store(true, Ordering::Relaxed);
}

pub(crate) fn is_on() -> bool {
    IS_ON.load(Ordering::Relaxed)
}

/// `done` files of `total`. Writes at most some hundreds of lines.
pub(crate) fn report(done: usize, total: usize) {
    if is_on() && (done == total || done % (total / 200).max(1) == 0) {
        println!("{PREFIX}{done} {total}");
    }
}

/// The files done and the total of a line, if it is one of progress.
pub fn parse(line: &str) -> Option<(usize, usize)> {
    let (done, total) = line.strip_prefix(PREFIX)?.split_once(' ')?;
    Some((done.parse().ok()?, total.parse().ok()?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_are_read_back() {
        assert_eq!(super::parse("\u{1}progress 3 40"), Some((3, 40)));
        assert_eq!(super::parse("extracted 3 of 40"), None);
        assert_eq!(super::parse("\u{1}progress x"), None);
    }
}
