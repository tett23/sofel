# ADR 0453: 無変更 pause 時の列キャッシュ維持と PairPos フォールバック経路の整理

Status: accepted-pending

## 文脈

[ADR 0452](0452-streamline-column-scan-utf8-context-sync-and-vertical-pass.md) を取り込んだ `0b06f79b` の時点で、43 項目のシェーピング対 HarfBuzz（以下 HB）計測のうち、温状態の複数項目が目標の `0.50` 倍を超えている。
高負荷環境（他プロセス競合あり）で再取得した `0b06f79b` 基準の対計測（本 ADR の `ctrl_ratio`）では、以下の温状態 16 項目が `0.50` 倍付近またはそれ以上に位置していた。

| 対象 | 入力 | 対 HB サイクル比（`0b06f79b`） |
| --- | --- | --- |
| `extra/arabic` | `role-default-und` | `1.0395` |
| `extra/devanagari` | `role-default-und` | `0.9974` |
| `extra/khmer` | `role-default-und` | `0.8900` |
| `NotoNastaliqUrdu-Regular` | `fa-thelittleprince.txt` | `0.8859` |
| `extra/amstelvar` | `role-default-und` | `0.8573` |
| `extra/myanmar` | `role-default-und` | `0.8533` |
| `NotoNastaliqUrdu-Regular` | `fa-words.txt` | `0.8521` |
| `extra/hebrew` | `role-default-und` | `0.8303` |
| `NotoSansDevanagari-Regular` | `hi-words.txt` | `0.8063` |
| `extra/source-serif` | `role-default-und` | `0.7836` |
| `NotoSansDuployan-Regular` | `duployan.txt` | `0.6258` |
| `Mplus1p-Regular` | `ja-runs.txt` | `0.5954` |
| `Amiri-Regular` | `fa-thelittleprince.txt` | `0.5614` |
| `Gulzar-Regular` | `fa-thelittleprince.txt` | `0.5398` |
| `SourceSerifVariable-Roman` | `react-dom.txt` | `0.5194` |
| `Roboto-Regular` | `en-words.txt` | `0.5142` |

参考として、同じ高負荷対計測で `extra/source-han` 縦書きは `0.4987` 倍、`Mplus1p-Regular` 縦書きは `0.4920` 倍だった（[ADR 0452](0452-streamline-column-scan-utf8-context-sync-and-vertical-pass.md) 時の低負荷計測ではそれぞれ `0.5228` 倍と `0.5073` 倍）。

本 ADR は、温状態のシェーピングにおける余計な列キャッシュ無効化、ペア参照フォールバック時の二重走査、および可変フォント判定の重複評価を削減する方針を決める。
`unsafe` 禁止、`sofel-shape` の `#![no_std]` および `extern crate alloc` 制約、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB との完全一致出力を維持する。

## 調査した事項

以下の行番号は `0b06f79b` を指す。
また、本節で用いる `cyc_delta` と `ins_delta` はそれぞれ試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0` 未満が改善を表す。
[ADR 0452](0452-streamline-column-scan-utf8-context-sync-and-vertical-pass.md) 適用後の `crates/sofel-shape/src/` について 6 件の仮説を実装し、`fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で検証して次の結果を得た。

1. 仮説 4（採用）: `apply_present_inner` の `stage.pause` 分岐（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8065)）は、`pause` が `false` を返した場合でも無条件に `lc.column_word = usize::MAX` として列キャッシュを無効化している。
   実際には `pause` がグリフ列を並び替えなければ同じ列のまま使える。
2. 仮説 6（採用）: [`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L7457) は隣接ペアで `pairs` キャッシュを外したときに `bool` しか返さないため、呼び出し元の [`apply_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L7567) が `advance_to_next_match`、`next_pair_pos`、および `pairs.get` をやり直している。
   さらに `pair_cache::key`（呼出し箇所 [`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L7527)、定義 [`pair_cache.rs`](../../crates/sofel-shape/src/layout/pair_cache.rs#L90)）の lookup 番号部分の組み立てがループ内に残っている。
   加えて、[`ShapeFont::varied`](../../crates/sofel-shape/src/font.rs#L568) があるのに [`cached_variation_delta`](../../crates/sofel-shape/src/layout/gpos.rs#L43) と [`apply_pair_x_advance_dev`](../../crates/sofel-shape/src/layout/gpos.rs#L497) が `location().hb_nonzero()` を再評価し、[`apply_lazy_pair_fast`](../../crates/sofel-shape/src/layout/gpos.rs#L316) が `lc.pair_indexes.get(pi_idx)` を 2 回引いている。
3. 仮説 1（不採用）: `apply_lazy_other_gsub`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L3276)）と `apply_lazy_other_gpos`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L3356)）で `cov_index.is_some()` 時にも `LazyParsedCache` を経由する試行（全型経由の 1A）は、`Amiri-Regular`（`ins_delta` `0.9828`）と `NotoNastaliqUrdu-Regular`（`0.9769`）で命令数を減らしたが、`extra/arabic`（`1.0106`）と `Gulzar-Regular` の `fa-words.txt`（`cyc_delta` `1.0392`）が退行し、温状態幾何平均は `ins_delta` `0.9986`、`cyc_delta` `1.0053` だった。
   `Ligature`、`Cursive`、および `Mark*` に限定した 1B でも `extra/*` と `NotoSansDevanagari-Regular` が `cyc_delta` `1.001..1.012` で優位が無かった。
4. 仮説 2（不採用）: `SkipLinks::back`（[`skip_links.rs`](../../crates/sofel-shape/src/layout/skip_links.rs#L319)）等の経路圧縮は、`Gulzar-Regular`（`ins_delta` `0.9953`）以外で `NotoNastaliqUrdu-Regular`（`1.0043` / `1.0054`）、`Amiri-Regular`（`1.0044`）、および `extra/hebrew`（`1.0030`）の命令数を増やし、温状態幾何平均 `ins_delta` は `1.0006` だった。
5. 仮説 3（不採用）: `try_chain_trie_lazy` から `trie_search_with_lazy` を共通化する試行は、`mem::take(&mut lc.chain_rules)` の往復で `Gulzar-Regular`（`ins_delta` `1.0005` / `1.0014`）と `NotoSansDevanagari-Regular`（`1.0006`）が微増し、温状態幾何平均 `ins_delta` は `1.0001` だった。
6. 仮説 5（不採用）: `VERTICAL_CACHE_SLOTS`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L2021)）の 1024 スロット直接写像化は `Mplus1p-Regular` 縦書き（`ins_delta` `0.9902`）を改善した一方、`extra/source-han` 縦書き（`cyc_delta` `1.0152`、`ins_delta` `1.0070`）が退行した。
   512 スロット 2-way 化は双方で退行した（`Mplus1p-Regular` 縦書き `ins_delta` `1.0030`、`extra/source-han` 縦書き `1.0048`）。

## 実装すること

### 1. 無変更 `pause` 時の列キャッシュ維持

[`SoaColumns`](../../crates/sofel-shape/src/buffer.rs#L537) に `pub(crate) reordered: bool` を追加し、`reverse_range` と `swap_items` では `end - start > 1` または `a != b` のとき、`rotate_left` と `rotate_right` では `end - start > 1 && k != 0` のときに `true` を立てる。
`apply_present_inner` では `stage.pause` 呼び出し前に `reordered` を `false` に戻し、呼び出し後に読み取って再び `false` に戻す。
`pause` の戻り値が `false` かつ `!reordered` のときは、`lc.column_word = usize::MAX` への無効化を省略する。

### 2. `apply_known_pairs` の隣接ミス返却、`varied` 参照の集約、および `pair_indexes` 共有

`apply_known_pairs` の戻り値を `(bool, usize)` に変更し、末尾完了時は `KNOWN_DONE`（`usize::MAX`）、通常経路へ戻すときは `KNOWN_FALLBACK`（`usize::MAX - 1`）、隣接ペアでキャッシュ経路を外れたときは第 2 グリフ位置 `pos = idx + 1` を返す。
`apply_known_pairs` 内部では、`pair_cache::key` のうち lookup 番号を含む上位ビット `lookup_prefix`（`(1u64 << 63) | (u64::from(lookup_u16) << 48)`）をループ外で一度だけ構成する。
また、`column`、`cps`、`clusters`、`masks`、および `pos` の 5 スライスの最小長 `avail` を先に求め、ループ前に各スライスを `..avail` で切り詰める。
`apply_pairs` は隣接ミス位置が返ったときに `advance_to_next_match`、`next_pair_pos`、および 2 回目の `pairs.get` を省略し、そのまま [`apply_lazy_lookup_at`](../../crates/sofel-shape/src/layout/apply.rs#L7663) 側へ進む。

加えて、`ShapeFont::varied` を `pub(crate)` に公開し、`cached_variation_delta` と `apply_pair_x_advance_dev` で `c.font.instance.location().hb_nonzero()` の再評価を `c.font.varied` に置き換える。
`apply_lazy_pair_fast` の format 2 経路でも、`lc.pair_indexes.get(pi_idx)` を第 2 グリフ用ダイジェスト `digest_second` の判定前に 1 回だけ取得して共有する。

## 実装しないこと

不採用とした仮説 1、2、3、および 5 は実装しない。
`SoaColumns` のデータ配置変更、`sanitize::assess` の遅延化、および冷経路の `apply_map_fallback` や `ShapePlan` の整理は本 ADR の対象外とする。

## 不変条件

- I1: 現行の `stage.pause` 群は `reverse_range`、`rotate_left`、`rotate_right`、および `swap_items` 経由のみでグリフを並び替えるため、並び替えが起きた場合は `SoaColumns::reordered` が `true` となり、`apply_present_inner` は `lc.column_word` を必ず無効化する（`SoaColumns` の各列は `pub(crate)` のため、将来 `pause` が列を直接入れ替える場合は別途 `reordered` の更新が要る）。
- I2: `apply_known_pairs` が `KNOWN_DONE` と `KNOWN_FALLBACK` 以外の位置 `pos` を返すのは、`b.successful`、`c.lookup_props == 0`、`!c.per_syllable`、`!b.have_output`、`b.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES == 0`、`index < 32768`、`lc.column_word == word`、`b.clean_tail >= left` が成り立ち、`masks[pos - 1] & lmask != 0` かつ `masks[pos] & lmask != 0` の隣接ペアで `key` が `None`（`(first | second) >> 24 != 0`）、`x_advance` または `x_offset` の絶対値が `limit` 以上、または `pairs` キャッシュを外したときに限る。
- I3: `apply_pairs` は `apply_known_pairs` が隣接ミス位置 `pos` を返したとき、`advance_to_next_match` および `next_pair_pos` と同じ `(idx, pos) = (pos - 1, pos)` に対して従来と同じ位置計算とキャッシュ書き込みを行う。
- I4: `c.font.varied` は `c.font.instance.location().hb_nonzero()` と同値であり、`cached_variation_delta` と `apply_pair_x_advance_dev` の判定結果を変えない。
- I5: すべての変更は `sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を維持し、全 43 項目の HB 出力と完全一致する。

## トレードオフ

- `SoaColumns` に 1 バイトの `reordered: bool` と 4 関数への分岐が加わる。
  ただし、`pause` が並び替えを起こさない場合の `lc.column_word = usize::MAX` による列再構築を避けられる。
- `rotate_left` と `rotate_right` は `k % len == 0` や同値要素だけの回転でも保守的に `reordered = true` を立てる。
  これは余計な除算や要素比較をホットパスに入れないための選択である。
- `apply_known_pairs` の戻り値を `(bool, usize)` に広げたため、`KNOWN_DONE` と `KNOWN_FALLBACK` の番兵定数が増えるが、隣接ペアでキャッシュを外したときの二重走査を除去できる。

## 結果

`0b06f79b` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）では、他プロセス競合によりロードアベレージが高かった（`192.75 101.79 52.59` から `174.86 139.93 79.89`）ため、サイクル比に加えて決定論的な命令数比（`ins_delta`）で評価した。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.5041` から `0.4974`（`cyc_delta` `0.9613`、`ins_delta` `0.9956`）。
- 温状態 22 項目幾何平均: `0.6268` から `0.6201`（`cyc_delta` `0.9876`、`ins_delta` `0.9955`）。
- 冷状態 21 項目幾何平均: `0.4012` から `0.3949`（`cyc_delta` `0.9345`、`ins_delta` `0.9956`）。
- 主な命令数削減: `Roboto-Regular` 初回 `en-words.txt`（`ins_delta` `0.9725`）、`extra/balinese` 温状態（`0.9818`）、`SourceSerifVariable-Roman` 初回（`0.9836`）、`Roboto-Regular` 初回 `en-thelittleprince.txt`（`0.9837`）、`extra/arabic` 温状態（`0.9849`）、`extra/khmer` 温状態（`0.9888`）、`NotoSansDevanagari-Regular` 初回（`0.9894`）、`SourceSerifVariable-Roman` 温状態 `react-dom.txt`（`0.9901`）、`Amiri-Regular` 初回（`0.9910`）、`NotoSansDevanagari-Regular` 温状態（`0.9910`）、および `Amiri-Regular` 温状態（`0.9912`）。
- 全 43 項目で最大の命令数増加は `extra/balinese` 初回の `ins_delta` `1.0025` だった。

検証コマンドでは、`cargo +1.99 test -p sofel-shape` が 39 スイート計 288 件通過、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings` が警告 0 件、`sofel-bench --testdata target/testdata --once --filter "shaping"` が全 43 項目で終了コード 0（HB 一致）だった。

`Mplus1p-Regular` 縦書きなど一部項目のサイクル比上昇（`0.4920` から `0.5212`、`ins_delta` `1.0021`）は上記ロード競合下の揺らぎを含み、命令数ベースではほぼ横ばいである。

## テスト設計

- `class_cache_tests`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9255)）内の `adr0443_i3_apply_known_pairs_max_ops_parity`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9293)）を更新し、`apply_known_pairs` の `(bool, usize)` 返却でも `broke` と `successful` の更新契約が保たれることを確かめる。
- `sofel-shape` の既存テスト 288 件および `sofel-bench --once --filter "shaping"` の 43 項目一致で、I1 から I5 の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I5 を満たし、`sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の命令数幾何平均（`ins_delta`）が全 43 項目、温状態 22 項目、および冷状態 21 項目のすべてで `1.000` 未満である。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard` がすべて通過する。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)
- [ADR 0452](0452-streamline-column-scan-utf8-context-sync-and-vertical-pass.md)
