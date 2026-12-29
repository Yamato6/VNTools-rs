#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::ini::MainSys;

// `MAINSYS.INI` never fails to parse: every input must give settings.
fuzz_target!(|data: &[u8]| {
    let ini = MainSys::parse(data);
    let _ = (ini.names.len(), ini.fonts.len(), ini.saves.len());
});
