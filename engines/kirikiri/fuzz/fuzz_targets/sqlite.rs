#![no_main]

use kirikiri::Database;
use kirikiri::sqlite::Value;
use libfuzzer_sys::fuzz_target;

const TABLES: [(&str, &str); 3] = [
    (
        "scene",
        "CREATE TABLE scene (id INTEGER PRIMARY KEY, title STRING, data)",
    ),
    (
        "text",
        "CREATE TABLE text (scene INTEGER not null, idx, text STRING, PRIMARY KEY (scene, idx))",
    ),
    ("next", "CREATE TABLE next (a UNIQUE, b, c, UNIQUE (c, b))"),
];

/// Writes the database, and reads it again.
fn check(db: &Database) {
    let Ok(file) = db.to_bytes() else { return };
    let read = Database::parse(&file).unwrap();
    // As text only if they differ, since NaN is not equal to itself.
    if read.tables != db.tables {
        assert_eq!(format!("{:?}", read.tables), format!("{:?}", db.tables));
    }
    // Only the counters of changes are others.
    let again = read.to_bytes().unwrap();
    assert_eq!(again.len(), file.len());
    assert_eq!(again[100..], file[100..]);
}

/// Three values per row, each from a byte with its kind and one or two more.
fn build(data: &[u8]) -> Database {
    let mut db = Database::new(&TABLES).unwrap();
    let mut data = data.iter().copied();
    while let Some(table) = data.next() {
        let values = (0..3).map(|_| {
            let (kind, byte) = (data.next().unwrap_or(0), data.next().unwrap_or(0));
            let size = usize::from(kind >> 3) * usize::from(byte) / 6;
            match kind % 8 {
                0 => Value::Null,
                1 | 2 => Value::Integer(i64::from(byte as i8) << (kind >> 3)),
                3 => Value::Integer((i64::from(byte) << 56 | i64::from(kind)) >> (kind >> 3)),
                4 => Value::Real(f64::from(byte) / f64::from(kind)),
                5 => Value::Blob(vec![byte; size]),
                6 => Value::Text(char::from(byte).to_string().repeat(size)),
                _ => Value::Text("二𠮷".repeat(size / 8)),
            }
        });
        let values = values.collect();
        db.tables[usize::from(table) % TABLES.len()].push(values);
    }
    db
}

// A file, or the rows of one.
fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => {
            if let Ok(db) = Database::parse(data) {
                check(&db);
                check(&db.without_rows());
            }
        }
        // More rows would only cost time.
        Some((_, data)) => check(&build(&data[..data.len().min(280)])),
        None => {}
    }
});
