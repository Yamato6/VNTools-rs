//! Texts of the interface in the languages of VNRevival's.

use crate::browse::Category;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Spanish,
    Japanese,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::English, Language::Spanish, Language::Japanese];

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Spanish => "es",
            Language::Japanese => "ja",
        }
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Spanish => "Español",
            Language::Japanese => "日本語",
        }
    }

    pub fn next(self) -> Language {
        match self {
            Language::English => Language::Spanish,
            Language::Spanish => Language::Japanese,
            Language::Japanese => Language::English,
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Language::English => &ENGLISH,
            Language::Spanish => &SPANISH,
            Language::Japanese => &JAPANESE,
        }
    }
}

pub struct Texts {
    pub open_game: &'static str,
    pub open_pack: &'static str,
    pub games: &'static str,
    pub recent: &'static str,
    pub no_recent: &'static str,
    pub drop_here: &'static str,
    pub engines: &'static str,
    pub opening: &'static str,
    pub packs: &'static str,
    pub all_packs: &'static str,
    pub files: &'static str,
    pub chosen: &'static str,
    pub filter: &'static str,
    pub name: &'static str,
    pub size: &'static str,
    pub all: &'static str,
    pub pictures: &'static str,
    pub sound: &'static str,
    pub movies: &'static str,
    pub scripts: &'static str,
    pub other: &'static str,
    pub nothing_found: &'static str,
    pub preview: &'static str,
    pub choose_file: &'static str,
    pub reading: &'static str,
    pub no_pictures: &'static str,
    pub fit: &'static str,
    pub unread_packs: &'static str,
}

impl Texts {
    pub fn category(&self, category: Category) -> &'static str {
        match category {
            Category::Picture => self.pictures,
            Category::Sound => self.sound,
            Category::Movie => self.movies,
            Category::Script => self.scripts,
            Category::Other => self.other,
        }
    }
}

const ENGLISH: Texts = Texts {
    open_game: "Open game…",
    open_pack: "Open pack…",
    games: "Games",
    recent: "Recent games",
    no_recent: "The games you open will be here.",
    drop_here: "Open a game's folder, or drop it on this window.",
    engines: "Engines",
    opening: "Opening the game…",
    packs: "Packs",
    all_packs: "All packs",
    files: "files",
    chosen: "selected",
    filter: "Search by name",
    name: "Name",
    size: "Size",
    all: "All",
    pictures: "Pictures",
    sound: "Sound",
    movies: "Movies",
    scripts: "Scripts",
    other: "Other",
    nothing_found: "No files match.",
    preview: "Preview",
    choose_file: "Choose a file to see it here.",
    reading: "Reading…",
    no_pictures: "It has no pictures to show.",
    fit: "Fit",
    unread_packs: "packs could not be read",
};

const SPANISH: Texts = Texts {
    open_game: "Abrir juego…",
    open_pack: "Abrir paquete…",
    games: "Juegos",
    recent: "Juegos recientes",
    no_recent: "Aquí aparecerán los juegos que abras.",
    drop_here: "Abre la carpeta de un juego o suéltala en esta ventana.",
    engines: "Motores",
    opening: "Abriendo el juego…",
    packs: "Paquetes",
    all_packs: "Todos los paquetes",
    files: "archivos",
    chosen: "seleccionados",
    filter: "Buscar por nombre",
    name: "Nombre",
    size: "Tamaño",
    all: "Todo",
    pictures: "Imágenes",
    sound: "Sonido",
    movies: "Vídeos",
    scripts: "Guiones",
    other: "Otros",
    nothing_found: "Ningún archivo coincide.",
    preview: "Vista previa",
    choose_file: "Elige un archivo para verlo aquí.",
    reading: "Leyendo…",
    no_pictures: "No tiene imágenes que mostrar.",
    fit: "Ajustar",
    unread_packs: "paquetes no se pudieron leer",
};

const JAPANESE: Texts = Texts {
    open_game: "ゲームを開く…",
    open_pack: "パックを開く…",
    games: "ゲーム",
    recent: "最近開いたゲーム",
    no_recent: "開いたゲームがここに表示されます。",
    drop_here: "ゲームのフォルダーを開くか、ここにドロップしてください。",
    engines: "エンジン",
    opening: "ゲームを開いています…",
    packs: "パック",
    all_packs: "すべてのパック",
    files: "ファイル",
    chosen: "個選択中",
    filter: "名前で検索",
    name: "名前",
    size: "サイズ",
    all: "すべて",
    pictures: "画像",
    sound: "音声",
    movies: "動画",
    scripts: "スクリプト",
    other: "その他",
    nothing_found: "一致するファイルがありません。",
    preview: "プレビュー",
    choose_file: "ファイルを選ぶとここに表示されます。",
    reading: "読み込み中…",
    no_pictures: "表示できる画像がありません。",
    fit: "全体",
    unread_packs: "個のパックを読めませんでした",
};
