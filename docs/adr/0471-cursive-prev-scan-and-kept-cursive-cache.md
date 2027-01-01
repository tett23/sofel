# ADR 0471: Cursive 逆方向 `IGNORE_FLAGS` 高速走査と `Kept::Cursive` キャッシュ

Status: accepted-pending

## 文脈

[ADR 0470](0470-indic-consonant-pos-deferral-cacheless-ttb-and-normalize-lazy-recompose.md) の導入後も、アラビア文字およびウルドゥー語ナスタアリーク体書体の温状態整形では、HarfBuzz（以下 HB）に対する命令数比とサイクル比の改善余地が残っていた（`impl/adr0470` `84dbbe0a` 時点で `NotoNastaliqUrdu-Regular` `shaping fa-thelittleprince.txt` `cyc/HB=0.7056`、`ins/HB=0.9034`、同 `fa-words.txt` `cyc/HB=0.7829`、`ins/HB=0.8505`、`Amiri-Regular` `cyc/HB=0.4594`、`Gulzar-Regular` `cyc/HB=0.3532`、`extra/arabic` `cyc/HB=0.8578`）。
実フォントの GPOS 表を調べると、`NotoNastaliqUrdu-Regular.ttf` の筆記接続（`Cursive`、ルックアップ型 `3`）はフラグ `0x000D`（`RIGHT_TO_LEFT | IGNORE_LIGATURES | IGNORE_MARKS`）、`Amiri-Regular.ttf` と `Gulzar-Regular.ttf` はフラグ `0x0009`（`RIGHT_TO_LEFT | IGNORE_MARKS`）を持つ一方、`iter_prev` が `RIGHT_TO_LEFT`（`0x0001`）を除外せずに `props & !IGNORE_FLAGS == 0` を判定していたため `SkipLinks::back_ignore` を外して汎用クロージャ経路 `SkipLinks::back` へ落ちていた。
さらに `apply_forward` の `kept` 分岐は `PairPos`、`MarkBase`、`MarkLig`、`MarkMark` のみをキャッシュし、`Cursive` では出現する `(lookup, prev_glyph, cur_glyph)` ごとにサブテーブルの `Coverage` 二分探索、`EntryExits` 読み取り、および `Anchor` 2 個の浮動小数スケールと丸めを毎回再実行していた。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を維持したまま、`Cursive` の前方接続走査と水平筆記接続解決を高速化する方針を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行 ÷ 基準（`impl/adr0470` `84dbbe0a`、ロードアベレージ `7.10 7.06 6.54` → `6.28 6.88 6.48`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
`fat` LTO（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測し、6 案を検証して `U1b + U2d` を採用、4 案を不採用とした。

1. **U1 原案（不採用、`Cursive` の `IGNORE_MARKS` 単独逆走査 + `MarkMark` `prev_mark_mark`）**: `ALL` `cyc_delta=1.0006`、`ins_delta=1.0001`（`WARM` `ins_delta=1.0001`、`COLD` `ins_delta=1.0001`）と後退した。`NotoNastaliqUrdu-Regular` の `Cursive` フラグが `0x0008` や `0x0009` ではなく `0x000D`（`IGNORE_LIGATURES` を含む）であるため高速経路へ入らず、また `MarkMark`（`Amiri` と `Gulzar` は `0x0000` で既存の `iter_prev_fast_props0` を通り、`NotoNastaliqUrdu` は `0x100`、`0x200`、および `0x400`、`extra/arabic` は `0x10` で対象外）への重複展開がコード肥大だけを招いた。
2. **U1b（採用、`prev_cursive_pos` で `RIGHT_TO_LEFT` を除いた全 `IGNORE_FLAGS` を逆走査、`MarkMark` は据え置き）**: 基準比で `ALL` `cyc_delta=0.9900`、`ins_delta=0.9997`（`WARM` `cyc_delta=0.9879`、`ins_delta=0.9996`、`COLD` `cyc_delta=0.9922`、`ins_delta=0.9999`）、`NotoNastaliqUrdu-Regular` `fa-words.txt` `cyc_delta=0.9445`、`ins_delta=0.9948`、`Amiri-Regular` `fa-thelittleprince.txt` `cyc_delta=0.9363`、`ins_delta=0.9980`、`Gulzar-Regular` `fa-words.txt` `cyc_delta=0.9485`、`ins_delta=0.9991` へ改善した。
3. **U2 原案（不採用、16 バイト `CursiveResult { attach: Option<(i32, i32, i32)> }` の直置き `Slots<CursiveResult>`）**: U1b 比で `ins_delta=0.9965`（`NotoNastaliqUrdu` `fa-thelittleprince.txt` `0.9385`、`fa-words.txt` `0.9417`）を得たものの、24 バイト/スロットのメモリ占有と `PairCache::bind` の無条件 `clear()` により `U1b` 比 `cyc_delta=1.0082`（`COLD` `ins_delta=1.0003`）と後退した。
4. **U2b（不採用、8 バイト圧縮 `CursiveResult(u64)` + 直置き `Slots` + `#[inline(never)] apply_cursives`）**: `NotoNastaliqUrdu` の `cyc_delta` は改善した一方（`fa-words.txt` 対基準 `0.8946`）、非 Cursive フォントでも `PairCache` 本体サイズ増（`Slots` 32 バイト）と `bind()` や `drop` の負荷が残り `COLD` `cyc_delta=1.0007`（対基準）となった。
5. **U2c（不採用、`PairCache::slots` への `CursiveResult` 混載）**: `PairCache` の構造体サイズ増は防げたが、`Gulzar-Regular` のように `PairPos` 18 個と `Cursive` 1 個を併用するフォントでは `slots` 競合と早期リサイズが増え、`Gulzar` 初回 `fa-thelittleprince.txt` が `ins_delta=0.9977 -> 1.0015` へ悪化した。
6. **U2d（採用、`PairCache::cursives: Option<Box<Slots<CursiveResult>>>` + 8 バイト圧縮 `CursiveResult(u64)` + `#[inline(never)] apply_cursives`）**: 非 Cursive フォントのメモリ負荷と `PairPos` とのスロット競合を同時に解消し、U1b + U2d で基準比 `ALL` `cyc_delta=0.9970`、`ins_delta=0.9967`、`WARM` `cyc_delta=0.9969`、`ins_delta=0.9931`、`COLD` `cyc_delta=0.9971`（`NotoNastaliqUrdu` `fa-thelittleprince.txt` `ins_delta=0.9392`、`fa-words.txt` `ins_delta=0.9376`）を達成した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `Cursive` 逆方向 `IGNORE_FLAGS` 高速走査（U1b）

[`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs#L896-L942) に `pub(super) fn prev_cursive_pos<const TRACK_UNSAFE: bool>` を追加する。
`c.lookup_props & !RIGHT_TO_LEFT` が `IGNORE_FLAGS`（`0x000E`）以外のビットを持たず、かつ `!c.per_syllable`、`(c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0`、および `!c.buffer.have_separate_output` を満たすとき、`c.buffer.soa.glyph_props[..idx]` を逆順に走査して `gp & ignore == 0` となる最初の位置 `at` を探し、`soa.mask_at(at) & c.lookup_mask != 0` なら `Some(at)` を返す。
条件を満たさない位置や `at` のマスク不一致時は、`TRACK_UNSAFE == true` に限り既存の `iter_prev` と同一の `at.saturating_sub(1)` または `0` を `unsafe_to_concat_from_outbuffer(..., idx + 1)` へ記録して `None` を返す。
その他のフラグ（`USE_MARK_FILTERING_SET`、`MARK_ATTACHMENT_TYPE_MASK`、デフォルト無視可能文字存在時等）では従来の `c.iter_reset_fast` + `c.iter_prev` へフォールバックする。
[`PosSubtable::Cursive`](../../crates/sofel-shape/src/layout/gpos.rs#L964-L967) は `prev_cursive_pos::<TRACK_UNSAFE>(c, idx)` を呼び、`MarkMark` は既存の `iter_prev` 経路を保つ。

### 2. `Kept::Cursive` キャッシュと水平筆記接続の分離（U2d）

[`pair_cache.rs`](../../crates/sofel-shape/src/layout/pair_cache.rs#L66-L112) に `CURSIVE_LIMIT = 1 << 20` と 8 バイト表現の `CursiveResult(u64)` を追加し、ビット 0 に接続有無（`0` は非接続キャッシュ、`1` は接続キャッシュ）、残り 63 ビットに 21 ビット符号付きバイアス表現の `exit_x`、`entry_x`、および `y_offset` を格納する（範囲外は `None` を返してキャッシュせず通常経路へ落とす）。
[`Kept`](../../crates/sofel-shape/src/layout/pair_cache.rs#L116-L125) に `Kept::Cursive` を追加し、[`PairCache`](../../crates/sofel-shape/src/layout/pair_cache.rs#L129-L138) に `cursives: Option<Box<Slots<CursiveResult>>>` を追加して [`clear`](../../crates/sofel-shape/src/layout/pair_cache.rs#L165-L173) および [`bind`](../../crates/sofel-shape/src/layout/pair_cache.rs#L177-L204) で存在時のみ `clear()` する（`font_serial`、`scale`、`ppem`、`coords` 変更時に自動無効化）。

[`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs#L1437-L1503) では水平方向の筆記接続確定処理を `pub(super) fn finish_cursive_horiz(c, i, exit_x, entry_x, y_offset)` へ抽出し、[`apply_cursive`](../../crates/sofel-shape/src/layout/gpos.rs#L1506-L1522) が水平方向時に `c.cursive_attach = Some((exit_x_px, entry_x_px, y_off_px))`（[`ApplyContext::cursive_attach`](../../crates/sofel-shape/src/layout/apply.rs#L505)）を記録した上で `finish_cursive_horiz` を呼ぶ（縦書き `Ttb` と `Btt` は従来処理をそのまま維持する）。
[`kept`](../../crates/sofel-shape/src/layout/apply.rs#L9379-L9423) は `gpos_view::CURSIVE` を `Kept::Cursive` へ写像し、`!c.direction.is_horizontal()` のとき `Kept::Nothing` へ落とす。
[`apply_forward`](../../crates/sofel-shape/src/layout/apply.rs#L9824-L9829) の温経路分岐から `#[inline(never)] fn apply_cursives`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9427-L9481)）を呼び、`prev_cursive_pos::<false>` で見つけた `prev_pos` のグリフ `prev_glyph`、ルックアップ添字 `index`、および現在位置のグリフ `cur_glyph` の組 `(index, prev_glyph, cur_glyph)` を `pair_cache::key` で照会し、命中時は `finish_cursive_horiz`（非接続時は `idx + 1` へ前進）、ミス時は `apply_lazy_lookup_at::<false>` 実行後に `CursiveResult::new(c.cursive_attach)` を格納する。

## 実装しないこと

- `MarkMark` への `prev_mark_mark` 逆走査追加（U1 原案）は、`0x0000` ルックアップが既に `iter_prev_fast_props0` を通り、`MARK_ATTACHMENT_TYPE_MASK` や `USE_MARK_FILTERING_SET` には適用できないため実装しない。
- `PairCache::cursives` の非 `Option` 直置き配置（U2 原案、U2b）および `PairCache::slots` への `CursiveResult` 混載（U2c）は、非 Cursive 時の固定費および `Gulzar` のスロット競合を招くため実装しない。
- 縦書き（`Ttb`、`Btt`）の `Cursive` キャッシュ化は対象外とし、従来通り `Kept::Nothing` へ落とす。

## 不変条件

- I1: `prev_cursive_pos` は `c.lookup_props & !RIGHT_TO_LEFT` が `IGNORE_FLAGS` のみから成り、`!c.per_syllable`、デフォルト無視可能文字なし、かつ `!have_separate_output` のとき、`0x0008`、`0x0009`、`0x000D` 等の各フラグ、先行マーク、合字、マスク不一致グリフ、バッファ先頭、および `PRODUCE_UNSAFE_TO_CONCAT` を含む全条件で `iter_prev` と同一の前方位置および `unsafe_to_concat_from_outbuffer` 範囲を返し、それ以外の条件では `iter_prev` へフォールバックする。
- I2: `CursiveResult` は全成分が `CURSIVE_LIMIT`（`1 << 20`）未満のとき `(exit_x, entry_x, y_offset)` および非接続 `None` を可逆符号化し、範囲外では `None` を返してフォールバックする。`PairCache::bind` は `font_serial`、`scale`、`ppem`、または `coords` のいずれかが変化したときに `cursives` を確実に無効化し、水平の `RTL` と `LTR`、`Anchor::Format3` デバイス表、バリアブル座標、`reverse_cursive_minor_offset`、後続 `MarkBase`、および縦書き `Ttb` フォールバックのすべてで `ShapePlan::with_eager_lookups()` と同一出力を与える。
- I3: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` と `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、温状態再利用バッファでのゼロ割り当て（構造上非 Cursive 時 `cursives == None` を保つ）、ならびに `sofel-bench --once --filter "shaping"` 全 43 項目の HB 完全一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `0x0009` と `0x000D` 筆記接続、先頭マーク、中間マークと合字、`coverage` 外基底グリフ、ZWNJ、および `PRODUCE_UNSAFE_TO_CONCAT` | `ShapePlan::with_eager_lookups()` とフラグおよび位置が完全一致 | I1 |
| `CursiveResult` 境界値 `±((1 << 20) - 1)`、`±(1 << 20)`、`None` | 範囲内は往復一致、範囲外は `None` でフォールバック | I2 |
| `RTL` と `LTR` の連鎖、`MarkBase` 併設、`Format3` の `ppem`、`scale`、および `font_serial` 変化、`fvar` 座標変化、および `Ttb` | 温再利用バッファで `with_eager_lookups()` と全出力一致 | I2 |
| 温再利用 `Cursive` 整形ループおよび既存ゼロ確保テスト群 | ヒープ割り当て 0 回 | I3 |
| `sofel-bench --once --filter "shaping"` 全 43 項目 | 終了コード 0、HB 100% パリティ | I3 |

## トレードオフ

- `PairCache` に `cursives: Option<Box<Slots<CursiveResult>>>`（8 バイト）が加わり、筆記接続を含むフォントを温経路で整形するときだけ 256〜8192 スロットの `Slots<(u64, CursiveResult)>`（16 バイト/スロット、最大 128 KiB）を遅延確保する。非 Cursive フォント（`Roboto`、`SourceSerif`、`Devanagari`、`Mplus`、`extra/arabic` 等）では `None` のまま確保ゼロを維持する。
- `kept` と `apply_forward` に `Kept::Cursive` 分岐が 1 つ増えるため、`Cursive` を持たない `extra/arabic` `shaping role-default-und` では `15,939 -> 15,960` 命令（`+21` 命令、`ins_delta=1.0013`）の微増がある一方、`NotoNastaliqUrdu-Regular`、`Gulzar-Regular`、`Amiri-Regular`、`NotoSansDuployan-Regular` で数千万命令の削減が上回り全体純減となる。

## 結果

`impl/adr0470`（`84dbbe0a`、基準計測時ロードアベレージ `7.10 7.06 6.54` → `6.28 6.88 6.48`）に対する最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ `12.12 8.28 6.79` → `9.65 8.22 6.85`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9970`（`-0.30%`）、`ins_delta=0.9967`（`-0.33%`）、対 HB 比 `cyc/HB = 0.3991 -> 0.3963`、`ins/HB = 0.4066 -> 0.4053`。
- 温状態 22 項目幾何平均: `cyc_delta=0.9969`（`-0.31%`）、`ins_delta=0.9931`（`-0.69%`）、対 HB 比 `cyc/HB = 0.5195 -> 0.5142`、`ins/HB = 0.5460 -> 0.5422`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9971`（`-0.29%`）、`ins_delta=1.0005`（`+0.05%`）、対 HB 比 `cyc/HB = 0.3027 -> 0.3016`、`ins/HB = 0.2986 -> 0.2988`。

ウルドゥー語とアラビア文字および筆記接続関連項目の結果は以下のとおりである。

| 対象 | 入力 | 基準命令数 → 試行命令数 | `cyc_delta` | `ins_delta` | 試行 `cyc/HB` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `544,282,344 -> 511,181,013` | `0.9507` | `0.9392` | `0.6739` | `0.8487` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `569,295,442 -> 533,769,242` | `0.9055` | `0.9376` | `0.7003` | `0.7972` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `1,112,069 -> 1,111,912` | `1.0015` | `0.9999` | `0.0390` | `0.0551` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `558,249 -> 558,396` | `1.0022` | `1.0003` | `0.0186` | `0.0278` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `226,858,997 -> 226,672,145` | `0.9686` | `0.9992` | `0.4464` | `0.5840` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `493,177 -> 493,404` | `0.9928` | `1.0005` | `0.7879` | `0.7509` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `3,909,838,806 -> 3,876,580,009` | `0.9558` | `0.9915` | `0.3378` | `0.2951` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `12,300,429 -> 12,263,863` | `1.0072` | `0.9970` | `0.6289` | `0.4885` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `2,462,834,916 -> 2,432,316,294` | `1.0336` | `0.9876` | `0.3474` | `0.2686` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `4,832,390 -> 4,832,774` | `0.8347` | `1.0001` | `0.2170` | `0.2195` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `6,709,207,521 -> 6,681,977,322` | `0.9915` | `0.9959` | `0.2310` | `0.2543` |
| `extra/arabic` | `shaping role-default-und` | `15,939 -> 15,960` | `1.0035` | `1.0013` | `0.8517` | `0.9535` |
| `extra/arabic` | `first shaping role-default-und` | `189,204 -> 189,369` | `1.0027` | `1.0009` | `0.6846` | `0.6828` |

## テスト設計

1. 統合テスト [`adr0471_i1_cursive_ignore_flags_and_mark_mask_match_eager`](../../crates/sofel-shape/tests/adr0471_cursive_cache.rs#L236-L343) で、`0x000D` と `0x0009` のフラグ、先頭マーク、中間マークと合字、`coverage` 外の基底グリフ（gid 5）、`ZWNJ` デフォルト無視可能文字、および `PRODUCE_UNSAFE_TO_CONCAT` について冷温両方で `ShapePlan::with_eager_lookups()` との一致を検証する（I1）。
2. 単体テスト [`adr0471_i2_cursive_result_packing_and_cache_invalidation`](../../crates/sofel-shape/src/layout/pair_cache.rs#L297-L353) で、`CursiveResult` の 21 ビット符号付き圧縮、境界外フォールバック、非接続キャッシュ `None`、および `ppem`、`scale`、`coords`、`font_serial` 変更時の無効化を検証する（I2）。
3. 統合テスト [`adr0471_i2_cursive_cache_rtl_ltr_device_var_and_chain_parity`](../../crates/sofel-shape/tests/adr0471_cursive_cache.rs#L346-L643) で、`RTL` と `LTR` の筆記連鎖、`MarkBase` 併設、`Anchor::Format3` デバイス表、`fvar` バリアブル座標、同一アドレス上書きによる `font_serial` 無効化（書き換え前後の非等価アサートは未設置）、および縦書き `Ttb` フォールバックについて `with_eager_lookups()` との一致を検証する（I2）。
4. 割り当て計測テスト [`adr0471_i3_warm_cursive_cache_zero_alloc`](../../crates/sofel-shape/tests/adr0471_zero_alloc.rs#L109-L155) で、温状態 `Kept::Cursive` 再利用ループがヒープ割り当て 0 回であることを検証する（I3）。非 Cursive 時の `cursives == None` は同テストで直接検証しておらず、`apply_cursives` 以外から `put_cursive` を呼ばない構造で保証する。
5. `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` で実フォント 43 項目の HB 100% パリティ（終了コード 0）を検証する（I3）。

## 受けいれ条件

- A1: テスト設計の単体テスト 1 件および統合テスト 3 件を含む `cargo +1.99 test -p sofel-shape` と `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` の `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` を満たし、`NotoNastaliqUrdu-Regular` の 2 項目が改善すること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0408: 文字組みで、グリフごとの lookup と規則の控えを持ち、文字の対応の表を行をまたいで残す](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0420: `PairCache` に Device 表付きペアを許可し非文脈 lookup の規則表経由を省く](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)
- [ADR 0461: `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、Indic トリガ短絡、`chain_rules` 添字キャッシュ、および冷経路 `hit_mask` 維持](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
- [ADR 0470: Indic 子音位置遅延、冷縦書き 1 パス、`MapBuilder` 特徴表再利用、および正規化段階 3 遅延出力](0470-indic-consonant-pos-deferral-cacheless-ttb-and-normalize-lazy-recompose.md)
