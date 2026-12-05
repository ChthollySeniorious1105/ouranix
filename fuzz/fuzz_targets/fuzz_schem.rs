#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    ouranix_fuzz::fuzz_schem_bytes(data);
});
