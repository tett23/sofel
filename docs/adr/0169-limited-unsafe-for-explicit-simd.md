# ADR 0169: 明示的な SIMD の命令のために、unsafe を一つのクレートに限って許す（[ADR 0003](0003-crate-layers.md)の修正）

Status: superseded [{"part":"実装しないこと（`sofel-simd` の外のクレートで `unsafe` を使うこと）","by":["docs/adr/0185-unsafe-counting-allocators-in-tests.md"]}]

## 文脈

[ADR 0003](0003-crate-layers.md) は、ライブラリのクレートを `#![forbid(unsafe_code)]` とし、`unsafe` は計測の結果を添えた ADR で範囲を限って許すと決めた。
[ADR 0004](0004-wasm-and-no-std.md) は、SIMD はまずスカラーの実装を書き、計測で必要と示せた箇所だけ足し、スカラーの実装を残すと決めた。

[SIMD の調査](../research/2026-12-07-simd-opportunities.md)は、CRC-32 や行ごとの累積和のように、`unsafe` を使わない書きかえでは自動ベクトル化に限りがある処理を挙げた。
メンテナーは、SIMD のための `unsafe` を解禁すると決めた（2026-12-07）。

この ADR は、明示的な SIMD の命令（`core::arch`）を使う `unsafe` を、一つのクレートに限って許す枠組みと、各命令を取り込む条件を決める。

## 調査した事項

調べたのは main の `1be40c00`（2026-12-07）と、[SIMD の調査](../research/2026-12-07-simd-opportunities.md) である。

- ワークスペースの `Cargo.toml` は `unsafe_code = "forbid"` とする（`Cargo.toml:16`）。
  `unsafe` を許すクレートは、`scripts/deps.txt` の `!unsafe` の行で決まり、今は `sofel-capi` だけである（`scripts/deps.txt:101`）。
  `scripts/check-deps.sh` は、`!unsafe` の無いクレートに `#![forbid(unsafe_code)]` を求める。
- ライブラリのクレートは `#![no_std]` なので（[ADR 0004](0004-wasm-and-no-std.md)）、実行時に CPU の機能を調べる `std::arch::is_*_feature_detected!` は使えない。
  `core::simd` は nightly だけにあり、stable のツールチェーンを使う方針（`docs/adr/0003-crate-layers.md:86`）に合わない。
- `aarch64` では NEON が、`x86_64` では SSE2 が、ターゲットの既定で有効である。
  `wasm32` の simd128 は、`-C target-feature=+simd128` を付けなければ有効にならない。CI の `wasm32-unknown-unknown` と `wasm32-wasip1` のジョブ（`.github/workflows/ci.yml:433-438`）は、これを付けていない（`ci.yml` に `simd128` と `target-feature` は無い）。
- HarfBuzz との一致は、IEEE 754 の `f32` を FMA で融合せずに計算することに頼る（[ADR 0026](0026-harfbuzz-rounding.md)、[ADR 0029](0029-variation-deltas.md)）。
- 調査は、明示的な命令の候補として、CRC-32（PMULL、PCLMULQDQ）と、`PaintMask` の行ごとの累積和を挙げた。どちらも実行速度は測っていない。

## 実装すること

### クレート

- 新しいクレート `sofel-simd` を足し、`scripts/deps.txt` に `!unsafe sofel-simd`、`!no_std sofel-simd`、`!no_alloc sofel-simd` を書く。
  `sofel-simd` は、ほかのクレートに依存しない。
  `sofel-simd` に依存してよいクレートは、`sofel-inflate`、`sofel-png`、`sofel-raster`、`sofel-bitmap`、`sofel-glyph-render` とし、依存の辺を `scripts/deps.txt` に書く。
  ほかのクレートが依存するときは、命令を取り込むプルリクエストで辺を足し、理由を書く。
- ほかのライブラリのクレートは、これまでどおり `#![forbid(unsafe_code)]` とする。
- `sofel-simd` は、`unsafe` を使う関数を外に出さず、安全な関数（slice を受けとり、結果を返す関数）だけを公開する。
  各関数は、同じ結果を返すスカラーの実装を持つ。
- 命令の選び方は、コンパイル時の `cfg(target_arch)` と `cfg(target_feature)` で決める。実行時には調べない。
  ターゲットに命令が無ければ、スカラーの実装を使う。
- 浮動小数点の関数は、FMA の融合と加算の順の変更をしない。

### 取り込む条件

- 命令の実装は、関数ごとのプルリクエストで足す。
  プルリクエストは、同じランナーで、[ADR 0168](0168-autovectorize-pixel-loops.md) の書きかえの後のスカラーの実装と、命令の実装を交互に測った記録を添える。
  ネイティブか wasm のどちらでも対象が短くならない命令は、取り込まない。
- これは、[ADR 0003](0003-crate-layers.md) の「計測の結果を添えたADRで、範囲を限って許す」を、「`sofel-simd` の中で、関数ごとのプルリクエストに計測の記録を添えて許す」と読みかえる。

### wasm の simd128

- CI に、`-C target-feature=+simd128` を付けた `wasm32-wasip1` のテストのジョブを足す。
  付けないジョブも残し、両方でスカラーの実装と命令の実装の結果が等しいことを確かめる。
- 配布する wasm のビルドに simd128 を付けるかは、命令を取り込むプルリクエストで、対象の実行環境の対応と計測を添えて決める。

### ADRのステータス

`sofel-simd` を足すプルリクエストで、[ADR 0003](0003-crate-layers.md) のステータスの行の変更の配列に、次の2つを足す。

- `{"part":"コードの方針（unsafe）","by":["docs/adr/0169-limited-unsafe-for-explicit-simd.md"]}`
- `{"part":"ワークスペースとクレート（sofel-simd の追加）","by":["docs/adr/0169-limited-unsafe-for-explicit-simd.md"]}`

この ADR は、採択のプルリクエストで `accepted-pending` とし、`sofel-simd` を足すプルリクエストで `accepted` とする。

## 実装しないこと

- `sofel-simd` の外のクレートで `unsafe` を使うこと（[ADR 0144](0144-cache-native-truetype-size-preparation.md) の、準備の値を公開するための `unsafe` は別の決定である）。
- 実行時の CPU の機能の判定。
- `core::simd`（nightly）。
- 結果がスカラーの実装と違う命令（近似の逆数など）。

## 不変条件

- I1: `sofel-simd` の各関数は、すべての入力で、スカラーの実装と同じ結果を返す。
- I2: `scripts/deps.txt` に `!unsafe` の行の無いライブラリのクレートは、`#![forbid(unsafe_code)]` を持つ。この ADR が足す `!unsafe` の行は `sofel-simd` だけである。
- I3: `sofel-simd` の公開の関数は、`unsafe fn` でない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 長さ0、1、命令の幅ちょうど、幅より1長い slice | スカラーの実装と同じ結果 | I1 |
| 境界にそろっていない slice（先頭を1バイトずらしたもの） | スカラーの実装と同じ結果 | I1 |
| simd128 の有無の両方の `wasm32-wasip1` | スカラーの実装と同じ結果 | I1 |
| `sofel-simd` の外のクレートに `unsafe` を足した写し | `check-deps.sh` が失敗する | I2 |

## 受けいれ条件

- A1: `sofel-simd` を足すプルリクエストで、`check-deps.sh` が通り、`aarch64`、`x86_64`、`wasm32-unknown-unknown`（simd128 の有無）でビルドできる。
- A2: 命令を取り込む各プルリクエストに、上の計測の記録がある。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。

- I1：関数ごとに、スカラーの実装と命令の実装を、表の入力と乱数の入力で比べるテスト（`adr0169_i1_...`）。simd128 の有無の両方の wasm で動かす。
- I2：`scripts/tests/test-check-deps.sh` に、`sofel-simd` の外に `unsafe` を足した写しが失敗する例を足す（名前の先頭に `ADR 0169 I2: ` を置く）。
- I3：公開の関数の一覧に `unsafe fn` が無いことを確かめるテスト（名前の先頭に `ADR 0169 I3: ` を置く）。

## トレードオフ

- `unsafe` の誤りは、型の検査で見つからない。範囲を一つのクレートと安全な関数の内側に限り、スカラーの実装との比較のテストで補う。
- ターゲットごとの命令の実装とスカラーの実装を、両方保つ手間がかかる。
- 実行時に CPU の機能を調べないので、ターゲットの既定より新しい命令（AVX2 など）は、ビルドの設定で有効にしないと使えない。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0004](0004-wasm-and-no-std.md)、[ADR 0006](0006-performance-measurement.md)、[ADR 0026](0026-harfbuzz-rounding.md)、[ADR 0029](0029-variation-deltas.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)、[ADR 0168](0168-autovectorize-pixel-loops.md)
- [SIMD の調査](../research/2026-12-07-simd-opportunities.md)
- 2026-12-07 のメンテナーの決定
