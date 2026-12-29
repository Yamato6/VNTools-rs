//! `.snw` members of `GRAPHIC.DAT`: the sway table of the falling-line
//! effect on the logo and credit screens. Sources are in `FORMATS.md`
//! (`.snw`, `FUN_0043d013`, `FUN_0043d155`).

use thiserror::Error;

/// Bytes of the header: three `u32` values `(6, 0, rows)`.
pub const HEADER: usize = 12;

/// Errors produced while reading a `.snw` member.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SnwError {
    /// The member is shorter than its header, or the table is cut short.
    #[error("truncated .snw: {len} bytes for {rows} rows")]
    Truncated { len: usize, rows: u32 },
}

/// A parsed `.snw` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snw {
    /// The first header word. Always 6 in the three files; its meaning is
    /// not known.
    pub tag: u32,
    /// Number of rows, one `u32` each. Always 620 in the three files.
    pub rows: u32,
    /// Horizontal position of the line for each row, in screen pixels
    /// before the object's own x is added.
    pub columns: Vec<u32>,
}

impl Snw {
    /// Reads a `.snw` member: the header, then one `u32` per row.
    pub fn parse(data: &[u8]) -> Result<Snw, SnwError> {
        let word = |at: usize| -> Option<u32> {
            data.get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let tag = word(0).ok_or(SnwError::Truncated {
            len: data.len(),
            rows: 0,
        })?;
        let rows = word(8).ok_or(SnwError::Truncated {
            len: data.len(),
            rows: 0,
        })?;
        let columns = (0..rows as usize)
            .map(|row| word(HEADER + row * 4))
            .collect::<Option<Vec<u32>>>()
            .ok_or(SnwError::Truncated {
                len: data.len(),
                rows,
            })?;
        Ok(Snw { tag, rows, columns })
    }

    /// Where the engine draws the sprite for `row` (`FUN_0043d155`).
    ///
    /// `base_x` is the object's random horizontal offset (its word 2). The
    /// vertical position is the row itself, moved up by 14 pixels for
    /// `kind` 0 and by 15 for `kind` 1 (word 0 of the object). Returns `None`
    /// when the engine skips the row (`x >= 800` or `y >= 600`).
    pub fn position(&self, kind: u32, base_x: i32, row: usize) -> Option<(i32, i32)> {
        let column = *self.columns.get(row)? as i32;
        let (dx, dy) = if kind == 0 { (-4, -14) } else { (-5, -15) };
        let x = base_x + column + dx;
        let y = row as i32 + dy;
        if x < 800 && y < 600 {
            Some((x, y))
        } else {
            None
        }
    }
}
