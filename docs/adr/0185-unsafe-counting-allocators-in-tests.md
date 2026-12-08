# ADR 0185: 確保を数えるアロケータのために、テストのターゲットに限って unsafe を許す（[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) の修正）

Status: accepted-pending

## 文脈

[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の I5 と、[ADR 0181](0181-bound-ot-svg-documents.md) の I3 と I4 は、一回の読み込みや描画の確保の上限を不変条件にしている。
二つの ADR のテスト設計は、確保を数えるアロケータをテストのバイナリに置いて、この上限を確かめると決めた（`0179:185-186`、`0181:153-154`）。
しかし、Rust でグローバルなアロケータを置くには `unsafe impl GlobalAlloc` が要る。
[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) は、`sofel-simd` の外のクレートで `unsafe` を使うことを実装しないことに挙げた（`0169:68`）。
そのため、二つの ADR のテストは、今の決まりのままでは書けない。

メンテナーは、テストのターゲットに限って `unsafe` を許すと決めた（2026-12-08）。
この ADR は、その範囲と形を決める。

## 調査した事項

調べたのは main の `2981b225` である。

- ワークスペースの `Cargo.toml` の `[workspace.lints.rust]` は `unsafe_code = "forbid"` とする。
  `[lints] workspace = true` のクレートでは、テストを含むすべてのターゲットに、コマンドラインの `-F unsafe_code` がかかり、ソースの `#![allow(unsafe_code)]` では緩められない。
  `rustc -F unsafe_code` に、`#![allow(unsafe_code)]` と `unsafe impl GlobalAlloc` を持つファイルを渡すと、`error[E0453]: allow(unsafe_code) incompatible with previous forbid` になる。
  `-D unsafe_code` では通る。
- ワークスペースの clippy の lints は、`indexing_slicing`、`arithmetic_side_effects`、`unwrap_used`、`expect_used`、`panic`、`cast_possible_truncation`、`cast_possible_wrap`、`cast_sign_loss` の八つで、どれも `deny` である。
- `scripts/deps.txt` の `!unsafe` の行は、`sofel-capi`、`sofel-outline`、`sofel-simd` を挙げる（`scripts/deps.txt:111-115`）。
  `sofel-capi` の統合テストは、C の ABI を呼ぶために、すでに `unsafe` を使う（`crates/sofel-capi/tests/container.rs:36` など）。
- `sofel-outline` は、[ADR 0144](0144-cache-native-truetype-size-preparation.md) の `unsafe` のために、ワークスペースの lints を使わない（`crates/sofel-outline/Cargo.toml:14-29`）。
  `[lints.rust]` には `unsafe_code = "deny"` と `unsafe_op_in_unsafe_fn = "deny"` を置き、`[lints.clippy]` には、ワークスペースの八つに `undocumented_unsafe_blocks` と `missing_safety_doc` を足したものを置く。
- `sofel-color` は `[lints] workspace = true` で（`crates/sofel-color/Cargo.toml:15-16`）、ライブラリの根に `#![forbid(unsafe_code)]` を持つ（`crates/sofel-color/src/lib.rs:43`）。
  `scripts/deps.txt` は `sofel-color` を `!no_std` とする（`:130`）。
- `scripts/check-deps.sh` は、`!unsafe` の無いクレートについて、ワークスペースの lints で禁じているか、ライブラリとバイナリのターゲットの根に `#![forbid(unsafe_code)]` があるかを確かめる（`scripts/check-deps.sh:64-91`）。
  `!unsafe` のクレートは、この検査から外れる（`:76`）。
  テストのターゲットは確かめない。
- リポジトリに、確保を数えるアロケータは無い（`rg -l GlobalAlloc crates tools` の結果が空）。
  `#![allow(unsafe_code)]` を持つファイルは、`crates/sofel-outline/src/lib.rs` だけである（`rg -l 'allow\(unsafe_code\)' crates tools bench fuzz`）。
- `crates/*/tests` のファイルのうち語の `unsafe` を含むものは 11 個で、7 個は `sofel-capi` の `unsafe` のブロック、4 個は `--unsafe-to-concat` などの文字列である（`rg -l '\bunsafe\b' crates/*/tests`）。

## 実装すること

- 確保を数えるアロケータを、統合テストのファイル（`crates/<クレート>/tests/*.rs`。下のディレクトリは含めない）に限って置いてよい。
  そのファイルの `unsafe` は、`std::alloc::System` に処理を渡し、確保の量を数えるだけの `GlobalAlloc` の実装に限る。
  この限りは、レビューの読みで確かめる。
- このアロケータを置くファイルは、次のとおりにする。
  - 先頭に `#![allow(unsafe_code)]` を置く。
  - 各 `unsafe` のブロックと `unsafe impl` に、`// SAFETY:` の注記を付ける。
  - グローバルなアロケータはテストのバイナリ全体にかかるので、確保の上限を確かめるテストのための新しいファイルにし、ほかのテストを置かない。
  - `cargo test` は一つのバイナリのテストを並行に動かすので、確保を数えるテストはファイルに一つとするか、数えるのをスレッドごとにする。
  - 数える値の足し算は、`checked_add` か `saturating_add` で書き、ワークスペースの clippy の lints を通す。
- このアロケータを置くクレートは、ワークスペースの lints を使わず、`sofel-outline` と同じ `[lints.rust]` と `[lints.clippy]` を置く。
  つまり、`[lints.rust]` に `unsafe_code = "deny"` と `unsafe_op_in_unsafe_fn = "deny"` を、`[lints.clippy]` にワークスペースの八つと `undocumented_unsafe_blocks = "deny"` と `missing_safety_doc = "deny"` を置く。
  ライブラリとバイナリの根の `#![forbid(unsafe_code)]` は残す。
- 今この形にするのは、[ADR 0181](0181-bound-ot-svg-documents.md) のための `sofel-color` である。
  `sofel-outline` は今の lints のままで、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) のテストを `crates/sofel-outline/tests/` の新しいファイルに置ける。
- `scripts/check-deps.sh` に、次の検査を足す。
  `crates/*/tests/*.rs` のうち `#![allow(unsafe_code)]` を含むファイルは、`GlobalAlloc` と `std::alloc::System` を含まなければならない。
  含まないときは、ファイルの名前を出して誤りで終わる。
  目印を語の `unsafe` でなく `#![allow(unsafe_code)]` にするのは、`unsafe_code = "deny"` の下では、この許可の無いファイルの `unsafe` がコンパイルで落ちるためである。
  `sofel-capi` は `unsafe_code` を `forbid` にしないクレートで、テストに許可を書かずに `unsafe` を使うので、この検査に掛からない。
- `docs/specifications/verification.md` に、テストの確保を数えるアロケータと、その範囲を書く。

## 実装しないこと

- ライブラリとバイナリのターゲットで `unsafe` を許すこと。
- 単体テスト（`#[cfg(test)]` のモジュール）で `unsafe` を許すこと。
  単体テストはライブラリのターゲットと同じクレートでコンパイルされ、根の `#![forbid(unsafe_code)]` を緩められないためである。
- 確保を数えるアロケータを共有するクレートを足すこと。
  アロケータは数十行で、置くファイルは二つなので、それぞれのファイルに書く。
- 確保の量を数える外部の依存（`stats_alloc` など）を足すこと。

## 不変条件

- I1: `!unsafe` の無いクレートのライブラリとバイナリのターゲットは、どれも `unsafe` を使えない（`scripts/check-deps.sh` が通る）。
- I2: `crates/*/tests/*.rs` のうち `#![allow(unsafe_code)]` を含むファイルは、どれも `GlobalAlloc` と `std::alloc::System` を含む（`scripts/check-deps.sh` が通る）。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 今のリポジトリ | `check-deps.sh` が通る | I1, I2 |
| `sofel-color` を上の lints の形にし、根の `#![forbid(unsafe_code)]` を残したもの | `check-deps.sh` が通る | I1 |
| 二行目の状態から、`sofel-color` の根の `#![forbid(unsafe_code)]` を消したもの | `check-deps.sh` が誤りで終わる | I1 |
| `crates/sofel-color/tests/` に、`#![allow(unsafe_code)]` を持ち `GlobalAlloc` を持たないファイルを足したもの | `check-deps.sh` が誤りで終わる | I2 |

## 受けいれ条件

- A1: `scripts/check-deps.sh` が、今のリポジトリと、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) と [ADR 0181](0181-bound-ot-svg-documents.md) の実装の後のリポジトリで通る。
- A2: 境界の表の三行目と四行目の入力で、`scripts/check-deps.sh` が誤りで終わることを、手で確かめる。
  コマンドと出力を、実装のプルリクエストに書く。
- A3: `cargo clippy` を CI と同じ設定で動かし、`sofel-color` と `sofel-outline` のテストのターゲットが通る。

## テスト設計

- I1 と I2 は、`scripts/check-deps.sh` で確かめる（CI の既存のジョブで動く）。
- A2 は、作業ツリーで境界の入力を作って `sh scripts/check-deps.sh` を動かし、終わった後に変更を戻す。
- 「`GlobalAlloc` の実装に限る」は検査で確かめられないので、レビューで読む。

## トレードオフ

- テストのターゲットに `unsafe` が入るので、テストのコードも `unsafe` の読みの対象になる。
  範囲を `GlobalAlloc` の実装に限り、置くファイルを検査で確かめることで、読む量を抑える。
- `sofel-color` は、ワークスペースの clippy の lints を写すので、ワークスペースの lints を変えるときに、写しも変える必要がある。
  `sofel-outline` も同じ形なので、手間の種類は今と変わらない。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0015](0015-c-abi.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)、[ADR 0169](0169-limited-unsafe-for-explicit-simd.md)、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)、[ADR 0181](0181-bound-ot-svg-documents.md)
- Rust, `std::alloc::GlobalAlloc`: https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html
