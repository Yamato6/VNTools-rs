# CatSystem2 engine data formats

グリザイアの果実 (Frontwing; the 2024 Full HD edition) runs on CatSystem2,
the engine of Ares inc.

Legend: 🔶 read from the shipped files and from prior work (the Python
VNTools' CatSystem2 Tools; GARbro for the packs' encryption), not checked in
the executable.

Build: `Grisaia.exe`, 6 036 992 bytes, version 2.6.1.92,
SHA-256 `c315f0d9c183995c0b81d1f353d2c7313a73c6cfad749e5d7d44ae62fedcbd03`.

All values are little-endian; names are Shift-JIS.

## Install layout

| File | Contents |
|------|----------|
| `scene.int` | scripts: 278 `.cst` |
| `image00.int` to `image07.int` | pictures: 77 773 `.hg3`; `image00` also has 205 `.anm` |
| `bgm.int`, `se.int` | music and sound effects: 41 and 1 172 Ogg Vorbis |
| `pcm_a.int` to `pcm_i.int` | voices: 29 317 Ogg |
| `movie.int` | 6 `.mpg`, 7 `.wmv` |
| `config.int` | settings: 6 XML, 1 CSV, 1 `.dat` |
| `export.int` | 81 `.zt` |
| `kcs.int`, `mot.int`, `ptcl.int` | 18, 55 and 13 `.kcs` |
| `fes.int`, `kx2.int` | 40 `.fes`, 3 `.kx2` |
| `update??.int` | none shipped; patches use the name (the uninstaller deletes them) |

All 28 shipped packs are encrypted. The English patch adds `update90.int`,
which is not, with changed members of `scene`, `image01` to `image04`, `fes`
and `config` under their own names.

Seven names are in two neighbouring picture packs, with the same contents.
`jb_yum_008_010.ogg` (`pcm_a`, `pcm_g`) and `kaz_ama_old_007_020.ogg`
(`pcm_b`, `pcm_h`) are in two voice packs with different contents; which one
the game plays is not known.

## `.int` packs 🔶

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[4] | `KIF\0` |
| 0x04 | u32 | record count |
| 0x08 | record[count] | table |

Table record, 0x48 bytes:

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[0x40] | name, padded with NULs |
| 0x40 | u32 | offset in the file |
| 0x44 | u32 | size |

Members follow in table order, without compression or padding.

### Encrypted packs 🔶

The first record is named `__key__.dat`. It is not a member: its size field
is the pack's seed, and its offset field has a value of unknown use. Before
each member's data goes a copy of the record **before** the member's own, as
stored in the table (the `__key__.dat` one for the first member).

- **Pack key**: `random(seed)` as 4 little-endian bytes, the key of Blowfish
  in ECB mode. Blocks are two little-endian u32. The last `size % 8` bytes of
  a member are not encrypted.
- **Offset and size** of record `i` (from 1): add `i` to the stored offset,
  then decipher the pair as one block.
- **Name** of record `i`: only its Latin letters change. With
  `shift = sum of the bytes of random(game key + i)`, modulo 256, and the
  letters in the order `zyx…aZYX…A` numbered 0 to 51, the letter `n` at
  position `p` of the name is stored as letter `51 - n + shift + p`, modulo
  52. The position counts every byte.
- **`random(seed)`**: first number of the Mersenne Twister MT19937 with its
  1998 seeding: each state word is the high half of `s`, then the high half
  of the next `s`, with `s = 69069 * s + 1`.

A wrong game key only spoils the names: contents depend on the seed alone.

### Game key 🔶

A CRC-32 of the passphrase (Shift-JIS): polynomial 0x04C11DB7, high bit
first, starting at 0xFFFFFFFF, with the whole value inverted after each byte.
This game's passphrase is `FW-XGHSGKCJ`, key 0xFFE695D1. It is in:

- the program's resource `V_CODE2/DATA`, encrypted with the Blowfish above.
  The key is the resource `KEY_CODE/KEY` with every byte XOR 0xCD, or
  `windmill` without it;
- `config\startup.xml`, element `<v_code>`.
