//! The pack members a script asks for.
//!
//! Commands name files without an extension; the handler adds it before
//! the pack lookup. This table says which extension and pack each name
//! argument goes to. Engines use it to check that every asset a script can
//! request exists, and `vntools lpp census` to list what is missing and
//! what is never used.
//!
//! Status: the extensions come from FORMATS.md's command table (handler
//! addresses there). `@` means "none" for `load_char` and `play_pchr`'s
//! sound (🔶, from usage). `load_cg_variant` (`A7`) adds `_H`/`_P`/`_HP` to
//! the name depending on its flags; it never appears in the shipped
//! scripts, so only the base name is reported.

use crate::script::{Arg, Op, Script};

/// The pack a member lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PackKind {
    Script,
    Graphic,
    Sound,
}

impl PackKind {
    /// The pack's file name under `PACK\`.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Script => "SCRIPT.DAT",
            Self::Graphic => "GRAPHIC.DAT",
            Self::Sound => "SOUND.DAT",
        }
    }
}

/// A name argument resolved to a pack member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    /// Offset of the instruction in its script.
    pub offset: usize,
    /// The command's opcode.
    pub code: u8,
    /// The name as written in the script.
    pub name: String,
    /// The member name the engine looks up, e.g. `TITLE.CRGB`.
    pub member: String,
    pub pack: PackKind,
}

/// Where a command's name argument at `index` goes: extension and pack.
pub fn target(code: u8, index: usize) -> Option<(&'static str, PackKind)> {
    use PackKind::{Graphic, Script, Sound};
    Some(match (code, index) {
        (0x89, 0) | (0xA5, 5) | (0xC4, 0) => ("ADP4", Sound),
        (0xA1, 0) | (0xA7, 0) => ("CRGB", Graphic),
        (0xA2, 0) => ("BGD", Graphic),
        (0xA3, 1) => ("CHAR", Graphic),
        (0xA5, 0) => ("PCHR", Graphic),
        (0xA8, 1) => ("CANM", Graphic),
        (0xC0, 0) => ("SMFD", Sound),
        (0xF0, 0) | (0xF1, 0) => ("OBJ", Script),
        _ => return None,
    })
}

/// Whether `name` means "no file" for this argument.
fn is_none(code: u8, name: &str) -> bool {
    matches!(code, 0xA3 | 0xA5) && name == "@"
}

/// Every asset `script` can request, in code order.
pub fn asset_refs(script: &Script) -> Vec<AssetRef> {
    let mut refs = Vec::new();
    for instruction in &script.instructions {
        let Op::Command { code, args } = &instruction.op else {
            continue;
        };
        for (index, arg) in args.iter().enumerate() {
            let Arg::Name(name) = arg else { continue };
            let Some((ext, pack)) = target(*code, index) else {
                continue;
            };
            if is_none(*code, name) {
                continue;
            }
            refs.push(AssetRef {
                offset: instruction.offset,
                code: *code,
                name: name.clone(),
                member: format!("{}.{ext}", name.to_ascii_uppercase()),
                pack,
            });
        }
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::COMMANDS;

    #[test]
    fn every_name_argument_has_a_target() {
        for command in COMMANDS {
            for (index, kind) in command.args().enumerate() {
                let is_name = kind == crate::script::ArgKind::Name;
                assert_eq!(
                    target(command.code, index).is_some(),
                    is_name,
                    "{} argument {index}",
                    command.name
                );
            }
        }
    }
}
