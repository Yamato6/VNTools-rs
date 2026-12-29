//! `.dsf` scripts: Shift-JIS text, one statement per line, classified the
//! way the engine's `Script_Dispatch` (`0x417a60`) does it.
//!
//! [`Script`] keeps every line with its ending, so it always writes back the
//! bytes it was read from. [`Statement::parse`] classifies one line; it never
//! fails, since the engine treats anything it does not recognize as text.

use std::fmt;

/// Size of the engine's script buffer: a longer script overruns it.
pub const MAX_SCRIPT: usize = 0x40000;
/// The longest line, without its ending, that the engine reads; a longer
/// one stops the script.
pub const MAX_LINE: usize = 1027;

/// How a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEnd {
    /// `\r\n`.
    CrLf,
    /// A lone `\n`.
    Lf,
    /// End of file.
    None,
}

impl LineEnd {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            LineEnd::CrLf => b"\r\n",
            LineEnd::Lf => b"\n",
            LineEnd::None => b"",
        }
    }
}

/// One line of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Byte position of the line's start in the script (what the engine's
    /// already-read marks count).
    pub offset: usize,
    /// The line without its ending.
    pub body: Vec<u8>,
    pub end: LineEnd,
}

impl Line {
    pub fn statement(&self) -> Statement<'_> {
        Statement::parse(&self.body)
    }
}

/// A whole script, line by line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    pub lines: Vec<Line>,
}

impl Script {
    /// Splits a script into lines. A line ends at `\r\n` or at a lone `\n`;
    /// the last line may have no ending.
    pub fn parse(data: &[u8]) -> Script {
        let mut lines = Vec::new();
        let mut start = 0;
        while start < data.len() {
            let (body_end, end, next) = match data[start..].iter().position(|&b| b == b'\n') {
                Some(i) => {
                    let lf = start + i;
                    if lf > start && data[lf - 1] == b'\r' {
                        (lf - 1, LineEnd::CrLf, lf + 1)
                    } else {
                        (lf, LineEnd::Lf, lf + 1)
                    }
                }
                None => (data.len(), LineEnd::None, data.len()),
            };
            lines.push(Line {
                offset: start,
                body: data[start..body_end].to_vec(),
                end,
            });
            start = next;
        }
        Script { lines }
    }

    /// The script's bytes: the input of [`Script::parse`] unchanged, unless
    /// lines were edited.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for line in &self.lines {
            out.extend_from_slice(&line.body);
            out.extend_from_slice(line.end.bytes());
        }
        out
    }
}

/// A command of the dispatch table.
#[derive(Debug, PartialEq, Eq)]
pub struct Op {
    /// The prefix that selects it, trailing space included where the
    /// engine has one (`TS 0` is a command, `TS0` is text).
    pub name: &'static str,
    /// Handler number: position in the table, counted from 1.
    pub number: u8,
    /// Address of the handler in `cc.exe`.
    pub handler: u32,
    /// The `sscanf` formats the handler reads its arguments with; empty if
    /// it reads none. `$` has two and takes the one that converts more.
    pub formats: &'static [&'static str],
}

impl Op {
    /// The name without its trailing space.
    pub fn keyword(&self) -> &'static str {
        self.name.trim_end()
    }
}

macro_rules! ops {
    ($( $n:literal $name:literal $handler:literal [$($format:literal),*] )*) => {
        /// The engine's 58 command names (`0x49f20c`), in the order
        /// `Script_Dispatch` tries them, with handlers from `Script_Init`
        /// (`0x417d40`).
        pub static OPS: [Op; 58] = [$(Op {
            name: $name,
            number: $n,
            handler: $handler,
            formats: &[$($format),*],
        }),*];
    };
}

ops! {
    1 ">" 0x415500 []
    2 "CSQ" 0x415530 ["CSQ %d %d %d %d %d %d %d"]
    3 "TH" 0x4155a0 []
    4 "TL" 0x4155e0 []
    5 "TP" 0x415620 []
    6 "TC" 0x415660 []
    7 "TN" 0x415680 []
    8 "TWS" 0x4156a0 ["TWS %d"]
    9 "TWP" 0x4156f0 ["TWP %d"]
    10 "TS " 0x415730 ["TS %d"]
    11 "FSZ " 0x415790 ["FSZ %d"]
    12 "FCO " 0x4157e0 ["FCO %d %d %d"]
    13 "SCL " 0x415840 ["SCL %s"]
    14 "SCM" 0x4158a0 []
    15 "BC" 0x414e30 ["BC %d %d %d"]
    16 "GL" 0x414e90 ["GL %d %s"]
    17 "GI" 0x414f80 ["GI %d %d"]
    18 "GO" 0x414ff0 ["GO %d %d"]
    19 "GP" 0x4150f0 ["GP %d %d %d %d"]
    20 "GD" 0x4150b0 []
    21 "GS" 0x415060 ["GS %d %d"]
    22 "CIN" 0x4152b0 ["CIN %d %d %d %d %d"]
    23 "CR" 0x415270 ["CR %d"]
    24 "CSI" 0x415320 []
    25 "CSO" 0x415340 []
    26 "CSC" 0x415360 ["CSC %d %d %d"]
    27 "SEF" 0x415420 ["SEF %d %d"]
    28 "CP" 0x4153d0 ["CP %d %d"]
    29 "AL" 0x415220 ["AL %d"]
    30 "WVP " 0x4158c0 ["WVP %d %s %d %d %d"]
    31 "WVS " 0x415990 ["WVS %d %d %d"]
    32 "MVP" 0x4159f0 ["MVP %s %d"]
    33 "MVS" 0x416ed0 []
    34 "SWITCH" 0x4165d0 ["SWITCH %s %d"]
    35 "0" 0x4165c0 []
    36 "1" 0x4165c0 []
    37 "2" 0x4165c0 []
    38 "3" 0x4165c0 []
    39 "4" 0x4165c0 []
    40 "5" 0x4165c0 []
    41 "6" 0x4165c0 []
    42 "7" 0x4165c0 []
    43 "8" 0x4165c0 []
    44 "9" 0x4165c0 []
    45 "IF" 0x4162b0 ["IF %s %s %s %s"]
    46 "ELSE" 0x4165c0 []
    47 "$" 0x415f90 ["$%s %s %d", "$%s %s $%s"]
    48 "RD" 0x4165c0 []
    49 "JMP" 0x415df0 ["JMP %s"]
    50 "JF" 0x415cd0 ["JF %s"]
    51 ":" 0x4165c0 []
    52 "CALL" 0x415ae0 ["CALL %s"]
    53 "RET" 0x415c50 []
    54 "WT " 0x416840 ["WT %d %d"]
    55 "WOPEN " 0x416990 ["WOPEN %d %s %d %d %d %d"]
    56 "WCLOSE " 0x416a50 ["WCLOSE %d"]
    57 "DST" 0x416a90 []
    58 "GEF" 0x415190 ["GEF %d %d %d"]
}

/// Number of `%` conversions in a format.
fn conversions(format: &str) -> usize {
    format.matches('%').count()
}

/// One argument read by a `%d` or `%s` conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg<'a> {
    Int(i32),
    Str(&'a [u8]),
}

impl fmt::Display for Arg<'_> {
    /// `%s` arguments as Shift-JIS bytes shown lossily; use the bytes
    /// themselves for anything but a listing.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Arg::Int(n) => write!(f, "{n}"),
            Arg::Str(s) => f.write_str(&String::from_utf8_lossy(s)),
        }
    }
}

/// A line that selected a command of [`OPS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command<'a> {
    pub op: &'static Op,
    /// Which of `op.formats` was used (0 when it has none).
    pub format: usize,
    /// What the format converted, in order, until the first conversion
    /// that failed: lines with fewer arguments than the format are normal
    /// (`CSQ 0 1 1`), the handlers do not check the count.
    pub args: Vec<Arg<'a>>,
    /// The line after the last thing the format matched.
    pub rest: &'a [u8],
    /// For `IF` and `ELSE`: where, in the line, the statement they run
    /// starts (see [`Statement::parse`]).
    pub then: Option<usize>,
}

impl Command<'_> {
    /// Conversions in the format used.
    pub fn expected_args(&self) -> usize {
        self.op
            .formats
            .get(self.format)
            .map_or(0, |f| conversions(f))
    }
}

/// What one line does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement<'a> {
    /// An empty line (skipped).
    Blank,
    /// A line starting with `/` (skipped).
    Comment(&'a [u8]),
    /// A line starting with `:`, the label without it (skipped; target of
    /// `JMP`).
    Label(&'a [u8]),
    /// A line shown as text: one starting with a full-width character, or
    /// one that matches no command (`Cmd_Text`).
    Text(&'a [u8]),
    /// A `>` line: the text after `>`, shown in another window style
    /// (`Cmd_TextGt`).
    TextGt(&'a [u8]),
    Command(Command<'a>),
}

impl<'a> Statement<'a> {
    /// Classifies a line (without its ending) as `Script_Step` and
    /// `Script_Dispatch` do.
    ///
    /// The engine first asks Windows whether the first character is
    /// full-width and, if so, shows the line as text; otherwise it takes the
    /// first command name the line starts with, and shows the line as text
    /// if there is none. Every name is ASCII and no ASCII character is
    /// full-width, so the first test never changes the outcome: a line is
    /// text exactly when it starts with no name.
    ///
    /// `IF a op b x ...`: when the condition holds the engine goes back to
    /// the last place in the line where the fourth word `x` appears and runs
    /// the line from there as a statement of its own (`IF $B == 1 JMP L1`,
    /// `IF $B == 0 $B = 1`); `then` is that position. When it does not hold
    /// and the next line starts with `ELSE `, it runs that line from its
    /// sixth byte; an `ELSE` line reached otherwise is skipped.
    pub fn parse(line: &'a [u8]) -> Statement<'a> {
        match line.first() {
            None => return Statement::Blank,
            Some(b'/') => return Statement::Comment(line),
            Some(b':') => return Statement::Label(&line[1..]),
            _ => {}
        }
        let Some(op) = OPS.iter().find(|op| line.starts_with(op.name.as_bytes())) else {
            return Statement::Text(line);
        };
        if op.name == ">" {
            return Statement::TextGt(&line[1..]);
        }
        let (format, args, rest) = op
            .formats
            .iter()
            .enumerate()
            .map(|(i, format)| {
                let (args, rest) = scan(line, format.as_bytes());
                (i, args, rest)
            })
            // The first format among those that convert the most.
            .rev()
            .max_by_key(|(_, args, _)| args.len())
            .unwrap_or((0, Vec::new(), &line[op.name.len()..]));
        let then = match op.name {
            "IF" => match args.get(3) {
                Some(Arg::Str(word)) => rfind(line, word),
                _ => None,
            },
            "ELSE" => line.starts_with(b"ELSE ").then_some(5),
            _ => None,
        };
        Statement::Command(Command {
            op,
            format,
            args,
            rest,
            then,
        })
    }
}

/// The last position of `needle` in `haystack`.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .rev()
        .find(|&i| haystack[i..].starts_with(needle))
}

/// Whitespace as the C runtime's `isspace` sees it.
fn is_space(b: u8) -> bool {
    b == b' ' || (0x09..=0x0d).contains(&b)
}

/// `sscanf` for the formats of [`OPS`]: literal bytes, whitespace (any
/// amount, none included), `%d` and `%s`. Returns what was converted until
/// the first failure and the input after the last literal or conversion
/// matched (whitespace skipped before a failure stays in it).
fn scan<'a>(input: &'a [u8], format: &[u8]) -> (Vec<Arg<'a>>, &'a [u8]) {
    let mut args = Vec::new();
    let mut pos = 0;
    let mut matched = 0;
    let mut f = 0;
    while f < format.len() {
        let c = format[f];
        if is_space(c) {
            while pos < input.len() && is_space(input[pos]) {
                pos += 1;
            }
            f += 1;
            continue;
        }
        if c == b'%' && f + 1 < format.len() {
            let mut p = pos;
            while p < input.len() && is_space(input[p]) {
                p += 1;
            }
            let start = p;
            match format[f + 1] {
                b'd' => {
                    let negative = matches!(input.get(p), Some(b'-'));
                    if matches!(input.get(p), Some(b'-' | b'+')) {
                        p += 1;
                    }
                    let digits = p;
                    let mut value: i32 = 0;
                    while p < input.len() && input[p].is_ascii_digit() {
                        value = value
                            .wrapping_mul(10)
                            .wrapping_add(i32::from(input[p] - b'0'));
                        p += 1;
                    }
                    if p == digits {
                        break;
                    }
                    args.push(Arg::Int(if negative {
                        value.wrapping_neg()
                    } else {
                        value
                    }));
                }
                b's' => {
                    while p < input.len() && !is_space(input[p]) {
                        p += 1;
                    }
                    if p == start {
                        break;
                    }
                    args.push(Arg::Str(&input[start..p]));
                }
                _ => break,
            }
            pos = p;
            matched = p;
            f += 2;
            continue;
        }
        if input.get(pos) != Some(&c) {
            break;
        }
        pos += 1;
        matched = pos;
        f += 1;
    }
    (args, &input[matched..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(line: &[u8]) -> Command<'_> {
        match Statement::parse(line) {
            Statement::Command(c) => c,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn table_numbers_follow_positions() {
        for (i, op) in OPS.iter().enumerate() {
            assert_eq!(usize::from(op.number), i + 1, "{}", op.name);
        }
    }

    #[test]
    fn lines_keep_their_endings() {
        let data = b"TP\r\nGL 1 a\n\r\n\nlast";
        let script = Script::parse(data);
        let ends: Vec<_> = script.lines.iter().map(|l| l.end).collect();
        assert_eq!(
            ends,
            [
                LineEnd::CrLf,
                LineEnd::Lf,
                LineEnd::CrLf,
                LineEnd::Lf,
                LineEnd::None
            ]
        );
        assert_eq!(script.lines[1].offset, 4);
        assert_eq!(script.to_bytes(), data);
        assert!(Script::parse(b"").lines.is_empty());
    }

    #[test]
    fn classification() {
        assert_eq!(Statement::parse(b""), Statement::Blank);
        assert_eq!(Statement::parse(b"//note"), Statement::Comment(b"//note"));
        assert_eq!(
            Statement::parse(b":SCENE001"),
            Statement::Label(b"SCENE001")
        );
        assert_eq!(Statement::parse(b">abc"), Statement::TextGt(b"abc"));
        // No name matches: text, as is a line starting with a space.
        assert_eq!(Statement::parse(b"NAME x"), Statement::Text(b"NAME x"));
        assert_eq!(Statement::parse(b"TS0"), Statement::Text(b"TS0"));
        assert_eq!(Statement::parse(b" TP"), Statement::Text(b" TP"));
        // Shift-JIS text.
        let text = "太一「……」".as_bytes();
        assert_eq!(Statement::parse(text), Statement::Text(text));
        assert_eq!(command(b"TS 1").op.name, "TS ");
        assert_eq!(command(b"TWS 1").op.name, "TWS");
    }

    #[test]
    fn arguments() {
        let c = command(b"WVP 1 bgm012.ogg 0 0 0");
        assert_eq!(
            c.args,
            [
                Arg::Int(1),
                Arg::Str(b"bgm012.ogg"),
                Arg::Int(0),
                Arg::Int(0),
                Arg::Int(0)
            ]
        );
        assert_eq!(c.rest, b"");

        let c = command(b"CSQ 0 1 1");
        assert_eq!(c.args.len(), 3);
        assert_eq!(c.expected_args(), 7);

        let c = command(b"WT -5 x");
        assert_eq!(c.args, [Arg::Int(-5)]);
        assert_eq!(c.rest, b" x");

        let c = command(b"$A = 1");
        assert_eq!((c.format, c.args.len()), (0, 3));
        let c = command(b"$A = $B");
        assert_eq!(c.format, 1);
        assert_eq!(c.args, [Arg::Str(b"A"), Arg::Str(b"="), Arg::Str(b"B")]);

        assert_eq!(command(b"TP").args, []);
    }

    #[test]
    fn if_runs_the_rest_of_its_line() {
        let line = b"IF $B == 1 JMP SCENE001";
        let c = command(line);
        assert_eq!(c.then, Some(11));
        assert_eq!(command(&line[11..]).op.name, "JMP");

        // The last occurrence of the fourth word.
        let line = b"IF $B == 0 $B = 1";
        assert_eq!(command(line).then, Some(11));

        assert_eq!(command(b"IF $B == 0").then, None);
        assert_eq!(command(b"ELSE JMP X").then, Some(5));
        assert_eq!(command(b"ELSE").then, None);
    }
}
