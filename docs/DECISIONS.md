# Decisions

The settled choices of VNTools-rs, and why they were made. New ones get the
next number and a line in the list of their subject.

### How the project works

* [D1](#d1-no-game-data-in-the-repository) No game data in the repository
* [D9](#d9-vnrevival-depends-on-these-crates-by-git-commit) VNRevival depends on these crates by git commit
* [D10](#d10-one-branch-per-engine) One branch per engine
* [D11](#d11-reverse-engineering-helpers-live-in-the-repository) Reverse-engineering helpers live in the repository
* [D12](#d12-repository-text-is-in-english) Repository text is in English
* [D13](#d13-builds-of-one-engine-share-a-crate) Builds of one engine share a crate
* [D54](#d54-the-crates-are-in-engines-codecs-and-tools) The crates are in `engines/`, `codecs/` and `tools/`
* [D55](#d55-the-documentation-has-one-place-for-each-reader) The documentation has one place for each reader

### Reading formats

* [D2](#d2-fields-come-from-the-program-not-from-guesses) Fields come from the program, not from guesses
* [D3](#d3-other-tools-are-oracles-only) Other tools are oracles only
* [D4](#d4-writers-round-trip) Writers round-trip
* [D5](#d5-every-reader-is-fuzzed) Every reader is fuzzed
* [D8](#d8-vnrevival-is-the-reference-for-what-engine-commands-do) VNRevival is the reference for what engine commands do
* [D14](#d14-save-labels-are-read-the-way-the-engine-reads-them) Save labels are read the way the engine reads them
* [D15](#d15-the-engines-own-code-is-an-oracle-when-the-game-cannot-run) The engine's own code is an oracle when the game cannot run
* [D16](#d16-addresses-name-one-build-checked-by-hash) Addresses name one build, checked by hash
* [D17](#d17-xml-scripts-use-a-small-parser-of-their-own) XML scripts use a small parser of their own
* [D19](#d19-profiles-keep-their-lines-the-engines-form-is-a-second-writer) Profiles keep their lines; the engine's form is a second writer

### Translations

* [D6](#d6-translations-are-gettext-po-files) Translations are gettext PO files
* [D7](#d7-translations-are-applied-at-load-time-by-vnrevival) Translations are applied at load time by VNRevival
* [D18](#d18-xml-script-texts-are-keyed-by-str-number) XML script texts are keyed by `STR` number
* [D21](#d21-ported-engines-rebuild-their-text-into-the-games-files) Ported engines rebuild their text into the game's files
* [D22](#d22-fs-translations-keep-ascii-narrow) FS translations keep ASCII narrow
* [D23](#d23-character-maps-and-the-python-text-files-are-shared) Character maps and the Python text files are shared
* [D32](#d32-catsystem2-speakers-names-are-one-message-per-script) CatSystem2 speakers' names are one message per script
* [D36](#d36-bgi-speakers-names-are-one-message-per-script) BGI speakers' names are one message per script
* [D38](#d38-bgi-translations-can-be-written-as-loose-scripts) BGI translations can be written as loose scripts
* [D42](#d42-kirikiri-text-is-keyed-as-in-the-python-tool-and-names-are-checked) KiriKiri text is keyed as in the Python tool, and names are checked
* [D45](#d45-a-dropped-result-is-not-a-read-flag) A dropped result is not a read flag
* [D46](#d46-siglusengine-text-leaves-out-empty-strings) SiglusEngine text leaves out empty strings
* [D61](#d61-save-progress-texts-are-not-translated) Save progress texts are not translated
* [D62](#d62-マジカルユニティー-text-is-keyed-by-profile-key-and-module-address) マジカル★ユニティー text is keyed by profile key and module address

### Ported engines

* [D20](#d20-engines-from-the-python-vntools-are-ported-at-parity) Engines from the Python VNTools are ported at parity
* [D24](#d24-criware-containers-get-a-crate-of-their-own) CRIWARE containers get a crate of their own
* [D25](#d25-yetis-dxt5-encoder-follows-pillows) Yeti's DXT5 encoder follows Pillow's
* [D26](#d26-yeti-rebuilds-move-the-headers-entry-points) Yeti rebuilds move the headers' entry points
* [D27](#d27-members-that-repeat-a-name-are-numbered-on-disk) Members that repeat a name are numbered on disk
* [D28](#d28-the-jpeg-of-nmv-frames-are-written-as-they-are) The JPEG of `.nmv` frames are written as they are
* [D29](#d29-patch-packs-leave-out-the-repeats-the-game-never-loads) Patch packs leave out the repeats the game never loads
* [D30](#d30-blowfish-comes-from-the-rustcrypto-blowfish-crate) Blowfish comes from the RustCrypto `blowfish` crate
* [D31](#d31-hg-3-pictures-that-cannot-be-decoded-stay-as-hg3) HG-3 pictures that cannot be decoded stay as `.hg3`
* [D33](#d33-catsystem2-patch-packs-are-not-encrypted) CatSystem2 patch packs are not encrypted
* [D34](#d34-bgi-members-are-compressed-for-real) BGI members are compressed for real
* [D35](#d35-compressedbg-pictures-are-read-to-the-end-of-every-row) CompressedBG pictures are read to the end of every row
* [D37](#d37-bgi-scripts-are-read-instruction-by-instruction) BGI scripts are read instruction by instruction
* [D39](#d39-kirikiri-packs-are-followed-not-imitated) KiriKiri packs are followed, not imitated
* [D40](#d40-edited-tlg-pictures-are-stored-without-lzss) Edited TLG pictures are stored without LZSS
* [D41](#d41-sqlite-databases-are-read-and-written-by-our-own-code) SQLite databases are read and written by our own code
* [D43](#d43-siglusengine-pictures-are-written-as-the-game-has-them) SiglusEngine pictures are written as the game has them
* [D44](#d44-the-jpeg-in-a-g00-picture-of-kind-3-is-not-decoded) The JPEG in a G00 picture of kind 3 is not decoded

### The window

* [D47](#d47-the-window-is-vntools-gui-drawn-with-egui) The window is `vntools-gui`, drawn with egui
* [D48](#d48-the-window-reads-through-the-crates-and-works-through-the-command-line) The window reads through the crates and works through the command line
* [D49](#d49-the-window-runs-itself-as-vntools-for-its-tasks) The window runs itself as `vntools` for its tasks
* [D50](#d50-the-window-takes-from-vntools-cli-what-only-it-can-decode) The window takes from `vntools-cli` what only it can decode
* [D51](#d51-loose-files-are-only-looked-at) Loose files are only looked at
* [D52](#d52-layered-pictures-are-seen-as-they-are-extracted) Layered pictures are seen as they are extracted
* [D53](#d53-the-window-plays-sound-with-rodio-and-decodes-it-apart) The window plays sound with rodio, and decodes it apart
* [D56](#d56-the-packages-have-both-programs-and-nothing-is-installed) The packages have both programs, and nothing is installed

## All of them

### D1. No game data in the repository

Packs, scripts, saves, movies, codec
DLLs and anything else from a game stay out (`.gitignore`). Readers take the
user's own copy; tests find it through an environment variable per engine
(`ADV2_GAME_DIR`, `ADV3_GAME_DIR`, `LPP_GAME_DIR`, `TCD3_GAME_DIR`,
`MAINSYSTEM_GAME_DIR`, `FS_GAME_DIR`) and are skipped when it is not set.

### D2. Fields come from the program, not from guesses

A format is reversed
from the game's own loaders (Ghidra), every member of every pack is decoded
in tests, and `FORMATS.md` names the address each field was read from, or
says that it is inferred. Fields guessed from the data alone were wrong in
Pure Mail until the engine was read.

### D3. Other tools are oracles only

FFmpeg and other decoders are used to
compare output (bit-exact where possible); their code is never copied.

### D4. Writers round-trip

Where a format can be written (packs, LZ, saves,
history), the tests rebuild the original files byte for byte.

### D5. Every reader is fuzzed

Every reader is fuzzed with `cargo fuzz` and returns errors instead of
panicking. Corpora stay local (`fuzz/corpus`).

### D6. Translations are gettext PO files

Translations are gettext PO files, exported per script by `vntools <engine>
text export` and checked by `text check`. The key (`msgctxt`) is `<script
stem>:<position>`, where the position is the engine's natural index (string
pool index, hex offset or record offset); the `msgid` holds the original text
so stale translations are detected.

### D7. Translations are applied at load time by VNRevival

Translations are applied at load time by VNRevival, never repacked into the
game's own files, so they can use Unicode.

### D8. VNRevival is the reference for what engine commands do

When it
learns more about a command, the names and notes here are updated to match.

### D9. VNRevival depends on these crates by git commit

A change it needs
is pushed here first, then VNRevival's lock file is moved to that commit.

### D10. One branch per engine

One branch per engine (`engine/<name>`), merged into `main` with a
fast-forward when a step is done. CI (`fmt`, `clippy -D warnings`, tests on
Linux, Windows and macOS) must pass before merging.

### D11. Reverse-engineering helpers live in the repository

Reverse-engineering helpers live in the repository: Ghidra scripts in
`re/ghidra/` (function names survive a lost Ghidra project) and census or
mapping tools as `vntools` subcommands.

### D12. Repository text is in English

### D13. Builds of one engine share a crate

Pleasure Box runs an earlier
OverflowADV2 build (201) whose packs differ from Pure Mail's. Its formats go
into `overflow-adv2` as variants detected from the data, with their own test
variable (`PBOX_GAME_DIR`), instead of a new crate.

### D14. Save labels are read the way the engine reads them

Large
PonPon's `Stamp::parse` takes digits from fixed byte offsets without
checking them, as `0x414a40` does, so a label that the engine would reject
(or accept) gets the same answer here. Save files shorter than a slot are
an error; longer ones are read like the engine, which ignores the rest.

### D15. The engine's own code is an oracle when the game cannot run

To
check logic that has no output file to compare (ADV3 expressions), the
EXE's function runs in an x86 emulator (`re/*.py`, Python with `unicorn`
and `pefile`), with only Windows imports and logging replaced. The test
that compares it with the crate is skipped unless the EXE path variable
(`ADV3_EXE`) is set, so CI does not need Python.

### D16. Addresses name one build, checked by hash

Every executable
address in a FORMATS.md is for the build whose SHA-256 heads that file
(TOPCAT: `AO_VO.exe` with the 2009-11-02 fix). Before a Ghidra step,
compare the program's hash with it; another build of the same game can
keep its data addresses and move its code, so a name script run on it
creates functions in the middle of others.

### D17. XML scripts use a small parser of their own

Summer Radish
Vacation!! scripts are a closed XML subset (13 element names, at most one
attribute, text only in `CREATE`, one element per line). `xml_script.rs`
parses and writes it without a dependency: `roxmltree` and `xmlparser` only
read, and with `quick-xml` the shipped layout (`&#xF8F1;` references,
self-closing empty elements) would still be written by hand. The writer
emits that one layout, so files edited by other tools come back normalised.

### D18. XML script texts are keyed by `STR` number

Under D6, the position
in a Summer Radish Vacation!! key is the number of the `STR` constant among
all the `STR` constants of the file, in file order: the counterpart of the
string table index, one number per text even when a `RESOURCE` holds several
choices. The `U+F8F0 + n` characters the engine replaces with `PlayerName0n`
are written `*n` in PO files, since translators cannot see private-use
characters and no shipped text contains `*`; `text::po_to_xml` turns them
back when a translation is applied.

### D19. Profiles keep their lines; the engine's form is a second writer

`ini::Profile` stores every line of a UTF-16 profile with its ending, so the
shipped `INI.cmp` members and `ENGINE.INI` rebuild byte for byte and `set`
changes only the value on the line that set it. `Profile::to_engine_bytes`
writes what `LocalProfile.mod` writes (`[name]` and `key=value`, LF, no
comments); use it for files the engine itself saves, such as
`SAVE\SMRADISH.INI`.

### D20. Engines from the Python VNTools are ported at parity

Each port
does what its Python tool does (packs, pictures, sound, text, repacking),
in its own crate with a `vntools <engine>` subcommand, and with round-trip
tests, a game-data test and fuzz targets (D1, D4, D5). The Python tool is
the oracle: extractions are compared with its output. Fields come from the
shipped files and the Python tool's notes, marked 🔶 in FORMATS.md; the
executable is opened only when the data leaves a question (a relaxation of
D2). Ports have no saves, screens or VNRevival backend.

### D21. Ported engines rebuild their text into the game's files

They
are not played by VNRevival, so for them D7 does not apply: a translation
is applied by rebuilding the engine's own scripts. Text is exported and
read back as PO (D6), and a command imports the `.txt` translations made
with the Python tools so that work is not lost.

### D22. FS translations keep ASCII narrow

The FS engine draws two bytes
per cell, so a translation's single-byte runs of odd length get a space
after them and ASCII is drawn two letters to a cell, instead of being
turned into full-width letters (half as much text per row). Messages are
keyed by line number (`<script>:<line>`), the engine's natural position
under D6. Characters Shift-JIS lacks (accented letters, `¿`, `¡`) are an
error unless the user asks for folding (`--fold`), which writes their
plain form.

### D23. Character maps and the Python text files are shared

`CharMap`
and `read_txt` live in `vntools-po`, used by every engine that rebuilds
Shift-JIS scripts (FVP, AdvHD); `favorite-fvp` re-exports them. Each
engine keeps its own `Translation`, encoder and issues, since limits,
keys and padding differ.

### D24. CRIWARE containers get a crate of their own

`.cpk` packs, their
`@UTF` tables and CRILAYLA come from CRI Middleware, not from the game's
developer, and other engines ship them too. They live in `criware`, like
`mpeg1` and `indeo`; `yeti-regista` keeps what is Yeti's own (LZSS, pak
containers, XTX textures, `sn.bin` scripts).

### D25. Yeti's DXT5 encoder follows Pillow's

Edited DXT5 textures are
encoded with the same arithmetic as Pillow's BC3 encoder, which the
Python tool uses (Pillow's licence is permissive), so repacked packs are
byte-equal to the Python tool's and checkable against it. Unchanged 4×4
blocks keep their original bytes, so a better encoder would only matter
for the blocks a translator edits.

### D26. Yeti rebuilds move the headers' entry points

Twelve `sn.bin`
scripts list u32 entry points into their code in the header. The Python
tool leaves them where they were when texts change size, so they would
land inside other instructions; the port moves them with the code, as
it does jump targets. Its scripts therefore differ from the Python tool's
in those words only (checked with every text one byte longer).

### D27. Members that repeat a name are numbered on disk

NeXAS packs may
hold several members with one name, some with different contents. The first
keeps its name and the rest get `#2`, `#3`… before the extension, and
packing takes the original pack (`--like`) to put each back in its place.
Not `~2`: on Windows `Thumbs~2.db` may be the short (8.3) name of
`Thumbs~11.db`, and copying the folder then overwrites one with the other.
The Python tool keeps only the last and cannot rewrite such packs, so its
folders differ from these where names repeat.

### D28. The JPEG of `.nmv` frames are written as they are

The Python tool
joins colour and transparency into a PNG; here each frame gives two `.jpg`,
with nothing lost and no JPEG decoder to depend on. No game at hand has
`.nmv` files. Take a decoder when one needs it.

### D29. Patch packs leave out the repeats the game never loads

NeXAS keeps
the first member of each name, over all its packs. An edited `day10#2.png`
would be named `day10.png` in a patch pack and replace the first one in the
game, so `--patch` skips it with a warning. A whole pack is still written
with it, also with a warning, as its place there is harmless.

### D30. Blowfish comes from the RustCrypto `blowfish` crate

CatSystem2
encrypts its packs with plain Blowfish over little-endian words, which the
crate has as `BlowfishLE`: maintained, permissively licensed, no `unsafe`
needed here, and it builds with the workspace's Rust 1.85. Own code would
carry the cipher's 1 042 table words for no gain. The rest (the seeding of
the Mersenne Twister, the name cipher, the CRC of the passphrase) is the
engine's own variant and stays in `ares-cs2`.

### D31. HG-3 pictures that cannot be decoded stay as `.hg3`

As with D28,
no game at hand has the JPEG kind (`img_jpg`, `img_al`), so there is no
decoder for it: `extract` writes the member as it is, with a warning, and
`repack` takes it back. The same goes for a picture whose PNG would replace
another member's file. Damaged pictures are still errors. Small pictures are
encoded with planes of at least 1024 bytes, as the game's are; the Python
tool writes shorter ones, which are read too.

### D32. CatSystem2 speakers' names are one message per script

グリザイアの果実
has 40 279 name lines, 13 192 of them the same name. The PO files hold each
name once per script, at its first line, and the translation goes to all its
lines; that leaves 67 543 messages instead of 106 534. The Python tool's text
files have every line: importing them takes the first translation of a name
and warns of others. A script can no longer give one name two translations.

### D33. CatSystem2 patch packs are not encrypted

The program opens
`update??.int` either way. The one patch pack at hand, made for this game, is
plain, so that form is known to work, and any tool can read it without the
game's passphrase. Copies of whole packs are still encrypted like the
original.

### D34. BGI members are compressed for real

The Python tool stores edited
members in DSC with literals only, so they grow (a script to four times its
size). `buriko-bgi` looks for copies and builds a Huffman code: its output is
a little smaller than the game's own. `pack --like` compresses the members
that the original has compressed, and copies the original's bytes for those
that were not edited, so an unedited folder gives the same pack.

### D35. CompressedBG pictures are read to the end of every row

The Python
tool, as GARbro, drops the coefficients in the last byte of a row of blocks,
and damages the first row of narrow 24-bit pictures. `buriko-bgi` reads them
all, so some pictures differ from the Python tool's in a few pixels. Every row
of the game's 8 339 pictures of version 2 ends exactly where this reading
does, and a copy of the Python tool without the first fault gives the same
pixels, so rows that end early or late are errors.

### D36. BGI speakers' names are one message per script

As in D32: 41 276
name lines come down to 1 365 messages, and the English patch gives no name
two translations in a script. Importing the Python tool's text files takes the
first translation of a name and warns of others.

### D37. BGI scripts are read instruction by instruction

The end of the
instructions has to be the first string, or the script is refused. The Python
tool searches for the word that pushes a string and loses the text of two
scripts. The names that only serve for debugging may point outside the file,
as they do in the English patch.

### D38. BGI translations can be written as loose scripts

`text apply
--loose` writes only the scripts that change, not compressed, to a folder; the
Python tool only writes packs. It is the form of the English patch, whose
loose scripts the game takes before the pack. If one of the files exists, nothing
is written unless `--force` is given, since the output may be a game folder
with a patch in it.

### D39. KiriKiri packs are followed, not imitated

The makers' zlib gives
other bytes than ours, so `pack --like` copies the original's bytes for
whatever did not change: the members, the index, and the header with the small
picture that some games put after it. An unedited folder gives the same pack.
The authors' notice in those packs, a member whose name asks not to extract
them, is not written as a file: `list` and `extract` print a note instead, as
the Python tool does. The crate is `kirikiri`, without a maker's name, as many
makers use the engine.

### D40. Edited TLG pictures are stored without LZSS

The packs compress every
member with zlib, which does better on the plain planes: a patch with 30
edited pictures takes 4.4 MB, and 5.5 MB if the pictures are compressed with
the format's own LZSS first. They are always TLG5. The tags of a TLG0 are lost
when it is edited, as in the Python tool, but `extract` warns of it.

### D41. SQLite databases are read and written by our own code

`rusqlite`
would bring a C compiler to the build and a newer Rust than the workspace's,
for databases of plain tables that are only read whole and written anew. The
module `kirikiri::sqlite` does that, and refuses to write what it does not
know (virtual tables, `WITHOUT ROWID`, `CREATE INDEX`). It also keeps a
translation such as `007` as text: SQLite, and with it the Python tool,
stores it in these `STRING` columns as the number 7. SQLite reads the text
back as it is; only its `integrity_check` remarks on it.

### D42. KiriKiri text is keyed as in the Python tool, and names are checked

The keys are `S`, `T`, `N`, `C` and `M` with the numbers of the databases. A
shown name (`N`) is one message per script, as in D32. The `M` names are what
the game looks characters up by in `envinit.tjs`, for their voices and
sprites; the English patch changes the name shown with `nameAlias` there. A
translated `M` name that `envinit.tjs` lacks is applied, but reported.
`text apply` does not read the text of the patch it writes, so a translation
can be applied again over itself; `--without` does the same for the other
commands.

### D43. SiglusEngine pictures are written as the game has them

The Python
tool stores edited pictures without compressing them, and says that kind 0
takes three bytes a pixel once unpacked. All of the game's 1 727 pictures of
that kind say four, and so does `visualarts-siglus`, which also compresses:
the game's 3 896 pictures written again take 99.7 % of their size. Only the
pixels that were edited are written. A pixel that cannot be seen before nor
after is not an edit, so the colours under transparent pixels stay even if the
editor drops them.

### D44. The JPEG in a G00 picture of kind 3 is not decoded

`extract` writes
it as `.jpg` and `pack` puts an edited one back, without the loss of a second
compression or a new dependency; the Python tool converts it to PNG. This game
has none, so it is only tested with made-up files.

### D45. A dropped result is not a read flag

Nothing in the bytecode of the
SiglusEngine says which commands have a read flag after them: it is told by the
next number and its line. The Python tool takes `03 00 00 00 00`, the
instruction that drops a command's result, for flag 3 when that is the next
one, and finds 79 instructions `00` that do not exist in 71 scenes. Here it is
never a flag. Every scene then uses the flags that it declares, in order, and
any instruction that is not known is an error.

### D46. SiglusEngine text leaves out empty strings

The English patch joins
messages that took several strings and empties the rest: 33 541 of them, which
the Python tool lists and a PO file has no use for. `import-txt` warns of a
translation written in one. Names are one message per scene, as in D32 (58 310
fewer). Strings that the scene compares with a value, such as the days of the
week, are exported with a comment that says so, since translating only some of
them changes what the scene does. There are no checks of length or codes: the
strings have any length, and what the engine does with a wrong code is not
known.

### D47. The window is `vntools-gui`, drawn with egui

VNRevival's own
interface was not reused: it lives in `vnr-core`, which depends on this
repository, and it is made for menus, not for lists of 100 000 files. The
window copies its colours, seal, panels and font instead. egui is plain Rust.
It asks for a newer Rust than the workspace's, so only this crate has a higher
`rust-version`.

### D48. The window reads through the crates and works through the command line

Lists and previews use the format crates directly, in a thread of
their own. Extracting, repacking and translating will run the commands of
`vntools`, so that each engine has the same options and gives the same files
in both, and nothing is written twice.

### D49. The window runs itself as `vntools` for its tasks

`vntools-cli` is
a library with a small program, and `vntools-gui --as-vntools <command>` is
that program: one file to install, a fault in a command does not close the
window, and stopping a task is ending its process. In that mode the commands
also write lines of progress, and of the report on a translation: each problem
and how much of each script is translated (`progress.rs`). The selection of the window goes
in a file for `extract --members`, as names do not fit in a command line. The
window refuses to write in the game's folder, and a test compares its options
with those of the commands, so that a new one is not forgotten.

### D50. The window takes from `vntools-cli` what only it can decode

Which
decoder each extension of Overflow's engines and TOPCAT's needs was written in
the commands; it is now in `pictures.rs`, public, and the window uses it, as it
does the listings in `views`. The packs of OverflowADV2 and ADV3 have the same
container: the extensions of their files, or their first script, tell which it
is, and one with only sound is what the others in its folder are.

### D51. Loose files are only looked at

The files that a game has beside its
packs are shown after them, but the tasks leave them out and say so: they can
be copied from the folder as they are, and the names of a selection could be
those of a pack's files too.

### D52. Layered pictures are seen as they are extracted

The window puts
sprites and faces together with the code of the commands (`views`), so both give
the same: every dress with the first face, and a picture with the first of its
faces. A preview draws up to 64 million pixels of sprites and cuts lines of over
2000 characters, which PSB data has. The search for the faces of the
SiglusEngine also knows those that dresses share (`BS_RK3x_face`), which the
Python tool did not: `extract` saves some 900 more pictures in `_composed`.
A face goes where its point is over that of the picture, not at the corner as
in the Python tool, which left out 43 sprites and misplaced the face of one.
The NeXAS engine keeps the faces of its sprites as pictures of their own that
an `.spm` pattern draws over the body: `extract` puts every pattern together
in `_sprites` unless `--no-composed` is given, and the window shows a face on
its body, from the first pattern that draws it over another picture. Patterns
whose faces the pack does not hold (about half in Majikoi A, all the same
kinds of face for every pose) are counted once at the end, not warned of one
by one.

### D53. The window plays sound with rodio, and decodes it apart

Its threads
decode a whole sound to 16-bit samples while it is heard, so that any part of
it can be drawn and gone to, and long music starts at once. `rodio` only takes
the samples to the sound card. Vorbis is read with `lewton`, as in VNRevival,
and HCA with `cridecoder`; both are only in the window, not in the format
crates. HCA was compared with FFmpeg: the same samples with the opposite sign,
which is not heard, and without the encoder's delay. TOPCAT's Ogg files have
one page with a wrong checksum, which is computed again before decoding.
MIDI music is told, not played: it would need a synthesizer and its
instruments.

### D54. The crates are in `engines/`, `codecs/` and `tools/`

Twenty folders
in the root hid the few that matter first. A crate goes in `engines/` when it
reads the formats of one engine, in `codecs/` when several engines or other
programs share the format, and in `tools/` when people run it or it is about
translations. The names of the crates do not change, so a git dependency, which
finds them by name, does not either.

### D55. The documentation has one place for each reader

The README shows what the project is, the manual (`docs/MANUAL.md`) how to use
it, `docs/DEVELOPING.md` how to build and test it. Each crate's README has only
what is of its engine, always in the same order, and its `FORMATS.md` begins
with a card, a map of the formats and the list of its sections. What applies to
several engines is written once and linked. The pages have to read well without
raw HTML, which the website leaves out.

### D56. The packages have both programs, and nothing is installed

As in VNRevival: a `.zip` for Windows, a `.dmg` for both kinds of Mac, and an
`.AppImage` and a `.tar.gz` for Linux, with Noto Sans JP, the license and the
manual with its pictures. The window is `vntools-gui.exe`, not `VNTools.exe`,
which in Windows is the same name as the `vntools.exe` of the command line. The
`.AppImage` starts one program, so it has only the window. A tag makes a draft
release, which is published by hand.

### D57. Patch packs are ordinary packs; the group is a library type

Summer Radish 2 ships patch packs (`SCRIPT000.cmp`, ...) that the engine
searches before the main pack of the same name. In `vntools ms` and the
browser each one is a pack like any other, opened on its own. What the game
opens is `overflow_mainsystem::PackGroup`, which searches the packs in the
engine's order and also by version, for VNRevival and the tests. A name
stored twice in one pack is extracted twice: the later copies get their
version (`.v%08X`, as in the saves) before the extension. The key of a pack is
found from its footer among the known ones, so no option asks for it.

### D58. Statements outside a block are kept as a bare block

`SCRIPT.mod` accepts any statement straight in `<SCRIPT>` and runs it in
file order with the blocks. `xml_script` keeps a run of them as a `Block`
with `bare: true` and no label, written back without `<BLOCK>`, so the file
comes back byte for byte and a reader that runs the blocks in order (as
VNRevival does) runs them where the engine would.

### D59. The game's own module gets its own signatures and tables

`SummerRadish.sdll` and `SummerRadish2.sdll` register functions of the same
names (`MAPSELECT`, `UNISELECT`, `TOPLADY`) that do different things, and
every other module is shared. `xml_script::SIGNATURES` stays the list of
Ver1.1, and Summer Radish 2's module has its own list
(`SUMMER_RADISH2_SIGNATURES`, looked up with `summer_radish2_signature`,
which falls back on the shared modules), as do its places and maps
(`SUMMER_RADISH2_PLACES`, `SUMMER_RADISH2_MAPS`). A later game with its own
module adds its own constants the same way.

### D60. Text is exported from the scripts the game runs

`vntools ms text export` and `check` given a main pack (`SCRIPT.cmp`) read it
with the patch packs beside it through `PackGroup`, so a translation is made
for the copy of each script that runs, not for a copy the game never opens.
This is the one place where `vntools ms` reads the group (D57); a patch pack
given by name is still read alone, and a game without patch packs reads as
before.

### D61. Save progress texts are not translated

The MainSystem XML scripts set `進行状況` to a text (`プロローグ`,
`【８月１０日（日）】`) that only ends a save slot's title. Text export
leaves it out, as it is neither a message nor a choice, and slot titles
stay as the game writes them.

### D62. マジカル★ユニティー text is keyed by profile key and module address

The game has no scripts, so its text comes in two PO files. `data.po`
holds the quiz, keyed by the profile's own section and key
(`data:QUIZ0001/ANSER0`); a question is one message, its three display
lines joined with `\n`, because the game splits them mid-word and a
translation needs its own breaks (three lines at most). `m-unity.po` holds
the scene lines and the speakers' names, keyed by the address of the string
in `M-UNITY.sdll` (`m-unity:1001d2a4`, hex as in D6); a name is one message
for all its lines, as D32. Under D7 the module is never patched: VNRevival
replaces the texts when it reads the tables.
