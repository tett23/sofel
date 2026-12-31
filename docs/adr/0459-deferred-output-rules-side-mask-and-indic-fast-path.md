# ADR 0459: `clear_output` 遅延化、`rules::List` の `side_mask`、および Indic 再配置短絡

Status: accepted-pending

## 文脈

[ADR 0458](0458-short-run-utf8-cjk-props-normalize-and-collect-present.md) を取り込んだ `3ad744c9` の時点でも、複雑スクリプトおよび短行の温状態項目が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている。
調査したコード構造から、次の 3 つの非効率が見つかった。

- `apply_string` が GSUB 順方向走査の開始時点で無条件に `clear_output_preserving_links()` を呼んで `have_output = true` にするため、実際に置換が発生しないルックアップでも `advance_to_next_match` の `!have_output` 高速経路が塞がれていた。
- `rules::List` が `start`、`len`、`long`、および `contextual: bool` のみを持ち、前後どちらを参照するか区別できないため、`apply_by_rules` から呼ぶ `around` が `SequenceContext` や `Ligature` など前方のみを参照するリストに対しても後方走査を行っていた。
- `indic::initial_reordering_consonant_syllable` が 1 グリフ音節や既に `shaper_position` が非減少の音節に対しても、`syllables` の退避と復元、`sort_by_shaper_position`、および `merge_clusters` のサイクル走査を実行していた。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB 出力との完全一致を維持したまま、これら 3 箇所の過剰処理を取り除く方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
9 案を `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で個別に A/B 検証し、3 案を採用して 6 案を棄却した。

1. `Exp 1A`（採用、`clear_output_preserving_links` の遅延化）: 基準比で `ALL` `ins_delta` `0.9982`、`WARM` `0.9965` だった。
2. `Exp 2A`（採用、`rules::List::side_mask`）: `Exp 1A` 比で `ALL` `ins_delta` `0.9951`、`WARM` `0.9904` だった。
3. `Exp 3A`（採用、Indic 再配置短絡）: `Exp 2A` 比で `ALL` `ins_delta` `0.9993`、`WARM` `0.9979`、`NotoSansDevanagari-Regular` `0.9683` だった。
4. `Exp 1B`（不採用、`load_column` の内ループへの巻き上げ）: `Exp 1A` 比で `ALL` `ins_delta` `1.0007`、`WARM` `1.0017`（ビットごとの `column_word != w` 分岐増と `ensure_lazy_*` 呼出増）だった。
5. `Exp 1C`（不採用、単一ビット語での `load_column` スキップ）: `Exp 3A` 比で `ALL` `ins_delta` `1.0012`、`WARM` `1.0022`、`extra/devanagari` `1.0084`（`advance_to_next_match` が `clean = 0` の低速経路へ落ちた）だった。
6. `Exp 2B`（不採用、小バッファ `[usize; 8]` による `MatchPositions` 遅延）: `Exp 2A` 比で `ALL` `ins_delta` `1.0016`、`WARM` `1.0017`、`extra/amstelvar` `1.0104`（スライス境界検査とコード膨張）だった。
7. `Exp 2C`（不採用、Format 2 のクラスキー化 `mask_key`）: `Exp 2A` 比で `ALL` `ins_delta` `1.0080`、`WARM` `1.0152`、`NotoNastaliqUrdu-Regular` `1.0567`（高ヒット経路に `class_of_meta` 参照が乗った）だった。
8. `Exp 3` および `Exp 3B`（不採用、`vowel_constraints` の境界検査および `u128` マスク）: `Exp 3` は `Exp 2A` 比で `extra/devanagari` `1.0030`、`Exp 3B` は `Exp 3A` 比で `NotoSansDevanagari-Regular` `1.0069`、`extra/devanagari` `1.0065` だった。
9. `Exp 4`（不採用、ASCII LTR pre-GSUB 融合）: `Exp 3A` 比で `ALL` `ins_delta` `1.0034`、`WARM` `1.0072`、`SourceSerifVariable-Roman` `1.0421`、`Mplus1p-Regular` `1.0270`、`Roboto-Regular` `en-words.txt` `1.0055` だった。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `clear_output_preserving_links` の遅延化（`Exp 1A`）

[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L2807) に `prepare_deferred_output` を追加し、`have_output = false` のまま `skip_links` を保持する。
[`ensure_output`](../../crates/sofel-shape/src/buffer.rs#L2733) を `make_room_for`、`replace_glyph`、および `delete_glyph` の初回書き込み時のみ呼ぶ。
`sync_with_links`（`buffer.rs:2844-2847`）では `!have_output` 時に高速復帰し（`reset_links || !self.successful` の場合は `skip_links.reset()` を呼ぶ）、`move_to`（`buffer.rs:3035`）でも先に `!self.successful` を検査してから `!self.have_output` の `self.idx = i` 高速復帰を行う。
`merge_clusters` の合字後退長には [`backtrack_len`](../../crates/sofel-shape/src/buffer.rs#L2569) を用いる。

[`apply_string`](../../crates/sofel-shape/src/layout/apply.rs#L9327) の `9342` 行目で GSUB 順方向走査に `prepare_deferred_output()` を使い、[`advance_to_next_match`](../../crates/sofel-shape/src/layout/apply.rs#L8708) の `!c.buffer.have_output` 跳躍を 3 経路（`8776`、`8816`、`8852` 行目）すべてに適用する。
また合字ベース走査（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L3905)、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L7157)、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8293)）でも `backtrack_len()` を用いる。

### 2. `rules::List::side_mask` と `UnitKind::WholeForwardContext`（`Exp 2A`）

[`rules.rs`](../../crates/sofel-shape/src/layout/rules.rs#L76) に `SIDE_NEXT0`、`SIDE_PREV0`、`SIDE_NEXT1`、`SIDE_PREV1`、および `SIDE_ALL` のビット定数を追加し、[`List`](../../crates/sofel-shape/src/layout/rules.rs#L92) に `side_mask: u8` を持たせる。
また [`UnitKind::WholeForwardContext`](../../crates/sofel-shape/src/layout/rules.rs#L42) を追加し、`SequenceContext` と `Ligature` を後方参照の無い前方文脈として分類する（[`rules.rs`](../../crates/sofel-shape/src/layout/rules.rs#L458)）。

[`around`](../../crates/sofel-shape/src/layout/apply.rs#L1904) を `side_mask` 引数つきへ改め、不要な `scan_next_side` と `scan_prev_side` を省略する。
[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2363) では `list.side_mask != 0`（`2381` 行目）のときにのみ `around` を呼ぶ。

### 3. Indic 再配置の高速経路（`Exp 3A`）

[`initial_reordering_consonant_syllable`](../../crates/sofel-shape/src/shapers/indic.rs#L575) 先頭に `end <= start` ガードを残し、1 グリフ音節（`end - start == 1`）かつ `shaper_category_at(start) != cat::REPHA` のときは、`shaper_position` と非子音の `mask` を更新して戻る（単独 `cat::REPHA` は `Mlym` の `RephMode::LogRepha` 整合のため従来経路へ通す）。
また、`shaper_position` が既に非減少（`is_sorted_by_key`）のときは、`syllables` の上書きと復元、`sort_by_shaper_position`、および `merge_clusters` のサイクル走査を省略する（ただし `ip.is_old_spec || end.wrapping_sub(start) > 127` では従来どおり `merge_clusters(base, end)` を実行する、`indic.rs:852-853`）。

## 実装しないこと

不採用とした `Exp 1B`、`Exp 1C`、`Exp 2B`、`Exp 2C`、`Exp 3`、`Exp 3B`、および `Exp 4` は実装しない。
呼び出し元の無くなった `clear_output_preserving_links` の削除は本 ADR の変更範囲外とする。

## 不変条件

- I1: `prepare_deferred_output()` で遅延化した出力バッファは、最初の `make_room_for`、`replace_glyph`、または `delete_glyph` の時点で `ensure_output()` により従来と同じ `have_output = true` の出力状態へ移行する。
  無変更で終了した場合は入力列を保持し、`!reset_links && self.successful` の場合に限り `skip_links` をそのまま保持する（`move_to` も `!self.successful` で `false` を返す）。
- I2: `backtrack_len()` を用いる合字後退走査は、`!have_output` 時に `have_separate_output == false` である前提のもとで `idx` 基準の正しい後方長を返し、従来の `out_len` 参照と一致する。
- I3: `rules::List::side_mask` は、リスト内のいずれかの `Unit` が参照し得る方向および深さビットをすべて包含し、`around` が省略する側の結果をいかなるルールも参照しない。
- I4: `initial_reordering_consonant_syllable` の短絡経路は、`end - start == 1 && category != cat::REPHA` または `shaper_position` 非減少のときのみ実行し、並び替えとクラスタ併合の結果を従来経路と一致させる。
- I5: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持し、全 43 項目の HB 出力と完全一致する。

## トレードオフ

- `rules::List` に 1 バイトの `side_mask` と `apply_by_rules` 側の分岐が増えるが、前方のみの `SequenceContext` や `Ligature` で後方走査を省けるため、特に `Amiri-Regular`、`NotoSansDevanagari-Regular`、および `NotoNastaliqUrdu-Regular` の命令数が大きく減少する。
- 初回計測の一部（最大で `SourceSerifVariable-Roman` 初回 `react-dom.txt` の `ins_delta` `1.0111`）で微増が生じるものの、温状態 22 項目のうち 19 項目で命令数が減少し、`ALL`、`WARM`、および `COLD` の全幾何平均が改善している。

## 結果

`3ad744c9` 相当（`47cbe294`）を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で次の結果を得た。
ロードアベレージは `249.20 251.16 269.91` から `255.55 253.16 269.62` だったため、決定論的な命令数比（`ins_delta`）を重視して評価した。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4229` から `0.4178`（`cyc_delta` `0.9834`、`ins_delta` `0.9924`）。
- 温状態 22 項目幾何平均: `0.5523` から `0.5434`（`cyc_delta` `0.9789`、`ins_delta` `0.9854`、22 項目中 19 項目で命令数減少）。
- 初回（冷状態）21 項目幾何平均: `0.3196` から `0.3173`（`cyc_delta` `0.9882`、`ins_delta` `0.9997`）。
- 全 43 項目で最大の命令数増加は `SourceSerifVariable-Roman` 初回 `react-dom.txt` の `ins_delta` `1.0111`（対 HB 比 `0.3647` → `0.3636`）だった。

主要項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.5201` → `0.4374` | `0.8735` | `0.9566` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7773` → `0.7000` | `0.9822` | `0.9585` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `0.3597` → `0.3424` | `0.9749` | `0.9674` |
| `extra/devanagari` | `shaping role-default-und` | `0.9983` → `0.9701` | `0.9629` | `0.9683` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.6660` → `0.6873` | `0.9466` | `0.9703` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.7542` → `0.7126` | `0.9548` | `0.9737` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `0.3813` → `0.3693` | `0.9529` | `0.9810` |
| `extra/myanmar` | `shaping role-default-und` | `0.8401` → `0.8330` | `0.9719` | `0.9816` |
| `extra/amstelvar` | `shaping role-default-und` | `0.8535` → `0.8500` | `0.9796` | `0.9854` |
| `extra/khmer` | `shaping role-default-und` | `0.8225` → `0.8581` | `1.0265` | `0.9881` |
| `extra/source-serif` | `shaping role-default-und` | `0.8185` → `0.8244` | `0.9878` | `0.9894` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.2412` → `0.2444` | `1.0017` | `0.9930` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4699` → `0.4415` | `0.9586` | `0.9963` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4426` → `0.4496` | `1.0022` | `0.9965` |
| `extra/arabic` | `shaping role-default-und` | `1.0020` → `1.0069` | `0.9951` | `0.9984` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.5010` → `0.5091` | `0.9905` | `0.9985` |

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`、および `sofel-bench --testdata target/testdata --once --filter "shaping"` を確認した（`cat::REPHA` と `Buffer::move_to` 修正後に `sofel-shape` のテスト、`clippy`、および `fmt` を再実行）。

## テスト設計

- `sofel-read` および `sofel-shape` の既存テスト全スイートおよび `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致）で I1 から I5 の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I5 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の幾何平均が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0458](0458-short-run-utf8-cjk-props-normalize-and-collect-present.md)
