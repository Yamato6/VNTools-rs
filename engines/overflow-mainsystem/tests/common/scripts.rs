//! XML script checks shared by the Summer Radish tests (FORMATS.md, "XML
//! scripts"). 妹でいこう！ has `.scr` scripts and uses none of this.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, HashSet};

use overflow_mainsystem::xml_script::{
    MAX_CHOICES, Node, Operator, PLAYER_NAME_BASE, ResourceView, Target, ValueKind, XmlScript,
};

/// Every statement list: block bodies and `IF` bodies, nested ones too.
pub fn statement_lists<'a>(body: &'a [Node], out: &mut Vec<&'a [Node]>) {
    out.push(body);
    for n in body {
        if let Node::IfBlock(ifs) = n {
            for i in ifs {
                statement_lists(&i.body, out);
            }
        }
    }
}

/// What [`follow_the_engine`] counted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EngineCounts {
    pub messages: usize,
    pub voiced: usize,
    pub renamed: usize,
    pub choices: usize,
    /// `JUMP`/`CALL` targets that are a `STR`.
    pub literal: usize,
    /// Literal targets without a label.
    pub whole_file: usize,
    /// Targets held in a variable.
    pub dynamic: usize,
}

/// What `SCRIPT.mod` and `Message.sdll` expect of the scripts, keyed by
/// upper-cased file stem: resources numbered from 0 in file order, each
/// followed by the function that reads it, unique GSCRIPT flags, `else`
/// only last, and every literal JUMP/CALL target naming one of the scripts
/// and a label in it.
pub fn follow_the_engine(scripts: &BTreeMap<String, XmlScript>) -> EngineCounts {
    let labels: BTreeMap<&str, HashSet<&str>> = scripts
        .iter()
        .map(|(f, s)| {
            let l = s.blocks.iter().filter_map(|b| b.label.as_deref());
            (f.as_str(), l.collect())
        })
        .collect();

    let mut c = EngineCounts::default();
    for (file, script) in scripts {
        let mut lists = Vec::new();
        for b in &script.blocks {
            statement_lists(&b.body, &mut lists);
        }
        // `walk` goes in file order.
        let mut next_no = 0;
        let mut seen = HashSet::new();
        for n in script.walk() {
            if let Node::Resource { no, values } = n {
                assert_eq!(*no, next_no.to_string(), "{file}: resource order");
                next_no += 1;
                for v in values {
                    if let Some(id) = v.value(ValueKind::GScript) {
                        assert!(id.parse::<u32>().is_ok(), "{file}: GSCRIPT {id}");
                        assert!(seen.insert(id), "{file}: GSCRIPT {id} twice");
                    }
                }
            }
        }
        for list in &lists {
            for (i, n) in list.iter().enumerate() {
                match n {
                    Node::Resource { no, .. } => {
                        let view = n
                            .resource_view()
                            .unwrap_or_else(|| panic!("{file}: resource {no} fits no layout"));
                        let Some(Node::Function { name, args }) = list.get(i + 1) else {
                            panic!("{file}: resource {no} not followed by a function");
                        };
                        match view {
                            ResourceView::Message(m) => {
                                assert_eq!(name, "MESSAGE", "{file}: resource {no}");
                                assert!(args.is_empty());
                                assert!(m.style & 0xfff != 0 && m.style & !0x8fff == 0);
                                assert!(
                                    m.text
                                        .chars()
                                        .all(|c| !('\u{e000}'..='\u{f8ff}').contains(&c)
                                            || (PLAYER_NAME_BASE..='\u{f8f7}').contains(&c))
                                );
                                c.messages += 1;
                                c.voiced += usize::from(m.voice.is_some());
                                c.renamed += usize::from(m.renamed_voice.is_some());
                            }
                            ResourceView::Choices(ch) => {
                                assert_eq!(name, "SELECT", "{file}: resource {no}");
                                assert!(ch.len() <= MAX_CHOICES);
                                // The result variable, then one "enabled"
                                // expression per choice.
                                assert_eq!(args.len(), 1 + ch.len(), "{file}: resource {no}");
                                assert!(args[0].value(ValueKind::Local).is_some());
                                c.choices += 1;
                            }
                        }
                    }
                    Node::Function { name, .. } if name == "MESSAGE" || name == "SELECT" => {
                        assert!(
                            i > 0 && matches!(list[i - 1], Node::Resource { .. }),
                            "{file}: {name} without a resource"
                        );
                    }
                    Node::IfBlock(ifs) => {
                        for (k, branch) in ifs.iter().enumerate() {
                            assert!(!branch.body.is_empty(), "{file}: IF without a body");
                            match &branch.condition {
                                Node::Operator { .. } => {}
                                cond => {
                                    assert_eq!(cond.value(ValueKind::Int), Some("1"), "{file}");
                                    assert_eq!(k, ifs.len() - 1, "{file}: else not last");
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for n in script.walk() {
            let (Node::Jump(t) | Node::Call(t)) = n else {
                continue;
            };
            let Some(s) = t.value(ValueKind::Str) else {
                assert!(t.value(ValueKind::Local).is_some(), "{file}: target {t:?}");
                c.dynamic += 1;
                continue;
            };
            let target = Target::parse(s);
            let to = target.file.map_or(file.clone(), str::to_uppercase);
            let Some(l) = labels.get(to.as_str()) else {
                panic!("{file}: {s}: no such script");
            };
            match target.label {
                Some(label) => assert!(l.contains(label), "{file}: {s}: no such label"),
                None => c.whole_file += 1,
            }
            c.literal += 1;
        }
    }
    c
}

/// A picture a script asks `Graphic.sdll` for.
pub struct PictureCall<'a> {
    pub file: &'a str,
    pub function: &'a str,
    /// Folder and base name, before the suffix.
    pub stem: String,
    pub extension: &'static str,
    /// The suffix values: the constant argument, or every constant assigned
    /// to the variable passed (or that a module sets it to); `None` when
    /// computed.
    pub suffixes: Option<Vec<i32>>,
}

/// Every `LOADBACK`, `LOADEVENT`, `LOADCHAR` and `LOADADDCHAR` call;
/// `set_by_modules` gives the values a module function writes to a variable.
pub fn picture_calls<'a>(
    scripts: &'a [(String, XmlScript)],
    set_by_modules: &[(&'a str, &[i32])],
) -> Vec<PictureCall<'a>> {
    // Constants assigned to variables anywhere, for suffix arguments.
    let mut assigned: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();
    for (var, values) in set_by_modules {
        assigned.entry(var).or_default().extend(*values);
    }
    for (_, script) in scripts {
        for n in script.walk() {
            if let Node::Operator {
                op: Operator::Assign,
                args,
            } = n
                && let [Node::Value { text: var, .. }, value] = args.as_slice()
                && let Some(v) = value.value(ValueKind::Int)
            {
                assigned.entry(var).or_default().insert(v.parse().unwrap());
            }
        }
    }
    let mut calls = Vec::new();
    for (file, script) in scripts {
        for n in script.walk() {
            let Node::Function { name, args } = n else {
                continue;
            };
            let (folder, extension) = match name.as_str() {
                "LOADBACK" => ("", "BGD"),
                "LOADEVENT" => ("", "CGD"),
                "LOADCHAR" => ("", "CHR"),
                "LOADADDCHAR" => ("ADDCHAR/", "CHR"),
                _ => continue,
            };
            let base = args[0].value(ValueKind::Str).unwrap();
            let values = |n: &Node| -> Option<BTreeSet<i32>> {
                match n {
                    Node::Value { kind, text } if *kind == ValueKind::Int => {
                        Some(BTreeSet::from([text.parse().unwrap()]))
                    }
                    Node::Value { text, .. } => assigned.get(text.as_str()).cloned(),
                    _ => None,
                }
            };
            let suffixes = match args.get(1) {
                None => Some(vec![0]),
                // A sum of two known values: every pair.
                Some(Node::Operator {
                    op: Operator::Add,
                    args: terms,
                }) if terms.len() == 2 => match (values(&terms[0]), values(&terms[1])) {
                    (Some(a), Some(b)) => Some(
                        a.iter()
                            .flat_map(|x| b.iter().map(move |y| x + y))
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect(),
                    ),
                    _ => None,
                },
                Some(n) => values(n).map(|s| s.into_iter().collect()),
            };
            calls.push(PictureCall {
                file,
                function: name,
                stem: format!("{folder}{base}"),
                extension,
                suffixes,
            });
        }
    }
    calls
}

/// The upper-cased `SOUND.cmp` member a `PLAYBGM`, `FADEOUTBGM` or `PLAYSE`
/// call names, if it names one.
pub fn sound_member(function: &str, args: &[Node]) -> Option<String> {
    let sound = match function {
        "PLAYBGM" | "FADEOUTBGM" => format!("BGM/{}", args.first()?.value(ValueKind::Str)?),
        "PLAYSE" => args[0].value(ValueKind::Str)?.to_string(),
        _ => return None,
    };
    Some(format!("{sound}.OGG").to_uppercase())
}
