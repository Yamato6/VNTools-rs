//! PSB data (M2's packaged structures): a tree of values, with its texts and
//! binary resources apart. Read only.

use std::fmt::Write as _;
use std::io::Read;

use flate2::read::ZlibDecoder;
use thiserror::Error;

const MAGIC: &[u8; 4] = b"PSB\0";
/// Before the size and the zlib data of a compressed PSB.
const MDF: &[u8; 4] = b"mdf\0";
const MAX_DEPTH: usize = 200;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PsbError {
    #[error("not a PSB file")]
    NotPsb,
    #[error("the compressed data is damaged")]
    BadZlib,
    #[error("encrypted PSB files are not supported")]
    Encrypted,
    #[error("PSB version {0} is not supported")]
    Version(u16),
    #[error("damaged at {0:#x}")]
    Damaged(usize),
    #[error("unknown type of value {0:#x} at {1:#x}")]
    UnknownType(u8, usize),
    #[error("the values are nested too deep or repeated too often")]
    TooLarge,
}

/// The value of a PSB. Texts and resources are taken from its [`Psb`].
#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    Int(i64),
    /// 32-bit numbers are widened.
    Float(f64),
    Text(String),
    Resource {
        data: &'a [u8],
        /// From the second table, of version 4.
        is_extra: bool,
    },
    /// Numbers stored together.
    Array(Vec<u64>),
    List(Vec<Value<'a>>),
    /// In the file's order.
    Object(Vec<(String, Value<'a>)>),
}

/// The bytes of a PSB, not compressed.
pub struct Psb {
    data: Vec<u8>,
}

impl Psb {
    /// Takes a PSB, or one in the `mdf` wrapper.
    pub fn new(file: &[u8]) -> Result<Self, PsbError> {
        let data = if file.starts_with(MDF) {
            let size = file.get(4..8).ok_or(PsbError::BadZlib)?;
            let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
            let mut data = Vec::new();
            ZlibDecoder::new(&file[8..])
                .take(u64::from(size) + 1)
                .read_to_end(&mut data)
                .map_err(|_| PsbError::BadZlib)?;
            if data.len() as u64 != u64::from(size) {
                return Err(PsbError::BadZlib);
            }
            data
        } else {
            file.to_vec()
        };
        if !data.starts_with(MAGIC) {
            return Err(PsbError::NotPsb);
        }
        Ok(Psb { data })
    }

    /// The file's value, with all those inside it.
    pub fn root(&self) -> Result<Value<'_>, PsbError> {
        let mut reader = Reader {
            data: &self.data,
            // Values may be shared, so a small file could ask for a huge
            // tree.
            budget: (1 << 22) + 4 * self.data.len(),
            names: Vec::new(),
            texts: Vec::new(),
            texts_at: 0,
            resources: Table::default(),
            extra: Table::default(),
        };
        let version = reader.number(4, 2)? as u16;
        if reader.number(6, 2)? != 0 {
            return Err(PsbError::Encrypted);
        }
        if version < 2 {
            return Err(PsbError::Version(version));
        }
        // After the size of the header.
        let mut header = [0; 7];
        for (i, place) in header.iter_mut().enumerate() {
            *place = reader.offset(12 + 4 * i)?;
        }
        let [names, texts, texts_at, offsets, sizes, data, root] = header;
        reader.texts = reader.array(texts)?.0;
        reader.texts_at = texts_at;
        reader.names = reader.read_names(names)?;
        reader.resources = reader.table(offsets, sizes, data)?;
        if version > 3 {
            let [offsets, sizes, data] = [
                reader.offset(0x2C)?,
                reader.offset(0x30)?,
                reader.offset(0x34)?,
            ];
            reader.extra = reader.table(offsets, sizes, data)?;
        }
        reader.value(root, 0)
    }
}

/// Where the resources are.
#[derive(Default)]
struct Table {
    offsets: Vec<u64>,
    sizes: Vec<u64>,
    data: usize,
}

struct Reader<'a> {
    data: &'a [u8],
    /// Values and bytes that may still be read.
    budget: usize,
    names: Vec<String>,
    texts: Vec<u64>,
    texts_at: usize,
    resources: Table,
    extra: Table,
}

impl<'a> Reader<'a> {
    fn spend(&mut self, amount: usize) -> Result<(), PsbError> {
        self.budget = (self.budget.checked_sub(amount)).ok_or(PsbError::TooLarge)?;
        Ok(())
    }

    fn bytes(&self, at: usize, size: usize) -> Result<&'a [u8], PsbError> {
        (at.checked_add(size))
            .and_then(|end| self.data.get(at..end))
            .ok_or(PsbError::Damaged(at))
    }

    /// Up to 8 bytes, the lowest first.
    fn number(&self, at: usize, size: usize) -> Result<u64, PsbError> {
        let mut bytes = [0; 8];
        bytes[..size].copy_from_slice(self.bytes(at, size)?);
        Ok(u64::from_le_bytes(bytes))
    }

    fn offset(&self, at: usize) -> Result<usize, PsbError> {
        Ok(self.number(at, 4)? as usize)
    }

    /// An array of numbers, and where it ends.
    fn array(&mut self, at: usize) -> Result<(Vec<u64>, usize), PsbError> {
        // A type byte with the size of the count, the count, another one with
        // the size of the numbers, and the numbers.
        let count_size = usize::from(self.bytes(at, 1)?[0]).wrapping_sub(0x0C);
        if !(1..=8).contains(&count_size) {
            return Err(PsbError::Damaged(at));
        }
        let count = self.number(at + 1, count_size)?;
        let at = at + 1 + count_size;
        let size = usize::from(self.bytes(at, 1)?[0]).wrapping_sub(0x0C);
        if !(1..=8).contains(&size) {
            return Err(PsbError::Damaged(at));
        }
        let total = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(size))
            .ok_or(PsbError::Damaged(at))?;
        let numbers = self.bytes(at + 1, total)?;
        self.spend(total / size)?;
        let numbers = numbers.chunks_exact(size).map(|bytes| {
            let mut number = [0; 8];
            number[..size].copy_from_slice(bytes);
            u64::from_le_bytes(number)
        });
        Ok((numbers.collect(), at + 1 + total))
    }

    fn table(&mut self, offsets: usize, sizes: usize, data: usize) -> Result<Table, PsbError> {
        Ok(Table {
            offsets: self.array(offsets)?.0,
            sizes: self.array(sizes)?.0,
            data,
        })
    }

    /// The names of the objects' keys, in a trie of bytes. Each name is read
    /// from its end to the start.
    fn read_names(&mut self, at: usize) -> Result<Vec<String>, PsbError> {
        let damaged = PsbError::Damaged(at);
        let (bases, end) = self.array(at)?;
        let (parents, end) = self.array(end)?;
        let (leaves, _) = self.array(end)?;
        let get = |numbers: &[u64], i: u64| -> Option<u64> {
            numbers.get(usize::try_from(i).ok()?).copied()
        };
        let mut names = Vec::new();
        for leaf in leaves {
            let mut name = Vec::new();
            let Some(mut node) = get(&parents, leaf) else {
                return Err(damaged);
            };
            while node != 0 {
                self.spend(1)?;
                let parent = get(&parents, node);
                let Some((parent, base)) =
                    parent.and_then(|parent| Some((parent, get(&bases, parent)?)))
                else {
                    return Err(damaged);
                };
                name.push(node.wrapping_sub(base) as u8);
                node = parent;
            }
            name.reverse();
            names.push(String::from_utf8_lossy(&name).into_owned());
        }
        Ok(names)
    }

    fn text(&mut self, at: usize, index: u64) -> Result<String, PsbError> {
        let damaged = PsbError::Damaged(at);
        let text = usize::try_from(index)
            .ok()
            .and_then(|index| usize::try_from(*self.texts.get(index)?).ok())
            .and_then(|offset| self.data.get(self.texts_at.checked_add(offset)?..))
            .and_then(|rest| Some(&rest[..rest.iter().position(|b| *b == 0)?]))
            .ok_or(damaged)?;
        self.spend(text.len())?;
        Ok(String::from_utf8_lossy(text).into_owned())
    }

    fn resource(&mut self, at: usize, index: u64, is_extra: bool) -> Result<Value<'a>, PsbError> {
        let table = if is_extra {
            &self.extra
        } else {
            &self.resources
        };
        let data = usize::try_from(index)
            .ok()
            .and_then(|index| Some((*table.offsets.get(index)?, *table.sizes.get(index)?)))
            .and_then(|(offset, size)| {
                let start = table.data.checked_add(usize::try_from(offset).ok()?)?;
                let end = start.checked_add(usize::try_from(size).ok()?)?;
                self.data.get(start..end)
            })
            .ok_or(PsbError::Damaged(at))?;
        self.spend(data.len())?;
        Ok(Value::Resource { data, is_extra })
    }

    fn child(&mut self, start: usize, offset: u64, depth: usize) -> Result<Value<'a>, PsbError> {
        let at = usize::try_from(offset)
            .ok()
            .and_then(|offset| start.checked_add(offset))
            .ok_or(PsbError::Damaged(start))?;
        self.value(at, depth + 1)
    }

    fn value(&mut self, at: usize, depth: usize) -> Result<Value<'a>, PsbError> {
        if depth > MAX_DEPTH {
            return Err(PsbError::TooLarge);
        }
        self.spend(1)?;
        let kind = self.bytes(at, 1)?[0];
        let size = |first: u8| usize::from(kind - first) + 1;
        Ok(match kind {
            0x00 | 0x01 => Value::Null,
            0x02 => Value::Bool(false),
            0x03 => Value::Bool(true),
            0x04 => Value::Int(0),
            0x05..=0x0C => {
                let size = size(0x05);
                let unused = 64 - 8 * size as u32;
                Value::Int((self.number(at + 1, size)? << unused) as i64 >> unused)
            }
            0x0D..=0x14 => Value::Array(self.array(at)?.0),
            0x15..=0x18 => {
                let index = self.number(at + 1, size(0x15))?;
                Value::Text(self.text(at, index)?)
            }
            0x19..=0x1C => {
                let index = self.number(at + 1, size(0x19))?;
                self.resource(at, index, false)?
            }
            0x1D => Value::Float(0.0),
            0x1E => Value::Float(f32::from_bits(self.number(at + 1, 4)? as u32).into()),
            0x1F => Value::Float(f64::from_bits(self.number(at + 1, 8)?)),
            0x20 => {
                let (offsets, start) = self.array(at + 1)?;
                let values = offsets.into_iter().map(|o| self.child(start, o, depth));
                Value::List(values.collect::<Result<_, _>>()?)
            }
            0x21 => {
                let (keys, end) = self.array(at + 1)?;
                let (offsets, start) = self.array(end)?;
                let mut members = Vec::new();
                for (key, offset) in keys.into_iter().zip(offsets) {
                    let name = usize::try_from(key).ok().and_then(|i| self.names.get(i));
                    let name = name.ok_or(PsbError::Damaged(at))?.clone();
                    self.spend(name.len())?;
                    members.push((name, self.child(start, offset, depth)?));
                }
                Value::Object(members)
            }
            0x22..=0x25 => {
                let index = self.number(at + 1, size(0x22))?;
                self.resource(at, index, true)?
            }
            _ => return Err(PsbError::UnknownType(kind, at)),
        })
    }
}

impl Value<'_> {
    /// As JSON with one-space indents, laid out as Python's `json.dumps`
    /// does. A resource is an object with `_resource`, its bytes in base64,
    /// and `_extra`.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out, 0);
        out
    }

    fn write_json(&self, out: &mut String, depth: usize) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Value::Int(value) => {
                let _ = write!(out, "{value}");
            }
            Value::Float(value) => write_float(out, *value),
            Value::Text(text) => write_text(out, text),
            Value::Resource { data, is_extra } => {
                let members: [(&str, Item); 2] = [
                    ("_resource", &|out, _| {
                        out.push('"');
                        write_base64(out, data);
                        out.push('"');
                    }),
                    ("_extra", &|out, _| {
                        out.push_str(if *is_extra { "true" } else { "false" });
                    }),
                ];
                write_items(
                    out,
                    depth,
                    ['{', '}'],
                    members,
                    |out, (name, value), depth| {
                        write_text(out, name);
                        out.push_str(": ");
                        value(out, depth);
                    },
                );
            }
            Value::Array(numbers) => {
                write_items(out, depth, ['[', ']'], numbers, |out, number, _| {
                    let _ = write!(out, "{number}");
                });
            }
            Value::List(values) => {
                write_items(out, depth, ['[', ']'], values, |out, value, depth| {
                    value.write_json(out, depth);
                });
            }
            Value::Object(members) => {
                write_items(
                    out,
                    depth,
                    ['{', '}'],
                    members,
                    |out, (name, value), depth| {
                        write_text(out, name);
                        out.push_str(": ");
                        value.write_json(out, depth);
                    },
                );
            }
        }
    }
}

type Item<'a> = &'a dyn Fn(&mut String, usize);

/// Writes a list or an object, one item per line.
fn write_items<T>(
    out: &mut String,
    depth: usize,
    [open, close]: [char; 2],
    items: impl IntoIterator<Item = T>,
    write: impl Fn(&mut String, T, usize),
) {
    let new_line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', depth));
    };
    out.push(open);
    let mut is_empty = true;
    for item in items {
        if !is_empty {
            out.push(',');
        }
        is_empty = false;
        new_line(out, depth + 1);
        write(out, item, depth + 1);
    }
    if !is_empty {
        new_line(out, depth);
    }
    out.push(close);
}

/// The shortest digits that give the number back, as Python writes them.
fn write_float(out: &mut String, value: f64) {
    let size = value.abs();
    if value.is_nan() {
        out.push_str("NaN");
    } else if value.is_infinite() {
        out.push_str(if value > 0.0 { "Infinity" } else { "-Infinity" });
    } else {
        let shortest = format!("{value:e}");
        let (digits, _) = split_exponent(&shortest);
        // Of two numbers as short and as near, Python takes the even one.
        let decimals = digits.split_once('.').map_or(0, |(_, d)| d.len());
        let nearest = format!("{value:.decimals$e}");
        let is_same = nearest.parse() == Ok(value);
        let text = if is_same { nearest } else { shortest };
        let (digits, exponent) = split_exponent(&text);
        if size != 0.0 && !(1e-4..1e16).contains(&size) {
            let sign = if exponent < 0 { '-' } else { '+' };
            let _ = write!(out, "{digits}e{sign}{:02}", exponent.abs());
        } else {
            let decimals = (decimals as i32 - exponent).max(1) as usize;
            let _ = write!(out, "{value:.decimals$}");
        }
    }
}

fn split_exponent(text: &str) -> (&str, i32) {
    let (digits, exponent) = text.split_once('e').expect("it has an exponent");
    (digits, exponent.parse().expect("the exponent is a number"))
}

fn write_text(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\0'..' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}

fn write_base64(out: &mut String, data: &[u8]) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in data.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(DIGITS[(bits >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::ZlibEncoder;

    use super::*;

    /// Numbers of one byte.
    fn array(numbers: &[u8]) -> Vec<u8> {
        let mut out = vec![0x0D, numbers.len() as u8, 0x0D];
        out.extend_from_slice(numbers);
        out
    }

    /// A list or an object's values, with their offsets before them.
    fn values(values: &[&[u8]]) -> Vec<u8> {
        let mut offset = 0;
        let offsets: Vec<u8> = (values.iter())
            .map(|value| {
                offset += value.len();
                (offset - value.len()) as u8
            })
            .collect();
        [array(&offsets), values.concat()].concat()
    }

    fn psb(root: &[u8]) -> Vec<u8> {
        // The names are `a` and `bc`: the nodes after the root are a, its
        // end, b, c and its end.
        let bases = [1, 0, 0, 0, 0, 0];
        let mut parents = vec![0u8; 0x70];
        let mut all_bases = vec![0u8; 0x70];
        all_bases[..6].copy_from_slice(&bases);
        parents[usize::from(b'a') + 1] = 0;
        parents[usize::from(b'b') + 1] = 0;
        all_bases[usize::from(b'b') + 1] = 5;
        parents[usize::from(b'c') + 5] = b'b' + 1;
        parents[1] = b'a' + 1;
        parents[2] = b'c' + 5;
        let names = [array(&all_bases), array(&parents), array(&[1, 2])].concat();
        let parts = [
            names,
            array(&[0, 2]),
            b"x\0\"\xE3\x81\x82\n\0".to_vec(),
            array(&[0]),
            array(&[4]),
            vec![0, 1, 2, 255],
            root.to_vec(),
        ];
        let mut file = b"PSB\0\x02\0\0\0\x28\0\0\0".to_vec();
        let mut at = 12 + 4 * parts.len();
        for part in &parts {
            file.extend((at as u32).to_le_bytes());
            at += part.len();
        }
        [file, parts.concat()].concat()
    }

    fn sample() -> Vec<u8> {
        let float = [&[0x1E][..], &0.1f32.to_le_bytes()].concat();
        let double = [&[0x1F][..], &1e-5f64.to_le_bytes()].concat();
        let items: [&[u8]; 9] = [
            &[1],
            &[3],
            &[5, 0xFE],
            &[6, 0, 1],
            &float,
            &double,
            &[0x1D],
            &[0x19, 0],
            &array(&[7, 200]),
        ];
        let list = [&[0x20][..], &values(&items)].concat();
        let empty = [&[0x20][..], &values(&[])].concat();
        let inner = [&[0x21][..], &array(&[0]), &values(&[&empty])].concat();
        let pair = [&[0x20][..], &values(&[&list, &inner])].concat();
        [&[0x21][..], &array(&[0, 1]), &values(&[&[0x15, 1], &pair])].concat()
    }

    const JSON: &str = r#"{
 "a": "\"あ\n",
 "bc": [
  [
   null,
   true,
   -2,
   256,
   0.10000000149011612,
   1e-05,
   0.0,
   {
    "_resource": "AAEC/w==",
    "_extra": false
   },
   [
    7,
    200
   ]
  ],
  {
   "a": []
  }
 ]
}"#;

    #[test]
    fn every_kind_of_value() {
        let file = psb(&sample());
        let json = |file: &[u8]| Psb::new(file).unwrap().root().unwrap().to_json();
        assert_eq!(json(&file), JSON);

        let mut wrapped = b"mdf\0".to_vec();
        wrapped.extend((file.len() as u32).to_le_bytes());
        let mut encoder = ZlibEncoder::new(wrapped, Compression::fast());
        encoder.write_all(&file).unwrap();
        assert_eq!(json(&encoder.finish().unwrap()), JSON);

        for len in 0..file.len() {
            let result = Psb::new(&file[..len]).map(|psb| psb.root().map(drop));
            assert!(!matches!(result, Ok(Ok(()))), "{len}");
        }
    }

    #[test]
    fn floats_as_python_writes_them() {
        for (value, text) in [
            (1.0, "1.0"),
            (-0.0, "-0.0"),
            (1e16, "1e+16"),
            (123456789012345680.0, "1.2345678901234568e+17"),
            (9999999999999998.0, "9999999999999998.0"),
            (0.0001, "0.0001"),
            (20.325_271_606_445_312, "20.325271606445312"),
            (-1234.5, "-1234.5"),
            (0.1, "0.1"),
            (0.000012, "1.2e-05"),
            (1e-300, "1e-300"),
            (f64::NEG_INFINITY, "-Infinity"),
        ] {
            let mut out = String::new();
            write_float(&mut out, value);
            assert_eq!(out, text);
        }
    }

    #[test]
    fn values_inside_themselves() {
        // A list whose only value is the list.
        let root = [&[0x20][..], &[0x0D, 1, 0x14], &(-12i64).to_le_bytes()].concat();
        let file = psb(&root);
        assert!(Psb::new(&file).unwrap().root().is_err());
        assert_eq!(
            Psb::new(&psb(&[0x26])).unwrap().root(),
            Err(PsbError::UnknownType(0x26, psb(&[0x26]).len() - 1))
        );
    }
}
