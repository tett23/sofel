//! Root ADR 0239: `check_shape` completes quickly on the `timeout-ff4e33e6`
//! `morx` non-advancing self-loop input.

#![allow(clippy::all, clippy::panic, clippy::indexing_slicing)]

use std::time::Instant;

use sofel_read_fuzz::check_shape;

const TIMEOUT_INPUT: &[u8] =
    include_bytes!("../../crates/sofel-shape/tests/fuzz-inputs/adr0239-shape-timeout.bin");

#[test]
fn adr0239_a3_fuzz_shape_timeout_completes_quickly() {
    assert_eq!(TIMEOUT_INPUT.len(), 13_586);
    let start = Instant::now();
    check_shape(TIMEOUT_INPUT);
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f64() < 1.0,
        "check_shape took {elapsed:?}, expected < 1s"
    );
}
