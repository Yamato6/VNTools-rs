//! `MAINSYS.INI`: settings, default names, fonts and save labels.
//!
//! Read once at start-up by `Ini_LoadMainSys` (`0x413a30`) through
//! `GetPrivateProfile*`; the file is Shift-JIS. This reader follows that
//! function: which keys it reads, their defaults, and where each value
//! lands.

use encoding_rs::SHIFT_JIS;

/// Number of `ConfigNN` slots (`u16` each, block at `*0x8ebea8`).
pub const CONFIG_SLOTS: usize = 64;

/// `ConfigNN` groups: the `BaseMaxN` key that holds the count, and the
/// first slot.
const CONFIG_GROUPS: [(&str, usize); 5] = [
    ("BaseMax1", 0x00),
    ("BaseMax2", 0x10),
    ("BaseMax3", 0x20),
    ("BaseMax4", 0x30),
    ("BaseMax5", 0x38),
];

/// `[NameData]` slots: 32-byte buffers from `0x8ec2bc`.
pub const NAME_SLOTS: usize = 8;
/// `[FontData]` slots: names from `0x8ebeb8`, weights from `0x8ec3bc`,
/// colours from `0x8c6d20`.
pub const FONT_SLOTS: usize = 32;
/// `[SaveData]` slots: times from `0x8c6fd0` and texts from `0x8c74d0`
/// (64 bytes each), `SaveName0NN`–`SaveName3NN` into `0x8c8470`,
/// `0x8c7f70`, `0x8c81f0` and `0x8c7cf0` (32 bytes each).
pub const SAVE_SLOTS: usize = 20;

/// One `[FontData]` slot: text takes its colour with `{font n}` and its
/// face and weight with `{effect n}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSlot {
    /// `FontNameNN`, e.g. `ＭＳ Ｐゴシック`; empty when missing.
    pub name: String,
    /// `FontSizeNN` (default 400). Despite the key it is a GDI weight:
    /// the shipped values are 400 to 700.
    pub weight: u16,
    /// `FontColorNN` (default `00FFFFFF`), hex digits 2–7 of the string:
    /// `0xRRGGBB` (the glyph routine `0x417090` stores the low byte as the
    /// blue of the screen's BGR pixels).
    pub color: u32,
}

/// The `[SaveData]` labels of one slot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveLabel {
    pub time: String,
    pub text: String,
    /// `SaveName0NN`..`SaveName3NN`: the four `[NameData]` names when it
    /// was saved (family, given, and their readings); the save dialog
    /// shows the first two.
    pub names: [String; 4],
}

/// The parsed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainSys {
    /// `ConfigNN` values by slot (`ConfigNN` is slot NN); unread slots
    /// are 0. Meanings are listed in FORMATS.md.
    pub config: [u16; CONFIG_SLOTS],
    /// `[NameData]` `NameNN`: the hero's family name, given name, and their
    /// readings in kana (`伊能`, `歩`, `いのう`, `あゆむ` by default).
    pub names: Vec<String>,
    pub fonts: Vec<FontSlot>,
    /// `[SaveData]`, `DataMax` slots.
    ///
    /// The engine does not check `Max` and `DataMax`: larger counts write
    /// past its arrays. This reader stops at [`NAME_SLOTS`], [`FONT_SLOTS`]
    /// and [`SAVE_SLOTS`].
    pub saves: Vec<SaveLabel>,
    /// `SaveTime99`: the automatic save.
    pub auto_save_time: String,
}

/// A Shift-JIS INI file, read the way `GetPrivateProfile*` does: section
/// and key names are case-insensitive, the first match wins.
struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    fn parse(data: &[u8]) -> Self {
        let (text, _, _) = SHIFT_JIS.decode(data);
        let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                sections.push((name.trim().to_string(), Vec::new()));
            } else if let (Some((key, value)), Some(section)) =
                (line.split_once('='), sections.last_mut())
            {
                if !key.trim_start().starts_with(';') {
                    section
                        .1
                        .push((key.trim().to_string(), value.trim().to_string()));
                }
            }
        }
        Self { sections }
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(section))
            .flat_map(|(_, keys)| keys)
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    /// `GetPrivateProfileIntA`: leading digits (an optional `-`), the
    /// default only when the key is missing.
    fn int(&self, section: &str, key: &str, default: i32) -> i32 {
        let Some(value) = self.get(section, key) else {
            return default;
        };
        let (negative, digits) = match value.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        let n = digits
            .bytes()
            .take_while(u8::is_ascii_digit)
            .fold(0i32, |n, d| {
                n.wrapping_mul(10).wrapping_add(i32::from(d - b'0'))
            });
        if negative { n.wrapping_neg() } else { n }
    }

    fn string(&self, section: &str, key: &str, default: &str) -> String {
        self.get(section, key).unwrap_or(default).to_string()
    }
}

/// Parses `FontColorNN` like the engine: characters 2..8 as hex digits,
/// without checking them.
fn parse_color(value: &str) -> u32 {
    let bytes = value.as_bytes();
    (2..8).fold(0u32, |acc, i| {
        let c = i32::from(bytes.get(i).map_or(0, |&b| b as i8));
        let digit = if c < i32::from(b':') {
            c - 0x30
        } else if c < i32::from(b'G') {
            c - 0x37
        } else {
            c - 0x57
        };
        acc.wrapping_mul(16).wrapping_add(digit as u32)
    })
}

impl MainSys {
    /// Parses the file's bytes. Missing keys take the engine's defaults,
    /// so this never fails.
    pub fn parse(data: &[u8]) -> Self {
        let ini = Ini::parse(data);

        let mut config = [0u16; CONFIG_SLOTS];
        let read_group = |config: &mut [u16; CONFIG_SLOTS], key: &str, first: usize| {
            let count = ini.int("ConfigData", key, 0).max(0) as usize;
            for (slot, value) in config.iter_mut().enumerate().skip(first).take(count) {
                *value = ini.int("ConfigData", &format!("Config{slot:02}"), 0) as u16;
            }
        };
        for (i, (key, first)) in CONFIG_GROUPS.iter().enumerate() {
            read_group(&mut config, key, *first);
            if i == 2 {
                // Read on its own after the third group, defaulting to 1.
                config[0x21] = ini.int("ConfigData", "Config33", 1) as u16;
            }
        }

        let count = |section: &str, key: &str, slots: usize| {
            (ini.int(section, key, 0).max(0) as usize).min(slots)
        };

        let names = (0..count("NameData", "Max", NAME_SLOTS))
            .map(|i| truncate(ini.string("NameData", &format!("Name{i:02}"), ""), 31))
            .collect();

        let fonts = (0..count("FontData", "Max", FONT_SLOTS))
            .map(|i| FontSlot {
                name: truncate(ini.string("FontData", &format!("FontName{i:02}"), ""), 31),
                weight: ini.int("FontData", &format!("FontSize{i:02}"), 400) as u16,
                color: parse_color(&ini.string(
                    "FontData",
                    &format!("FontColor{i:02}"),
                    "00FFFFFF",
                )),
            })
            .collect();

        let saves = (0..count("SaveData", "DataMax", SAVE_SLOTS))
            .map(|i| SaveLabel {
                time: ini.string("SaveData", &format!("SaveTime{i:02}"), ""),
                text: ini.string("SaveData", &format!("SaveText{i:02}"), ""),
                names: std::array::from_fn(|n| {
                    ini.string("SaveData", &format!("SaveName{n}{i:02}"), "")
                }),
            })
            .collect();

        Self {
            config,
            names,
            fonts,
            saves,
            auto_save_time: ini.string("SaveData", "SaveTime99", ""),
        }
    }
}

/// Keeps at most `max` Shift-JIS bytes (the engine reads into 32-byte
/// buffers), without splitting a character.
fn truncate(text: String, max: usize) -> String {
    let mut len = 0;
    let mut end = 0;
    for (i, c) in text.char_indices() {
        let bytes = if c.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&c) {
            1
        } else {
            2
        };
        if len + bytes > max {
            break;
        }
        len += bytes;
        end = i + c.len_utf8();
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sjis(text: &str) -> Vec<u8> {
        SHIFT_JIS.encode(text).0.into_owned()
    }

    const SAMPLE: &str = "\
;; comment
[ConfigData]
BaseMax1=2
Config00=8
Config01=-1
Config02=99
BaseMax2=1
Config16=1
BaseMax3=1
Config32=7
BaseMax5=1
Config56=1
[NameData]
Max=2
Name00=伊能
Name01=徹
[FontData]
Max=2
FontName00=ＭＳ Ｐゴシック
FontColor00=007090FF
FontSize01=700
[SaveData]
DataMax=1
SaveTime00=1999/11/26
SaveName100=徹
";

    #[test]
    fn reads_like_get_private_profile() {
        let ini = MainSys::parse(&sjis(SAMPLE));
        assert_eq!(&ini.config[..3], &[8, 0xFFFF, 0]);
        assert_eq!(ini.config[16], 1);
        assert_eq!(ini.config[32], 7);
        assert_eq!(ini.config[33], 1, "Config33 defaults to 1");
        assert_eq!(ini.config[56], 1);
        assert_eq!(ini.names, ["伊能", "徹"]);
        assert_eq!(ini.fonts[0].name, "ＭＳ Ｐゴシック");
        assert_eq!(ini.fonts[0].weight, 400);
        assert_eq!(ini.fonts[0].color, 0x7090FF);
        assert_eq!(ini.fonts[1].weight, 700);
        assert_eq!(ini.fonts[1].color, 0xFFFFFF);
        assert_eq!(ini.saves[0].time, "1999/11/26");
        assert_eq!(ini.saves[0].names[1], "徹");
        assert_eq!(ini.auto_save_time, "");
    }

    #[test]
    fn counts_stop_at_the_engine_arrays() {
        let ini = MainSys::parse(
            b"[NameData]\nMax=2000000000\n[FontData]\nMax=99\n[SaveData]\nDataMax=21\n",
        );
        assert_eq!(ini.names.len(), NAME_SLOTS);
        assert_eq!(ini.fonts.len(), FONT_SLOTS);
        assert_eq!(ini.saves.len(), SAVE_SLOTS);
    }

    #[test]
    fn names_fit_the_engine_buffers() {
        assert_eq!(truncate("あ".repeat(20), 31), "あ".repeat(15));
        assert_eq!(truncate("abc".into(), 31), "abc");
    }
}
