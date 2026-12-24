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
//! <FUNCTION name="MESSAGE"/>     empty elements are self-closing
//! </BLOCK>
//! </SCRIPT>
//! ```
//!
//! Only `CREATE` holds text. `&`, `<` and `>` are escaped as entities, and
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

/// Kind of a `CREATE` value (`type` attribute).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ValueKind {
    /// `INT`: a decimal integer.
    Int,
    /// `STR`: a string (text, file names, `file::label` targets).
    Str,
    /// `BOOL`: `TRUE` in every shipped script.
    Bool,
    /// `GLOBAL`: a variable kept across games.
    Global,
    /// `LOCAL`: a variable of the current game.
    Local,
    /// `GSCRIPT`: an id in a `RESOURCE` (speaker, voice and choice slots).
    GScript,
}

impl ValueKind {
    pub const ALL: [Self; 6] = [
        Self::Int,
        Self::Str,
        Self::Bool,
        Self::Global,
        Self::Local,
        Self::GScript,
    ];

    /// The `type` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "INT",
            Self::Str => "STR",
            Self::Bool => "BOOL",
            Self::Global => "GLOBAL",
            Self::Local => "LOCAL",
            Self::GScript => "GSCRIPT",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// `OPERATOR` type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Operator {
    /// `=`: assignment, first operand is the variable.
    Assign,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    And,
    Or,
    /// `MINUS`: one operand, negated.
    Minus,
}

impl Operator {
    pub const ALL: [Self; 12] = [
        Self::Assign,
        Self::Eq,
        Self::Ne,
        Self::Lt,
        Self::Le,
        Self::Gt,
        Self::Ge,
        Self::Add,
        Self::Sub,
        Self::And,
        Self::Or,
        Self::Minus,
    ];

    /// The `type` attribute, unescaped.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::And => "&&",
            Self::Or => "||",
            Self::Minus => "MINUS",
        }
    }

    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.symbol() == symbol)
    }
}

/// One `IF` of an `IFBLOCK`: the first child is the condition (an
/// `OPERATOR`, or `INT` for a branch that always runs), the rest its body.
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
    /// `RESOURCE no=…`: data for the next `FUNCTION` (message text, choices).
    Resource {
        no: String,
        values: Vec<Node>,
    },
    /// `IFBLOCK`: the first `IF` whose condition holds runs.
    IfBlock(Vec<If>),
    /// `JUMP`: to a label (`file::label`, or a variable holding one).
    Jump(Box<Node>),
    /// `CALL`: like `JUMP`, returning at `RETURN`.
    Call(Box<Node>),
    Return,
    GameStart,
    GameEnd,
}

/// A `BLOCK`, the unit `JUMP` and `CALL` reach by label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub label: Option<String>,
    pub body: Vec<Node>,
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
        let blocks = root
            .into_children()?
            .into_iter()
            .map(|e| {
                if e.name != "BLOCK" {
                    return Err(misplaced("SCRIPT", &e));
                }
                let label = e.optional_attribute("label")?;
                let body = nodes(e.into_children()?)?;
                Ok(Block { label, body })
            })
            .collect::<Result<_, _>>()?;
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
        Node::Value { kind, text } => {
            if text.is_empty() {
                open(out, "CREATE", Some(("type", kind.name())), true);
            } else {
                let _ = write!(out, "<CREATE type=\"{}\">", kind.name());
                escape(out, text, false);
                out.push_str("</CREATE>\n");
            }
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
            parse("<SCRIPT><BLOCK><OPERATOR type=\"*\"/></BLOCK></SCRIPT>"),
            XmlScriptError::UnknownOperator("*".into())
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
}
