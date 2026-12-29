#![no_main]

use criware::Table;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(table) = Table::parse(data) else {
        return;
    };
    // Whatever the writer accepts reads back as the same table, and writes
    // the same bytes again.
    if let Ok(bytes) = table.to_bytes() {
        let again = Table::parse(&bytes).expect("written table reads");
        assert_eq!(again.name, table.name);
        assert_eq!(again.rows, table.rows);
        assert_eq!(again.to_bytes().expect("rewritten"), bytes);
    }
});
