//! What a command tells line by line to a program that runs it: how far it
//! is, and its report on a translation.

use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the lines start with, before the files done and the total.
const PREFIX: &str = "\u{1}progress ";
/// Before the texts translated of a script, all its texts and its name.
const SCRIPT: &str = "\u{1}script ";
/// Before a problem of a translation.
const PROBLEM: &str = "\u{1}problem ";

/// A line read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// The files done and the total.
    Progress(usize, usize),
    Script {
        name: String,
        translated: usize,
        total: usize,
    },
    /// `<where>: <what>`.
    Problem(String),
}

static IS_ON: AtomicBool = AtomicBool::new(false);

/// Commands write these lines in their output from now on.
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

/// How much of a script is translated. Only for a program that runs the
/// command.
pub(crate) fn script(name: &str, translated: usize, total: usize) {
    if is_on() && total > 0 {
        println!("{SCRIPT}{translated} {total} {name}");
    }
}

/// The problems of a translation, which people read in the errors.
pub(crate) fn problems(problems: &[impl Display]) {
    for problem in problems {
        if is_on() {
            println!("{PROBLEM}{}", problem.to_string().replace('\n', " "));
        } else {
            eprintln!("{problem}");
        }
    }
}

/// What a line tells, if it is one of these.
pub fn parse(line: &str) -> Option<Note> {
    if let Some(problem) = line.strip_prefix(PROBLEM) {
        return Some(Note::Problem(problem.to_owned()));
    }
    if let Some(rest) = line.strip_prefix(SCRIPT) {
        let mut parts = rest.splitn(3, ' ');
        return Some(Note::Script {
            translated: parts.next()?.parse().ok()?,
            total: parts.next()?.parse().ok()?,
            name: parts.next()?.to_owned(),
        });
    }
    let (done, total) = line.strip_prefix(PREFIX)?.split_once(' ')?;
    Some(Note::Progress(done.parse().ok()?, total.parse().ok()?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_are_read_back() {
        use super::{Note, parse};
        assert_eq!(parse("\u{1}progress 3 40"), Some(Note::Progress(3, 40)));
        let script = Note::Script {
            name: "a b.po".to_owned(),
            translated: 3,
            total: 40,
        };
        assert_eq!(parse("\u{1}script 3 40 a b.po"), Some(script));
        let problem = Note::Problem("a:3: not a text".to_owned());
        assert_eq!(parse("\u{1}problem a:3: not a text"), Some(problem));
        assert_eq!(super::parse("extracted 3 of 40"), None);
        assert_eq!(super::parse("\u{1}progress x"), None);
    }
}
