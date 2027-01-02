//! XML scripts (`.xml` in `SCRIPT.cmp`) of later MainSystem builds
//! (サマー・ラディッシュ・バケーション！！ Ver1.1), read by `SCRIPT.mod`
//! through xerces-c 2.4.
//!
//! The files use a closed subset of XML, always written the same way:
//!
//! ```text
//! <?xml version="1.0"?>          declaration, then one element per line,
//! <SCRIPT>                       LF line ends, no indentation, LF at the end
//! <BLOCK label="朝">              a label is optional (`<BLOCK>`)
//! <OPERATOR type="=">            statement or expression
//! <CREATE type="LOCAL">MOVE</CREATE>
//! <CREATE type="INT">0</CREATE>
//! </OPERATOR>
//! <FUNCTION name="MESSAGE"/>     empty elements are self-closing, but an
//! <CREATE type="STR"></CREATE>   empty CREATE is open and closed
//! </BLOCK>
//! </SCRIPT>
//! ```
//!
//! Only `CREATE` holds text. `&`, `<`, `>` and `'` are escaped as entities, and
//! the private-use characters the engine replaces with the hero's names
//! (U+F8F0, U+F8F1) as character references (`&#xF8F1;`).
//! [`XmlScript::to_bytes`] writes this layout, so every shipped script
//! comes back byte for byte (`tests/summer_radish_game_data.rs`).
//!
//! This module only models the tree; what the statements do is in
//! FORMATS.md, "XML scripts".

use std::fmt::{self, Write as _};

use thiserror::Error;

/// Errors produced while parsing an XML script.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum XmlScriptError {
    #[error("not UTF-8")]
    NotUtf8,
    #[error("byte {0}: {1}")]
    Syntax(usize, &'static str),
    #[error("closing </{found}> does not match <{open}>")]
    Mismatch { open: String, found: String },
    #[error("<{0}> is not a script element")]
    UnknownElement(String),
    #[error("<{child}> cannot appear inside <{parent}>")]
    Misplaced { parent: String, child: String },
    #[error("<{element}> needs attribute `{attribute}`")]
    MissingAttribute {
        element: String,
        attribute: &'static str,
    },
    #[error("<{element}> has unexpected attribute `{attribute}`")]
    UnexpectedAttribute { element: String, attribute: String },
    #[error("<{0}> has text")]
    UnexpectedText(String),
    #[error("unknown CREATE type `{0}`")]
    UnknownType(String),
    #[error("unknown OPERATOR type `{0}`")]
    UnknownOperator(String),
    #[error("<{0}> needs {1}")]
    Arity(&'static str, &'static str),
}

/// Kind of a `CREATE` value (`type` attribute), in the order of the
/// engine's type numbers (`NIL` = 0 … `LSCRIPT` = 8). The shipped scripts
/// use `INT`, `STR`, `BOOL`, `GLOBAL`, `LOCAL` and `GSCRIPT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ValueKind {
    /// `NIL`: no value; the text is ignored.
    Nil,
    /// `BOOL`: `TRUE` in every shipped script.
    Bool,
    /// `INT`: a decimal integer.
    Int,
    /// `STR`: a string (text, file names, `file::label` targets).
    Str,
    /// `FLOAT`: a decimal number.
    Float,
    /// `GLOBAL`: a named variable kept across games.
    Global,
    /// `LOCAL`: a named variable of the current game (saved with it).
    Local,
    /// `GSCRIPT`: numbered flag of the current script file, kept across
    /// games: the "already read" mark of a message and the "already
    /// chosen" mark of a choice. Unique per file.
    GScript,
    /// `LSCRIPT`: numbered variable of the current script file, kept with
    /// the game.
    LScript,
}

impl ValueKind {
    pub const ALL: [Self; 9] = [
        Self::Nil,
        Self::Bool,
        Self::Int,
        Self::Str,
        Self::Float,
        Self::Global,
        Self::Local,
        Self::GScript,
        Self::LScript,
    ];

    /// The `type` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Nil => "NIL",
            Self::Bool => "BOOL",
            Self::Int => "INT",
            Self::Str => "STR",
            Self::Float => "FLOAT",
            Self::Global => "GLOBAL",
            Self::Local => "LOCAL",
            Self::GScript => "GSCRIPT",
            Self::LScript => "LSCRIPT",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// `OPERATOR` type, in the order of the engine's operator numbers (`=` = 1
/// … `NOT` = 19). The shipped scripts use `= == != < <= > >= + - && ||
/// MINUS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Operator {
    /// `=`: assignment, first operand is the variable.
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    /// `MINUS`: one operand, negated.
    Minus,
    /// `NOT`: one operand, logical not.
    Not,
}

impl Operator {
    pub const ALL: [Self; 19] = [
        Self::Assign,
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Div,
        Self::Mod,
        Self::BitAnd,
        Self::BitOr,
        Self::BitXor,
        Self::Eq,
        Self::Ne,
        Self::Lt,
        Self::Le,
        Self::Gt,
        Self::Ge,
        Self::And,
        Self::Or,
        Self::Minus,
        Self::Not,
    ];

    /// The `type` attribute, unescaped.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Mod => "%",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::And => "&&",
            Self::Or => "||",
            Self::Minus => "MINUS",
            Self::Not => "NOT",
        }
    }

    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.symbol() == symbol)
    }
}

/// One `IF` of an `IFBLOCK`: the first child is the condition (an
/// `OPERATOR`, or `INT 1` for the `else` branch), the rest its body. The
/// engine refuses to run an `IF` without a body; the parser accepts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct If {
    pub condition: Node,
    pub body: Vec<Node>,
}

/// An element inside a `BLOCK`. Statements and expressions share one type
/// because the format nests them freely (a `CREATE` alone in a block, an
/// `OPERATOR` as a function argument).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// `CREATE`: a constant or a variable name.
    Value {
        kind: ValueKind,
        text: String,
    },
    /// `OPERATOR`.
    Operator {
        op: Operator,
        args: Vec<Node>,
    },
    /// `FUNCTION name=…`: a call of an engine function.
    Function {
        name: String,
        args: Vec<Node>,
    },
    /// `RESOURCE no=…`: data for the next `FUNCTION` (message text, choices),
    /// see [`Node::resource_view`]. `no` counts the resources of a file
    /// from 0; running one records it as the position a save restarts from.
    Resource {
        no: String,
        values: Vec<Node>,
    },
    /// `IFBLOCK`: the first `IF` whose condition holds runs.
    IfBlock(Vec<If>),
    /// `JUMP`: to a [`Target`] (a `STR`, or a variable holding one).
    Jump(Box<Node>),
    /// `CALL`: like `JUMP`, returning at `RETURN`.
    Call(Box<Node>),
    Return,
    GameStart,
    GameEnd,
}

/// A `BLOCK`, the unit `JUMP` and `CALL` reach by label.
///
/// `SCRIPT.mod` keeps any statement found directly in `<SCRIPT>` among the
/// blocks and runs the children of the file in order, so a block that ends
/// without `RETURN` or `JUMP` goes on into what follows. Statements outside
/// a `BLOCK` (one in Summer Radish 2's `arbeit.XML`) are kept as a `bare`
/// block: no label, written without `<BLOCK>` around them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub label: Option<String>,
    pub body: Vec<Node>,
    /// The statements sit directly in `<SCRIPT>`, outside any `BLOCK`.
    pub bare: bool,
}

/// A parsed XML script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlScript {
    pub blocks: Vec<Block>,
}

/// The declaration every shipped script starts with.
pub const DECLARATION: &str = "<?xml version=\"1.0\"?>";

impl XmlScript {
    /// Parses a script. Whitespace between elements, comments and the
    /// declaration are skipped; text inside `CREATE` is kept as is.
    pub fn parse(data: &[u8]) -> Result<Self, XmlScriptError> {
        let text = std::str::from_utf8(data).map_err(|_| XmlScriptError::NotUtf8)?;
        let root = Lexer { src: text, pos: 0 }.document()?;
        if root.name != "SCRIPT" {
            return Err(XmlScriptError::Misplaced {
                parent: "document".into(),
                child: root.name,
            });
        }
        root.no_attributes()?;
        let mut blocks: Vec<Block> = Vec::new();
        for e in root.into_children()? {
            if e.name == "BLOCK" {
                let label = e.optional_attribute("label")?;
                let body = nodes(e.into_children()?)?;
                blocks.push(Block {
                    label,
                    body,
                    bare: false,
                });
                continue;
            }
            // Runs of statements outside a block make one bare block.
            let n = node(e)?;
            match blocks.last_mut() {
                Some(b) if b.bare => b.body.push(n),
                _ => blocks.push(Block {
                    label: None,
                    body: vec![n],
                    bare: true,
                }),
            }
        }
        Ok(Self { blocks })
    }

    /// Writes the script in the shipped layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.to_string().into_bytes()
    }

    /// Every node of every block, depth first (parents before children).
    pub fn walk(&self) -> impl Iterator<Item = &Node> {
        let mut stack: Vec<&Node> = self
            .blocks
            .iter()
            .rev()
            .flat_map(|b| b.body.iter().rev())
            .collect();
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            stack.extend(node.children().rev());
            Some(node)
        })
    }

    /// The text of every `STR` constant, in [`XmlScript::walk`] order.
    pub fn strings_mut(&mut self) -> Vec<&mut String> {
        fn collect<'a>(node: &'a mut Node, out: &mut Vec<&'a mut String>) {
            match node {
                Node::Value {
                    kind: ValueKind::Str,
                    text,
                } => out.push(text),
                Node::Value { .. } | Node::Return | Node::GameStart | Node::GameEnd => {}
                Node::Operator { args, .. } | Node::Function { args, .. } => {
                    args.iter_mut().for_each(|a| collect(a, out));
                }
                Node::Resource { values, .. } => values.iter_mut().for_each(|v| collect(v, out)),
                Node::IfBlock(ifs) => {
                    for i in ifs {
                        collect(&mut i.condition, out);
                        i.body.iter_mut().for_each(|b| collect(b, out));
                    }
                }
                Node::Jump(target) | Node::Call(target) => collect(target, out),
            }
        }
        let mut out = Vec::new();
        for block in &mut self.blocks {
            block.body.iter_mut().for_each(|n| collect(n, &mut out));
        }
        out
    }
}

impl Node {
    /// Direct children, in file order.
    pub fn children(&self) -> impl DoubleEndedIterator<Item = &Node> {
        let (single, list, ifs): (Option<&Node>, &[Node], &[If]) = match self {
            Self::Operator { args, .. } | Self::Function { args, .. } => (None, args, &[]),
            Self::Resource { values, .. } => (None, values, &[]),
            Self::IfBlock(ifs) => (None, &[], ifs),
            Self::Jump(target) | Self::Call(target) => (Some(target), &[], &[]),
            Self::Value { .. } | Self::Return | Self::GameStart | Self::GameEnd => (None, &[], &[]),
        };
        single.into_iter().chain(list).chain(
            ifs.iter()
                .flat_map(|i| std::iter::once(&i.condition).chain(&i.body)),
        )
    }

    /// The text of a `CREATE` of this kind.
    pub fn value(&self, kind: ValueKind) -> Option<&str> {
        match self {
            Self::Value { kind: k, text } if *k == kind => Some(text),
            _ => None,
        }
    }

    /// What a `RESOURCE` holds, read the way `Message.sdll` reads it.
    /// `None` for another node, or values that fit neither layout.
    pub fn resource_view(&self) -> Option<ResourceView<'_>> {
        let Self::Resource { values, .. } = self else {
            return None;
        };
        let int = |i: usize| values.get(i)?.value(ValueKind::Int)?.parse::<i32>().ok();
        let get = |i: usize, kind| values.get(i)?.value(kind);
        match int(0)? {
            RESOURCE_MESSAGE if (5..=7).contains(&values.len()) => {
                Some(ResourceView::Message(Message {
                    seen: get(1, ValueKind::GScript)?,
                    text: get(2, ValueKind::Str)?,
                    name_plate: int(3)?,
                    style: int(4)?,
                    voice: match values.get(5) {
                        Some(v) => Some(v.value(ValueKind::Str)?),
                        None => None,
                    },
                    renamed_voice: match values.get(6) {
                        Some(v) => Some(v.value(ValueKind::Str)?),
                        None => None,
                    },
                }))
            }
            RESOURCE_CHOICES
                if values.len() % 2 == 1 && (3..=1 + 2 * MAX_CHOICES).contains(&values.len()) =>
            {
                values[1..]
                    .chunks(2)
                    .map(|c| {
                        Some(Choice {
                            seen: c[0].value(ValueKind::GScript)?,
                            text: c[1].value(ValueKind::Str)?,
                        })
                    })
                    .collect::<Option<_>>()
                    .map(ResourceView::Choices)
            }
            _ => None,
        }
    }
}

/// First value of a `RESOURCE` read by `MESSAGE`.
pub const RESOURCE_MESSAGE: i32 = 0;
/// First value of a `RESOURCE` read by `SELECT`.
pub const RESOURCE_CHOICES: i32 = 1;
/// `SELECT` shows at most this many choices.
pub const MAX_CHOICES: usize = 32;
/// The engine replaces `U+F8F0 + n` in a message with the variable
/// `PlayerName0n` (n = 0..7) before drawing it.
pub const PLAYER_NAME_BASE: char = '\u{f8f0}';

/// The `RESOURCE` before a `MESSAGE` or a `SELECT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceView<'a> {
    Message(Message<'a>),
    Choices(Vec<Choice<'a>>),
}

/// `RESOURCE` of a `MESSAGE`: `INT 0, GSCRIPT seen, STR text, INT
/// name_plate, INT style[, STR voice[, STR renamed_voice]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message<'a> {
    /// `GSCRIPT` flag set once the message has been read (skip mode).
    pub seen: &'a str,
    /// Text; `U+F8F0 + n` stands for `PlayerName0n` ([`PLAYER_NAME_BASE`]).
    pub text: &'a str,
    /// Row of the name plate picture (`NameTexture` in `MESSAGE.INI`):
    /// negative for none; 0 is the hero, drawn from `PlayerName01` once the
    /// player has renamed him (`ChangePlayerName` bit 0).
    pub name_plate: i32,
    /// Low 12 bits: text colour set of the speaker. Bit 15 is set on three
    /// sung lines; its effect is not traced.
    pub style: i32,
    /// Voice file in `VOICE.cmp`, without extension.
    pub voice: Option<&'a str>,
    /// Voice played instead when the player renamed the hero
    /// (`ChangePlayerName` bit 1) and this is not empty: a take that does
    /// not say his default name.
    pub renamed_voice: Option<&'a str>,
}

/// One choice of a `SELECT` `RESOURCE` (`INT 1`, then `GSCRIPT seen, STR
/// text` per choice).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<'a> {
    /// `GSCRIPT` flag set once the choice has been taken (drawn in the
    /// other colour afterwards).
    pub seen: &'a str,
    pub text: &'a str,
}

/// Where a `JUMP` or `CALL` goes, split the way `SCRIPT.mod` splits it:
/// the file is everything before the first `:`, the label everything after
/// the run of `:` that follows (`FILE::label`, `::label`, `FILE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target<'a> {
    /// Script file name without `.xml` (the engine upper-cases it and opens
    /// `SCRIPT/<FILE>.xml`); `None` for the current file.
    pub file: Option<&'a str>,
    /// `BLOCK` label; `None` to start at the first block.
    pub label: Option<&'a str>,
}

impl<'a> Target<'a> {
    pub fn parse(s: &'a str) -> Self {
        let (file, label) = match s.split_once(':') {
            Some((file, rest)) => (file, rest.trim_start_matches(':')),
            None => (s, ""),
        };
        let some = |s: &'a str| (!s.is_empty()).then_some(s);
        Self {
            file: some(file),
            label: some(label),
        }
    }
}

/// What a function argument must evaluate to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Int,
    Str,
    /// A variable the function writes (`SELECT`'s result).
    Variable,
    /// Any value or expression (`SELECT`'s enabling conditions).
    Any,
}

/// One parameter of an engine function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub kind: ArgKind,
    /// A missing argument takes the handler's default.
    pub optional: bool,
}

/// The parameters an engine function reads from its argument list, as its
/// handler in the module that registers it reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signature {
    pub name: &'static str,
    /// Module file in `module\` that registers it.
    pub module: &'static str,
    pub params: &'static [Param],
    /// Read for every argument after `params` (`SELECT`'s one condition per
    /// choice).
    pub rest: Option<Param>,
}

const fn req(name: &'static str, kind: ArgKind) -> Param {
    Param {
        name,
        kind,
        optional: false,
    }
}

const fn opt(name: &'static str, kind: ArgKind) -> Param {
    Param {
        name,
        kind,
        optional: true,
    }
}

const fn sig(name: &'static str, module: &'static str, params: &'static [Param]) -> Signature {
    Signature {
        name,
        module,
        params,
        rest: None,
    }
}

use ArgKind::{Int, Str};

/// The functions whose handlers have been read, in registration order per
/// module. Registered but never called by the scripts, and not listed:
/// `SCROLLBG`, `PLAYVOICE`, `STOPVOICE`, `WAITVOICE`, `AUTOSAVE`, `TITLE`.
/// `QUAKEX` and `QUAKEY` are only called by ＬＯＳＴ−Ｍ.
pub const SIGNATURES: &[Signature] = &[
    sig("MESSWINDOW", "Message.sdll", &[opt("show", Int)]),
    sig("MESSAGE", "Message.sdll", &[]),
    Signature {
        name: "SELECT",
        module: "Message.sdll",
        params: &[req("result", ArgKind::Variable)],
        rest: Some(req("enabled", ArgKind::Any)),
    },
    sig("ADDVOICEANIMECHAR", "Message.sdll", &[opt("char", Int)]),
    sig("WIPE", "Graphic.sdll", &[opt("kind", Int)]),
    sig(
        "LOADEVENT",
        "Graphic.sdll",
        &[
            req("name", Str),
            opt("suffix", Int),
            opt("x", Int),
            opt("y", Int),
        ],
    ),
    sig(
        "LOADBACK",
        "Graphic.sdll",
        &[
            req("name", Str),
            opt("suffix", Int),
            opt("x", Int),
            opt("y", Int),
        ],
    ),
    sig(
        "LOADCHAR",
        "Graphic.sdll",
        &[
            req("name", Str),
            opt("suffix", Int),
            opt("slot", Int),
            opt("position", Int),
            opt("arg4", Int),
            opt("arg5", Int),
        ],
    ),
    sig(
        "LOADADDCHAR",
        "Graphic.sdll",
        &[req("name", Str), opt("suffix", Int), opt("slot", Int)],
    ),
    sig("ERASECHAR", "Graphic.sdll", &[opt("slot", Int)]),
    sig(
        "QUAKEX",
        "Graphic.sdll",
        &[opt("pixels", Int), opt("times", Int), opt("step_ms", Int)],
    ),
    sig(
        "QUAKEY",
        "Graphic.sdll",
        &[opt("pixels", Int), opt("times", Int), opt("step_ms", Int)],
    ),
    sig(
        "SCROLLCG",
        "Graphic.sdll",
        &[req("ms", Int), req("x", Int), req("y", Int)],
    ),
    sig("PLAYMOVIE", "Graphic.sdll", &[req("file", Str)]),
    sig(
        "PLAYBGM",
        "Sound.sdll",
        &[req("name", Str), opt("loop", Int)],
    ),
    sig(
        "FADEOUTBGM",
        "Sound.sdll",
        &[opt("unless", Str), opt("speed", Int)],
    ),
    sig("STOPBGM", "Sound.sdll", &[]),
    sig(
        "PLAYSE",
        "Sound.sdll",
        &[req("name", Str), opt("arg1", Int)],
    ),
    sig("STOPSE", "Sound.sdll", &[]),
    sig(
        "WAITSE",
        "Sound.sdll",
        &[opt("timeout", Int), opt("flags", Int)],
    ),
    sig("UNISELECT", "SummerRadish.sdll", &[]),
    sig("MAPSELECT", "SummerRadish.sdll", &[opt("map", Int)]),
    sig("TOPLADY", "SummerRadish.sdll", &[]),
    sig("BYTEVIEW", "SummerRadish.sdll", &[]),
    sig(
        "WAITTIME",
        "Engine.sdll",
        &[opt("ms", Int), opt("flags", Int)],
    ),
    sig("SETQUITCODE", "Engine.sdll", &[opt("code", Int)]),
    sig("NAMEENTRY", "NameEntry.sdll", &[]),
    sig("SETDEFAULTNAME", "NameEntry.sdll", &[]),
    sig(
        "EASYTITLE",
        "EasyTitle.sdll",
        &[req("ini", Str), opt("page", Int)],
    ),
    sig("EASYSOUNDMODE", "EasyOmakeMode.sdll", &[req("ini", Str)]),
    sig("EASYCGMODE", "EasyOmakeMode.sdll", &[req("ini", Str)]),
    sig("EASYREPLAYMODE", "EasyOmakeMode.sdll", &[req("ini", Str)]),
];

/// The functions `SummerRadish2.sdll` registers, which Summer Radish 2 has in
/// place of `SummerRadish.sdll` (every other module is the same). The scripts
/// never call `KANJYOINFO` or `KANJYOINFOEND`.
pub const SUMMER_RADISH2_SIGNATURES: &[Signature] = &[
    sig("UNISELECT", "SummerRadish2.sdll", &[]),
    sig("MAPSELECT", "SummerRadish2.sdll", &[opt("map", Int)]),
    sig("TOPLADY", "SummerRadish2.sdll", &[]),
    sig("KANJYOINFO", "SummerRadish2.sdll", &[]),
    sig("KANJYOINFOEND", "SummerRadish2.sdll", &[]),
];

/// The signature of an engine function in Summer Radish 2: one of
/// [`SUMMER_RADISH2_SIGNATURES`], or of the modules it shares with Summer
/// Radish Vacation!! 1.1.
pub fn summer_radish2_signature(name: &str) -> Option<&'static Signature> {
    SUMMER_RADISH2_SIGNATURES
        .iter()
        .chain(
            SIGNATURES
                .iter()
                .filter(|s| s.module != "SummerRadish.sdll"),
        )
        .find(|s| s.name == name)
}

/// Base length in milliseconds of a `FADEOUTBGM` fade, by its `speed`
/// argument (3 and above count as 0). `Sound.sdll` scales it by
/// `(1000 - s) / 500`, `s` being a speed the host reports.
pub const BGM_FADE_MS: [u32; 3] = [1000, 500, 2000];

/// Places by number: the value `MAPSELECT` stores in `移動場所`, and the
/// variable `CHAR_<place>` whose value picks the face shown on the place.
pub const PLACES: [&str; 15] = [
    "寮",
    "夏蕪",
    "駅",
    "道路",
    "海",
    "ロビー",
    "瞬",
    "神楽",
    "踊子",
    "舞",
    "フロア",
    "レジ",
    "倉庫",
    "カフェ",
    "店前",
];

/// One of the maps `MAPSELECT` shows; the paths are `GRAPHIC.cmp` members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceMap {
    pub picture: &'static str,
    /// Click map whose area `n` + 1 is place `places[n]`.
    pub click_map: &'static str,
    /// Highlight of each place.
    pub chips: &'static str,
    /// Place numbers (indices into [`PLACES`]) by area.
    pub places: &'static [u8],
}

/// The maps by `MAPSELECT`'s argument (`SummerRadish.sdll` table at
/// `0x100154b0`, 9 words each). Faces come from `MAP/FACE.TEXB`.
pub const MAPS: [PlaceMap; 3] = [
    PlaceMap {
        picture: "MAP/MAP_HIRU.CGD",
        click_map: "MAP/MAP_MAP.CMAP",
        chips: "MAP/MAP_CHIP.TEXB",
        places: &[0, 1, 2, 3, 4],
    },
    PlaceMap {
        picture: "MAP/MAP_YORU.CGD",
        click_map: "MAP/MAP_YORU.CMAP",
        chips: "MAP/MAP_CHIP.TEXB",
        places: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    },
    PlaceMap {
        picture: "MAP/TENNAI.CGD",
        click_map: "MAP/TENNAI_MAP.CMAP",
        chips: "MAP/TENNAI.TEXB",
        places: &[11, 10, 12, 13, 14],
    },
];

/// Pictures `BYTEVIEW` shows for places 10 to 14 (`GRAPHIC.cmp` members).
pub const BYTE_PICTURES: [&str; 5] = [
    "BYTE/FLOOR.CGD",
    "BYTE/REGISTER.CGD",
    "BYTE/SOUKO.CGD",
    "BYTE/OPENCAFE.CGD",
    "BYTE/MISEMAE.CGD",
];

/// The value `TOPLADY` stores in `FLAG020`, by which of `FLAG001` to
/// `FLAG004` is the largest (the first one on a tie).
pub const TOPLADY_RESULTS: [i32; 4] = [4, 5, 3, 6];

/// What `UNISELECT` adds to the uniform chosen (0 to 2) to set `制服番号`
/// and `EV制服`: (2, 24) in `SummerRadish.sdll`, (24, 24) in
/// `SummerRadish2.sdll`.
pub const UNIFORM_BASES: [(i32, i32); 2] = [(2, 24), (24, 24)];

/// Summer Radish 2's places by number (`SummerRadish2.sdll`): the value
/// `MAPSELECT` stores in `移動場所`, and the variable `CHAR_<place>` whose
/// value picks the face shown on the place.
pub const SUMMER_RADISH2_PLACES: [&str; 11] = [
    "店の前",
    "レジ",
    "フロア",
    "事務室",
    "更衣室",
    "倉庫",
    "店の裏",
    "駅前",
    "豆前",
    "空の部屋",
    "りでるの部屋",
];

/// Summer Radish 2's maps by `MAPSELECT`'s argument, morning, noon, evening
/// and night (`SummerRadish2.sdll` table at `0x100162d8`): one click map and
/// the same 11 places on each. Faces come from `MAP/FACE.TEXB`.
pub const SUMMER_RADISH2_MAPS: [PlaceMap; 4] = {
    const fn map(picture: &'static str) -> PlaceMap {
        PlaceMap {
            picture,
            click_map: "MAP/map.CMAP",
            chips: "MAP/MAP_CHIP.TEXB",
            places: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        }
    }
    [
        map("MAP/MAP_ASA.CGD"),
        map("MAP/MAP_HIRU.CGD"),
        map("MAP/MAP_YUU.CGD"),
        map("MAP/MAP_YORU.CGD"),
    ]
};

/// The signature of an engine function, if its handler has been read.
pub fn signature(name: &str) -> Option<&'static Signature> {
    SIGNATURES.iter().find(|s| s.name == name)
}

impl Signature {
    /// Whether `args` fit: no required argument missing, none too many, and
    /// every constant of the kind the handler reads. Variables and
    /// expressions fit any value parameter (their kind is only known when
    /// the script runs).
    pub fn accepts(&self, args: &[Node]) -> bool {
        let required = self.params.iter().filter(|p| !p.optional).count();
        if args.len() < required || (self.rest.is_none() && args.len() > self.params.len()) {
            return false;
        }
        args.iter().enumerate().all(|(i, arg)| {
            let param = self.params.get(i).or(self.rest.as_ref());
            param.is_some_and(|p| arg_fits(p.kind, arg))
        })
    }
}

fn arg_fits(kind: ArgKind, arg: &Node) -> bool {
    use ValueKind as V;
    match arg {
        Node::Value { kind: k, .. } => match (kind, k) {
            (_, V::Global | V::Local | V::GScript | V::LScript) => true,
            (ArgKind::Variable, _) => false,
            (ArgKind::Any, _) | (Int, V::Int) | (Str, V::Str) => true,
            _ => false,
        },
        Node::Operator { .. } => kind != ArgKind::Variable,
        _ => false,
    }
}

/// `LOADCHAR` `position` flag: the position in the low 16 bits applies
/// only when another character is on screen; alone, the character stands at
/// position 0.
pub const POSITION_UNLESS_ALONE: i32 = 0x4000_0000;

/// The text `Graphic.sdll` appends to a picture name for a `suffix`
/// argument (`Graphic_PictureSuffix` `0x10001420`): bits 12 to 14 give a
/// digit count `n`; with `n` > 0 the low 12 bits are written as a decimal
/// of `n` digits, with `n` = 0 as the letter `A` + value − 1 (nothing for
/// 0). Bit 16 then appends `_H`. Picture names are not case sensitive.
pub fn picture_suffix(value: i32) -> String {
    let digits = ((value >> 12) & 7) as usize;
    let n = value & 0xfff;
    let mut s = if digits > 0 {
        format!("{n:0digits$}")
    } else if n > 0 {
        char::from_u32(0x40 + n as u32).map_or_else(String::new, String::from)
    } else {
        String::new()
    };
    if value & 0x1_0000 != 0 {
        s.push_str("_H");
    }
    s
}

fn misplaced(parent: &str, child: &Element) -> XmlScriptError {
    XmlScriptError::Misplaced {
        parent: parent.into(),
        child: child.name.clone(),
    }
}

fn nodes(elements: Vec<Element>) -> Result<Vec<Node>, XmlScriptError> {
    elements.into_iter().map(node).collect()
}

fn one(name: &'static str, mut elements: Vec<Element>) -> Result<Node, XmlScriptError> {
    match (elements.pop(), elements.is_empty()) {
        (Some(e), true) => node(e),
        _ => Err(XmlScriptError::Arity(name, "one child")),
    }
}

fn node(e: Element) -> Result<Node, XmlScriptError> {
    Ok(match e.name.as_str() {
        "CREATE" => {
            let kind = e.attribute("type")?;
            let kind = ValueKind::from_name(&kind).ok_or(XmlScriptError::UnknownType(kind))?;
            if !e.children.is_empty() {
                return Err(misplaced("CREATE", &e.children[0]));
            }
            Node::Value { kind, text: e.text }
        }
        "OPERATOR" => {
            let op = e.attribute("type")?;
            let op = Operator::from_symbol(&op).ok_or(XmlScriptError::UnknownOperator(op))?;
            Node::Operator {
                op,
                args: nodes(e.into_children()?)?,
            }
        }
        "FUNCTION" => {
            let name = e.attribute("name")?;
            Node::Function {
                name,
                args: nodes(e.into_children()?)?,
            }
        }
        "RESOURCE" => {
            let no = e.attribute("no")?;
            Node::Resource {
                no,
                values: nodes(e.into_children()?)?,
            }
        }
        "IFBLOCK" => {
            e.no_attributes()?;
            let ifs = e
                .into_children()?
                .into_iter()
                .map(|i| {
                    if i.name != "IF" {
                        return Err(misplaced("IFBLOCK", &i));
                    }
                    i.no_attributes()?;
                    let mut body = nodes(i.into_children()?)?.into_iter();
                    let condition = body
                        .next()
                        .ok_or(XmlScriptError::Arity("IF", "a condition"))?;
                    Ok(If {
                        condition,
                        body: body.collect(),
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            if ifs.is_empty() {
                return Err(XmlScriptError::Arity("IFBLOCK", "an IF"));
            }
            Node::IfBlock(ifs)
        }
        "JUMP" => {
            e.no_attributes()?;
            Node::Jump(Box::new(one("JUMP", e.into_children()?)?))
        }
        "CALL" => {
            e.no_attributes()?;
            Node::Call(Box::new(one("CALL", e.into_children()?)?))
        }
        "RETURN" | "GAMESTART" | "GAMEEND" => {
            e.no_attributes()?;
            if let Some(c) = e.children.first() {
                return Err(misplaced(&e.name, c));
            }
            let leaf = match e.name.as_str() {
                "RETURN" => Node::Return,
                "GAMESTART" => Node::GameStart,
                _ => Node::GameEnd,
            };
            e.into_children()?;
            leaf
        }
        "SCRIPT" | "BLOCK" | "IF" => return Err(misplaced("statement list", &e)),
        _ => return Err(XmlScriptError::UnknownElement(e.name)),
    })
}

/// A generic element, before it is checked against the script grammar.
#[derive(Debug)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Element>,
    /// Text content (unescaped); only `CREATE` may have any.
    text: String,
}

impl Element {
    fn attribute(&self, name: &'static str) -> Result<String, XmlScriptError> {
        self.optional_attribute(name)?
            .ok_or_else(|| XmlScriptError::MissingAttribute {
                element: self.name.clone(),
                attribute: name,
            })
    }

    /// The only attribute the element may have.
    fn optional_attribute(&self, name: &'static str) -> Result<Option<String>, XmlScriptError> {
        let mut found = None;
        for (k, v) in &self.attributes {
            if k != name || found.is_some() {
                return Err(XmlScriptError::UnexpectedAttribute {
                    element: self.name.clone(),
                    attribute: k.clone(),
                });
            }
            found = Some(v.clone());
        }
        Ok(found)
    }

    fn no_attributes(&self) -> Result<(), XmlScriptError> {
        match self.attributes.first() {
            Some((k, _)) => Err(XmlScriptError::UnexpectedAttribute {
                element: self.name.clone(),
                attribute: k.clone(),
            }),
            None => Ok(()),
        }
    }

    /// The children of an element that may not hold text.
    fn into_children(self) -> Result<Vec<Element>, XmlScriptError> {
        if !self.text.is_empty() {
            return Err(XmlScriptError::UnexpectedText(self.name));
        }
        Ok(self.children)
    }
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn error(&self, what: &'static str) -> XmlScriptError {
        XmlScriptError::Syntax(self.pos, what)
    }

    fn eat(&mut self, s: &str) -> bool {
        let found = self.rest().starts_with(s);
        if found {
            self.pos += s.len();
        }
        found
    }

    fn skip_space(&mut self) {
        let rest = self.rest();
        self.pos += rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    /// Skips whitespace, comments and processing instructions (the
    /// declaration) before markup.
    fn skip_misc(&mut self) -> Result<(), XmlScriptError> {
        loop {
            self.skip_space();
            let end = if self.eat("<!--") {
                "-->"
            } else if self.eat("<?") {
                "?>"
            } else {
                return Ok(());
            };
            let n = self
                .rest()
                .find(end)
                .ok_or_else(|| self.error("unterminated markup"))?;
            self.pos += n + end.len();
        }
    }

    fn document(mut self) -> Result<Element, XmlScriptError> {
        self.eat("\u{feff}");
        self.skip_misc()?;
        let root = self.element()?;
        self.skip_misc()?;
        if self.pos != self.src.len() {
            return Err(self.error("data after the root element"));
        }
        Ok(root)
    }

    fn name(&mut self) -> Result<String, XmlScriptError> {
        let rest = self.rest();
        let n = rest
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
            .unwrap_or(rest.len());
        if n == 0 {
            return Err(self.error("expected a name"));
        }
        self.pos += n;
        Ok(rest[..n].to_owned())
    }

    /// An element, starting at its `<`.
    fn element(&mut self) -> Result<Element, XmlScriptError> {
        if !self.eat("<") {
            return Err(self.error("expected `<`"));
        }
        let name = self.name()?;
        let mut attributes = Vec::new();
        loop {
            self.skip_space();
            if self.eat("/>") {
                return Ok(Element {
                    name,
                    attributes,
                    children: Vec::new(),
                    text: String::new(),
                });
            }
            if self.eat(">") {
                break;
            }
            let key = self.name()?;
            self.skip_space();
            if !self.eat("=") {
                return Err(self.error("expected `=`"));
            }
            self.skip_space();
            let quote = match self.rest().chars().next() {
                Some(q @ ('"' | '\'')) => q,
                _ => return Err(self.error("expected a quoted value")),
            };
            self.pos += 1;
            let n = self
                .rest()
                .find(quote)
                .ok_or_else(|| self.error("unterminated value"))?;
            let value = unescape(&self.rest()[..n]).ok_or_else(|| self.error("bad reference"))?;
            self.pos += n + 1;
            attributes.push((key, value));
        }
        let mut children = Vec::new();
        let mut text = String::new();
        loop {
            let n = self
                .rest()
                .find('<')
                .ok_or_else(|| self.error("unterminated element"))?;
            let raw = &self.rest()[..n];
            // Text between child elements is layout; only a leaf keeps it.
            if !raw.trim_matches([' ', '\t', '\r', '\n']).is_empty() || children.is_empty() {
                text.push_str(&unescape(raw).ok_or_else(|| self.error("bad reference"))?);
            }
            self.pos += n;
            if self.rest().starts_with("<!--") || self.rest().starts_with("<?") {
                self.skip_misc()?;
                continue;
            }
            if self.eat("</") {
                let found = self.name()?;
                self.skip_space();
                if !self.eat(">") {
                    return Err(self.error("expected `>`"));
                }
                if found != name {
                    return Err(XmlScriptError::Mismatch { open: name, found });
                }
                break;
            }
            children.push(self.element()?);
        }
        // Whitespace before the first child is layout too.
        if !children.is_empty() && text.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
            text.clear();
        }
        Ok(Element {
            name,
            attributes,
            children,
            text,
        })
    }
}

/// Resolves entities and character references; `None` on a bad one.
fn unescape(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest.find(';')?;
        let name = &rest[..end];
        rest = &rest[end + 1..];
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(hex) = name.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    name.strip_prefix('#')?.parse().ok()?
                };
                char::from_u32(code)?
            }
        });
    }
    out.push_str(rest);
    Some(out)
}

/// Escapes text or an attribute value the way the shipped scripts do.
fn escape(out: &mut String, s: &str, attribute: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\u{e000}'..='\u{f8ff}' => {
                let _ = write!(out, "&#x{:X};", c as u32);
            }
            _ => out.push(c),
        }
    }
}

fn open(out: &mut String, name: &str, attribute: Option<(&str, &str)>, empty: bool) {
    out.push('<');
    out.push_str(name);
    if let Some((k, v)) = attribute {
        let _ = write!(out, " {k}=\"");
        escape(out, v, true);
        out.push('"');
    }
    out.push_str(if empty { "/>\n" } else { ">\n" });
}

fn close(out: &mut String, name: &str) {
    let _ = writeln!(out, "</{name}>");
}

/// An element with element children; self-closing when there are none.
fn parent<'a>(
    out: &mut String,
    name: &str,
    attribute: Option<(&str, &str)>,
    children: impl IntoIterator<Item = &'a Node>,
) {
    let mut children = children.into_iter().peekable();
    if children.peek().is_none() {
        open(out, name, attribute, true);
        return;
    }
    open(out, name, attribute, false);
    for c in children {
        write_node(out, c);
    }
    close(out, name);
}

fn write_node(out: &mut String, node: &Node) {
    match node {
        // Even an empty one is written open and closed.
        Node::Value { kind, text } => {
            let _ = write!(out, "<CREATE type=\"{}\">", kind.name());
            escape(out, text, false);
            out.push_str("</CREATE>\n");
        }
        Node::Operator { op, args } => parent(out, "OPERATOR", Some(("type", op.symbol())), args),
        Node::Function { name, args } => parent(out, "FUNCTION", Some(("name", name)), args),
        Node::Resource { no, values } => parent(out, "RESOURCE", Some(("no", no)), values),
        Node::IfBlock(ifs) => {
            open(out, "IFBLOCK", None, false);
            for i in ifs {
                parent(
                    out,
                    "IF",
                    None,
                    std::iter::once(&i.condition).chain(&i.body),
                );
            }
            close(out, "IFBLOCK");
        }
        Node::Jump(target) => parent(out, "JUMP", None, [target.as_ref()]),
        Node::Call(target) => parent(out, "CALL", None, [target.as_ref()]),
        Node::Return => open(out, "RETURN", None, true),
        Node::GameStart => open(out, "GAMESTART", None, true),
        Node::GameEnd => open(out, "GAMEEND", None, true),
    }
}

impl fmt::Display for XmlScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        out.push_str(DECLARATION);
        out.push('\n');
        open(&mut out, "SCRIPT", None, self.blocks.is_empty());
        for b in &self.blocks {
            if b.bare {
                for n in &b.body {
                    write_node(&mut out, n);
                }
                continue;
            }
            let label = b.label.as_deref().map(|l| ("label", l));
            open(&mut out, "BLOCK", label, false);
            for n in &b.body {
                write_node(&mut out, n);
            }
            close(&mut out, "BLOCK");
        }
        if !self.blocks.is_empty() {
            close(&mut out, "SCRIPT");
        }
        f.write_str(&out)
    }
}

impl XmlScript {
    /// A readable listing, one statement per line, nested statements
    /// indented by two spaces:
    ///
    /// ```text
    /// block 朝                        `block` alone when there is no label,
    ///                                 `outside a block` for a bare one
    ///   MOVE = -32                    LOCAL variables by name
    ///   resource 0: 0, gscript:1, "あら。　\u{f8f1}くん。", 0, 0
    ///   MESSAGE()
    ///   if (global:G >= 1) && (L < 2) operands that are operations in ()
    ///     jump "day::昼"
    ///   elif 1
    ///     call FILE_寮
    ///   end
    ///   return
    /// ```
    ///
    /// `STR` values are quoted, with `\`, `"`, control and private-use
    /// characters escaped (`\u{f8f1}`); `INT` values are bare; other kinds
    /// read `kind:text` (`global:`, `gscript:`, `bool:` …). The listing is
    /// for reading only: it is not parsed back.
    pub fn listing(&self) -> String {
        let mut out = String::new();
        for b in &self.blocks {
            match &b.label {
                _ if b.bare => out.push_str("outside a block\n"),
                Some(label) => {
                    let _ = writeln!(out, "block {label}");
                }
                None => out.push_str("block\n"),
            }
            for n in &b.body {
                list_statement(&mut out, n, 1);
            }
        }
        out
    }
}

fn list_statement(out: &mut String, node: &Node, depth: usize) {
    let indent = "  ".repeat(depth);
    match node {
        Node::IfBlock(ifs) => {
            for (k, i) in ifs.iter().enumerate() {
                let head = if k == 0 { "if" } else { "elif" };
                let _ = writeln!(out, "{indent}{head} {}", Listed(&i.condition));
                for n in &i.body {
                    list_statement(out, n, depth + 1);
                }
            }
            let _ = writeln!(out, "{indent}end");
        }
        _ => {
            let _ = writeln!(out, "{indent}{}", Listed(node));
        }
    }
}

/// A node on one line, as [`XmlScript::listing`] writes it.
struct Listed<'a>(&'a Node);

impl Listed<'_> {
    /// An operand: in parentheses when it is itself an infix operation.
    fn operand(f: &mut fmt::Formatter<'_>, node: &Node) -> fmt::Result {
        match node {
            Node::Operator { op, args }
                if args.len() == 2 && !matches!(op, Operator::Minus | Operator::Not) =>
            {
                write!(f, "({})", Listed(node))
            }
            _ => write!(f, "{}", Listed(node)),
        }
    }

    fn list(f: &mut fmt::Formatter<'_>, nodes: &[Node]) -> fmt::Result {
        for (k, n) in nodes.iter().enumerate() {
            if k > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{}", Listed(n))?;
        }
        Ok(())
    }
}

impl fmt::Display for Listed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Node::Value { kind, text } => list_value(f, *kind, text),
            Node::Operator { op, args } => match (op, args.as_slice()) {
                (Operator::Minus, [a]) => {
                    f.write_str("-")?;
                    Self::operand(f, a)
                }
                (Operator::Not, [a]) => {
                    f.write_str("!")?;
                    Self::operand(f, a)
                }
                (_, [a, b]) if !matches!(op, Operator::Minus | Operator::Not) => {
                    Self::operand(f, a)?;
                    write!(f, " {} ", op.symbol())?;
                    Self::operand(f, b)
                }
                _ => {
                    write!(f, "{}(", op.symbol())?;
                    Self::list(f, args)?;
                    f.write_str(")")
                }
            },
            Node::Function { name, args } => {
                write!(f, "{name}(")?;
                Self::list(f, args)?;
                f.write_str(")")
            }
            Node::Resource { no, values } => {
                write!(f, "resource {no}:")?;
                if !values.is_empty() {
                    f.write_str(" ")?;
                }
                Self::list(f, values)
            }
            Node::IfBlock(ifs) => write!(f, "ifblock ({} if)", ifs.len()),
            Node::Jump(target) => write!(f, "jump {}", Listed(target)),
            Node::Call(target) => write!(f, "call {}", Listed(target)),
            Node::Return => f.write_str("return"),
            Node::GameStart => f.write_str("gamestart"),
            Node::GameEnd => f.write_str("gameend"),
        }
    }
}

fn list_value(f: &mut fmt::Formatter<'_>, kind: ValueKind, text: &str) -> fmt::Result {
    let plain = !text.is_empty()
        && !text.chars().any(|c| {
            c.is_whitespace() || c.is_control() || needs_escape(c) || ",()\":".contains(c)
        });
    match kind {
        ValueKind::Str => quoted(f, text),
        ValueKind::Int if text.parse::<i64>().is_ok() => f.write_str(text),
        ValueKind::Local if plain && text.parse::<f64>().is_err() => f.write_str(text),
        _ => {
            write!(f, "{}:", kind.name().to_ascii_lowercase())?;
            if plain {
                f.write_str(text)
            } else {
                quoted(f, text)
            }
        }
    }
}

/// Characters a quoted listing value writes as `\u{…}`: controls and the
/// private-use area (the hero's names, U+F8F0 on).
fn needs_escape(c: char) -> bool {
    c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c)
}

fn quoted(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    for c in text.chars() {
        match c {
            '\\' | '"' => write!(f, "\\{c}")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            c if needs_escape(c) => write!(f, "\\u{{{:x}}}", u32::from(c))?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<SCRIPT>
<BLOCK label="朝">
<OPERATOR type="=">
<CREATE type="LOCAL">MOVE</CREATE>
<OPERATOR type="MINUS">
<CREATE type="INT">32</CREATE>
</OPERATOR>
</OPERATOR>
<RESOURCE no="0">
<CREATE type="INT">0</CREATE>
<CREATE type="GSCRIPT">1</CREATE>
<CREATE type="STR">あら。　&#xF8F1;くん。</CREATE>
<CREATE type="INT">0</CREATE>
<CREATE type="INT">0</CREATE>
</RESOURCE>
<FUNCTION name="MESSAGE"/>
<IFBLOCK>
<IF>
<OPERATOR type="&amp;&amp;">
<OPERATOR type="&gt;=">
<CREATE type="GLOBAL">G</CREATE>
<CREATE type="INT">1</CREATE>
</OPERATOR>
<OPERATOR type="&lt;">
<CREATE type="LOCAL">L</CREATE>
<CREATE type="INT">2</CREATE>
</OPERATOR>
</OPERATOR>
<JUMP>
<CREATE type="STR">day::昼</CREATE>
</JUMP>
</IF>
<IF>
<CREATE type="INT">1</CREATE>
<CALL>
<CREATE type="LOCAL">FILE_寮</CREATE>
</CALL>
</IF>
</IFBLOCK>
<RETURN/>
</BLOCK>
<BLOCK>
<GAMEEND/>
</BLOCK>
</SCRIPT>
"#;

    #[test]
    fn sample_listing() {
        let s = XmlScript::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(
            s.listing(),
            "block 朝\n\
             \x20 MOVE = -32\n\
             \x20 resource 0: 0, gscript:1, \"あら。　\\u{f8f1}くん。\", 0, 0\n\
             \x20 MESSAGE()\n\
             \x20 if (global:G >= 1) && (L < 2)\n\
             \x20   jump \"day::昼\"\n\
             \x20 elif 1\n\
             \x20   call FILE_寮\n\
             \x20 end\n\
             \x20 return\n\
             block\n\
             \x20 gameend\n"
        );
    }

    #[test]
    fn listing_marks_values_that_could_be_misread() {
        let value = |kind, text: &str| Node::Value {
            kind,
            text: text.into(),
        };
        let s = XmlScript {
            blocks: vec![Block {
                label: None,
                bare: false,
                body: vec![Node::Function {
                    name: "F".into(),
                    args: vec![
                        value(ValueKind::Local, "12"),
                        value(ValueKind::Local, "a b"),
                        value(ValueKind::Int, "x"),
                        value(ValueKind::Str, "q\"\\\n"),
                        value(ValueKind::Bool, "TRUE"),
                        value(ValueKind::Nil, ""),
                        Node::Operator {
                            op: Operator::Not,
                            args: vec![Node::Operator {
                                op: Operator::Eq,
                                args: vec![value(ValueKind::Int, "1"), value(ValueKind::Int, "2")],
                            }],
                        },
                    ],
                }],
            }],
        };
        assert_eq!(
            s.listing(),
            "block\n  F(local:12, local:\"a b\", int:x, \"q\\\"\\\\\\n\", bool:TRUE, nil:\"\", !(1 == 2))\n"
        );
    }

    #[test]
    fn strings_mut_follows_walk_order() {
        let mut s = XmlScript::parse(SAMPLE.as_bytes()).unwrap();
        let walked: Vec<String> = s
            .walk()
            .filter_map(|n| n.value(ValueKind::Str))
            .map(str::to_owned)
            .collect();
        assert_eq!(walked, ["あら。　\u{f8f1}くん。", "day::昼"]);
        let mut strings = s.strings_mut();
        assert_eq!(strings.len(), 2);
        *strings[0] = "<Hi> & bye".into();
        let bytes = s.to_bytes();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("<CREATE type=\"STR\">&lt;Hi&gt; &amp; bye</CREATE>"));
        assert_eq!(XmlScript::parse(&bytes).unwrap(), s);
    }

    #[test]
    fn sample_parses_and_writes_back() {
        let s = XmlScript::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(s.blocks.len(), 2);
        assert_eq!(s.blocks[0].label.as_deref(), Some("朝"));
        assert_eq!(s.blocks[1].label, None);
        assert_eq!(s.blocks[1].body, [Node::GameEnd]);
        let Node::Resource { no, values } = &s.blocks[0].body[1] else {
            panic!()
        };
        assert_eq!(no, "0");
        assert_eq!(
            values[2],
            Node::Value {
                kind: ValueKind::Str,
                text: "あら。　\u{f8f1}くん。".into()
            }
        );
        let Node::IfBlock(ifs) = &s.blocks[0].body[3] else {
            panic!()
        };
        let Node::Operator {
            op: Operator::And,
            args,
        } = &ifs[0].condition
        else {
            panic!()
        };
        assert!(matches!(
            args[0],
            Node::Operator {
                op: Operator::Ge,
                ..
            }
        ));
        assert!(matches!(
            args[1],
            Node::Operator {
                op: Operator::Lt,
                ..
            }
        ));
        assert_eq!(
            ifs[1].condition,
            Node::Value {
                kind: ValueKind::Int,
                text: "1".into()
            }
        );
        assert_eq!(s.to_string(), SAMPLE);
        // OPERATOR 4, RESOURCE 6, FUNCTION 1, IFBLOCK 13, RETURN 1, GAMEEND 1.
        assert_eq!(s.walk().count(), 26);
        assert!(s.walk().any(|n| matches!(n, Node::Call(_))));
    }

    #[test]
    fn every_type_and_operator_round_trips() {
        for kind in ValueKind::ALL {
            assert_eq!(ValueKind::from_name(kind.name()), Some(kind));
        }
        for op in Operator::ALL {
            assert_eq!(Operator::from_symbol(op.symbol()), Some(op));
            let s = format!(
                "<?xml version=\"1.0\"?>\n<SCRIPT>\n<BLOCK>\n<OPERATOR type=\"{}\">\n\
                 <CREATE type=\"LSCRIPT\">3</CREATE>\n<CREATE type=\"FLOAT\">1.5</CREATE>\n\
                 <CREATE type=\"NIL\"></CREATE>\n</OPERATOR>\n</BLOCK>\n</SCRIPT>\n",
                op.symbol()
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            );
            assert_eq!(XmlScript::parse(s.as_bytes()).unwrap().to_string(), s);
        }
    }

    #[test]
    fn statements_outside_blocks_round_trip() {
        let s = "<?xml version=\"1.0\"?>\n<SCRIPT>\n<BLOCK label=\"a\">\n<RETURN/>\n</BLOCK>\n\
                 <OPERATOR type=\"=\">\n<CREATE type=\"LOCAL\">F</CREATE>\n\
                 <CREATE type=\"INT\">1</CREATE>\n</OPERATOR>\n<RETURN/>\n\
                 <BLOCK label=\"b\">\n<CREATE type=\"STR\">l&apos;eau</CREATE>\n\
                 <CREATE type=\"STR\"></CREATE>\n</BLOCK>\n</SCRIPT>\n";
        let script = XmlScript::parse(s.as_bytes()).unwrap();
        let bare: Vec<_> = script.blocks.iter().map(|b| b.bare).collect();
        assert_eq!(bare, [false, true, false]);
        assert_eq!(script.blocks[1].body.len(), 2);
        assert_eq!(script.blocks[1].label, None);
        assert_eq!(script.to_string(), s);
        assert!(
            script
                .listing()
                .contains("\noutside a block\n  F = 1\n  return\n")
        );
        assert_eq!(
            XmlScript::parse(b"<SCRIPT><IF/></SCRIPT>").unwrap_err(),
            XmlScriptError::Misplaced {
                parent: "statement list".into(),
                child: "IF".into()
            }
        );
    }

    #[test]
    fn targets_split_like_the_engine() {
        let t = |file, label| Target { file, label };
        assert_eq!(Target::parse("day::昼"), t(Some("day"), Some("昼")));
        assert_eq!(Target::parse("::昼"), t(None, Some("昼")));
        assert_eq!(Target::parse("day"), t(Some("day"), None));
        assert_eq!(Target::parse("day:昼"), t(Some("day"), Some("昼")));
        assert_eq!(Target::parse("day:::昼:x"), t(Some("day"), Some("昼:x")));
        assert_eq!(Target::parse(""), t(None, None));
    }

    #[test]
    fn resources_read_like_message_sdll() {
        let s = XmlScript::parse(SAMPLE.as_bytes()).unwrap();
        let view = s.blocks[0].body[1].resource_view().unwrap();
        assert_eq!(
            view,
            ResourceView::Message(Message {
                seen: "1",
                text: "あら。　\u{f8f1}くん。",
                name_plate: 0,
                style: 0,
                voice: None,
                renamed_voice: None,
            })
        );
        let choices = "<SCRIPT><BLOCK><RESOURCE no=\"3\"><CREATE type=\"INT\">1</CREATE>\
                       <CREATE type=\"GSCRIPT\">0</CREATE><CREATE type=\"STR\">a</CREATE>\
                       <CREATE type=\"GSCRIPT\">1</CREATE><CREATE type=\"STR\">b</CREATE>\
                       </RESOURCE></BLOCK></SCRIPT>";
        let s = XmlScript::parse(choices.as_bytes()).unwrap();
        assert_eq!(
            s.blocks[0].body[0].resource_view(),
            Some(ResourceView::Choices(vec![
                Choice {
                    seen: "0",
                    text: "a"
                },
                Choice {
                    seen: "1",
                    text: "b"
                }
            ]))
        );
        // An odd number of choice values, or a wrong kind, fits no layout.
        let bad = choices.replace("<CREATE type=\"STR\">b</CREATE>", "");
        let s = XmlScript::parse(bad.as_bytes()).unwrap();
        assert_eq!(s.blocks[0].body[0].resource_view(), None);
        let bad = choices.replace("\"GSCRIPT\">1", "\"INT\">1");
        let s = XmlScript::parse(bad.as_bytes()).unwrap();
        assert_eq!(s.blocks[0].body[0].resource_view(), None);
        assert_eq!(Node::Return.resource_view(), None);
    }

    #[test]
    fn layout_and_comments_are_ignored() {
        let loose = "\u{feff}<?xml version='1.0'?>\r\n<!-- x -->\r\n<SCRIPT>\r\n  <BLOCK label='a'>\r\n    \
                     <FUNCTION name=\"WIPE\" >\r\n      <CREATE type=\"INT\">2</CREATE>\r\n    </FUNCTION>\r\n    \
                     <FUNCTION name=\"STOPBGM\"></FUNCTION>\r\n  </BLOCK >\r\n</SCRIPT>";
        let s = XmlScript::parse(loose.as_bytes()).unwrap();
        assert_eq!(
            s.to_string(),
            "<?xml version=\"1.0\"?>\n<SCRIPT>\n<BLOCK label=\"a\">\n<FUNCTION name=\"WIPE\">\n\
             <CREATE type=\"INT\">2</CREATE>\n</FUNCTION>\n<FUNCTION name=\"STOPBGM\"/>\n</BLOCK>\n</SCRIPT>\n"
        );
    }

    #[test]
    fn text_keeps_its_spaces_and_escapes() {
        let s = "<SCRIPT><BLOCK><CREATE type=\"STR\"> a&amp;b&#60;&#x3E;\u{3000}</CREATE></BLOCK></SCRIPT>";
        let s = XmlScript::parse(s.as_bytes()).unwrap();
        let text = " a&b<>\u{3000}";
        assert_eq!(
            s.blocks[0].body,
            [Node::Value {
                kind: ValueKind::Str,
                text: text.into()
            }]
        );
        assert!(s.to_string().contains("> a&amp;b&lt;&gt;\u{3000}</CREATE>"));
    }

    #[test]
    fn errors() {
        let parse = |s: &str| XmlScript::parse(s.as_bytes()).unwrap_err();
        assert_eq!(XmlScript::parse(b"\xff"), Err(XmlScriptError::NotUtf8));
        assert_eq!(
            parse("<SCRIPT><BLOCK></SCRIPT>"),
            XmlScriptError::Mismatch {
                open: "BLOCK".into(),
                found: "SCRIPT".into()
            }
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><FOO/></BLOCK></SCRIPT>"),
            XmlScriptError::UnknownElement("FOO".into())
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><OPERATOR type=\"**\"/></BLOCK></SCRIPT>"),
            XmlScriptError::UnknownOperator("**".into())
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><CREATE type=\"REAL\">1</CREATE></BLOCK></SCRIPT>"),
            XmlScriptError::UnknownType("REAL".into())
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><FUNCTION/></BLOCK></SCRIPT>"),
            XmlScriptError::MissingAttribute {
                element: "FUNCTION".into(),
                attribute: "name"
            }
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><JUMP/></BLOCK></SCRIPT>"),
            XmlScriptError::Arity("JUMP", "one child")
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><RETURN>x</RETURN></BLOCK></SCRIPT>"),
            XmlScriptError::UnexpectedText("RETURN".into())
        );
        assert_eq!(
            parse("<SCRIPT><BLOCK><IFBLOCK><IF/></IFBLOCK></BLOCK></SCRIPT>"),
            XmlScriptError::Arity("IF", "a condition")
        );
        assert!(matches!(
            parse("<SCRIPT></SCRIPT><x/>"),
            XmlScriptError::Syntax(..)
        ));
        assert!(matches!(
            parse("<SCRIPT a=\"&bad;\"/>"),
            XmlScriptError::Syntax(..)
        ));
    }

    fn value(kind: ValueKind, text: &str) -> Node {
        Node::Value {
            kind,
            text: text.into(),
        }
    }

    #[test]
    fn signatures_check_arguments() {
        let load_char = signature("LOADCHAR").unwrap();
        let name = value(ValueKind::Str, "ST_MAI1a");
        let int = value(ValueKind::Int, "5");
        let local = value(ValueKind::Local, "制服番号");
        assert!(load_char.accepts(&[name.clone(), local.clone(), int.clone()]));
        assert!(!load_char.accepts(&[]));
        assert!(!load_char.accepts(std::slice::from_ref(&int)));
        assert!(!load_char.accepts(&[name.clone(), name.clone()]));
        assert!(!load_char.accepts(&vec![name.clone(); 7]));

        let select = signature("SELECT").unwrap();
        let cond = Node::Operator {
            op: Operator::Eq,
            args: vec![local.clone(), int.clone()],
        };
        assert!(select.accepts(&[local.clone(), value(ValueKind::Bool, "TRUE"), cond.clone()]));
        assert!(!select.accepts(&[cond, local]));
        assert!(signature("MESSAGE").unwrap().accepts(&[]));
        assert!(
            !signature("MESSAGE")
                .unwrap()
                .accepts(std::slice::from_ref(&int))
        );
        assert!(signature("SCROLLBG").is_none());
        let quake = signature("QUAKEX").unwrap();
        assert!(quake.accepts(&[int.clone(), int.clone(), int.clone()]));
        assert!(!quake.accepts(&[int.clone(), int.clone(), int.clone(), int.clone()]));
        // Summer Radish 2 swaps the game's own module, keeps the others.
        let module = |name| summer_radish2_signature(name).map(|s| s.module);
        assert_eq!(module("MAPSELECT"), Some("SummerRadish2.sdll"));
        assert_eq!(module("KANJYOINFO"), Some("SummerRadish2.sdll"));
        assert_eq!(module("MESSAGE"), Some("Message.sdll"));
        assert_eq!(module("BYTEVIEW"), None);
        assert!(signature("KANJYOINFO").is_none());
    }

    #[test]
    fn picture_suffixes() {
        assert_eq!(picture_suffix(0), "");
        assert_eq!(picture_suffix(2), "B");
        assert_eq!(picture_suffix(24), "X");
        assert_eq!(picture_suffix(0x1000), "0");
        assert_eq!(picture_suffix(0x1002), "2");
        assert_eq!(picture_suffix(0x3007), "007");
        assert_eq!(picture_suffix(0x1_0000), "_H");
        assert_eq!(picture_suffix(0x1_0000 + 25), "Y_H");
    }
}
