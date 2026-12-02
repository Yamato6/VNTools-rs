# vntools-po

A small reader and writer for gettext **PO** files, the format that
translation tools (Poedit, Lokalize, Weblate, Crowdin, OmegaT) work with.
The engine crates export their script text as PO catalogs and read
translations back from them; see [`overflow-adv2`](../overflow-adv2/)
(`vntools adv2 text`).

Supported: the header entry, `msgctxt`, `msgid`, `msgstr`, multi-line
strings, translator comments (`# `), extracted comments (`#.`),
references (`#:`), flags (`#,`, such as `fuzzy`), and obsolete entries
(`#~`, skipped). Plural forms are rejected: game scripts do not use them.
Errors give the line number.

```rust
use vntools_po::Catalog;

let mut catalog = Catalog::parse(&std::fs::read_to_string("hiro01.po")?)?;
for message in &catalog.messages {
    if message.is_translated() {
        println!("{:?} -> {}", message.context, message.string);
    }
}
let text = catalog.write(); // gettext-style output
```
