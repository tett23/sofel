def replace(path, old, new)
  text = File.read(path)
  abort "unexpected source in #{path}: #{old}" unless text.scan(old).length == 1
  File.write(path, text.sub(old, new))
end

replace('crates/sofel-shape/src/lib.rs', 'pub use plan::{', <<~RUST)
  use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

  static GPOS_PLAN_PROBE: AtomicU8 = AtomicU8::new(2);

  #[doc(hidden)]
  pub fn set_gpos_plan_probe(mode: u8) {
      GPOS_PLAN_PROBE.store(mode, Relaxed);
  }

  pub use plan::{
RUST

replace(
  'crates/sofel-shape/src/plan.rs',
  'if apply_gpos {',
  'if apply_gpos && crate::GPOS_PLAN_PROBE.load(crate::Relaxed) == 2 {'
)

replace(
  'crates/sofel-shape/src/layout/pair_index.rs',
  'if matches!(table, PosSubtable::PairClasses { .. })',
  "if crate::GPOS_PLAN_PROBE.load(crate::Relaxed) != 0\n            && matches!(table, PosSubtable::PairClasses { .. })"
)

replace(
  'bench/src/bin/gpos_indexes.rs',
  'let font_bytes = std::fs::read(&args[2]).unwrap();',
  <<~RUST.chomp
    sofel_shape::set_gpos_plan_probe(match args[9].as_str() {
            "A" => 2,
            "B" => 1,
            "C" => 0,
            _ => unreachable!(),
        });
        let font_bytes = std::fs::read(&args[2]).unwrap();
  RUST
)
