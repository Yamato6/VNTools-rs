//! The stage tables of マジカル★ユニティー, read from its game module
//! `module\M-UNITY.sdll`.
//!
//! The game has no scripts: each stage is a table of commands in the
//! module's `.data` (play music, scenes of spoken lines, quiz battles,
//! movies, voices). [`GameModule::read`] follows the tables from
//! [`STAGE_TABLES`] the way `Stage_Run` does and returns them as data. The
//! layouts are in `FORMATS.md`, "The game module (`M-UNITY.sdll`)".
//!
//! Only the shipped build is known (PE timestamp [`TIMESTAMP`]); any other
//! build is refused, since the table address would not hold.

use thiserror::Error;

/// PE timestamp of the shipped `M-UNITY.sdll` (2003-12-17).
pub const TIMESTAMP: u32 = 0x3fe0_9b2d;
/// Address of the (unused) table 0; stage `n` is at `STAGE_TABLES + 20·n`.
pub const STAGE_TABLES: u32 = 0x1001_be34;
/// Stages 1 … 5.
pub const STAGES: usize = 5;
/// Voices of a battle, in the order the game plays them.
pub const BATTLE_VOICES: [&str; 7] = [
    "appears",
    "question",
    "hurry",
    "hit",
    "player hit",
    "player out of lives",
    "defeated",
];
/// Sound effects of a battle.
pub const BATTLE_SOUNDS: [&str; 3] = ["appears", "player hit", "defeated"];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StagesError {
    #[error("not a PE32 module")]
    NotPe,
    #[error("module timestamp {0:#010x}, not the known M-UNITY.sdll build")]
    UnknownBuild(u32),
    #[error("address {0:#010x} is outside the module")]
    Outside(u32),
    #[error("null {what} at {at:#010x}")]
    Null { what: &'static str, at: u32 },
    #[error("stage {stage}: {count} commands")]
    BadCount { stage: usize, count: i32 },
    #[error("scene at {at:#010x}: {count} lines")]
    BadLines { at: u32, count: i32 },
    #[error("stage {stage}, command {index}: unknown code {code}")]
    UnknownCode {
        stage: usize,
        index: usize,
        code: u32,
    },
    #[error("stage {stage}: time-over command {index} of {count}")]
    BadTimeOver {
        stage: usize,
        index: i32,
        count: usize,
    },
}

/// One spoken line of a scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Speaker as shown, e.g. `【クリス】`.
    pub speaker: String,
    pub text: String,
    /// Addresses of the speaker's and the text's strings in the module:
    /// what the translations are keyed by (`unity_text`).
    pub speaker_address: u32,
    pub text_address: u32,
    /// `SOUND/VOICE/<name>.ogg`.
    pub voice: Option<String>,
    /// The sprite's mouth follows the voice.
    pub lip_sync: bool,
    /// `SOUND/SE/%03d.ogg`.
    pub sound: Option<u32>,
}

/// Lines over a sprite and background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    /// `GRAPHIC/CHR/<name>.CHR`.
    pub sprite: Option<String>,
    /// `GRAPHIC/BG/<name>.BGD`.
    pub background: Option<String>,
    pub lines: Vec<Line>,
}

/// A quiz battle against one enemy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battle {
    /// `GRAPHIC/MANPU/<name>.MANP`.
    pub enemy: String,
    /// Shadow kind, see [`Battle::shadow_sprite`].
    pub shadow: i32,
    pub shadow_x: i32,
    pub shadow_y: i32,
    /// Right answers needed.
    pub hit_points: u32,
    pub seconds_per_question: u32,
    /// In the order of [`BATTLE_VOICES`].
    pub voices: [Option<String>; 7],
    /// In the order of [`BATTLE_SOUNDS`].
    pub sounds: [Option<u32>; 3],
}

impl Battle {
    /// The shadow sprite, `GRAPHIC/CHR/<name>.CHR`.
    pub fn shadow_sprite(&self) -> Option<&'static str> {
        match self.shadow {
            0 => Some("kagezako"),
            1 => Some("kageboss"),
            3 => Some("kagebos3"),
            _ => None,
        }
    }
}

/// One command of a stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Code 1: music (`SOUND/BGM/<name>.ogg`, after `BGM/INTORO/<name>.ogg`
    /// if there is one) and the stage clock.
    Music { name: String, seconds: u32 },
    /// Code 2 (timed: the stage clock runs) or 3 (untimed).
    Scene { timed: bool, scene: Scene },
    /// Code 4.
    Battle(Battle),
    /// Code 5: full-screen `MOVIE\<name>.avi`.
    Movie(String),
    /// Code 6: boss movie on a layer behind the HUD.
    BossMovie { name: String, sound: Option<u32> },
    /// Code 7: a voice, waited for.
    Voice(String),
}

/// One stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// `GRAPHIC/BG/<name>.BGD`.
    pub background: Option<String>,
    pub commands: Vec<Command>,
    /// The command whose time-over plays [`Stage::time_over_scene`].
    pub time_over_command: Option<usize>,
    pub time_over_scene: Option<Scene>,
}

impl Stage {
    /// Every scene of the stage, the time-over scene last.
    pub fn scenes(&self) -> impl Iterator<Item = &Scene> {
        self.commands
            .iter()
            .filter_map(|c| match c {
                Command::Scene { scene, .. } => Some(scene),
                _ => None,
            })
            .chain(self.time_over_scene.as_ref())
    }
}

/// The stages of the game module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameModule {
    /// Stages 1 … 5.
    pub stages: Vec<Stage>,
}

impl GameModule {
    /// Reads the stage tables from the bytes of `M-UNITY.sdll`.
    pub fn read(file: &[u8]) -> Result<Self, StagesError> {
        let image = Image::parse(file)?;
        if image.timestamp != TIMESTAMP {
            return Err(StagesError::UnknownBuild(image.timestamp));
        }
        let stages = (1..=STAGES)
            .map(|n| image.stage(n, STAGE_TABLES + 20 * n as u32))
            .collect::<Result<_, _>>()?;
        Ok(Self { stages })
    }

    /// Every scene of every stage.
    pub fn scenes(&self) -> impl Iterator<Item = &Scene> {
        self.stages.iter().flat_map(Stage::scenes)
    }
}

struct Section {
    address: u32,
    size: u32,
    raw: usize,
    raw_size: u32,
}

/// The loaded view of a PE32 file: enough to follow pointers.
struct Image<'a> {
    file: &'a [u8],
    base: u32,
    timestamp: u32,
    sections: Vec<Section>,
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

impl<'a> Image<'a> {
    fn parse(file: &'a [u8]) -> Result<Self, StagesError> {
        let pe = || -> Option<Self> {
            if file.get(..2)? != b"MZ" {
                return None;
            }
            let nt = le32(file, 0x3c)? as usize;
            if file.get(nt..nt.checked_add(4)?)? != b"PE\0\0" {
                return None;
            }
            let sections = le16(file, nt + 6)? as usize;
            let timestamp = le32(file, nt + 8)?;
            let optional = le16(file, nt + 20)? as usize;
            let opt = nt + 24;
            if le16(file, opt)? != 0x10b {
                return None;
            }
            let base = le32(file, opt + 28)?;
            let table = opt + optional;
            let sections = (0..sections)
                .map(|i| {
                    let s = table + 40 * i;
                    Some(Section {
                        size: le32(file, s + 8)?,
                        address: le32(file, s + 12)?,
                        raw_size: le32(file, s + 16)?,
                        raw: le32(file, s + 20)? as usize,
                    })
                })
                .collect::<Option<_>>()?;
            Some(Self {
                file,
                base,
                timestamp,
                sections,
            })
        };
        pe().ok_or(StagesError::NotPe)
    }

    /// The byte at `va`; past a section's raw data (but inside the section)
    /// it is 0, as when loaded.
    fn byte(&self, va: u32) -> Result<u8, StagesError> {
        let rva = va.wrapping_sub(self.base);
        for s in &self.sections {
            let span = s.size.max(s.raw_size);
            if rva >= s.address && rva - s.address < span {
                let off = rva - s.address;
                if off >= s.raw_size {
                    return Ok(0);
                }
                return self
                    .file
                    .get(s.raw + off as usize)
                    .copied()
                    .ok_or(StagesError::Outside(va));
            }
        }
        Err(StagesError::Outside(va))
    }

    fn u32(&self, va: u32) -> Result<u32, StagesError> {
        let mut b = [0; 4];
        for (i, x) in b.iter_mut().enumerate() {
            *x = self.byte(va.wrapping_add(i as u32))?;
        }
        Ok(u32::from_le_bytes(b))
    }

    fn i32(&self, va: u32) -> Result<i32, StagesError> {
        self.u32(va).map(|v| v as i32)
    }

    /// The UTF-16LE string that `ptr` points to, if not null.
    fn string(&self, ptr: u32) -> Result<Option<String>, StagesError> {
        if ptr == 0 {
            return Ok(None);
        }
        let mut units = Vec::new();
        let mut va = ptr;
        loop {
            let u = u16::from_le_bytes([self.byte(va)?, self.byte(va.wrapping_add(1))?]);
            if u == 0 {
                break;
            }
            units.push(u);
            va = va.wrapping_add(2);
        }
        Ok(Some(String::from_utf16_lossy(&units)))
    }

    /// The string whose pointer is at `at`, which must not be null.
    fn name(&self, at: u32, what: &'static str) -> Result<String, StagesError> {
        self.string(self.u32(at)?)?
            .ok_or(StagesError::Null { what, at })
    }

    fn sound(&self, at: u32) -> Result<Option<u32>, StagesError> {
        let v = self.i32(at)?;
        Ok((v >= 0).then_some(v as u32))
    }

    fn stage(&self, stage: usize, at: u32) -> Result<Stage, StagesError> {
        let background = self.string(self.u32(at)?)?;
        let count = self.i32(at + 4)?;
        let time_over = self.i32(at + 8)?;
        let commands_at = self.u32(at + 12)?;
        let scene_at = self.u32(at + 16)?;
        // Tables are in .data; a larger count is not a table.
        if !(0..=1024).contains(&count) {
            return Err(StagesError::BadCount { stage, count });
        }
        let commands = (0..count as u32)
            .map(|k| {
                let op = commands_at.wrapping_add(8 * k);
                self.command(
                    stage,
                    k as usize,
                    self.u32(op)?,
                    self.u32(op.wrapping_add(4))?,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let time_over_command = match time_over {
            -1 => None,
            i if i >= 0 && (i as usize) < commands.len() => Some(i as usize),
            index => {
                return Err(StagesError::BadTimeOver {
                    stage,
                    index,
                    count: commands.len(),
                });
            }
        };
        let time_over_scene = match scene_at {
            0 => None,
            p => Some(self.scene(p)?),
        };
        Ok(Stage {
            background,
            commands,
            time_over_command,
            time_over_scene,
        })
    }

    fn command(
        &self,
        stage: usize,
        index: usize,
        code: u32,
        data: u32,
    ) -> Result<Command, StagesError> {
        let at = |n: u32| data.wrapping_add(4 * n);
        Ok(match code {
            1 => Command::Music {
                name: self.name(data, "music")?,
                seconds: self.u32(at(1))?,
            },
            2 | 3 => Command::Scene {
                timed: code == 2,
                scene: self.scene(data)?,
            },
            4 => Command::Battle(self.battle(data)?),
            5 => Command::Movie(self.name(data, "movie")?),
            6 => Command::BossMovie {
                name: self.name(data, "movie")?,
                sound: self.sound(at(1))?,
            },
            7 => Command::Voice(self.name(data, "voice")?),
            code => return Err(StagesError::UnknownCode { stage, index, code }),
        })
    }

    fn scene(&self, at: u32) -> Result<Scene, StagesError> {
        let sprite = self.string(self.u32(at)?)?;
        let background = self.string(self.u32(at.wrapping_add(4))?)?;
        let count = self.i32(at.wrapping_add(8))?;
        let lines_at = self.u32(at.wrapping_add(12))?;
        if !(0..=1024).contains(&count) {
            return Err(StagesError::BadLines { at, count });
        }
        let lines = (0..count as u32)
            .map(|i| {
                let l = lines_at.wrapping_add(20 * i);
                Ok(Line {
                    speaker: self.name(l, "speaker")?,
                    text: self.name(l.wrapping_add(4), "text")?,
                    speaker_address: self.u32(l)?,
                    text_address: self.u32(l.wrapping_add(4))?,
                    voice: self.string(self.u32(l.wrapping_add(8))?)?,
                    lip_sync: self.byte(l.wrapping_add(12))? != 0,
                    sound: self.sound(l.wrapping_add(16))?,
                })
            })
            .collect::<Result<_, StagesError>>()?;
        Ok(Scene {
            sprite,
            background,
            lines,
        })
    }

    fn battle(&self, at: u32) -> Result<Battle, StagesError> {
        let word = |n: u32| self.u32(at.wrapping_add(4 * n));
        let voices_at = word(6)?;
        let sounds_at = word(7)?;
        let mut voices: [Option<String>; 7] = Default::default();
        for (i, v) in voices.iter_mut().enumerate() {
            *v = self.string(self.u32(voices_at.wrapping_add(4 * i as u32))?)?;
        }
        let mut sounds = [None; 3];
        for (i, s) in sounds.iter_mut().enumerate() {
            *s = self.sound(sounds_at.wrapping_add(4 * i as u32))?;
        }
        Ok(Battle {
            enemy: self.name(at, "enemy")?,
            shadow: word(1)? as i32,
            shadow_x: word(2)? as i32,
            shadow_y: word(3)? as i32,
            hit_points: word(4)?,
            seconds_per_question: word(5)?,
            voices,
            sounds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PE32 with one section at RVA 0x1000 holding `data` (raw) and
    /// `extra` zero bytes after it (virtual only).
    fn module(timestamp: u32, data: &[u8], extra: u32) -> Vec<u8> {
        let mut f = vec![0u8; 0x200];
        f[..2].copy_from_slice(b"MZ");
        f[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        f[0x80..0x84].copy_from_slice(b"PE\0\0");
        f[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        f[0x88..0x8c].copy_from_slice(&timestamp.to_le_bytes());
        f[0x94..0x96].copy_from_slice(&0xe0u16.to_le_bytes());
        f[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        f[0x98 + 28..0x98 + 32].copy_from_slice(&0x1000_0000u32.to_le_bytes());
        let s = 0x98 + 0xe0;
        let len = data.len() as u32;
        f[s + 8..s + 12].copy_from_slice(&(len + extra).to_le_bytes());
        f[s + 12..s + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        f[s + 16..s + 20].copy_from_slice(&len.to_le_bytes());
        f[s + 20..s + 24].copy_from_slice(&0x200u32.to_le_bytes());
        f.extend_from_slice(data);
        f
    }

    #[test]
    fn refuses_other_files() {
        assert_eq!(GameModule::read(b"MZ"), Err(StagesError::NotPe));
        let m = module(1, &[0; 16], 0);
        assert_eq!(GameModule::read(&m), Err(StagesError::UnknownBuild(1)));
    }

    #[test]
    fn reads_past_raw_data_as_zero() {
        let m = module(TIMESTAMP, &[1, 2, 3, 4], 0x100);
        let image = Image::parse(&m).unwrap();
        assert_eq!(image.u32(0x1000_1000), Ok(0x0403_0201));
        assert_eq!(image.u32(0x1000_1004), Ok(0));
        assert_eq!(
            image.u32(0x1000_1104),
            Err(StagesError::Outside(0x1000_1104))
        );
        assert_eq!(image.string(0x1000_1004), Ok(Some(String::new())));
        assert_eq!(image.string(0), Ok(None));
    }
}
