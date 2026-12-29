//! Which members of a pack a command takes.

use std::collections::HashSet;
use std::path::PathBuf;

use clap::Args;

use crate::read_text;

/// The options that choose members.
#[derive(Args)]
pub struct MemberOptions {
    /// Only members whose name contains this text (any case). Where the
    /// extraction keeps a list of its files, they are added to an earlier one.
    #[arg(short, long)]
    filter: Option<String>,
    /// Only the members whose names are in this text file, one per line, as
    /// `list` shows them. Added to an earlier extraction as with --filter.
    #[arg(long, value_name = "FILE")]
    members: Option<PathBuf>,
}

/// The members chosen.
pub struct Members {
    /// In lower case.
    filter: Option<String>,
    names: Option<HashSet<String>>,
}

impl MemberOptions {
    pub fn read(self) -> Result<Members, String> {
        let names = match &self.members {
            Some(path) => {
                let text = read_text(path)?;
                let lines = text.trim_start_matches('\u{feff}').lines();
                let names: HashSet<String> = (lines.filter(|line| !line.is_empty()))
                    .map(str::to_owned)
                    .collect();
                if names.is_empty() {
                    return Err(format!("{}: there are no names", path.display()));
                }
                Some(names)
            }
            None => None,
        };
        Ok(Members {
            filter: self.filter.map(|filter| filter.to_lowercase()),
            names,
        })
    }
}

impl Members {
    #[cfg(test)]
    pub const ALL: Members = Members {
        filter: None,
        names: None,
    };

    #[cfg(test)]
    pub fn containing(filter: Option<&str>) -> Self {
        Members {
            filter: filter.map(str::to_lowercase),
            names: None,
        }
    }

    #[cfg(test)]
    pub fn listing(names: &[&str]) -> Self {
        Members {
            filter: None,
            names: Some(names.iter().map(|&name| name.to_owned()).collect()),
        }
    }

    pub fn is_all(&self) -> bool {
        self.filter.is_none() && self.names.is_none()
    }

    /// Whether a name was given whole, in the list.
    pub fn lists(&self, name: &str) -> bool {
        self.names.is_some() && self.has(name)
    }

    pub fn has(&self, name: &str) -> bool {
        (self.names.as_ref()).is_none_or(|names| names.contains(name))
            && (self.filter.as_ref()).is_none_or(|filter| name.to_lowercase().contains(filter))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_chosen_by_text_and_by_name() {
        let path = std::env::temp_dir().join(format!("vntools-members-{}", std::process::id()));
        let read = |filter: Option<&str>, members| {
            let options = MemberOptions {
                filter: filter.map(str::to_owned),
                members,
            };
            options.read()
        };
        std::fs::write(&path, "\u{feff}a.png\r\n音/B.ogg\n\n").unwrap();
        let listed = read(None, Some(path.clone())).unwrap();
        let both = read(Some("OGG"), Some(path.clone())).unwrap();
        std::fs::write(&path, "\n").unwrap();
        let empty = read(None, Some(path.clone()));
        std::fs::remove_file(&path).unwrap();
        assert!(listed.has("a.png") && listed.has("音/B.ogg"));
        // The names are exact, and an empty line is not one.
        assert!(!listed.has("A.png") && !listed.has("aa.png") && !listed.has(""));
        assert!(both.has("音/B.ogg") && !both.has("a.png"));
        assert!(empty.is_err() && !listed.is_all());
        let all = read(None, None).unwrap();
        assert!(all.is_all() && all.has("x"));
        assert!(Members::containing(Some("B.O")).has("音/b.ogg"));
    }
}
