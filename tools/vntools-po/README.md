# vntools-po

A small reader and writer of gettext **PO** files, the format of translation
tools such as Poedit, Lokalize, Weblate, Crowdin and OmegaT. Every engine
crate exports its text and reads translations with it.

How to translate a game is in the [user manual](../../docs/MANUAL.md#translating-a-game).

## Use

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

Supported: the header entry, `msgctxt`, `msgid`, `msgstr`, multi-line
strings, translator comments (`# `), extracted comments (`#.`),
references (`#:`), flags (`#,`, such as `fuzzy`), and obsolete entries
(`#~`, skipped). Plural forms are rejected: game scripts do not use them.
Errors give the line number.

## Helpers

For the engines that write their text back in the game's own encoding:

| | |
|---|---|
| `CharMap` | the [character map](../../docs/MANUAL.md#characters-that-the-game-lacks) of a patched font, one `á=ｱ` per line. `apply` writes a translation with the replacements, `reverse` shows a script's text with the originals |
| `txt::read_txt` | the text files of the Python VNTools (`ID\|0xADDRESS\|TEXT`), to import translations made with them |
