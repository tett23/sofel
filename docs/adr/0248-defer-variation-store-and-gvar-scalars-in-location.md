# ADR 0248: Location 生成時の VariationStore と gvar 共有タプル係数の遅延計算

Status: accepted-pending

## 文脈

[ADR 0030](0030-variation-evaluation-corrections.md) はフォント変化量評価の丸め順序とソース同一性を厳密に定めた際、`Location::from_coords`（[var.rs](../../crates/sofel-font/src/var.rs#L906-L959)）の中で利用しうる全 `StoreKind`（7 種: `Hvar`、`Vvar`、`Mvar`、`Gdef`、`Base`、`Colr`、`Cff2`）の `StoreScalars` を `HbF32` と `Ft` の両方で事前計算し、さらに `gvar` の共有タプル係数 `gvar_hb` と `gvar_ft` もまとめて計算する構成とした。

しかしプロファイル調査（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度6）および基準ベンチマーク（[2026-12-15-adr0118-baseline-ci-macos-arm64.md](../benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md#L28-L44)）では、この一括先行計算が極端な性能差の主因となっている。
具体的には `location wght=500` で `RobotoFlex-Variable` が `33.9 µs`（HarfBuzz 比 `97.85` 倍、FreeType 比 `1,732.64` 倍）、`AdobeVFPrototype` が `21.0 µs`（HarfBuzz 比 `200.87` 倍、FreeType 比 `1,825.76` 倍）かかり、プロファイル計測でも `location_new/robotoflex` が `104.29 µs`（`190` 確保、`6,868 B`）、`location_new/adobevf` が `174.22 µs` を費やしている。

原因を詳しく調べたところ、主に次の三点が判明した。
第一に、正規化座標を計算したいだけの場面でも `StoreKind::ALL`（`7` 種）× `2` 算術（計 `14` 回）の `variation_store` 呼び出し（`GDEF` のサニタイズ 2 回と CFF2 フォントでの `Cff::new` 2 回を含む）が毎回走る点である。
第二に、`gvar::shared_hb` と `gvar::shared_ft`（[gvar.rs](../../crates/sofel-font/src/var/gvar.rs#L31-L51)）が共有タプル 1 件ごとに `peak_values(peak).collect::<Vec<_>>()` で一時 `Vec<i16>` を確保しており、`RobotoFlex` 1 回の生成で `180` 回以上の小配列確保が起きている点である。
第三に、1 グリフだけ照会するフォールバック経路 `OnTheFly::all_zero`（[var.rs](../../crates/sofel-font/src/var.rs#L2464-L2470)）が全領域 `0..store.region_count()` を毎回全走査しているため、事前計算を外した単発照会でも遅くなる構造になっている点である。

一方で `scripts/tests/test-check-deps.sh`（[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) I2）は `sofel-font` の `#![forbid(unsafe_code)]` と `#![no_std]` を厳しく強制しており、`AtomicPtr` 等による暗黙の内部可変キャッシュは使えない。
本 ADR は、`sofel-font` の `#![forbid(unsafe_code)]` と [ADR 0003](0003-crate-layers.md) の不変値原則を守ったまま、`Location` 生成時の先行計算を分離して遅延化し、`gvar` のタプルごと確保を除去する方式を決定する。

## 調査した事項

関連コードと基準ベンチマークの構造は次のとおりである。

- `crates/sofel-font/src/var.rs`:
  - `variation_store`（`L62-L81`）が `StoreKind::Gdef` で `font.shaping_table(b"GDEF")` を、`StoreKind::Cff2` で `Cff::new(font)` を呼んでいる。
    `from_coords`（`L916-L927`）が `hb_scalars` と `ft_scalars` の両配列から `variation_store` を独立に呼び出すため、同じ表を 2 度開き、不要な CFF2 パーサ構築（`AdobeVFPrototype` で `174.22 µs` に膨らむ主因）まで繰り返している。
  - `OnTheFly::all_zero`（`L2464-L2470`）は `coords` がすべて `0` かを確認すれば済む場面でも全領域 `region_scalar` を走査している。
- `crates/sofel-font/src/var/gvar.rs`:
  - `shared_hb`（`L31-L40`）と `shared_ft`（`L42-L51`）が各共有タプルごとに `peak_values(peak).collect::<Vec<_>>()` でヒープ確保を行っている。
- `bench/src/variation.rs` と `bench/src/variation_deltas.rs`:
  - `"location wght=500"`（`variation.rs:73`）と `"location with reference queries wght=499/500"`（`L124-L131`）は座標生成と 1 グリフ照会のみを行う一方、`"advance wght=500"`（`L154`）や `"HVAR item delta cached"`（`variation_deltas.rs:62`）は同じ `Location` を使って全グリフを反復照会する。

## 実装すること

### 1. `Location` 生成の座標専用化と明示的準備メソッドの導入

`Location::new`、`Location::named_instance`、`Location::from_design`、`Location::from_normalized_16_16`、`Location::from_normalized_2_14`（および内部の `from_coords`）では、正規化座標（`hb_coords`、`ft_coords`）、座標有無や既定判定フラグ（`hb_nonzero`、`ft_default`、`ft_coords_supplied`）、FreeType 検証エラー（`ft_error`）、作成元情報 `SourceFont` だけを計算し、`hb_scalars`、`ft_scalars`、`gvar_hb`、`gvar_ft` の事前計算を行わない。
これにより `Location::new` での 7 ストア × 2 算術、`Cff::new`、`GDEF` サニタイズ、`gvar` 全タプル計算をすべて省き、HarfBuzz および FreeType の座標設定と同等の速度域へ引き下げる。

また、`Location` に必要なストアや `gvar` 係数を明示的に計算および保持する可変メソッド群 `Location::prepare_store(&mut self, font: &Font<'data>, kind: StoreKind)`、`Location::prepare_gvar(&mut self, font: &Font<'data>)`、および `Location::prepare(&mut self, font: &Font<'data>)` を追加する。
さらに、`hb_scalars` と `ft_scalars` の準備や取得を必要な `StoreKind` 単位のみで行えるようにし（`Location::new` の時点で使わない `Base`/`Vvar`/`Mvar`/`Colr`/`Cff2` 等を作らない）、同じ `ItemVariationStore`（および `Cff`）を両算術用に開く場合も 1 度のパースで済ませる。

### 2. `gvar` 共有タプル評価のゼロ確保化と `OnTheFly` 高速化

`crates/sofel-font/src/var/gvar.rs` の `shared_hb`、`shared_ft`、`tuple_scalar_hb`、`tuple_scalar_ft` を見直し、`Tuple` ビューから `peak_values(peak).collect::<Vec<_>>()` で一時 `Vec<i16>` を作る処理を撤廃して、`Tuple::axis(axis)`（および中間座標取得も `Tuple` 参照ベース）を直接走査してスカラーを求める。
これだけで `RobotoFlex` の `gvar` 共有タプル評価に伴う `180` 回超の `Vec` 確保がすべて消滅する。

同時に `OnTheFly::all_zero`（[var.rs](../../crates/sofel-font/src/var.rs#L2464-L2470)）は全領域を走査するのをやめ、`!self.supplied || self.coords.iter().all(|&c| c == A::Coord::default())`（`StoreKind::Mvar` の HarfBuzz 経路で全 0 座標から非 0 係数が効く `peak == 0` 特殊ケースに注意しつつ、空座標および `!supplied` や各行の実際の `regionIndices` 走査と等価な条件判定）に留めることで、未準備 `Location` での単発照会（`location with reference queries wght=499/500`）を高速化する。

### 3. 全グリフ反復経路や作業領域へのキャッシュ統合と既存ベンチマークの整合

全グリフを連続走査する既存層では次のとおりキャッシュを維持と遅延構築する。

- `sofel-outline::Outlines`（`sofel-outline` は既に `!unsafe` 許可かつ `NativeSizeCache` のパターンを持つ [ADR 0144](0144-cache-native-truetype-size-preparation.md) 枠内）および `sofel_font::GlyphScratch` / `FtAdvanceScratch` は、可変 `gvar` や `StoreScalars` が未準備の `Location` を受け取った際、初回アウトラインや幅取得時に作業領域または内部キャッシュへ一度だけ `gvar` / `HVAR` / `VVAR` 係数を保持して再利用する。
- `bench/src/variation.rs`（`location wght=500` と `location with reference queries` を計り終えた後の `L83` 以降、全グリフ `advance wght=500` / `box` / `outline` を計る共有 `location` 作成箇所）および `bench/src/variation_deltas.rs`（`"HVAR item delta cached"` 用の `location` 作成箇所）は明示的に `prepare_store` / `prepare_gvar`（あるいは `prepare`）を呼び出し、単発の座標設定コストと定常キャッシュ利用コストをそれぞれ正しく計測できるようにする。
- 仕様および [ADR 0030](0030-variation-evaluation-corrections.md) のステータス記録へ本 ADR による遅延準備方針の補足を追記する（採択時）。

## 実装しないこと

- `sofel-font` へ `unsafe`（`AtomicPtr` 等）を許可して `!unsafe sofel-font` を `scripts/deps.txt` に追加すること（`ADR 0169 I2` および `scripts/tests/test-check-deps.sh` に反する）。
- 可変座標の正規化アルゴリズム、`avar` v2 写像順序、丸め誤差規則（`FT_MulDiv` / `HbF32` / `HbF64`）の変更。

## 不変条件

- I1: 未準備の `Location`、特定ストアのみ `prepare_store` した `Location`、すべて `prepare` した `Location` のいずれを使っても、`Instance` の全問い合わせ（`advance`、`v_advance`、`item_delta`、`glyf_extents`、`metrics_position`、`baseline`、`apply_gvar_hb`、`apply_gvar_ft`、CFF2 `blend`）の返り値が変更前とビット一致する。
- I2: `Location::new`、`named_instance`、`from_design`、`from_normalized_*` の戻り値から得られる正規化座標や設計座標および `ft_error`、および `hb_nonzero`、および `ft_default` は変更前と同一であり、かつ `Location::new` 内で `variation_store`、`Cff::new`、`shaping_table(GDEF)`、`gvar::shared_*` を実行しない。
- I3: `gvar::shared_hb` と `gvar::shared_ft` は `Tuple::axis` の直接走査のみで元の `peak_values().collect::<Vec<_>>()` 版と全タプルで一致するスカラーを返し、タプル単位の `Vec<i16>` 確保を行わない。
- I4: `Location::prepare` 系の二重呼び出しや順序違いの呼び出しは冪等であり、異なる `Font`（バイト列ポインタまたはフェイス番号不一致）へ渡された場合は準備済みキャッシュが別フォントへ誤適用されない（[ADR 0030](0030-variation-evaluation-corrections.md) の同一性規則を維持）。
- I5: `sofel-font` は `#![no_std]`、`#![forbid(unsafe_code)]`、`Location: Clone + Send + Sync` を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `RobotoFlex` と `AdobeVFPrototype` で `Location::new` のみ実行 | `variation_store` や `Cff::new`、`gvar` を走らせず数 µs 以下かつ最小確保で完了する | I2, I3 |
| 未準備 `Location` で 1 グリフだけ `advance` を呼ぶ | `OnTheFly` により全領域走査なしで正しい送り幅を返す | I1 |
| `Location::prepare_store(&font, StoreKind::Hvar)` 後に全グリフ `item_delta` 照会 | `HVAR` キャッシュが効き、未準備版や他ストア計算済み版と全項目一致する | I1, I4 |
| `Location::new(&font_a, ...)` で作成した `Location` に対して `font_b`（コピーまたは別フォント）で照会 | ポインタ不一致により `OnTheFly` に切り替わり、`font_b` 側の正しい変化量を返す | I1, I4 |
| 異なる境界（空座標、`ft_coords_supplied = false`、中間タプル、`!all_zero`）の `OnTheFly` | 従来の全走査版 `OnTheFly::all_zero` がある場合と結果が完全一致する | I1 |

## 受けいれ条件

- A1: `cargo test -p sofel-font -p sofel-outline -p sofel-shape -p sofel-conformance` が全件通過すること（`variation_api`、`variation_arithmetic_digest`、`cff2_variation`、`gvar` 適合テストを含む）。
- A2: `scripts/bench-compare.sh --filter RobotoFlex-Variable --filter SourceSerifVariable-Roman --filter AdobeVFPrototype` において、`location wght=500` および `location with reference queries wght=499/500` の対 HarfBuzz/FreeType 比が大幅に改善し、`advance wght=500`、`box wght=500`、`outline 48px wght=500`、`HVAR item delta cached` に退行がないこと。
- A3: 計数アロケータテストで `Location::new` の確保数および `gvar::shared_hb`/`shared_ft` 内のタプル毎 `Vec` 確保が消滅していることを確認すること。
- A4: `scripts/check-deps.sh` が通ること（`sofel-font` が `!unsafe` なしのまま通過すること）。

## テスト設計

- `adr0248_i1_i2_unprepared_and_prepared_location_match_all_queries`: RobotoFlex、SourceSerifVariable、AdobeVFPrototype 等で、未準備、`Hvar` 単独準備、`prepare` 全準備の 3 状態の `Location` について、`advance`、`v_advance`、`item_delta::<HbF32>`/`HbF64`/`Ft`、`apply_gvar_*`、CFF2 ブレンド結果がすべて一致することを検証する（`crates/sofel-font/tests/var.rs`）。
- `adr0248_i3_gvar_shared_scalars_direct_tuple_no_inner_allocs`: `Tuple` 直接走査による `shared_hb`/`shared_ft` が複雑な共有タプルや軸順や中間座標を含むテーブルで元とビット一致し、出力結果 1 本（2 本）以外のヒープ確保が発生しないことを計数アロケータで検証する（`crates/sofel-font/tests/var.rs`）。
- `adr0248_i4_foreign_font_and_idempotent_prepare`: 準備済み `Location` の別コピーフォント適用、`Location::prepare_store` の再呼び出し、および `!supplied` / ゼロ座標の境界で安全かつ同一結果を検証する（`crates/sofel-font/tests/var.rs`）。

## トレードオフ

`Location::new` を座標専用化して `Location::prepare*`（および `GlyphScratch`/`Outlines` でのキャッシュ）に分けると、もし既存コードが `Location::new` だけを呼んでそのまま何千ものグリフを直接 `Instance::item_delta` へ回し、かつスクラッチや `prepare` を使わない場合には `OnTheFly` が動く分だけ遅くなる可能性がある。
代替案として `sofel-font` へ `unsafe` を導入し `AtomicPtr` による遅延スロット（[tt_prepared.rs](../../crates/sofel-outline/src/tt_prepared.rs) 相当）を `Location` に組み込む方法もあるが、`scripts/tests/test-check-deps.sh` が強制する `#![forbid(unsafe_code)]`（`ADR 0169 I2`）とフォント読み込みクレートの無安全性保証を壊す代償が大きい。
したがって、安全コードと [ADR 0003](0003-crate-layers.md) の明示的準備やスクラッチ契約の範囲で、単発の `Location::new` を 100 倍前後高速化しつつ、ループ経路に `prepare` とスクラッチキャッシュを整える本案が最も堅実である。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [docs/benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md](../benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md)
- [crates/sofel-font/src/var.rs](../../crates/sofel-font/src/var.rs)
- [crates/sofel-font/src/var/gvar.rs](../../crates/sofel-font/src/var/gvar.rs)
- [ADR 0003: クレート階層と不変設計](0003-crate-layers.md)
- [ADR 0030: 変化量の評価の修正（丸めの順序とキャッシュの同一性）](0030-variation-evaluation-corrections.md)
- [ADR 0169: 明示的 SIMD のための限定的な unsafe](0169-limited-unsafe-for-explicit-simd.md)
