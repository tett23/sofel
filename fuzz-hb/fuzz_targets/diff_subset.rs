#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| sofel_read_fuzz_hb::check_diff_subset(data));
