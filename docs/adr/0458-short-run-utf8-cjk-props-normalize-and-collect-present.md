# ADR 0458: 短行シェーピングの 3 バイト UTF-8 復号、CJK 判定、正規化短絡、および `collect_present` の整理

Status: accepted-pending

## 文脈

[ADR 0457](0457-branchless-pair-probe-and-clean-advance-scan.md) を取り込んだ後の `xctrace` Time Profiler では、`Mplus1p-Regular`（`ja-runs.txt`、平均 6.6 バイト/行）の CPU 時間が次の項目に分散していた。

- `push_utf8`: `19.0%`
- `shape_core_entry`: `10.9%`
- `apply_map::<false>`: `7.6%`
- `normalize`: `6.6%`
- `SegmentProperties::guess`: `6.5%`
- `collect_present`: `6.2%`（`GlyphLookups::activate` `1.9%`、`ensure_buffer_lazy_cache` `2.0%`）
- `into_glyph_buffer`: `5.0%`
- `compute_unicode_props`: `3.5%`

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HarfBuzz（以下 HB）出力との完全一致を維持したまま、これら短行および毎行固定費を削減する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
4 件の採用構成（`C1b`、`C2`、`C3b`、`C4`）と 2 件の不採用案（`C1`、`C3`）を `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で検証した。

1. `C1b`（採用、`Utf8::add_chunk` の 3 バイト UTF-8 直接復号）: 単独計測で `Mplus1p-Regular` `ja-runs.txt` が `ins_delta` `0.9826`（`cyc_delta` `0.9883`）、温状態幾何平均 `ins_delta` `0.9966` だった。
2. `C2`（採用、CJK スクリプト判定と `normalize_with` 短絡）: 単独計測で `Mplus1p-Regular` `ja-runs.txt` が `ins_delta` `0.9201`、縦書きが `0.9240`、`ALL`（43 項目）`ins_delta` `0.9944` だった。
3. `C3b`（採用、`collect_present`、`GlyphLookups::activate`、`sync_tables` 整理）: 単独計測で `NotoSansDevanagari-Regular` `ins_delta` `0.9947`、`NotoNastaliqUrdu-Regular` `fa-words.txt` `0.9954`、温状態対 HB 比 `0.5715` から `0.5541` を得た。
4. `C4`（採用、`into_glyph_buffer` および `Buffer::clear` の重複削除）: 単独計測で `ALL` `cyc_delta` `0.9983`、`ins_delta` `0.9993`、温状態 `ins_delta` `0.9962` だった。
5. `C1`（不採用、`decode_utf8_step` 書換および `add_utf` と `push_utf8` の `#[inline]` 化）: `ALL` `cyc_delta` `1.0098`、`ins_delta` `1.0015`（`Mplus1p-Regular` `ja-runs.txt` `1.0028`、`SourceSerifVariable-Roman` 初回 `1.0142`）と悪化したため破棄した。
6. `C3`（不採用、`len <= 8` で `collect_present` と `column` を省く `apply_short_warm` の `Digest` 走査）: `ALL` `cyc_delta` `1.0219`、`ins_delta` `1.0219`（`Roboto-Regular` `en-words.txt` `1.0927` は `apply_known_pairs` の `column` 喪失、`NotoSansDevanagari-Regular` `1.1050` と `Mplus1p-Regular` 縦書き `1.1045` は `GlyphLookups` ビット絞込喪失により悪化）のため破棄した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. 3 バイト UTF-8 の直接復号（`C1b`）

[`Utf8::add_chunk`](../../crates/sofel-shape/src/utf.rs#L116) の `149-171` 行目で、`0xE1..=0xEC`、`0xEE..=0xEF`、および `b0 == 0xE0 && b1 >= 0xA0` のとき（継続バイトが `0x80..=0xBF` の場合）に `text.as_chunks::<3>()` を使って 3 バイト UTF-8 を直接デコードする。
過長表現（`0xE0 0x80..=0x9F`）、サロゲート（`0xED 0xA0..=0xBF`）、切り詰め、および正規範囲の `0xED 0x80..=0x9F`（`U+D000..=U+D7FF`）は従来経路へ戻す。

### 2. CJK スクリプトおよび一般カテゴリ範囲判定と `normalize_with` 短絡（`C2`）

[`props.rs`](../../crates/sofel-shape/src/props.rs#L40) に `guess_script_cp` を追加し、[`SegmentProperties::guess`](../../crates/sofel-shape/src/props.rs#L76) において ASCII と `< 0x3040` の分岐後に `Hani`、`Hira`、`Kana`、および `Hang` の主要 4 範囲（`0x3041..=0x3096`、`0x30A1..=0x30FA`、`0x4E00..=0x9FFF`、`0xAC00..=0xD7A3`）を直接解決する。
[`compute_unicode_props`](../../crates/sofel-shape/src/normalize.rs#L96) の `100-108` 行目でも同じ 4 範囲を先に解決する（ASCII 高速経路は含まない）。
さらに [`normalize_with`](../../crates/sofel-shape/src/normalize.rs#L517) の `537-568` 行目では、`HAS_CONTINUATIONS == 0` かつ `might_short_circuit` のときに `is_unicode_mark_at` と `next_glyphs` を省いて `cold.glyph_index` へ直接マップする。
全コードポイントがマップされた `done == count` 時（`551-554` 行目）は `clear_output` と `sync` も省き、`done < count` 時（`555-563` 行目）は `buffer.clear_output()` と `buffer.sync()` を呼ぶ。

### 3. `collect_present`、`GlyphLookups::activate`、および `sync_tables` の整理（`C3b`）

[`LazyLayoutCache::sync_tables`](../../crates/sofel-shape/src/buffer.rs#L1815) に `#[inline]` を付与する。
[`GlyphLookups::activate`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L52) からコールド経路を分離し、[`add_known_to`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L222) を追加する。
[`collect_present`](../../crates/sofel-shape/src/layout/apply.rs#L2817) と [`note_glyph`](../../crates/sofel-shape/src/layout/apply.rs#L2943) では `add_known_to` へ差し替えて `words > 1` 時の `dir` と `known` の二重参照を省き、`collect_present`（`2843-2848` 行目）では `present` の `fill(0)` 再利用へ整える。

### 4. `into_glyph_buffer` と `Buffer::clear` の重複削除（`C4`）

[`into_glyph_buffer`](../../crates/sofel-shape/src/shape.rs#L333) で、`extend` 前の重複 `reserve` を削り、[`into_unicode`](../../crates/sofel-shape/src/buffer.rs#L4087) 側の `buf.clear()` と重複する `buf.clear()` を `buf.len = 0`（`shape.rs:363`）に短縮する。
あわせて [`Buffer::clear`](../../crates/sofel-shape/src/buffer.rs#L2488) の `2499` 行目から、全読み取り側が `..context_len[i]` で区切る `context`（40 バイト）のゼロ埋めを削除する。

## 実装しないこと

不採用とした `C1`（`decode_utf8_step` 書換）と `C3`（`len <= 8` での `collect_present` および `column` 迂回）は実装しない。

## 不変条件

- I1: `Utf8::add_chunk` の 3 バイト復号は、正規の 3 バイト UTF-8 スカラ値のみを直接受理し、過長符号化、サロゲート、および切り詰めは従来経路と同じ置換文字処理を行う。
- I2: `guess_script_cp` と `compute_unicode_props` の高速 4 範囲および ASCII 経路は、対象コードポイントで UCD テーブル参照と完全に一致する。
- I3: `normalize_with` の短絡経路は、`HAS_CONTINUATIONS == 0` かつ `might_short_circuit` が成り立つときに限り実行し、正規化出力とグリフ列を従来経路と一致させる（`done < count` では `clear_output` と `sync` を実行する）。
- I4: `collect_present`、`note_glyph`、`add_known_to`、`into_glyph_buffer`、および `Buffer::clear` の変更は、ルックアップ有無ビット集合、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB 出力一致を保つ。
- I5: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を維持する。

## トレードオフ

- `props.rs` と `normalize.rs` に CJK 範囲の分岐が増えるため、非 CJK のごく一部の初回計測（最大で `Roboto-Regular` 初回 `en-thelittleprince.txt` の `ins_delta` `1.0054`）で微増が生じる。
- 一方で、温状態 22 項目すべてで命令数が減少し、`Mplus1p-Regular` の横書きと縦書きおよび `extra/source-han` 縦書きがそろって `0.50` 倍を下回った。

## 結果

`c6a11d39`（PR #686）を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で次の結果を得た。
ロードアベレージは `ctrl` 前 `277.55 250.44 195.70`、`trial` 後 `291.93 263.78 206.42` だったため、決定論的な命令数比（`ins_delta`）を重視して評価した。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4300` から `0.4227`（`cyc_delta` `0.9801`、`ins_delta` `0.9856`）。
- 温状態 22 項目幾何平均: `0.5729` から `0.5548`（`cyc_delta` `0.9622`、`ins_delta` `0.9745`）。
  温状態 22 項目のすべてで命令数が減少した。
- 初回（冷状態）21 項目幾何平均: `0.3184` から `0.3179`（`cyc_delta` `0.9992`、`ins_delta` `0.9973`）。
- 全 43 項目で最大の命令数増加は `Roboto-Regular` 初回 `en-thelittleprince.txt` の `ins_delta` `1.0054` だった。

主要項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.6003` → `0.4936` | `0.8626` | `0.8895` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `0.5171` → `0.4240` | `0.8865` | `0.8974` |
| `extra/source-han` | `shaping role-default-und TTB` | `0.5280` → `0.4605` | `0.8838` | `0.8814` |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `0.4455` → `0.4364` | `0.9701` | `0.9519` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.5291` → `0.5233` | `0.9797` | `0.9887` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.5086` → `0.4727` | `0.8795` | `0.9855` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4881` → `0.4516` | `0.9233` | `0.9835` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.9007` → `0.7856` | `0.7981` | `0.9843` |
| `extra/devanagari` | `shaping role-default-und` | `1.0090` → `0.9830` | `0.9838` | `0.9912` |
| `extra/myanmar` | `shaping role-default-und` | `0.8559` → `0.8306` | `0.9714` | `0.9834` |
| `extra/khmer` | `shaping role-default-und` | `0.8058` → `0.8165` | `0.9823` | `0.9861` |
| `extra/amstelvar` | `shaping role-default-und` | `0.8972` → `0.8772` | `0.9757` | `0.9902` |
| `extra/source-serif` | `shaping role-default-und` | `0.8373` → `0.8158` | `0.9702` | `0.9920` |
| `extra/hebrew` | `shaping role-default-und` | `0.8520` → `0.8342` | `0.9848` | `0.9934` |
| `extra/arabic` | `shaping role-default-und` | `1.0056` → `1.0063` | `0.9948` | `0.9961` |

`NotoNastaliqUrdu-Regular` の `fa-words.txt`（`ins_delta` `0.9934`、`cyc_delta` `1.0676`）と `fa-thelittleprince.txt`（`0.9944`、`1.0174`）および `Gulzar-Regular` の `fa-thelittleprince.txt`（`0.9967`、`1.0274`）と `fa-words.txt`（`0.9984`、`1.0378`）は高負荷下のサイクル揺らぎを含むものの、命令数はすべて減少した。

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`（全スイート通過、失敗 0、無視 0）、および `sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）を確認した。

## テスト設計

- [`props.rs`](../../crates/sofel-shape/src/props.rs#L195) に単体テスト `adr0458_i2_fast_script_and_category_ranges_match_ucd` を追加し、ASCII での `guess_script_cp` と 4 範囲での UCD スクリプト、`general_category == OtherLetter`、および `!is_default_ignorable` の一致を確かめる。
- `sofel-read` および `sofel-shape` の既存テスト全スイートおよび `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致）で I1 から I5 の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I5 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の幾何平均が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であり、温状態 22 項目すべてで `ins_delta < 1.0000` である。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0457](0457-branchless-pair-probe-and-clean-advance-scan.md)
