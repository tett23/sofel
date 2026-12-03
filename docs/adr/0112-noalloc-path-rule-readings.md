# ADR 0112: 確保しないモジュールの検査の決まりを実装に合わせ、`self::super::` の抜け道を塞ぐ（[ADR 0098](0098-allocation-free-validator-modules.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0098](0098-allocation-free-validator-modules.md) は、`sofel-type1` と `sofel-bitmapfont` の `src/noalloc/` が確保しないことを、名前と経路の検査で確かめると決めた。
検査は、`alloc` の名前を書かないことと、許す一覧の経路だけを書くことの2つである。

実装（PR #377）の `scripts/check-deps.sh` は、ADR の一覧より多くの経路を許し、ADR の一覧より多くの名前を拒む。
ADR の一覧のとおりでは、`u16::try_from` や `#[allow(clippy::...)]` のような、確保しない書き方まで拒むためである。
`docs/specifications.md` は実装の決まりを書いているが、ADR は書いていない。
また、調べると、実装の検査には、ディレクトリの外のモジュールを `self::super::` で持ちこめる抜け道があった。

この ADR は、実装の検査の決まりを ADR の決まりとし、抜け道を塞ぎ、変わった不変条件をこの ADR の番号で書きなおす。

## 調査した事項

調べたのは main の `be9a0637`（2026-12-03）である。

- [ADR 0098](0098-allocation-free-validator-modules.md) の許す経路は、`core::`、`crate::noalloc::`、`self::`、`super::`（`src/noalloc/` の中を指すものだけ）と、`deps.txt` の `!no_alloc` のクレートだけである（`docs/adr/0098-allocation-free-validator-modules.md:31`）。
  拒む名前は、`alloc::`、`Vec`、`Box`、`String`、`vec!`、`format!`、`.to_vec(`、`.to_string(`、`.to_owned(`、`.collect` である（`:30`）。
- `scripts/check-deps.sh:138-190` の検査は、ファイルごとに次のことをする。
  - `//` で始まる行と、行の中の空白と `//` より後を除いて読む（`:159`）。ブロック注釈（`/* */`）は除かない。
  - 拒む名前（`:160`）は、ADR の一覧に加えて、`Rc`、`Arc`、`extern crate` を含む。
  - `crate::` の後が `noalloc` でない経路を拒む（`:167-168`）。
  - ディレクトリの直下の `mod.rs` では、`super::` を拒む（`:169-171`）。どのファイルでも `super::super::` を拒む（`:172`）。どちらも、直前が `:` の `super::` は拾わない。
  - 経路の先頭に許す名前は、`core`、`self`、`super`、整数と浮動小数点数の型、`bool`、`char`、`str`、`clippy`、`rustdoc`、`!no_alloc` のクレート、ディレクトリの中のファイル名（拡張子を除いたもの）と、そのファイルの1行の `use` と `pub use` の行にある小文字の語のすべてである（`:153-157`、`:175-177`）。
  - `use` と `pub use` の行は、`core::`、`crate::`、`self::`、`super::`、`!no_alloc` のクレートで始まらなければ拒む（`:178-181`）。
  - 小文字の語と `::` からなる経路の先頭が、上の許す名前に無ければ拒む（`:182-183`）。
- 次の行は、どの検査にも拾われない。`self::super::` の `super` は直前が `:` なので `super::` の検査に拾われず、`self` は許す名前にある。
  - `printf 'use self::super::cipher;\n' | grep -oE '(^|[^:.[:alnum:]_])super::'` は何も出さず、終了の状態は1だった。
  - ディレクトリの直下の `mod.rs` の `self::super::` は、`src/noalloc/` の外のモジュールを指す。
- 2つのディレクトリで、ADR の一覧に無い先頭を持つ経路は、次のとおりだった（`src/noalloc/*.rs` の経路の先頭を数えた）。
  - 整数と浮動小数点数の型：`usize::`、`u32::`、`i32::`、`i64::` など。`sofel-bitmapfont` では、経路の大半を占める。
  - `use core::fmt;` が持ちこむ `fmt::`（`sofel-type1` で21か所、`sofel-bitmapfont` で3か所）。
  - 属性の `clippy::`（`crates/sofel-bitmapfont/src/noalloc/pcf.rs:3`、`crates/sofel-type1/src/noalloc/cid.rs:411`）。
- `docs/specifications.md:188` は、拒む名前に `Rc`、`Arc`、`extern crate` を含め、経路の先頭にプリミティブの型、ディレクトリの中のモジュール、確かめた `use` が持ちこむ名前、lint の道具を許すと書く。リンクは [ADR 0098](0098-allocation-free-validator-modules.md) だけである。
- `scripts/tests/test-check-deps.sh:126-179` は、`ADR 0098 I1` と `ADR 0098 I2` の名前で、拒む名前、外へ出る経路、`super::` の扱い、ディレクトリの無い場合を確かめる。
  - 許す側は、`use core::fmt;` の後の `fmt::`、`use crate::noalloc::walk::step;`、`u16::try_from` を書いた写しが通ることを確かめる（`:133`）。
  - `extern crate std;` の写しは、`ADR 0098 I2` の名前で確かめる（`:157-161`）。
  - `Rc`、`Arc`、`clippy::`、ディレクトリの中のファイル名の経路、`self::super::` のテストは無い。

## 実装すること

### [ADR 0098](0098-allocation-free-validator-modules.md) の読みかえ

- 拒む名前（`:30`）に、`Rc`、`Arc`、`extern crate` を足す。
- 経路の先頭に書ける名前（`:31`）に、次を足す。
  - 整数と浮動小数点数の型（`u8` から `u128`、`usize`、`i8` から `i128`、`isize`、`f32`、`f64`）と、`bool`、`char`、`str`。
  - ディレクトリの中のファイル名（拡張子を除いたもの）。`mod.rs` が宣言するモジュールを、その名前で指すためである。
  - そのファイルの1行の `use` と `pub use` の行にある小文字の語。
  - 属性で lint を名指す `clippy` と `rustdoc`。
- `use` と `pub use` の行は、これまでどおり、`core::`、`crate::`、`self::`、`super::`、`!no_alloc` のクレートで始まるものだけとする。
- `super::` は、ディレクトリの直下の `mod.rs` では書かず、どのファイルでも `super::super::` を書かない。
  入れ子のディレクトリからの `super::super::` も拒む（いまの `src/noalloc/` に入れ子のディレクトリは無い）。
- 注釈は、`//` で始まる行と、行の中の空白と `//` より後だけを読まない。ブロック注釈は読む。

### 抜け道を塞ぐ

- `check-deps.sh` は、`self::super::` を、`super::` と同じ決まりで扱う。
  ディレクトリの直下の `mod.rs` では `self::super::` を拒み、どのファイルでも `self::super::super::` を拒む。
- `check-deps.sh` の注釈と誤りの文の ADR の番号（`:138`、`:163`、`:185`）を、この ADR に改める。

### テスト

- `scripts/tests/test-check-deps.sh` に、次の写しの例を足す。
  - `Rc` か `Arc` を書いた写しは失敗する。
  - ディレクトリの直下の `mod.rs` に `use self::super::cipher;` を書いた写しは失敗する。
  - `walk.rs` に `#[allow(clippy::indexing_slicing)]` と `i32::MAX` を書いた写しは通る。
  - `mod.rs` の `use` の行を除き、`mod.rs` に `walk::step(x)` を書いた写しは通る（ファイル名の決まりだけで通る）。
- いまの `ADR 0098 I1` のテスト（ディレクトリの無い場合を含む）の名前を `ADR 0112 I1` に、`ADR 0098 I2` のテストの名前を `ADR 0112 I2` に付けなおす。
  ただし、`extern crate std;` の写しは、拒む名前の検査に当たるので `ADR 0112 I1` とする。

### 文書

- `docs/specifications.md:188` に、`self::super::` の決まりとブロック注釈の扱いを足し、この ADR へのリンクを足す。

### ADRのステータス

この ADR の実装のプルリクエストで、[ADR 0098](0098-allocation-free-validator-modules.md) を `superseded [{"part":"確保しないモジュールの拒む名前と許す経路（I1、I2）","by":["docs/adr/0112-noalloc-path-rule-readings.md"]}]` に改める。

## 実装しないこと

- 型の解決や名前の解決を、コンパイラで確かめること。
- 複数行の `use` の行と、`pub(crate) use` の行を、`use` の行として読むこと。
  いまは、複数行の `use` の続きの行の語は先頭に許す名前に入らず、`pub(crate) use` の行は `use` の行として検査されない（`check-deps.sh:176`、`:178`）。
  どちらも、経路の先頭の検査（`:182-183`）は受ける。
- ブロック注釈を読まないこと。

## 不変条件

- I1: `!no_alloc_dir` の行の各ディレクトリは存在し、その中のファイルに、[ADR 0098](0098-allocation-free-validator-modules.md) の拒む名前と、`Rc`、`Arc`、`extern crate` が無い（`//` の注釈を除く）。
- I2: `!no_alloc_dir` の行の各ディレクトリの中のファイルで、経路の先頭は上の許す名前だけであり、`use` と `pub use` の行は上の5つの先頭で始まるものだけであり、ディレクトリの直下の `mod.rs` に `super::` と `self::super::` が無く、どのファイルにも `super::super::` と `self::super::super::` が無い。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| いまの `deps.txt` とソース | `check-deps.sh` が通る | I1, I2 |
| `!no_alloc_dir` のディレクトリを消した写し | 失敗する | I1 |
| `walk.rs` に `Rc<u8>` か `Arc<u8>` を書いた写し | 失敗する | I1 |
| `walk.rs` に `extern crate std;` を書いた写し | 失敗する | I1 |
| `//` の注釈の中にだけ `Vec` を書いた写し | 通る | I1 |
| `walk.rs` に `#[allow(clippy::indexing_slicing)]` と `i32::MAX` を書いた写し | 通る | I2 |
| `mod.rs` の `use` の行を除き、`walk::step(x)` を書いた写し | 通る | I2 |
| `walk.rs` に `use std::vec;` を書いた写し | 失敗する | I2 |
| ディレクトリの直下の `mod.rs` に `use self::super::cipher;` を書いた写し | 失敗する | I2 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書く。
テストの名前は `ADR 0112 I1`、`ADR 0112 I2` を含む形とする。

- `self::super::` のテストは、いまの検査では通ってしまうので、書いた時点で失敗する。
- ほかに足すテストは、検査の振る舞いを変えないので、書いた時点で通る。
  そのため、`check-deps.sh` を変えた写しで、各テストが失敗することを確かめる。
  変える写しは、許す名前から `clippy` を除いたもの、`i32` を除いたもの、ファイル名の一覧を空にしたもの、拒む名前から `Rc` を除いたもの、`Arc` を除いたものとする。

## トレードオフ

- 許す先頭が増えるので、検査の見逃しの余地も増える。
  たとえば、ディレクトリの中のファイル名と同じ名前の、確保する依存のクレートがあれば、そのクレートを指す経路を見逃しうる。
  `use` の行の語は、その行が検査を通るかによらず許す名前に入るが、検査を通らない行があればそのファイルは失敗する。
  代わりに、確保しない書き方を、`core::` を前に付けた書き方に直さずに済む。
- 入れ子のディレクトリからの、ディレクトリの中を指す `super::super::` も拒む。
  代わりに、検査をファイルの位置によらない形に保てる。

## 参考文献

- [ADR 0094](0094-allocation-in-type1-and-bitmapfont.md)、[ADR 0096](0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](0098-allocation-free-validator-modules.md)
- PR #377（2026-11-18）
