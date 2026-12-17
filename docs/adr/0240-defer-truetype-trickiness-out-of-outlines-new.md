# ADR 0240: TrueType の tricky 判定を Outlines::new から遅らせて一度だけ持つ

Status: accepted-pending

## 文脈

[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) は、TrueType の tricky 判定をグリフごとではなく `Outlines::new` で一度だけ行うと決めた。
同じ ADR の受けいれ条件 A2 は、`Outlines::new` と輪郭だけの描画に繰り返しの揺れを超える退行が無いことを求めている。

2026-12-08 と 2026-12-14 の CI の比較計測で、`Outlines::new` は glyf フォント 5 件すべてで退行した。
`Outlines::new` の時点で判定を走らせず、ネイティブ v40 か自動ヒンタが初めて要るときに一度だけ計算して `Outlines` に持つことで、ヒンティングの短縮と `Outlines::new` の無退行を両立できる。

## 調査した事項

調べたのは main の `2a2da46e`、issue #578 の比較記録（CI 実行 `49308316413`）、および [2026-12-08 の比較記録](../benchmarks/2026-12-08-adr0166-outlines-new-compare-bench-ci-linux-arm64.md) と [ヒンティングの比較記録](../benchmarks/2026-12-08-adr0166-hint-compare-bench-ci-linux-arm64.md) である。

- 実行 `49308316413`（`5ba227c7` 対 `a85d70ee`）で、`outlines new` は 5 件の glyf フォントすべてで「長い」と判定された。
  native では `Roboto-Regular` が `0.10` から `0.80` µs（`+700.0%`）、`Comfortaa-Regular-new` が `0.10` から `1.20` µs（`+1100.0%`）、`NotoNastaliqUrdu-Regular` が `0.10` から `1.10` µs（`+1000.0%`）、`RobotoFlex-Variable` が `0.10` から `8.45` µs（`+8350.0%`）、`SourceSerifVariable-Roman` が `0.10` から `2.50` µs（`+2400.0%`）へ延びた。
  wasm でも同じ 5 件が `0.10` µs から `1.20` 〜 `9.90` µs（`+1100.0%` 〜 `+9800.0%`）へ延びた。
  CFF の 4 フォント（`SourceSansPro-Regular`、`NotoSerifMyanmar-Regular`、`AdobeVFPrototype`、`SourceHanSans-Regular_subset`）はすべて「揺れの中」だった。
- `crates/sofel-outline/src/lib.rs:610` で、`Outlines::new` は `Format::Glyf` のときに必ず `tt_policy::tricky(font)` を呼ぶ。
  `tt_policy::tricky`（`crates/sofel-outline/src/tt_policy.rs:166-193`）は `OS/2`、`name` の全レコード走査（`ascii_name`）、および `cvt `、`fpgm`、`prep` の長さと条件付きチェックサムを読む。
  `Outlines::new` はヒンティングを使わない輪郭描画、`glyph_extents`、`render_face`（`crates/sofel-glyph-render/src/face.rs:89`）、C API の `font_handle`（`crates/sofel-capi/src/lib.rs:458`）からも呼ばれる。
- `Outlines` で `tricky` を読む箇所は二つしかない。
  一つ目は `Outlines::native_tricky`（`crates/sofel-outline/src/lib.rs:639-644`）で、`prepare_native_size`（`:1030`）から `version == 40` のときだけ呼ばれる。
  二つ目は `autofit::load`（`crates/sofel-outline/src/autofit/mod.rs:1092`）の `if outlines.tricky` である。
- `Outlines` はすでに [ADR 0144](0144-cache-native-truetype-size-preparation.md) で `NativeSizeCache`（`crates/sofel-outline/src/tt_prepared.rs:30`）を持ち、`Send` と `Sync`、`no_std`、`Clone` を保ったまま原子変数で遅延初期化を行っている。
- `tt_policy::tricky(&self.font)` の値は `self.font` のバイト列だけで決まり、可変フォントの位置 `location` やグリフ番号に依存しない。
  このため、`Format::Cff` や `Format::Unsupported` でも `native_tricky`（`crates/sofel-outline/src/lib.rs:642`）で毎回再計算せず同じ `Outlines` 内で共有できる。

## 実装すること

- `crates/sofel-outline/src/lib.rs` の `Outlines` から `Outlines::new` での `tt_policy::tricky` 呼び出し（`:610`）を除き、遅延キャッシュ `TrickyCache`（`core::sync::atomic::AtomicU8` を包み、未判定 `0`、非 tricky `1`、tricky `2` を表す）に置き換える。
  公開 API、C ABI、および `Outlines` の `Send`、`Sync`、`Clone`、`#![no_std]` 要件は変えない。
- `TrickyCache::get_or_init(&self, init: impl FnOnce() -> bool) -> bool` は、`Relaxed` で状態を読み、`1` または `2` なら即座に `bool` を返す。
  `0` のときは `init()` を呼んで結果を `1 + u8::from(result)` として `Relaxed` で書き込み、その値を返す。
  並行に複数のスレッドが同時に `0` を読んでも `tt_policy::tricky` は純粋関数であり同じ値を書き込むため競合で値が壊れず、ヒープ確保も `unsafe` も不要である。
- `Outlines::with_location`（`crates/sofel-outline/src/lib.rs:622-634`）は `self.tricky.clone()`（その時点の状態を `Relaxed` で読んで新しい `AtomicU8` を作る）を引き継ぎ、同じフォントでの別位置に判定を持ち越せるようにする。
- `Outlines::native_tricky(&self)`（`crates/sofel-outline/src/lib.rs:639`）は、`Format` に依らず `self.tricky.get_or_init(|| tt_policy::tricky(&self.font))` を返す。
  これにより `Format::Cff` でも 2 回目以降の v40 ネイティブ準備で `name` を再走査しない。
- `Outlines::is_glyf_tricky(&self)` を追加し、`matches!(self.format, Format::Glyf) && self.native_tricky()` を返す。
  `crates/sofel-outline/src/autofit/mod.rs:1092` は `outlines.is_glyf_tricky()` を使う。
  これにより `Format::Cff` の自動ヒンティング経路でも `tt_policy::tricky` を一切呼ばない。
- 文書とテストを更新する。
  - [docs/specifications/rendering.md](../specifications/rendering.md) の自動ヒンタの項（`:9`）について、`Outlines::new` ではなく初めて使うときに一度だけ判定して `Outlines` に持つ説明に直す。
  - `crates/sofel-outline/src/tt_policy.rs:448-455` のテストが直接 `outlines.tricky` を見ている箇所を `outlines.is_glyf_tricky()` に直す。

### ADR のステータス

この ADR を採択するプルリクエストで、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) の Status を `superseded` にし、次の変更を記録する。

- `{"part":"実装すること","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"supplement","note":"Outlines::new での先行判定をやめ、初回使用時に原子変数へ一度だけ記憶する"}`
- `{"part":"実装しないこと","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"replace","note":"内部可変性によるキャッシュを禁止しない"}`
- `{"part":"受けいれ条件 A2","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"replace","note":"Outlines::new に退行が無いことを遅延判定で満たす"}`

## 実装しないこと

- [ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) で入れた `ascii_name` のゼロ確保比較や、FreeType 準拠の判定規則（ファミリー名一覧、テーブル署名一覧）を変えること。
- 輪郭の読み込みや `glyph_extents` など、ヒンティングしない経路から `tt_policy::tricky` を呼ぶこと。
- ロックやヒープ確保、または `unsafe` を使うこと。

## 不変条件

- I1: 任意のフォントで、`Outlines::is_glyf_tricky()` と `Outlines::native_tricky()` の返り値は、変更前の `outlines.tricky`（`glyf && tt_policy::tricky`）と `outlines.native_tricky()` に等しい。
- I2: 一度 `is_glyf_tricky` または `native_tricky` を評価した後の `Outlines` とその `clone` および `with_location` からの派生は、すでに確定した判定を引き継ぎ、再判定しない。
- I3: `Outlines::new` は `OS/2`、`name`、`cvt `、`fpgm`、`prep` を走査せず、輪郭だけの描画や `glyph_extents` の呼び出しでも `tt_policy::tricky` を実行しない。
- I4: 複数スレッドで同じ `Outlines` の `is_glyf_tricky` と `native_tricky` を同時に呼んでも、すべてのスレッドが I1 と同じ結果を返し、`Outlines` の `Send + Sync` を保つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| glyf フォント（tricky と非 tricky）を `Outlines::new` で開く | `name` を走査せず、`is_glyf_tricky` 初回呼び出しで正しい値を返す | I1, I3 |
| 判定済みの `Outlines` で `load_auto_hinted` や `load_truetype_v40` を複数グリフ分呼ぶ | 判定関数は 1 回だけ走り、2 グリフ目以降は記憶値を使う | I1, I2 |
| 判定済みまたは未判定の `Outlines` で `clone` と `with_location` を作る | 判定済みなら再判定せず引き継ぎ、未判定なら新しい `Outlines` でも初回に正しく判定する | I1, I2 |
| `OTTO`（CFF と CFF2）フォントで `load_auto_hinted` と `load_truetype_v40` を呼ぶ | 自動ヒンタは `tt_policy::tricky` を呼ばず、`native_tricky` は初回のみ計算する | I1, I2, I3 |
| 同じ `Outlines` を複数スレッドから同時に `load_auto_hinted` と `load_truetype_v40` に渡す | 全スレッドが同じ判定と出力を得る | I1, I4 |

## 受けいれ条件

- A1: `adr0166_i1_...` と新規 `adr0240_i1_...` から `adr0240_i4_...` の単体テスト、および既存のヒンティング適合テスト（`hint_selection`、`hint_slot`、`autohint`）がすべて通る。
- A2: 同じ CI ランナー（`scripts/bench-compare.sh`）で変更の前後を交互に測り、基準の `5ba227c7` に対して `outlines new` に繰り返しの揺れを超える退行が無い。
  同時に、glyf フォントの `autohint 16px` と `native hint 16px first load` が `5ba227c7` より短くなる。
  すでに `NativeSizeCache`（[ADR 0144](0144-cache-native-truetype-size-preparation.md)）で判定が 0 回だった `native hint 16px normal` と、tricky 判定の対象外の CFF フォントには、繰り返しの揺れを超える退行が無い。
- A3: `Outlines` の `Send + Sync` 検査と `wasm32-unknown-unknown` ビルドが通り、`unsafe` を増やさない。

## テスト設計

- I1：既存の `adr0166_i1_tricky_decision_matches_reference_on_hand_built_fonts` と `adr0166_i1_tricky_decision_matches_reference_on_test_fonts`（`crates/sofel-outline/src/tt_policy.rs:460`、`:684`）を `is_glyf_tricky()` と `native_tricky()` に合わせて通し、未判定の初回と 2 回目の値が一致することを確かめる（`adr0240_i1_...`）。
- I2、I3：判定呼び出し回数を数える `#[cfg(test)]` カウンタを使い、`Outlines::new` と `Outlines::load` では増えず、1 回目の `load_auto_hinted` または `load_truetype_v40` で 1 増え、2 回目以降および `clone` や `with_location` 後には増えないことを確かめる（`adr0240_i2_...`、`adr0240_i3_...`）。
- I4：`std::thread::scope` で複数スレッドから同時に `is_glyf_tricky()` と `native_tricky()` を呼び、全スレッドで同じ結果になることと静的 `Send + Sync` アサーションを確かめる（`adr0240_i4_...`）。
- A2：`scripts/bench-compare.sh` の `--filter outlines new` で `5ba227c7` 対実装版、および `--filter hint 16px` で `5ba227c7` 対実装版を計測し、`outlines new` が無退行かつ glyf の `autohint 16px` と `native hint 16px first load` が短縮する記録を `docs/benchmarks/` に残す。

## トレードオフ

- `Outlines` 構造体の `tricky` フィールドは `bool` から `AtomicU8` に代わるため、いずれも 1 バイトで構造体の大きさは増えない。
- 並行に同じ未判定の `Outlines` へ初めてヒント読み込みが走ると、まれに複数スレッドが同時に `tt_policy::tricky` を計算しうるが、ロックを持たずに済み、以降の呼び出しはすべて 1 回の原子読み出しで済む。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md)
- [2026-12-08 の outlines new 比較記録](../benchmarks/2026-12-08-adr0166-outlines-new-compare-bench-ci-linux-arm64.md)、[2026-12-08 のヒンティング比較記録](../benchmarks/2026-12-08-adr0166-hint-compare-bench-ci-linux-arm64.md)
- issue #578 の CI 比較実行 `49308316413`
