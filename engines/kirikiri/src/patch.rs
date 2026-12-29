//! Which packs of a game folder are patches, and which of them load.
//!
//! The engine's `Initialize.tjs` adds the game's own packs, then
//! `patch.xp3`, then `patch2.xp3`, `patch3.xp3`… up to the first number that
//! is missing. A file of a later pack replaces those of the same name.
//! Patches have no folders: files are found by their name alone.

/// The packs of a game folder, from the first loaded to the last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadOrder {
    /// The game's own packs, by name. The game has a fixed order for them.
    pub base: Vec<String>,
    /// `patch.xp3`, `patch2.xp3`…
    pub patches: Vec<String>,
    /// Patches that the game does not load, as a number before theirs is
    /// missing.
    pub ignored: Vec<String>,
    /// The name of a new patch that loads after all the others.
    pub next_patch: String,
}

impl LoadOrder {
    /// From the names of the files of the folder; those that are not
    /// `.xp3` are left out.
    pub fn new<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Self {
        let mut order = LoadOrder::default();
        let mut patches = Vec::new();
        for name in names {
            let name = name.as_ref();
            match patch_number(name) {
                Some(number) => patches.push((number, name.to_owned())),
                None if stem(name).is_some() => order.base.push(name.to_owned()),
                None => {}
            }
        }
        order.base.sort_by_cached_key(|name| name.to_lowercase());
        patches.sort();
        let mut next = 2;
        for (number, name) in patches {
            if number == 1 {
                order.patches.push(name);
            } else if number == next {
                order.patches.push(name);
                next += 1;
            } else {
                order.ignored.push(name);
            }
        }
        order.next_patch = if order.patches.is_empty() {
            "patch.xp3".to_owned()
        } else {
            format!("patch{next}.xp3")
        };
        order
    }
}

fn stem(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    extension.eq_ignore_ascii_case("xp3").then_some(stem)
}

/// 1 for `patch.xp3`, N for `patchN.xp3` from 2 on. Other numbers, and those
/// with zeros before, are not patches to the engine.
pub fn patch_number(name: &str) -> Option<u32> {
    let stem = stem(name)?.to_ascii_lowercase();
    let digits = stem.strip_prefix("patch")?;
    if digits.is_empty() {
        return Some(1);
    }
    let number: u32 = digits.parse().ok()?;
    (number >= 2 && number.to_string() == digits).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_load_up_to_the_first_missing_number() {
        let names = [
            "patch10.xp3",
            "voice.xp3",
            "patch3.xp3",
            "Data.xp3",
            "PATCH2.XP3",
            "patch.xp3",
            "patch5.xp3",
            "patch1.xp3",
            "patch2.txt",
        ];
        let order = LoadOrder::new(names);
        assert_eq!(order.base, ["Data.xp3", "patch1.xp3", "voice.xp3"]);
        assert_eq!(order.patches, ["patch.xp3", "PATCH2.XP3", "patch3.xp3"]);
        assert_eq!(order.ignored, ["patch5.xp3", "patch10.xp3"]);
        assert_eq!(order.next_patch, "patch4.xp3");
    }

    #[test]
    fn a_new_patch_loads_last() {
        let next = |names: &[&str]| LoadOrder::new(names).next_patch;
        assert_eq!(next(&["data.xp3"]), "patch.xp3");
        assert_eq!(next(&["patch.xp3"]), "patch2.xp3");
        // The game takes patch2.xp3 without patch.xp3.
        assert_eq!(next(&["patch2.xp3"]), "patch3.xp3");
        assert_eq!(patch_number("patch+3.xp3"), None);
        assert_eq!(patch_number("patch03.xp3"), None);
    }
}
