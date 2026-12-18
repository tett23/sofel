# sofel

[日本語版](docs/readme.ja.md)

sofel is a Rust font engine for text shaping, font subsetting, glyph loading, hinting, and rasterization.
It combines work typically done by HarfBuzz and FreeType so that shaping and rendering can share font data and caches.
With native TrueType hinting, an outline view can reuse initialization for up to two combinations of size, load target, and interpreter version.
The library crates are designed for `no_std` and WebAssembly, with a separate C ABI for applications that use native or WASI builds.

## What it supports

- Read and validate TrueType, OpenType/CFF and CFF2, collections, dfont, WOFF and WOFF2, and legacy formats such as Type 1, PFR, and bitmap fonts.
  The common face API (`sofel_font::FaceData`) opens a Mac resource fork that stores a Type 1 font in `POST` resources as a Type 1 face.
- Shape OpenType and AAT text runs, including vertical text and variable fonts. Applications provide line breaking, bidirectional run segmentation, and font fallback.
  Normalization reuses character-to-glyph lookups within long runs that use the font's built-in mapping.
- Load and hint outlines, rasterize glyphs, and work with COLR, embedded bitmaps, and OpenType SVG. The vector and GPU APIs expose data for applications to draw glyphs.
  Grayscale rasterization uses an index of the cells touched by each outline.
- Subset and instantiate fonts as sfnt, with options to retain glyph IDs and extract CFF data for PDF embedding. Encode single-face sfnt fonts as WOFF or WOFF2.

The [specification](docs/specifications.md) describes the supported cases and the [roadmap](docs/roadmap.md) tracks work in progress.

## Build and try it

The repository pins its Rust toolchain in [rust-toolchain.toml](rust-toolchain.toml).
From the repository root, install the combined command and list its operations.

```sh
cargo install --locked --path crates/sofel-cli --bin sofel
sofel help
sofel help --ai
sofel render --ppem 48 --text "office & affix" font.ttf > sample.pgm
sofel render --ppem 48 --color --text "Hello 😀" color-font.ttf > sample.pam
sofel info --json --face-index 0 font.ttc
```

Use `sofel info FONT_FILE` to read embedded license records, embedding flags, and OpenType features by face.
It accepts TrueType, OpenType, collections, and dfont (except resource forks that hold a Type 1 font in `POST` resources), and lists every face of a collection or dfont by default.
The Rust API for the same information is `sofel_font::inspect::FontInspection`. [Font inspection specification](docs/specifications/fonts.md#フォント情報の検査)

You can also build and run the individual commands from a checkout.

```sh
cargo run --release --bin sofel-shape -- font.ttf 'Hello'
cargo run --release --bin sofel-shape -- --direction=ttb --features=vrt2 --output-format=json --text-file=ja.txt font.otf
cargo run --release --bin sofel-shape -- --font-file=font.ttf 'Hello' -o out.json
cargo run --release --bin sofel-render -- --ppem 48 --char U+0041 font.ttf > a.pgm
cargo run --release --bin sofel-subset -- --font-file=font.ttf --unicodes=41-5A -o subset.ttf
cargo run --release --bin sofel-validate -- --json font.ttf
```

`sofel-shape` also accepts `hb-shape`'s `--font-file`, `-o`, `-n`, `--batch`, `--version`, and `--list-*` options ([ADR 0190](docs/adr/0190-sofel-shape-remaining-options.md)).
Each command documents its arguments with `--help`, and `sofel help [<SUBCOMMAND>...] --ai` prints structured JSON help for AI agents. The [command specification](docs/specifications/interfaces.md#道具) covers exit codes, input formats, and output conventions. To build the font gallery, run `sh scripts/render-font-gallery.sh` and open `target/font-gallery/index.html`.

## Use the library

| Interface | Documentation |
| --- | --- |
| Rust | [English API guide](docs/api.en.md) and [Japanese API guide](docs/api.md) |
| C and language bindings | [Public C header](crates/sofel-capi/include/sofel.h) and [C ABI guide](docs/api.en.md#c-abi) |
| Haskell on native targets and WASI | [Haskell FFI example and GHC/Wasm link check](tools/ghc-wasm-link/) |

For whole-file validation with container unwrapping and layout damage summaries, call `sofel_validate::validate` (or `sofel_font::validate::validate_unwrapped` for already-unwrapped bytes). [Font validation specification](docs/specifications/fonts.md#フォント全体の検証とレイアウト損傷まとめ)

To query which OpenType script and language a font uses, call `sofel_shape::layout_selection`. It uses the same selection rules as a shaping plan and reads the accepted script lists directly. [Shaping specification](docs/specifications/shaping.md)

Reusable shaping plans index glyph membership and classes for eligible OpenType GPOS PairPos format 2 lookups. When a table does not fit the limits, the plan looks it up directly. [ADR 0210](docs/adr/0210-index-gpos-pair-coverage-and-classes.md)

A Rust caller that shapes many lines with one plan can call `ShapePlan::with_prepared_chain_rules` to keep the plan's chained context rules ready, up to 32,768 rules. The output is the same as with the unprepared plan; ordinary plans do not prepare them. [ADR 0127](docs/adr/0127-opt-in-chain-rule-preparation.md)

For FreeType face queries without a HarfBuzz counterpart, `sofel_font::Face::font_format` returns FreeType's format name, `BitmapFace::bdf_property` and `BitmapFace::bdf_charset_id` return BDF and PCF properties and charsets, `TrackKerning::track_kerning` returns AFM track kerning, and `Font::sfnt_lang_tag` returns `name` table language tags. The C functions are `sofel_face_font_format`, `sofel_face_bdf_property`, `sofel_face_bdf_charset_id`, `sofel_face_bitmap_charmaps`, `sofel_face_track_kerning`, and `sofel_font_sfnt_lang_tag`. [Common face specification](docs/specifications/fonts.md#共通フェイス-api) · [ADR 0193](docs/adr/0193-freetype-face-property-queries.md)

Build the C ABI as a native static or shared library, or as a WASI static library.

```sh
cargo build --release --locked -p sofel-capi
cargo build --release --locked -p sofel-capi --target wasm32-wasip1
```

Compile bindings against the header from the same revision. `sofel_font_create` borrows its font bytes, so the caller keeps them alive while the font or any borrowed view uses them. See the [migration guide](docs/api.en.md#differences-from-harfbuzz-and-freetype) for ownership, shaping plans, size and variation arguments, FreeType-style metrics, and whose allocator frees each result. sofel has its own ABI, so migration involves updating the call sites.

## Conformance and performance

Reference tests compare font processing against pinned versions of HarfBuzz and FreeType. The conformance specification lists the coverage and known differences. The benchmark records report the measured platforms and input for each comparison. The v1 performance target is to take at most half the time of the corresponding reference operations on native targets and Wasm. [Conformance](docs/specifications/verification.md) · [Benchmark records](docs/benchmarks/) · [Performance roadmap](docs/roadmap.md#性能)

CFF subsets can retain the original glyph IDs for PDF embedding.
sofel writes the retained CFF programs into contiguous storage and bounds the auxiliary arrays used to remap subroutine IDs. [CFF subsetting specification](docs/specifications/subsetting.md)
For TrueType subsets embedded in PDF as `FontFile2`, `sofel-subset --pdf-required-tables` adds the `cvt `, `prep`, and `fpgm` tables that PDF Reference 1.6 requires as zero-length tables when the subset lacks them. The same flag is `Flags::PDF_REQUIRED_TABLES` in Rust and `SOFEL_SUBSET_FLAGS_PDF_REQUIRED_TABLES` in C. OTS rejects fonts with zero-length tables, so set it only for PDF embedding. [Subsetting specification](docs/specifications/subsetting.md)

## Development

```sh
git config core.hooksPath .githooks
cargo test --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --lib --no-deps
sh scripts/test-capi.sh native
```

The hooks use [adr-guard](https://github.com/tett23/adr-guard) v0.14.0 or later. Decisions are recorded in [docs/adr](docs/adr/). The [verification guide](docs/specifications/verification.md) describes reference data, generators, and CI coverage. The [Japanese README](docs/readme.ja.md) retains the detailed development commands and additional examples.

On pull requests, conformance CI runs on Linux only, in four jobs: two for the tests of the three longest test binaries, one for the remaining tests, and one for the additional checks. Pushes to main also run the two macOS jobs, one for the three longest test binaries and one for the rest. [Linux-only conformance on pull requests](docs/adr/0199-linux-only-conformance-on-pull-requests.md) Conformance CI caches the four native reference executables by their build inputs and runs the comparisons on every code change. [CI reference tools](docs/adr/0147-key-ci-reference-caches-by-build-inputs.md)

## License

sofel is distributed under the MIT license. The [third-party notices](THIRD_PARTY_NOTICES.md) include the FreeType License and Unicode License v3 notices for the affected parts. [MIT license](LICENSE)

> Portions of this software are copyright © 2026 The FreeType Project (https://freetype.org). All rights reserved.

> The GPU outline shaders are based on the Slug algorithm by Eric Lengyel (https://github.com/EricLengyel/Slug). Copyright © 2017 Eric Lengyel.
