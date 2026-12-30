# ADR 0262: 配布アーカイブに、Brotli の辞書と Rust の標準ライブラリのライセンス文書を入れる

Status: accepted-pending

## 文脈

sofel の配布アーカイブは、`LICENSE` と `THIRD_PARTY_NOTICES.md` を持つ。
流用したコードとデータの表示は、後者に集めると決めている（[ADR 0002](0002-license-and-reuse.md)）。
ところが、組み込んだものの二つが、ここから漏れている。

ktav と golem は、sofel の `THIRD_PARTY_NOTICES.md` を自分の配布物に写す。
ここでの漏れは、その利用者にも伝わる。

## 調査した事項

main のコミット [f3cda04](https://github.com/tett23/sofel/tree/f3cda04e) と、公開済みの v1.0.0-rc6 の macOS のアーカイブで確かめた（2026-12-30）。

- `sofel-brotli` は、Brotli の辞書のデータを組み込む。元の表示は Dropbox, Inc. の BSD-3-Clause で、[`src/dictionary/LICENSE`](https://github.com/tett23/sofel/blob/f3cda04e/crates/sofel-brotli/src/dictionary/LICENSE) にある。バイナリの配布にも、著作権表示と条件文を添えるよう求めている。
- `THIRD_PARTY_NOTICES.md` に、この表示は無い。`sofel-brotli` の `Cargo.toml` の `license` も `MIT` だけである。
- 公開済みの `sofel` の実行ファイルには、辞書の文字列が入っている。
- リポジトリの `crates/` の下で、ライセンスの文書を自分で持つのは、この一つだけである。
- 配布する実行ファイルとライブラリには、Rust の標準ライブラリが入る。その表示は、ツールチェーンの `share/doc/rust/COPYRIGHT-library.html` にあるが、アーカイブには無い。
- `sofel-cli` と `sofel-capi` は、crates.io のクレートに依存しない。
- WASI 版のアーカイブが持つのは静的ライブラリだけで、wasi-libc は入らない。利用者がリンクするときに加わる。

## 実装すること

### 1. Brotli の辞書の表示

`THIRD_PARTY_NOTICES.md` に「Brotli dictionary」の節を足し、組み込んだファイルの名前、取得元、ライセンスの全文を書く。
`sofel-brotli` の `license` を `MIT AND BSD-3-Clause` に直す。
`src/dictionary/LICENSE` は、crate の中に残す。

### 2. 漏れを見つける検査

`scripts/check-notices.sh` を足し、通常の CI で動かす。
`crates/` の下にある `LICENSE`、`COPYING`、`NOTICE` で始まるファイルの全文が、`THIRD_PARTY_NOTICES.md` にあることを確かめる。
比べるときは、空白と改行の並びを一つの空白とみなす。
無ければ、ファイルのパスを出して終了コード 1 で止まる。

この検査が見つけるのは、crate の中に文書を置いたのに、写し忘れたものに限る。
文書を置かずに流用したコードは、[ADR 0002](0002-license-and-reuse.md) のとおりレビューで見る。

### 3. Rust の標準ライブラリの文書

`scripts/release-package.sh` は、`COPYRIGHT-library.html` をアーカイブの `THIRD_PARTY_LICENSES/rust/` に入れる。
ツールチェーンに文書が無ければ、アーカイブを作らずに止まる。
展開した後の検査で、元の文書と一致することを確かめる。

`THIRD_PARTY_NOTICES.md` の始まりに、標準ライブラリの表示がこの場所にあることを書く。

仕様書の配布の節を、同じ変更で直す。

## 実装しないこと

- 公開済みのアーカイブを差し替えること。
- `THIRD_PARTY_NOTICES.md` を、流用元ごとのファイルに分けること。ktav と golem がこの名前で写している。
- テストの道具だけが使うもの（参照実装、テストのフォント）の表示を、配布物から分けること。
- wasi-libc の文書を入れること。配布物に入っていない。

## 不変条件

- I1: `crates/` の下のライセンスの文書は、どれも全文が `THIRD_PARTY_NOTICES.md` にある。
- I2: 配布するどのアーカイブも、`LICENSE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES/rust/COPYRIGHT-library.html` を持ち、元のファイルとバイト単位で一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 今の `crates/` と、辞書の節を足した文書 | 成功 | I1 |
| 辞書の節の無い文書 | 終了コード 1、`crates/sofel-brotli/src/dictionary/LICENSE` を出す | I1 |
| 改行の位置だけが違う写し | 成功 | I1 |
| 条件文が一語だけ違う写し | 終了コード 1 | I1 |
| 新しい crate が `COPYING` を持ち、写しが無い | 終了コード 1、パスを出す | I1 |
| ライセンスの文書を持つ crate が一つも無い | 成功 | I1 |
| `COPYRIGHT-library.html` の無いツールチェーン | アーカイブを作らずに失敗 | I2 |

## 受けいれ条件

- A1: 通常の CI で `scripts/check-notices.sh` が成功する。
- A2: 手動で動かした配布のワークフローで、三つのアーカイブが I2 を満たす。タグの無い実行は公開に進まない。
- A3: ktav と golem が sofel の版を上げた後、Dropbox の表示がそれぞれの配布物に入る。

## テスト設計

I1 は、`scripts/tests/test-adr0262-i1-notices.sh` で、小さな偽のリポジトリに対して表の行ごとに確かめる。
検査を先に書き、今の `THIRD_PARTY_NOTICES.md` で失敗することを確かめてから、節を足す。
I2 は、`scripts/release-package.sh` の展開した後の検査で確かめる。
A3 は、それぞれのリポジトリで版を上げるときに確かめる。

## トレードオフ

- 標準ライブラリの文書は、展開すると 1.5 MB ある。圧縮すると約 44 KB になる。
  要る部分だけを抜き出す案は、版ごとに中身を確かめる手間が要るので採らない。
- 全文を比べるので、`THIRD_PARTY_NOTICES.md` の側で文面を整えると検査が失敗する。
  ライセンスの文は元のまま載せるものなので、この失敗は望ましい。

## 参考文献

- [ADR 0002](0002-license-and-reuse.md)
- [tett23/ktav ADR 0092: 配布アーカイブに、組み込んだ第三者のライセンス文書を入れる](https://github.com/tett23/ktav/blob/main/docs/adr/0092-ship-third-party-licenses-with-the-cli.md)
