#!/bin/sh
set -eu
source=$1
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT

awk '
  /^pub fn render\(/ || /^pub fn render</ || /^pub fn render_colr_v0/ { load = 1 }
  load && /^    let (info|base) = outlines$/ {
    print "    let (outline_phase, scale) = (ColrPhase::start(1), Scale::pixels(font, ppem, ppem));"
    print
    inside_load = 1
    next
  }
  load && /^    let font = outlines.font\(\);/ { font = 1 }
  load && !font && /^    outlines$/ {
    print "    let (outline_phase, scale) = (ColrPhase::start(1), Scale::pixels(outlines.font(), ppem, ppem));"
    print
    inside_load = 1
    next
  }
  inside_load && /\.load\(glyph, Scale::pixels\(/ {
    print "        .load(glyph, scale, scratch)"
    next
  }
  inside_load && /\.map_err\(RenderError::Outline\)\?;/ {
    print
    print "    drop(outline_phase);"
    inside_load = 0
    load = 0
    font = 0
    next
  }
  /^pub fn render_loaded/ { raster = 1 }
  raster && /^\) -> Result/ {
    print
    print "    let _phase = ColrPhase::start(2);"
    raster = 0
    next
  }
  /^fn colr_layer_range/ { stream = 1; pattern = 1 }
  /^fn layer_color/ || /^fn layer_records/ { pattern = 1 }
  !stream && /^pub fn color_layers/ { pattern = 1 }
  pattern && /\{$/ {
    print
    print "    let _phase = ColrPhase::start(0);"
    pattern = 0
    next
  }
  /\.map_while\(move \|index\| \{/ {
    print
    print "            let _phase = ColrPhase::start(0);"
    next
  }
  /let cpal = font.table\(cpal::TAG\)/ {
    print "        let cpal_phase = ColrPhase::start(0);"
    print
    print "        drop(cpal_phase);"
    next
  }
  /let palette: Vec<Color> = match options.palette/ {
    print "    let palette_phase = ColrPhase::start(0);"
    palette = 1
  }
  palette && /^    \};$/ {
    print
    print "    drop(palette_phase);"
    palette = 0
    next
  }
  /Ok\(bitmap\) => blend_layer\(image,/ {
    print "            Ok(bitmap) => {"
    print "                let _phase = ColrPhase::start(3);"
    print "                blend_layer(image, &bitmap, [color.b, color.g, color.r, color.a]);"
    print "            }"
    next
  }
  { print }
' "$source" > "$tmp"
cat "$tmp" > "$source"
cat >> "$source" <<'RS'

extern crate std;

use core::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static PHASE_NS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static PHASE_COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

struct ColrPhase {
    phase: usize,
    start: Instant,
}

impl ColrPhase {
    fn start(phase: usize) -> Self {
        Self { phase, start: Instant::now() }
    }
}

impl Drop for ColrPhase {
    fn drop(&mut self) {
        let ns = u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        PHASE_NS[self.phase].fetch_add(ns, Ordering::Relaxed);
        PHASE_COUNT[self.phase].fetch_add(1, Ordering::Relaxed);
    }
}

/// Take totals in phase order: color, load, rasterize, composite.
pub fn adr0130_take_profile() -> [(u64, u64); 4] {
    core::array::from_fn(|i| (
        PHASE_NS[i].swap(0, Ordering::Relaxed),
        PHASE_COUNT[i].swap(0, Ordering::Relaxed),
    ))
}
RS
