# ADR 0409: 配布するバイナリを fat LTO、codegen-units=1、panic=abort でビルドする

Status: accepted-pending

## 文脈

sofel が配布するバイナリは、Cargo の `release` の既定の設定でビルドしている。
既定の設定はビルドの時間を優先し、クレートの境をまたぐ最適化を限る。
sofel は 30 個のクレートに分かれているので、小さな関数の呼び出しがクレートの境を多くまたぐ。

目標は、同じフォントと同じ入力に対する sofel の CPU サイクル数を、HarfBuzz と FreeType の半分以下にすることである。
この ADR は、コードを変えずに効く、ビルドの設定を決める。
試行の枝 `poc/hb-ft-2x`（`b49581cc`）は、main にマージせず Codex の作業の参考に残すと、指示者が 2026-12-30 に決めた。

「LTO」は、リンクのときに全部のクレートをまとめて最適化すること（link-time optimization）を指す。
「配布物」は、[ADR 0132](0132-publish-tagged-github-releases.md) が決める、タグから GitHub に公開するアーカイブを指す。
CLI の実行ファイルと、C ABI の静的ライブラリと動的ライブラリが入る。

## 調査した事項

`f3cda04e` の設定は次のとおりである。

- ルートの `Cargo.toml` に `[profile.*]` の節は無い。`.cargo/config.toml` も無い。
- `bench/Cargo.toml` の `[profile.release]` は `debug = "line-tables-only"` だけを持つ。
- `scripts/release-package.sh` は、`cargo build --locked --release` と `cargo rustc --locked --release` で配布物をビルドし、`target/<ターゲット>/release` から集める。

二つのビルドの差は、枝の [2026-12-29 の計測の記録](../audits/2026-12-29-hb-ft-2x-baseline.md)にある。
同じコード（`f3cda04e`）を、既定の設定と、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort` を付けた設定で測った。

- sofel のサイクルは、387 項目の幾何平均で 0.892 倍になった（同じ記録の `base.tsv` と `lto.tsv` からの計算）。
- HB か FT との比が 0.50 以下のものは、410 個の比較のうち 64 個から 84 個に増えた。

この値は、Apple M1 Max、macOS 27.0、`rustc` 1.99.1 で測った。
二つのビルドは別の時刻に測ったので、機械の混み具合の違いを含みうる。
三つの設定のそれぞれの効果は分けて測っていない。

二つのビルドの全項目の値は、[2026-12-29 の計測の記録](../audits/2026-12-29-hb-ft-2x-baseline.md)にある。
[2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)は、変更の前と後の両方をこの設定でビルドしたもので、コードの変更の効果を示す。

C ABI の関数は、今も panic を C に伝えない。
`crates/sofel-capi/src/lib.rs` は、panic が `extern "C"` の境でプロセスを止めると書いている。
`crates/` の Rust のコードに、`catch_unwind` の利用は無い。

## 実装すること

- ルートの `Cargo.toml` に、`release` を継ぐ `dist` という設定を足す。

```toml
[profile.dist]
inherits = "release"
lto = "fat"
codegen-units = 1
panic = "abort"
```

- `scripts/release-package.sh` のビルドを、`--release` から `--profile dist` に変え、集める場所を `target/<ターゲット>/dist` に変える。対象は、CLI、動的ライブラリ、静的ライブラリの全部と、配布する 3 つのターゲットの全部である。
- 仕様書とリリースの手順に、配布物の設定を書く。

## 実装しないこと

- `[profile.release]` を変えること。試験、変換の道具、比較の計測が `--release` を使い、CI のビルドの時間が延びるためである。延びる量は計測していない。
- `bench/Cargo.toml` の既定の設定を変えること。2 倍の計測で LTO を使うときは、環境変数で指定する。
- `target-cpu` や、計測の結果を使う最適化（PGO）を使うこと。

## 効く範囲

この設定は、sofel の Rust のクレートを依存として使う側には効かない。
Cargo は、ビルドするワークスペースのルートの設定だけを使い、依存の側の `[profile.*]` を読まないためである。
Rust から使う側が同じ速さを得るには、使う側の `Cargo.toml` に同じ設定を書く。

配布物の C ABI のライブラリは、sofel の中が最適化された形で渡る。
ただし、使う側のコードと sofel の間の LTO は行わない。

## 不変条件

なし。
設定の値だけを決め、入力に対する結果を変えないためである。
結果が変わらないことは、受けいれ条件の A1 で確かめる。

## 受けいれ条件

- A1: `dist` でビルドした実行ファイルで、`sofel-bench --once` の照合と、`scripts/release-package.sh` の中の検査が通る。前者は `bench/` が別のワークスペースなので、環境変数で同じ設定を付けて行う。
- A2: 配布する 3 つのターゲットのビルドが、リリースの workflow で通る。
- A3: 配布物の大きさとビルドの時間を、変更の前後で記録する。どちらも、この ADR を書いた時点では計測していない。

## テスト設計

- A1 と A2: 新しい試験は足さない。`release-package.sh` の既存の検査（ヘッダーと許諾の照合、実行ファイルの有無、C からのリンク）を使う。
- 照合に使う既存の試験の `shape_hash` と `outline_hash` は、`release` の設定で動く。`dist` で同じ値になることは、`sofel-bench --once` で代える。

## 届かなかった項目

- この設定だけでは、2 倍に届かない。410 個の比較のうち、326 個が 0.50 を超えたまま残る。

## トレードオフ

- 配布物のビルドの時間とメモリが増える。LTO が全部のクレートを一度に扱うためである。量は計測していない。
- CLI が panic したとき、終了コード 101 ではなく、シグナル（SIGABRT）で終わる（動かして確かめてはいない）。panic の後の片付け（`Drop`）は動かない。
- 開発者が `--release` で測る速さと、配布物の速さが違う。性能の記録には、どちらの設定かを書く必要がある。
- x86_64 と wasm32 では、この設定の速さを計測していない。

## 参考文献

- [ADR 0013](0013-benchmark-harness.md)
- [ADR 0132](0132-publish-tagged-github-releases.md)
- [ADR 0187](0187-compare-benchmarks-on-ci-arm-runner.md)
- [Cargo の profile の説明](https://doc.rust-lang.org/cargo/reference/profiles.html)（2026-12-30 に取得）
