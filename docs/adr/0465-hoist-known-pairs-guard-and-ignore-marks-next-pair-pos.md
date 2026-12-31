# ADR 0465: `apply_pairs` 内の `apply_known_pairs` 判定のループ外への移動と `next_pair_pos` の `IGNORE_MARKS` 高速経路

Status: accepted-pending

## 文脈

[ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) を取り込んだ `5ab04670` の時点の温状態シェーピングでは、`extra/arabic`（対 HarfBuzz サイクル比 `1.0099`、`role-default-und`）、`extra/devanagari`（`0.9469`）、`extra/hebrew`（`0.8161`）、`extra/source-serif`（`0.7965`）、`NotoNastaliqUrdu-Regular`（`fa-words.txt` `0.7698`、`fa-thelittleprince.txt` `0.7333`）、および `NotoSansDevanagari-Regular`（`hi-words.txt` `0.7388`）に温経路の余剰オーバーヘッドが残っていた。

第一に、[`apply_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9597) は `c.lookup_props != 0`（Arabic、Hebrew、Devanagari、および Urdu で標準的な `IGNORE_MARKS = 8`）のようにループ中に不変な条件で [`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9459) が即座に `(false, KNOWN_FALLBACK)` を返す場合でも、毎反復 `apply_known_pairs` を呼び出していた。

第二に、[`next_pair_pos`](../../crates/sofel-shape/src/layout/gpos.rs#L240) は `c.lookup_props == 0` だけを高速処理しており、`IGNORE_MARKS` でも毎回 `iter_reset_fast` と `iter_next` を経由して `iter_next_slow` へ落ちていた。

本 ADR は、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに HarfBuzz（以下 HB）出力との完全一致を維持したままこれらを削減する方針と、同時に検証した 4 仮説（`W1`〜`W4`）の採否を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
4 つの仮説（`W1`〜`W4`）を `5ab04670` 基準の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で段階的に検証し、`W1` を採用して `W2`、`W3`、および `W4` を棄却した。

1. `W1`（採用、`apply_known_pairs` 事前条件のループ外移動 + `next_pair_pos` の `IGNORE_MARKS` 高速経路）:
   `5ab04670`（ロードアベレージ `111.33 123.50 94.99` → `93.82 116.45 94.14`）との比較（`W1` 終了時 `54.69 89.77 88.72`）では `ALL`（43 項目）`cyc_delta` `0.9941`、`ins_delta` `0.9986`、`WARM`（22 項目）`cyc_delta` `0.9910`、`ins_delta` `0.9979`、`COLD`（21 項目）`cyc_delta` `0.9973`、`ins_delta` `0.9993` であり、`extra/arabic` は `1.0129` → `0.9898`、`extra/source-serif` は `0.8212` → `0.7397`（`ins_delta` `0.9631`）、`extra/hebrew` は `0.8230` → `0.7808`（`ins_delta` `0.9699`）へ改善した。
   テスト追加後の最終ビルドを `5ab04670` と連続計測（`ctrl` `55.95 78.24 82.66` → `54.71 73.63 80.62`、`W1` `69.31 86.49 85.76` → `60.63 80.25 83.43`）でも、`ALL` `cyc_delta` `0.9931`、`ins_delta` `0.9987`、`WARM` `cyc_delta` `0.9841`、`ins_delta` `0.9979`（`COLD` `cyc_delta` `1.0027`、`ins_delta` `0.9995`）を確認した。
2. `W2`（不採用、短文 `len <= 16` での `lc.column` / `load_column` 省略および `apply_present_inner`（適用後 `10055-10070` 行目）の GSUB 後 `load_column` 省略）:
   `W1` 比で `ALL` `cyc_delta` `1.0157`、`ins_delta` `1.0111`、`WARM` `cyc_delta` `1.0236`、`ins_delta` `1.0198`、`COLD` `cyc_delta` `1.0076`、`ins_delta` `1.0021` と悪化した。
   `len <= 16` で `lc.column` を構築しないと `apply_known_pairs` が動かなくなるため `Roboto-Regular` `shaping en-words.txt` が `ins_delta` `1.1553`（`cyc_delta` `1.2302`）増加し、`advance_to_next_match` の `g.word` 個別参照でも `extra/hebrew`（`1.0558`）、`NotoNastaliqUrdu-Regular` `fa-words.txt`（`1.0426`）、`NotoSansDevanagari-Regular` `hi-words.txt`（`1.0331`）、および `extra/arabic`（`1.0320`）が悪化した。
   また `len > 16` のみ通る `NotoNastaliqUrdu-Regular` `fa-thelittleprince.txt`（`ins_delta` `1.0281`）と `SourceSerifVariable-Roman` `react-dom.txt`（`1.0196`）も `10055-10070` 行目の `load_column` 省略により悪化したため、`W2` 全体を棄却した。
3. `W3`（不採用、`Utf8::add_chunk` の 2 バイト UTF-8 `0xC2..=0xDF` `as_chunks::<2>()` 高速ループ）:
   `W1` 比で `ALL` `cyc_delta` `1.0098`、`ins_delta` `1.0005`、`WARM` `cyc_delta` `1.0093`、`ins_delta` `1.0000`、`COLD` `cyc_delta` `1.0104`、`ins_delta` `1.0010` となった。
   `extra/hebrew`（`ins_delta` `0.9932`）と `extra/arabic`（`0.9981`）は改善したものの、`#[inline] fn add_chunk` 内の分岐追加により `NotoSansDevanagari-Regular` `hi-words.txt`（`1.0025`）、`Roboto-Regular` 初回 `en-thelittleprince.txt`（`1.0071`）、および `SourceSerifVariable-Roman` 初回 `react-dom.txt`（`1.0061`）が増えたため棄却した。
4. `W4`（不採用、`trie_search_with_lazy` の分割借用と `MatchPositions` の 8 スロット縮小）:
   分割借用と `MatchPositions` 縮小の併合検証では `W1` 比で `ALL` `cyc_delta` `1.0104`、`ins_delta` `1.0029`、`WARM` `cyc_delta` `1.0090`、`ins_delta` `1.0046`（`Gulzar-Regular` `fa-thelittleprince.txt` `ins_delta` `1.0323`、`fa-words.txt` `1.0288`、`NotoSansDuployan-Regular` `duployan.txt` `1.0146`）と悪化した。
   `ApplyContext` を一切変えない `TrieLazySplit` で分割借用のみを単独検証した場合も、`W1` 比で `ALL` `cyc_delta` `1.0001`、`ins_delta` `1.0002`、`WARM` `cyc_delta` `0.9965`、`ins_delta` `1.0000`、`COLD` `cyc_delta` `1.0038`、`ins_delta` `1.0004`（`Gulzar-Regular` 初回 `fa-thelittleprince.txt` `0.9937`、`NotoSansDevanagari-Regular` `hi-words.txt` `1.0022`、`SourceSerifVariable-Roman` 初回 `react-dom.txt` `1.0061`）となり、全体の純減につながらないため棄却した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `apply_pairs` 内の `apply_known_pairs` 事前条件のループ外移動（`W1` 前半）

[`apply_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9597-L9626) で、ループ不変の事前条件 `can_known_pairs`（`c.lookup_props == 0`、`!c.per_syllable`、`!c.buffer.have_output`、`(c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0`、`u16::try_from(index).is_ok_and(|u| u >> 15 == 0)`、および `c.buffer.lazy_cache.as_deref().is_some_and(|lc| lc.column_word == (index >> 6))`）をループ前で一度だけ評価する。
`can_known_pairs` が `false` の場合は [`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9459) を呼ばずに `KNOWN_FALLBACK` を選び、`advance_to_next_match`、`next_pair_pos`、および単一ペアキャッシュ（`lc.pairs.get`）へ進む。

### 2. `next_pair_pos` の `IGNORE_MARKS` 高速経路（`W1` 後半）

[`next_pair_pos`](../../crates/sofel-shape/src/layout/gpos.rs#L240-L287)（`253-276` 行目）で、`c.lookup_props == IGNORE_MARKS && !c.per_syllable && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0` の場合に `soa.glyph_props.get(next..len)` を走査し、最初の非マーク（`gp & gprops::MARK == 0`）を探索する。
非マークが `c.lookup_mask` と一致すれば `Some(at)` を返し、マスク不一致時は `if TRACK_UNSAFE { c.buffer.unsafe_to_concat(idx, at.wrapping_add(1)); }` を呼んで `None` を返す。
末尾まで非マークが見つからない場合または `next >= len` の場合は、`if TRACK_UNSAFE && len > 0 { c.buffer.unsafe_to_concat(idx, len); }` を呼んで `None` を返し、`iter_next_slow` と同一の `unsafe_to_concat` 範囲と `max_ops` 不変性を保つ。

## 実装しないこと

- `W2`（`len <= 16` での `lc.column` / `load_column` 省略および GSUB 後の `load_column` 省略）は、短文の `apply_known_pairs` 無効化と列走査喪失により `ALL` `ins_delta` `1.0111` 悪化したため実装しない。
- `W3`（`Utf8::add_chunk` の `0xC2..=0xDF` `as_chunks::<2>()` 高速ループ）は、Devanagari や ASCII を含む全体で `ALL` `ins_delta` `1.0005` 悪化したため実装しない。
- `W4`（`trie_search_with_lazy` 分割借用および `MatchPositions` 8 スロット縮小）は、`Gulzar` と `Duployan` の悪化（併合時 `ins_delta` `1.0029`、分割借用単独でも `ALL` `cyc_delta` `1.0001`、`ins_delta` `1.0002`）のため実装しない。

## 不変条件

- I1: `apply_pairs` が `can_known_pairs` をループ外で判定しても、[`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9459) の返り値、バッファ位置、および `max_ops` 消費は従来の毎反復判定と一致し、[`next_pair_pos`](../../crates/sofel-shape/src/layout/gpos.rs#L240) の `IGNORE_MARKS` 経路は `iter_reset_fast` + `iter_next` と同一の次位置 `Option<usize>` および `UNSAFE_TO_CONCAT` 範囲を返す。
- I2: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持し、全 43 項目の HB 出力と完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `IGNORE_MARKS`、`!per_syllable`、かつ `!has_di` で先頭後に複数 `MARK` を経て `lookup_mask` 一致の非マークがある | マークを飛ばし非マーク位置 `Some(at)` を返し `UNSAFE_TO_CONCAT` を付けない | I1 |
| `IGNORE_MARKS` で最初の非マークが `lookup_mask` と不一致 | `None` を返し `idx..at+1` に `UNSAFE_TO_CONCAT` を付ける | I1 |
| `IGNORE_MARKS` で末尾まで全要素が `MARK` または `next >= len` | `None` を返し `len > 0` なら `idx..len` に `UNSAFE_TO_CONCAT` を付ける | I1 |
| `apply_pairs` に `lookup_props == IGNORE_MARKS` とキャッシュ済みペアを与える | `apply_known_pairs` を迂回してマーク越しのペアへ `lc.pairs` デルタを適用する | I1 |
| 全 43 項目の HB 出力比較 | 全項目完全一致 | I2 |

## トレードオフ

- `next_pair_pos`（`#[inline(always)]`）へ `IGNORE_MARKS` 走査を加えたことでコード配置がわずかに変わり、`Roboto-Regular` `shaping en-words.txt`（`ins_delta` `1.0066`）や `SourceSerifVariable-Roman` `shaping react-dom.txt`（`1.0052`）で微小な命令増が生じたが、対 HB 比はともに `0.48` 倍以下に留まり、全体および `extra/source-serif`、`extra/hebrew`、および `NotoNastaliqUrdu` のサイクル削減が上回った。
- `next_pair_pos` の `IGNORE_MARKS` 経路は `SkipLinks::fore_ignore` を経由しない線形走査であるため、極端に長い連続マーク列では `SkipLinks` キャッシュの恩恵を受けないが、通常の文字間マーク数（1〜3 個）ではリンク参照と更新のコストを省ける。

## 結果

`5ab04670` を基準とした最終ビルドとの連続 `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目、基準側ロードアベレージ `55.95 78.24 82.66` → `54.71 73.63 80.62`、試行側 `69.31 86.49 85.76` → `60.63 80.25 83.43`）で次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4063` → `0.4042`（`cyc_delta` `0.9931`、`ins_delta` `0.9987`、命令数比 `0.4130` → `0.4123`）。
- 温状態 22 項目幾何平均: `0.5425` → `0.5341`（`cyc_delta` `0.9841`、`ins_delta` `0.9979`、命令数比 `0.5607` → `0.5596`）。
- 初回（冷状態）21 項目幾何平均: `0.3002` → `0.3019`（`cyc_delta` `1.0027`、`ins_delta` `0.9995`、命令数比 `0.2997` → `0.2994`）。初回 `W1` 計測（ロードアベレージ `54.69 89.77 88.72` 対 初期 `ctrl` `111.33 123.50 94.99` → `93.82 116.45 94.14`）では `COLD` `cyc_delta` `0.9973`、`ins_delta` `0.9993` だった。
- 全 43 項目で最大の命令数増加は `Roboto-Regular` `shaping en-words.txt` の `ins_delta` `1.0066`（対 HB 比 `0.4770` → `0.4814`）だった。

| 対象 | 入力 | 基準 → 試行（対 HB サイクル比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `extra/source-serif` | `shaping role-default-und` | `0.7965` → `0.7527` | `0.9395` | `0.9631` |
| `extra/hebrew` | `shaping role-default-und` | `0.8161` → `0.7895` | `0.9656` | `0.9699` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.7698` → `0.6678` | `0.9079` | `0.9997` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.7333` → `0.7180` | `0.9516` | `1.0000` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7388` → `0.7287` | `0.9787` | `0.9995` |
| `extra/arabic` | `shaping role-default-und` | `1.0099` → `1.0092` | `1.0046` | `1.0001` |

初期比較（対初期 `ctrl`）では `extra/arabic` が対 HB 比 `1.0129` → `0.9898`（`cyc_delta` `0.9856`、`ins_delta` `1.0002`）となり、連続計測と併せて `extra/arabic` は 1.0 倍近傍（`0.9898`〜`1.0092`）で推移した。

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`（全テスト通過、失敗 0、無視 0）、`sofel-bench --once --filter "shaping" --testdata target/testdata`（全 43 項目 HB 一致、終了コード 0）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` を確認した。

## テスト設計

[`adr0465_i1_next_pair_pos_ignore_marks_and_apply_pairs_props`](../../crates/sofel-shape/src/layout/apply.rs#L11863) で、マーク飛ばし、マスク不一致、末尾到達、`next >= len` 時の `UNSAFE_TO_CONCAT` 境界、および `IGNORE_MARKS` での `apply_pairs` 動作を検証する（I1）。
既存の `sofel-shape` 全テストおよび `sofel-bench --once --filter "shaping" --testdata target/testdata` の全 43 項目 HB 一致検査で I2 を検証する。

## 受けいれ条件

- A1: I1 および I2 を満たし、`sofel-shape` の全テスト（新規テストを含む）が通過する。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` で全 43 項目が HB と一致し終了コード 0 を返す。
- A3: `fat` LTO 対計測で `ALL` と `WARM` の `cyc_delta < 1.0000` かつ `ins_delta < 1.0000`、`COLD` の `ins_delta < 1.0000` を満たす（冷経路は今回の変更対象外のため、高負荷下のサイクル変動を含め `ins_delta` を基準とする）。
- A4: `cargo +1.99 fmt --check`、`clippy -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)
- [ADR 0461](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
- [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
