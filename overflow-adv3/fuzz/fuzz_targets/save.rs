#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv3::save;

fuzz_target!(|data: &[u8]| {
    let _ = save::check_flag_block(data);
    let _ = save::record_count(data, save::READ_RECORD);
    let _ = save::record_count(data, save::SWITCH_RECORD);
});
