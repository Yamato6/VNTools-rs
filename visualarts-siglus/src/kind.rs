/// What a loose file of the game is, by its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `.g00`, `.g01`
    Picture,
    /// `.nwa`, `.ogg`
    Sound,
    /// `.ovk`: the voices of a scene.
    Voices,
    /// `.omv`, `.wmv`, `.mpg`
    Movie,
    /// `.dbs`
    Table,
    /// `Gameexe.dat`
    Config,
    /// `.ttf`, `.otf`
    Font,
    /// `.gan`
    Animation,
    Data,
}

impl Kind {
    pub fn of(name: &str) -> Self {
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        match extension.to_ascii_lowercase().as_str() {
            "g00" | "g01" => Self::Picture,
            "nwa" | "ogg" => Self::Sound,
            "ovk" => Self::Voices,
            "omv" | "wmv" | "mpg" => Self::Movie,
            "dbs" => Self::Table,
            "dat" => Self::Config,
            "ttf" | "otf" => Self::Font,
            "gan" => Self::Animation,
            _ => Self::Data,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Sound => "sound",
            Self::Voices => "voices",
            Self::Movie => "movie",
            Self::Table => "table",
            Self::Config => "config",
            Self::Font => "font",
            Self::Animation => "animation",
            Self::Data => "data",
        }
    }
}
