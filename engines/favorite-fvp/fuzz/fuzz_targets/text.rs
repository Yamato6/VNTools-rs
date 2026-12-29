#![no_main]
use favorite_fvp::Hcb;
use favorite_fvp::text::{self, CharMap, Translation};
use libfuzzer_sys::fuzz_target;

// The first two bytes give the length of a text (a character map, a
// Python text file and a translation at once); the rest is the script.
fuzz_target!(|data: &[u8]| {
    let Some((len, rest)) = data.split_first_chunk::<2>() else {
        return;
    };
    let len = (u16::from_le_bytes(*len) as usize).min(rest.len());
    let (head, script) = rest.split_at(len);
    let head = String::from_utf8_lossy(head);

    let _ = text::read_txt(&head);
    let charmap = CharMap::parse(&head).ok();
    if let Some(map) = &charmap {
        let _ = map.reverse(&map.apply(&head).0);
    }
    let Ok(hcb) = Hcb::parse(script) else {
        return;
    };
    let mut catalog = text::export("fuzz.hcb", &hcb, "", charmap.as_ref());
    for m in &mut catalog.messages {
        m.string = head.to_string();
    }
    let mut translation = Translation::new();
    translation.add_catalog("fuzz.po", &catalog);
    let count = text::entries(&hcb).len();
    for fixed in [false, true] {
        let (out, _, _) = translation.apply("fuzz.hcb", &hcb, charmap.as_ref(), fixed);
        // A moved script can be refused (a jump into an instruction), but
        // what is written reads back with the same strings.
        let Ok((bytes, reloc)) = out.to_bytes() else {
            assert!(!fixed, "fixed mode moved nothing, so it cannot fail");
            continue;
        };
        if fixed {
            assert!(!reloc.moved);
            assert_eq!(bytes.len(), script.len());
        }
        let back = Hcb::parse(&bytes).unwrap();
        assert_eq!(text::entries(&back).len(), count);
    }
});
