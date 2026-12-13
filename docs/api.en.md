# sofel API guide

[日本語版](api.md)

sofel provides Rust libraries and a C ABI for reading fonts, shaping text, loading and rasterizing glyphs, and subsetting fonts.
Use the [public C header](../crates/sofel-capi/include/sofel.h) for signatures, return values, and ownership rules, and the [specification](specifications.md) for behavior.
The header documents the corresponding Rust, HarfBuzz (HB), and FreeType (FT) operations for C callers.

```sh
cargo doc --workspace --lib --no-deps
```

## Rust APIs

| Task | Crates and entry points |
| --- | --- |
| Open a font | `sofel_font::Font::new(&data, face_index)` borrows the bytes of an sfnt font or collection. `FaceData::new` owns a copy and `FaceData::open` opens a common face for sfnt and supported legacy formats such as Type 1, PFR, and PCF. |
| Expand a container | `sofel_container::unwrap` takes an output limit and expands gzip, LZW, or bzip2 wrapping and a WOFF or WOFF2 container. Expand before opening the face. |
| Inspect and validate | `sofel_validate::validate` unwraps containers and validates sfnt, collections, dfont, and legacy formats, returning `FileValidation` with `LayoutDamageSummary` (`sofel_font::validate::validate_unwrapped` takes already-unwrapped bytes). `sofel-read` provides borrowed sfnt table views and validators. Use `sofel-type1` or `sofel-bitmapfont` for their respective formats. The font API exposes character maps, names, metrics, and variation instances. |
| Shape text | Add text to a `sofel_shape::UnicodeBuffer`, choose `SegmentProperties`, create a `ShapePlan`, and call `shape` or `shape_with_extents`. Read glyph IDs, clusters, and positions from the resulting `GlyphBuffer`. Recover its allocation with `into_unicode`. |
| Load and rasterize glyphs | Load into a `sofel_outline::Scratch`, send contours to a `sofel_geom::Pen`, and rasterize with `sofel_raster::Rasterizer` (which also exposes `RgbaImage` and `BgraImage::to_unpremultiplied_rgba`). `sofel-glyph-render` provides single-glyph (`render`, `render_bitmap_strike`, `render_glyph_color`) and single-line text rendering (`render_text_gray_*`, `render_text_color`, `compose_*`). |
| Read color glyphs | `sofel-color` handles palettes and paint commands. `sofel-bitmap` exposes embedded images and strikes. |
| Subset and serialize | Configure `sofel_subset::Input` with glyph IDs, Unicode values, flags, and axis settings. Use `subset` directly, or compute the closure and glyph mapping with `Plan` before executing. Reuse `Prepared` when subsetting the same font repeatedly. `sofel-write` also exposes sfnt building and object serialization. |
| Work with Unicode and layout metadata | `sofel-unicode` exposes Unicode properties. `sofel-shape` provides feature parsing, language and script tags, and buffer serialization. |

Share immutable fonts and plans, and keep mutable buffers, outline scratch space, and rasterizers per worker.
A caller that shapes many lines with one plan can replace it with `ShapePlan::with_prepared_chain_rules`, which keeps the chained context rules ready at the cost of preparation time and memory; the output does not change ([ADR 0127](adr/0127-opt-in-chain-rule-preparation.md)).
Outline coordinates have a positive-up y axis, while raster rows run from top to bottom.
Use design units for unscaled metrics, 26.6 fixed-point for scaled outline coordinates, and 16.16 fixed-point for outline scale factors.
Shaping positions use the scale passed to the shaper. `Scale::unscaled(&font)` returns positions in design units.
Read the relevant API contract when mixing shaping positions, outline coordinates, and bitmap placement.

### Rust shaping example

The low-level shaper takes one run and returns glyphs and positions. Use `shape_with_extents` when the shaper needs glyph boxes for fallback mark placement or vertical origins, including CFF and color glyphs.

```rust
use sofel_font::Font;
use sofel_shape::{BufferFlags, Scale, SegmentProperties, ShapePlan, UnicodeBuffer, shape};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = std::fs::read(std::env::args_os().nth(1).expect("font path"))?;
    let font = Font::new(&data, 0).map_err(|e| format!("open font: {e:?}"))?;
    let mut text = UnicodeBuffer::new();
    text.set_flags(BufferFlags::BOT.union(BufferFlags::EOT));
    text.push_utf8(b"Hello", 0, None);

    let properties = SegmentProperties::default().guess(&text, None);
    let plan = ShapePlan::new((&font).into(), properties, &[]);
    let glyphs = shape((&font).into(), &Scale::unscaled(&font), &plan, text);
    for (info, position) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        println!("{} {} {}", info.glyph, info.cluster, position.x_advance);
    }
    Ok(())
}
```

## C ABI

Build and link the static library with the header from the same revision. sofel commits to C ABI compatibility starting at 1.0.0. [C ABI specification](specifications.md)

```sh
cargo build --release -p sofel-capi
cargo rustc --release -p sofel-capi --lib --crate-type staticlib -- --print native-static-libs
```

Add `crates/sofel-capi/include` to the include path and link `target/release/libsofel_capi.a` with the system libraries printed by the second command.

### Find an entry point

| Task | C API |
| --- | --- |
| Open and inspect a font | `sofel_font_create`, `sofel_font_table`, `sofel_font_name_*`, `sofel_font_sfnt_name*`, `sofel_font_postscript_name` |
| Open a legacy or compressed font | Expand compressed input with `sofel_container_unwrap`. Use `sofel_face_create` to open a common face from expanded or raw input. Query face count, mappings, and bitmap strikes with `sofel_face_*`. |
| Get glyph mappings and metrics | `sofel_font_nominal_glyph`, `sofel_font_variation_glyph`, `sofel_font_h_advance`, `sofel_font_v_advance`, `sofel_font_v_origin`, `sofel_font_glyph_extents` |
| Query layout metadata | `sofel_font_feature_tags` for feature enumeration, `sofel_font_metrics_position` and `sofel_font_baseline` for metrics, `sofel_math_*` and `sofel_jstf_*` for MATH and JSTF |
| Shape and inspect text | `sofel_buffer_*`, `sofel_segment_guess`, `sofel_shape_plan_*`, `sofel_shape`, `sofel_face_shape`. Use `sofel_unicode_*`, `sofel_language_*`, `sofel_feature_parse`, and the script and OpenType tag helpers to prepare the inputs. |
| Decompose or rasterize | `sofel_outline_load`, `sofel_outline_decompose`, `sofel_face_outline_draw`, `sofel_rasterizer_*`, `sofel_render_glyph`, `sofel_face_render_glyph` |
| Read color glyphs | `sofel_paint_glyph` for paint commands or `sofel_render_color_glyph` for pixels |
| Validate or subset | `sofel_validate` and `sofel_diagnostic_*` for validation. Use `sofel_subset_input_*`, optionally `sofel_subset_prepared_*` and `sofel_subset_plan_*`, then `sofel_subset` or `sofel_subset_plan_execute` for output. |

### Ownership and errors

- `sofel_font_create` borrows the font bytes. Keep them at a stable address and read-only until every font, dependent handle, and borrowed view has been released. `sofel_face_create` copies the bytes of a common face.
- Destroy each opaque handle with its matching `*_destroy` function. Destroy a shape plan before its font. A variation location may outlive its font handle while the source bytes remain valid. `sofel_font_table` returns a view into the input bytes. Release owned subset or decompression output with `sofel_bytes_destroy`, and paint command arrays with `sofel_paint_commands_free`.
- Check each function's return convention. Many return `SOFEL_OK` or a negative `SOFEL_ERROR_*`. Pointer-returning constructors can return NULL. Where a constructor takes an error output, follow its pointer requirements. For example, `sofel_font_create` requires a non-NULL error output. `sofel_error_string` gives an English diagnostic.
- For caller-owned arrays, follow the capacity contract of each function. For example, `sofel_buffer_glyphs` returns the glyph count and writes nothing when the capacity is insufficient. `sofel_render_glyph` returns `SOFEL_ERROR_BUFFER_TOO_SMALL` and reports the required byte count.

### C ABI types and declarations

Use the declarations in `sofel.h` when writing FFI bindings.
Use the target C ABI for `size_t`, pointer widths, and structure alignment.
In Haskell, use `CSize` for `size_t`, `Int32` and `Int64` for the fixed-width signed results, and `Word32` for glyph IDs and clusters.
For example, `sofel_segment_t` contains `int32_t direction`, `uint32_t script`, and `const sofel_language_t *language` in that order.
`sofel_bytes_t` contains `const uint8_t *data` and `size_t len`.
Types such as `sofel_font_t`, `sofel_buffer_t`, and `sofel_shape_plan_t` are opaque handles passed by pointer.
`sofel_buffer_glyphs` returns an `int64_t` containing the count or a negative error code.
The [public header](../crates/sofel-capi/include/sofel.h) provides the complete declarations, constants, structs, and callback types.

```c
#include "sofel.h"

uint32_t sofel_version(void);
const char *sofel_error_string(int32_t error);
sofel_font_t *sofel_font_create(const uint8_t *data, size_t len, uint32_t index,
                                int32_t *error);
void sofel_font_destroy(sofel_font_t *font);
int32_t sofel_font_table(const sofel_font_t *font, uint32_t tag, const uint8_t **data,
                         size_t *len);
int32_t sofel_location_create(const sofel_font_t *font, uint32_t named_instance,
                              const sofel_variation_t *variations, size_t count,
                              sofel_location_t **out);
void sofel_location_destroy(sofel_location_t *location);

sofel_buffer_t *sofel_buffer_create(void);
void sofel_buffer_destroy(sofel_buffer_t *buffer);
int32_t sofel_buffer_add_utf8(sofel_buffer_t *buffer, const char *text, size_t len,
                              size_t item_offset, size_t item_len);
int32_t sofel_segment_guess(const char *utf8, size_t len, const sofel_segment_t *in,
                            const sofel_language_t *default_language, sofel_segment_t *out);
sofel_shape_plan_t *sofel_shape_plan_create(const sofel_font_t *font,
                                            const sofel_location_t *location,
                                            const sofel_segment_t *segment,
                                            const sofel_feature_t *features, size_t n,
                                            int32_t *error);
void sofel_shape_plan_destroy(sofel_shape_plan_t *plan);
int32_t sofel_shape(const sofel_font_t *font, const sofel_location_t *location,
                    const sofel_scale_t *scale,
                    const sofel_shape_plan_t *plan, sofel_buffer_t *buffer);
int64_t sofel_buffer_glyphs(const sofel_buffer_t *buffer, uint32_t *glyphs, uint32_t *clusters,
                            uint32_t *flags, int32_t *positions, size_t capacity);

int32_t sofel_render_glyph(const sofel_font_t *font, const sofel_location_t *location,
                           uint32_t glyph, uint16_t ppem,
                           sofel_outline_scratch_t *scratch, sofel_rasterizer_t *rasterizer,
                           uint8_t *pixels, size_t capacity, size_t *len, int32_t *box);
int32_t sofel_paint_glyph(const sofel_font_t *font, const sofel_location_t *location,
                          uint32_t glyph, uint16_t palette,
                          const sofel_color_t *custom_colors, size_t n_custom,
                          sofel_color_t foreground, uint16_t ppem,
                          sofel_paint_commands_t *out);
void sofel_paint_commands_free(sofel_paint_commands_t *commands);
int32_t sofel_subset_input_create(sofel_subset_input_t **input);
void sofel_subset_input_destroy(sofel_subset_input_t *input);
int32_t sofel_subset(const sofel_font_t *font, const sofel_subset_input_t *input,
                     sofel_bytes_t *out);
void sofel_bytes_destroy(sofel_bytes_t *bytes);
```

### Shape one run

Supply a font, UTF-8 text, and the range for a single run.
When direction or language is known, set it in the input segment. For vertical runs set `direction` to `SOFEL_DIRECTION_TTB` and pass any required features at plan creation.
`sofel_buffer_add_utf8` assigns clusters from input byte offsets. Pass the original text and the run's offset and length when clusters must refer to the original text.
Use `sofel_segment_guess` to fill unspecified properties, supplying a fallback language if your application requires one.
Carry over buffer flags and cluster level with `sofel_buffer_set_flags` and `sofel_buffer_set_cluster_level` when porting a HarfBuzz caller.
Plan creation takes the font, variation location, segment properties, and features. Reuse the plan across runs with the same inputs.

```c
#include "sofel.h"

enum { EXAMPLE_BUFFER_ALLOCATION_FAILED = 1 };

int shape_run(const uint8_t *data, size_t size, const char *text, size_t len,
              size_t run_start, size_t run_len,
              uint32_t *gids, uint32_t *clusters, int32_t *positions,
              size_t capacity, size_t *glyph_count) {
  if (text == NULL || glyph_count == NULL)
    return SOFEL_ERROR_NULL;
  if (run_start > len || run_len > len - run_start)
    return SOFEL_ERROR_INVALID_ARGUMENT;

  int32_t status;
  sofel_font_t *font = sofel_font_create(data, size, 0, &status);
  if (font == NULL)
    return status;

  sofel_buffer_t *buffer = sofel_buffer_create();
  sofel_shape_plan_t *plan = NULL;
  if (buffer == NULL) {
    status = EXAMPLE_BUFFER_ALLOCATION_FAILED;
    goto done;
  }

  sofel_segment_t unset = {0}, properties;
  status = sofel_segment_guess(text + run_start, run_len, &unset, NULL, &properties);
  if (status != SOFEL_OK)
    goto done;
  status = sofel_buffer_add_utf8(buffer, text, len, run_start, run_len);
  if (status != SOFEL_OK)
    goto done;
  plan = sofel_shape_plan_create(font, NULL, &properties, NULL, 0, &status);
  if (plan == NULL)
    goto done;
  status = sofel_shape(font, NULL, NULL, plan, buffer);
  if (status != SOFEL_OK)
    goto done;

  int64_t count = sofel_buffer_glyphs(buffer, gids, clusters, NULL, positions, capacity);
  if (count < 0) {
    status = (int32_t)count;
  } else {
    *glyph_count = (size_t)count;
    if (*glyph_count > capacity)
      status = SOFEL_ERROR_BUFFER_TOO_SMALL;
  }

done:
  sofel_shape_plan_destroy(plan);
  sofel_buffer_destroy(buffer);
  sofel_font_destroy(font);
  return status;
}
```

Both run boundaries must fall on UTF-8 character boundaries.
`EXAMPLE_BUFFER_ALLOCATION_FAILED` is a positive status defined by this example.
The caller provides space for four position values per glyph in the order x advance, y advance, x offset, y offset.
This small example opens a font and builds a plan on each call. Keep both outside the per-run path in applications that shape repeated runs.
Add line breaking, bidi resolution, font fallback, run segmentation, and glyph placement in the application layer.

### Load glyphs and subset fonts

Choose a nominal-glyph or explicit FreeType-style charmap query, then use the returned glyph ID with a metric query or an outline loader. The common face APIs take ppem for advance and kerning calls and return 26.6 pixel values.
Provide a location for variable fonts and a ppem or scale where the loader requires one.
Use `sofel_outline_decompose` for pen callbacks, `sofel_render_glyph` for grayscale images, and `sofel_paint_glyph` for color paint commands.

To embed a subset, create a `sofel_subset_input_t`, add shaped glyph IDs to `SOFEL_SUBSET_SET_GLYPHS`, and select the output flags.
Set `SOFEL_SUBSET_FLAGS_RETAIN_GIDS` when the document refers to original glyph IDs.
If you allow renumbering, obtain the old-to-new map from `sofel_subset_plan_old_to_new_glyphs`.
Use `sofel_subset_input_pin_all_axes_to_default` only when embedding the default variation instance. `SOFEL_ERROR_NOT_FOUND` means the font has no axes.
With non-default locations, use the corresponding supported axis-pin operations and check for `SOFEL_ERROR_UNSUPPORTED`.
Call `sofel_subset` or execute the plan, then consume the output before releasing it.
An OpenType subset contains the sfnt tables. If the document format requires a standalone CFF payload, open the subset with `sofel_font_create` and extract its `CFF ` table.

This example writes the default instance and preserves glyph IDs. After success, consume the output and call `sofel_bytes_destroy(out)`.

```c
#include "sofel.h"

int32_t subset_default_instance(const sofel_font_t *font,
                                const uint32_t *gids, size_t n,
                                sofel_bytes_t *out) {
  if (gids == NULL && n != 0)
    return SOFEL_ERROR_NULL;

  sofel_subset_input_t *input = NULL;
  int32_t status = sofel_subset_input_create(&input);
  if (status != SOFEL_OK)
    return status;

  for (size_t i = 0; i < n; i++) {
    status = sofel_subset_input_set_add(input, SOFEL_SUBSET_SET_GLYPHS, gids[i]);
    if (status != SOFEL_OK)
      goto done;
  }
  status = sofel_subset_input_set_flags(input, SOFEL_SUBSET_FLAGS_RETAIN_GIDS);
  if (status != SOFEL_OK)
    goto done;
  status = sofel_subset_input_pin_all_axes_to_default(input, font);
  if (status == SOFEL_OK || status == SOFEL_ERROR_NOT_FOUND)
    status = sofel_subset(font, input, out);

done:
  sofel_subset_input_destroy(input);
  return status;
}
```

## Differences from HarfBuzz and FreeType

sofel has its own C ABI. Port the call sites and use the types and headers from sofel. [ADR 0015](adr/0015-c-abi.md), [ADR 0113](adr/0113-no-harfbuzz-freetype-compat-layer.md)

| Upstream API | sofel porting notes |
| --- | --- |
| HB blob, face, and font objects | `sofel_font_create` creates one immutable font handle. The caller keeps its input bytes alive and owns the handle lifetime. |
| HB font scale and variations, FT face size and variations | Pass a `sofel_location_t`, a `sofel_scale_t`, ppem, or fixed-point scale explicitly, as specified by the operation. For `sofel_shape`, NULL location selects the default variation instance and NULL scale gives design-unit positions. |
| `hb_shape`, `hb_buffer_guess_segment_properties` | Create and reuse a shape plan. Pass a fallback language to `sofel_segment_guess` if needed. It reads no process locale. |
| HB borrowed glyph arrays | Read the shaped data into caller-owned arrays with `sofel_buffer_glyphs`. Clear a reused buffer with `sofel_buffer_clear`. |
| `hb_ot_layout_table_get_feature_tags` | Use `sofel_font_feature_tags` and choose GSUB or GPOS. The API preserves table order and duplicate records. |
| HB subset input sets, result face and blob | Address the set by `SOFEL_SUBSET_SET_*` in each call. The result is owned bytes. Subset instancing has the limits listed in [the list of unsupported cases](../crates/sofel-subset/unsupported.tsv) and [the specification](specifications.md). |
| `hb_font_funcs` | Font data comes from the supplied bytes. Explicit APIs cover supported operations such as synthetic bold and slant. |
| `hb_draw_funcs`, `hb_paint_funcs` | Outline pen callbacks take integer coordinates. `sofel_paint_glyph` returns a paint command array in design units. Apply the scale transform during replay and provide a monochrome fallback for `SOFEL_PAINTED_NONE` if needed. Pass palette overrides when requesting the commands. See [Replaying color paint commands](#replaying-color-paint-commands) for the callback mapping. |
| `FT_New_Memory_Face`, `FT_Load_Glyph`, glyph-slot metrics | Use the sfnt font or the common face as appropriate. Pick the unhinted, native-hinted, or auto-hinted loader explicitly. Use `sofel_font_ft_glyph_metrics` for slot metrics in font units as with `FT_LOAD_NO_SCALE \| FT_LOAD_NO_HINTING`. For CFF, the random seed is zero and restarts on each call. |
| `FT_Set_Charmap`, `FT_Get_Char_Index`, `FT_Get_Next_Char` | Query `sofel_font_ft_charmaps` and pass a charmap index at every call. For iteration, check code point zero with `sofel_font_ft_charmap_glyph` before iterating with `sofel_font_ft_charmap_next`. The latter returns the next strictly greater code point. |
| `FT_Outline_Decompose` with early stop | Use `sofel_outline_decompose_until`. A nonzero callback value stops decomposition and is returned through `pen_result`, separately from the API status. |
| `FT_Property_Set`, `FT_Memory` | Pass `sofel_hint_properties_t` to the loader or the autohint cache as required. Use Rust's `#[global_allocator]` when the embedding Rust application needs to select the allocator. |

When partial instancing leaves no feature variation records and all remaining lookup variation records are empty and select the default lookups, sofel omits those lookup variation records.
This changes the subset bytes while preserving the selected lookup sequence. [ADR 0117](adr/0117-omit-redundant-lookup-variation-records.md)

HarfBuzz and FreeType can return different glyph metrics or character mappings for the same font.
Keep the metric and lookup family that matches your old code. For example, pair HarfBuzz shaping with its advance semantics, and compare FreeType slot metrics using the corresponding `_ft_` query and original load flags.
Conformance tests compare against HarfBuzz 15.1.0 and FreeType 2.15.0, using the cases and options in the specification.
The expected-difference lists record cases that differ in [shaping](../conformance/expected-failures.txt), [FreeType behavior](../conformance/expected-failures-freetype.txt), and [subset output](../conformance/expected-failures-subset.txt).
Keep tests for the flags and fonts used by your application. [Conformance scope](specifications.md), [Benchmarks](benchmarks/)

### Replaying color paint commands

To port code that uses `hb_paint_funcs`, iterate through the array returned by `sofel_paint_glyph` and use each command's `kind` to dispatch.

| sofel command | HarfBuzz callback and arguments |
| --- | --- |
| `PUSH_TRANSFORM`, `POP_TRANSFORM` | `push_transform` takes the first six entries in `values` in xx, yx, xy, yy, dx, dy order. `pop_transform` closes it. |
| `PUSH_CLIP_GLYPH`, `PUSH_CLIP_RECTANGLE`, `POP_CLIP` | `push_clip_glyph` takes `glyph`. `push_clip_rectangle` takes xmin, ymin, xmax, ymax. `pop_clip` closes either clip. |
| `FILL_SOLID`, `FILL_GLYPH` | `color` or `fill_glyph` with the recorded color and optional glyph. A palette index of −1 means foreground. |
| `FILL_LINEAR`, `FILL_RADIAL`, `FILL_SWEEP` | The matching gradient callback takes the geometry in `values`. Linear uses x0, y0, x1, y1, x2, y2. Radial uses x0, y0, r0, x1, y1, r1. Sweep uses x0, y0, start and end in radians. Build the color line from `stops`, `n_stops`, and the extend mode. |
| `IMAGE` | `image` takes the byte range, width, height, and format (PNG for mode 0, SVG for mode 1). Slant is zero. Pass extents if `has_extents` is set. |
| `PUSH_GROUP`, `POP_GROUP` | `push_group_for` and `pop_group` take the composite mode. With `push_group` alone, the push takes no mode. |
| `COLOR_GLYPH` | `color_glyph` takes `glyph`. sofel records the position where HarfBuzz would handle a failed callback. |

Command names in the table have the `SOFEL_PAINT_` prefix.
When replay needs HarfBuzz-scaled coordinates, add transforms at the root and around `PaintGlyph` and `PaintColrGlyph` as required.
A command array owns its gradient stops and decompressed SVG bytes. It borrows other image data from the font.
Consume these values while their owner is alive and release the array with `sofel_paint_commands_free`.

## WebAssembly and Haskell FFI

The Rust library crates can target `wasm32-unknown-unknown`. Build the C ABI for `wasm32-wasip1`.

```sh
cargo build --release -p sofel-capi --target wasm32-wasip1
wasm32-wasi-ghc -O -o sofel-check.wasm tools/ghc-wasm-link/Main.hs \
  target/wasm32-wasip1/release/libsofel_capi.a
```

The GHC/Wasm link check compiles and runs a small FFI client that opens a font, shapes text, and subsets it.
On x86-64 Linux, use `sh tools/ghc-wasm-link/fetch.sh` to install the pinned toolchain and `sh tools/ghc-wasm-link/run.sh` to run the check. [GHC/Wasm link check](../tools/ghc-wasm-link/)
For a Golem port, keep the font bytes in stable storage for the lifetime of the C handles, even across separate Haskell FFI calls.
Carry over direction, language, feature enumeration, variation coordinates, and glyph IDs. Compare horizontal and vertical PDFs end to end, including glyph placement, page breaks, embedded font data, and text extraction. [Integration roadmap](roadmap.md)
