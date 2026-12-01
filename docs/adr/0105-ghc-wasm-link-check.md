# ADR 0105: GHC の wasm のツールチェーンで C ABI をリンクできることを CI で確かめる

Status: accepted-pending

## 文脈

Golem は、wasm の版を GHC の wasm のバックエンドでビルドする。
sofel を Golem に組みこむには、sofel の C ABI（`sofel-capi`）の静的ライブラリを、GHC の wasm のツールチェーンでリンクできなければならない。
2026-12-02 の調査では、これを確かめられなかった。
手元の macOS には、GHC の wasm のツールチェーンが無く、Golem のツールチェーンの取得のスクリプトは x86-64 の Linux だけを受け付けるからである。

sofel の CI は、wasi-sdk の clang で C のプログラムとリンクできることを確かめている。
しかし、GHC の wasm のツールチェーンは、自分の版の wasi-sdk と、自分のリンクの設定を持つ。
この ADR は、GHC の wasm のツールチェーンでのリンクと実行を、sofel の CI で確かめることを決める。

## 調査した事項

- Golem の `scripts/fetch-ghc-wasm.sh:56-59` は、`uname` が `Linux-x86_64` でなければ失敗する。
- 同じスクリプトは、ghc-wasm-meta のコミット `8079eb96bbc63823d99ad8acaff0765532625474` を固定し（`:34`）、GHC の wasm の 9.10 の版を `ghc-wasm-bindists` の `20260731T193144` から取る（`:37-39`）。SHA-256 も書いてある。
- Golem の CI は、`ubuntu-24.04` の `wasm` のジョブで、この GHC で Golem をビルドし、Node の WASI で確かめる（Golem `.github/workflows/ci.yml:900-912`）。
- sofel の `scripts/test-capi.sh` の `wasm` の手順（`:83-92`）は、`sofel-capi` を `wasm32-wasip1` の静的ライブラリにビルドし、wasi-sdk の clang で C のテストとリンクし、wasmtime で走らせる。リンクに setjmp のライブラリも C++ の実行時ライブラリも要らないことも確かめる（`:11-12`）。2026-12-02 に、手元で `WASMTIME=<wasmtime 50.0.1> sh scripts/test-capi.sh wasm` が `ok: sofel C ABI` で通った（調査のエージェントの報告）。
- 手元の macOS（aarch64）には、`wasm32-wasi-ghc`、`wasm32-wasi-cabal`、`wasm-ld` が無かった（同じ報告）。

## 実装すること

- `tools/ghc-wasm-link/` に、Haskell の小さなプログラムと、それをビルドして走らせるスクリプトを置く。
  - プログラムは、FFI で `sofel_font_create`、`sofel_font_units_per_em`、`sofel_font_nominal_glyph`、`sofel_buffer_create` から `sofel_buffer_glyphs` までの1回のシェーピング、`sofel_subset` を呼び、結果を標準出力に書く。フォントは、[ADR 0007](0007-sfnt-read-foundation.md) の組み立て方で作ったバイト列を、ソースに埋めこむ。
  - スクリプトは、`sofel-capi` を `wasm32-wasip1` の静的ライブラリにビルドし、GHC の wasm のツールチェーンでプログラムとリンクし、wasmtime で走らせ、出力を期待の値と比べる。
- ツールチェーンは、Golem と同じ ghc-wasm-meta のコミットと bindist を、SHA-256 を確かめて取る。版は `tools/ghc-wasm-link/` の中に書き、Golem の版を上げたら同じく上げる。
- CI に、`ubuntu-24.04` で動くジョブを足す。
  - 動かすのは、`crates/sofel-capi/`、`tools/ghc-wasm-link/`、`Cargo.lock`、`rust-toolchain.toml` を変えたプルリクエストと、`main` への push である。
  - ツールチェーンは、版を鍵にしてキャッシュする。
- `docs/specifications.md` の C ABI の節と、`docs/api.md` の wasm の節に、GHC の wasm で確かめていることを書く。

## 実装しないこと

- Golem のビルドの設定（`cabal.project.wasm` のリンクのオプションなど）を写すこと。この ADR は、GHC の wasm のツールチェーンでリンクし動くことだけを確かめる。Golem に組みこんだときのビルドは、Golem のリポジトリで確かめる。
- macOS での GHC の wasm のツールチェーン。
- GHC のネイティブのバックエンドでのリンク。

## 不変条件

- I1: CI の `ubuntu-24.04` で、固定した GHC の wasm のツールチェーンは、`sofel-capi` の `wasm32-wasip1` の静的ライブラリと `tools/ghc-wasm-link/` のプログラムを、追加のライブラリ（setjmp、C++ の実行時ライブラリ）なしでリンクできる。
- I2: リンクしたプログラムを wasmtime で走らせた出力は、同じプログラムの期待の値と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| いまの `sofel-capi` | リンクでき、出力が期待と等しい | I1, I2 |
| `sofel-capi` の静的ライブラリを渡さずにリンクする | リンクが失敗する（スクリプトが、検査が働いていることを確かめる） | I1 |
| 期待の値の1つを変えた写し | 比べる手順が失敗する | I2 |

## テスト設計

- I1、I2：上のスクリプトを CI で走らせる。名前に `ADR 0105 I1` と `ADR 0105 I2` を含む手順にする。
- 実装のまえに、スクリプトを足し、`sofel-capi` を渡さない形で走らせて、リンクが失敗することを確かめる。
- 表の2行目と3行目は、`scripts/tests/` のテストとして、スクリプトに手を加えた写しで確かめる（ツールチェーンの要るテストなので、同じ CI のジョブで走らせる）。

## トレードオフ

- GHC の wasm のツールチェーンは大きく、取得とキャッシュの分だけ CI の時間と容量が増える。動かすのを、C ABI に関わる変更と `main` への push に限る。
- Golem の版を sofel に写すので、Golem が版を上げるたびに、sofel の版も上げる手間がある。代わりに、Golem が使うのと同じツールチェーンでリンクを確かめられる。

## 参考文献

- [ADR 0004](0004-wasm-and-no-std.md)、[ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0015](0015-c-abi.md)
- Golem `scripts/fetch-ghc-wasm.sh`、`.github/workflows/ci.yml`（`main` `867bb1e1`）
- ghc-wasm-meta（https://gitlab.haskell.org/haskell-wasm/ghc-wasm-meta）
