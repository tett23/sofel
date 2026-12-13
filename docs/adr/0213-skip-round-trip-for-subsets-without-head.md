# ADR 0213: `head` の無いサブセットを、往復の検査から外す条件を足す

Status: accepted-pending

## 文脈

[ADR 0206](0206-fuzz-round-trip-checks.md) は、`subset` の fuzz の対象に、サブセットの輪郭と送り幅を元のフォントと比べる検査を足した。
比べから外す条件は三つで、元のフォントに検証器の `Error` があるとき、サブセット化が失敗したとき、元のフォントが `CFF2` を持つときである。
同じ ADR のトレードオフの節は、検証器が拾わない形の入力で fuzz が失敗したら、比べから外す条件を、[ADR 0206](0206-fuzz-round-trip-checks.md) を直す ADR で足すと決めている。
この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。

PR #549 の CI の「fuzz (subset)」のジョブ（run 49157998104）が、この比べで落ちた。
panic の文は `Mismatch("the subset does not open: NoHead")` である。
比べは、サブセットを `sofel_font::Font::new(out, 0)` で開き、開けなければ違いとして報告する（[fuzz/src/lib.rs#L1667-L1676](https://github.com/tett23/sofel/blob/7419a5af7a1e5519d8cb04cf41d6ab4d189ece4a/fuzz/src/lib.rs#L1667-L1676)）。
元のフォントは開けて検証器も通るのに、サブセットには `Font::new` の読む `head` が無かった。

CI の落ちた入力そのものは、取り出せなかった（artifact の置き場への接続が拒まれた）。
そこで、コードを読んで `head` の無い出力ができる経路を探し、それぞれの経路の入力を作って再現した。
見つかった三つの経路は、どれも HarfBuzz 15.1.0 が同じく `head` の無い出力を返す。
サブセット化の誤りではないので、この ADR は、その三つの経路に限って比べから外すと決める。

## 調査した事項

sofel のサブセット化と `sofel-font` は origin/main のコミット `824bf62386d1f7fbd76bfb0a78243ab42c15e2c0` で読んだ。
該当のファイルは、今のブランチ `wip/nohead` でも同じ内容である。
比べの関数は、[ADR 0206](0206-fuzz-round-trip-checks.md) を実装したコミット `7419a5af7a1e5519d8cb04cf41d6ab4d189ece4a` で読んだ。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読み、`tools/hb-dump/build.sh` で作った `hb-dump --subset` で動かした。

### `Font::new` が `head` を探す順

`Font::new` は、輪郭の表（`glyf`、`GLYF`、`CFF `、`CFF2`）も `sbix` も無いフォントでは、Apple の `bhed` を先に読み、読めなければ `head` を読む。
どちらも読めなければ `FontError::NoHead` を返す（[crates/sofel-font/src/lib.rs#L598-L606](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-font/src/lib.rs#L598-L606)）。
したがって `NoHead` になるのは、出力に、`Head::new` の読める `head` も、輪郭の無いときの `bhed` も無い場合である。

### サブセット化が `head` を書く場所

サブセット化は、元のフォントが `glyf` か `GLYF` を持ち、それを捨てないとき、`head` の処理を飛ばす。
`head` は、`glyf` の処理が `loca` と一緒に書く（[crates/sofel-subset/src/tables/mod.rs#L275-L279](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L275-L279)）。
HarfBuzz も同じく、`glyf` か `GLYF` があれば `head` を飛ばす（[hb-subset.cc#L328-L340](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc#L328-L340)）。

ところが `glyf` の処理は、二つの場合に `Ok(false)` を返し、`glyf` も `loca` も `head` も書かずに終わる（[crates/sofel-subset/src/tables/glyf.rs#L503-L511](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L503-L511)）。

- `GLYF` と `LOCA` の両方が空でなく在ることと、処理中の表が `GLYF` であることが食い違う。
  たとえば、`GLYF` があって `LOCA` が無いフォントの `GLYF` である。
- 元の `head` の `indexToLocFormat` か `glyphDataFormat` が 1 を超える。

この二つは、HarfBuzz の `glyf::subset` の `extended != (c->table_tag == HB_OT_TAG_GLYF)` と `has_valid_glyf_format` の写しである（[OT/glyf/glyf.hh#L36-L40](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L36-L40)、[#L97-L108](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L97-L108)）。
HarfBuzz は `false` を「表が空になった」と読み、その表を出力から除いて成功する（[hb-subset-table.hh#L178-L182](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L178-L182)）。
`head` は飛ばした後なので、出力に `head` は残らない。

もう一つの経路は `bhed` である。
サブセット化は、知らない表を、`PASSTHROUGH_UNRECOGNIZED` が立っていなければ捨てる（[crates/sofel-subset/src/tables/mod.rs#L311-L315](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L311-L315)）。
`bhed` は知らない表なので、`head` を持たず `bhed` だけを持つフォントのサブセットには、どちらの表も無い。
HarfBuzz も、知らない表を同じ条件で捨てる（[hb-subset.cc#L359-L363](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc#L359-L363)）。

### 再現と HarfBuzz との比べ

HarfBuzz の `test/api/fonts` の Roboto-Regular.abc.ttf を書き換えて、三つの入力を作った。
どれも、`Font::new` で開け、検証器の `Error` は無い。
グリフ 1 を残すサブセットを、sofel の `compare_subset` と `hb-dump --subset --gids=1` にかけた結果は次のとおりである。

| 入力 | フラグ | sofel の出力の表 | `compare_subset` | HarfBuzz の出力の表 |
| --- | --- | --- | --- | --- |
| A: `head` の `glyphDataFormat`（52 バイト目）を 2 にする | 既定 | `glyf`、`loca`、`head` が無い | `Err(Mismatch("… NoHead"))` | sofel と同じ |
| A の `glyphDataFormat` を 1 にする | 既定 | `glyf`、`loca`、`head` がある | `Ok(Same)` | （動かしていない） |
| B: `glyf` と `loca` を知らないタグに、`head` を `bhed` に改名する | 既定 | `bhed` も `head` も無い | `Err(Mismatch("… NoHead"))` | sofel と同じ |
| B | `PASSTHROUGH_UNRECOGNIZED` | `bhed` と改名した表がある | `Ok(Same)` | sofel と同じ |
| C: `glyf` を `GLYF` に改名する（`LOCA` は無い） | 既定、`PASSTHROUGH_UNRECOGNIZED` | `GLYF`、`loca`、`head` が無い | `Err(Mismatch("… NoHead"))` | sofel と同じ |
| C の `loca` も `LOCA` に改名する | 既定 | `GLYF`、`LOCA`、`head` がある | `Ok(Same)` | （動かしていない） |

「sofel と同じ」は、出力の表のタグの並びが等しいことを指す。
表のバイト列は比べていない。

検証器は、`indexToLocFormat` が 2 のときは `InvalidIndexToLocFormat` の `Error` を出すので、その入力は [ADR 0206](0206-fuzz-round-trip-checks.md) の条件ですでに比べから外れる。
`glyphDataFormat` は確かめないので、A は比べに進む。

### 比べられないこと

A と C の出力には輪郭の表が無いので、`head` を補っても、残したグリフの輪郭は元と等しくならない。
B の出力には `hmtx` などが残るが、`Font::new` が開けないので、送り幅も読めない。
三つとも、[ADR 0206](0206-fuzz-round-trip-checks.md) の I1 の比べそのものが成り立たない。

### CI の入力について

CI の落ちた入力がこの三つの経路のどれかであることは、確かめていない。
手元で `subset` の対象を `-fork=3 -ignore_crashes=1` で 8 分ほど動かしたが、`NoHead` の違いは出ず、出た 12 個の落ち方はどれも [ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md) の BASE だった。
コードを読んだ範囲では、`head` を書くのは上の二か所（`glyf` の処理と `head` の処理）だけで、`head` の処理は元の `head` が読めなければ誤りを返す（[crates/sofel-subset/src/tables/mod.rs#L404-L413](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L404-L413)）。
そのため、元のフォントが開けてサブセット化が成功し、出力が `NoHead` になる経路は、上の三つのほかに無いと見込む。

## 実装すること

### 比べから外す条件

`fuzz/src/lib.rs` の `compare_outputs` で、サブセットを `Font::new` で開いた結果が `Err(FontError::NoHead)` のとき、次のどちらかが成り立てば `Compared::Skipped` を返す。
どちらも成り立たなければ、今と同じく `Err(Mismatch)` を返す。

- S1: 元のフォントの表の目録に `glyf` か `GLYF` があり、サブセットの表の目録にはどちらも無い。
  上の A と C の経路で、HarfBuzz の `glyf::subset` が輪郭の表を捨てる場合である。
- S2: 元のフォントに `head` が無いか、その `head` を `sofel_read::head::Head::new` が読めない。
  上の B の経路で、元のフォントを `Font::new` が `bhed` で開いた場合である。

`NoHead` 以外の理由でサブセットが開けないときと、サブセットが開けたときの扱いは変えない。

### 判定の関数

S1 と S2 の判定を、`fuzz/src/lib.rs` の公開の関数 `head_less_subset_is_expected(source: &Sfnt<'_>, subset: &Sfnt<'_>) -> bool` に置く。
`compare_outputs` はこの関数を呼び、単体テストもこの関数を直に呼ぶ。

### 仕様書

仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) の往復の検査の記述に、`head` の無いサブセットを外す条件を足し、この ADR へのリンクを付ける。

## 実装しないこと

- サブセット化の振る舞いを変えること。
  三つの経路とも HarfBuzz と同じ表を出力するので、[ADR 0022](0022-subsetting.md) の HarfBuzz との突き合わせに沿っている。
- 検証器が `glyphDataFormat` の 1 を超える値を `Error` にすること。
  OpenType の仕様は今の形式を 0 とするだけで、ほかの値を禁じるかは書いていない。
  検証器の診断を変えるかは、ほかの検証器の利用者にも関わるので、別の ADR で扱う。
- `head` の無いサブセットでも、`hmtx` から送り幅だけを比べること。
  `Font::new` が開けないので、送り幅を読む別の道が要り、比べの関数が [ADR 0206](0206-fuzz-round-trip-checks.md) の範囲を越えるからである。
- `NoHead` 以外の `FontError` を比べから外すこと。
  今の fuzz で出ておらず、出たときに経路を調べて決める。

## 不変条件

- I1: `compare_subset` が [ADR 0206](0206-fuzz-round-trip-checks.md) の比べの条件を満たし、サブセットを `Font::new` で開くと `NoHead` になるとき、S1 か S2 が成り立てば結果は `Ok(Compared::Skipped)` で、どちらも成り立たなければ `Err(Mismatch)` である。
- I2: `head_less_subset_is_expected(source, subset)` は、S1 か S2 が成り立つときに限り `true` を返す。
- I3: サブセットが `Font::new` で開けるときの `compare_subset` の結果は、この ADR の前と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| A（`glyphDataFormat` が 2） | `Ok(Compared::Skipped)` | I1, I2 |
| A の `glyphDataFormat` を 1（ちょうど通る値）にする | `Ok(Compared::Same)` | I3 |
| B（`bhed` だけ）、既定のフラグ | `Ok(Compared::Skipped)` | I1, I2 |
| B、`PASSTHROUGH_UNRECOGNIZED` | `Ok(Compared::Same)` | I3 |
| C（`GLYF` だけで `LOCA` が無い） | `Ok(Compared::Skipped)` | I1, I2 |
| C に `LOCA` を足す | `Ok(Compared::Same)` | I3 |
| 元が正しい glyf のフォントで、サブセットが `glyf` を持ち `head` だけを欠く（テストで組み立てる） | `head_less_subset_is_expected` が `false` | I2 |
| 元が正しい glyf のフォントで、サブセットが `glyf` も `head` も欠く（テストで組み立てる） | `head_less_subset_is_expected` が `true` | I2 |
| 表の無い sfnt を元とサブセットにする | `head_less_subset_is_expected` が `true`（S2） | I2 |

## 受けいれ条件

- A1: 不変条件 I1 から I3 のテストと、[ADR 0206](0206-fuzz-round-trip-checks.md) の既存のテストが通る。
- A2: `subset` を `-ignore_crashes=1` 付きで手元で 5 分以上動かし、`the subset does not open` の違いが出ないことを確かめる。
  コマンドと結果を実装のプルリクエストに書く。
  [ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md) を実装する前は、BASE の落ち方は出てよい。

## テスト設計

- テストは `fuzz/tests/adr0213.rs` に置き、名前は `adr0213_i<番号>_<内容>` とする。
- 入力 A、B、C は、[ADR 0206](0206-fuzz-round-trip-checks.md) のテストと同じく `target/testdata/harfbuzz/test/api/fonts` の Roboto-Regular.abc.ttf を読み、テストの中で書き換えて作る。
  A は `head` の 52 バイト目からの 2 バイトを書き換え、B と C は表の目録のタグを書き換える。
  各入力で、`Font::new` で開けることと、検証器の `Error` が無いことも確かめる。
- I1 と I3 は、境界の表の行の入力でグリフ 1 を残す `Input` を作り、`compare_subset` の結果を assert する。
- I2 の組み立てる行は、Roboto-Regular.abc.ttf の表から `head`（と `glyf`、`loca`）を除いた組を `sofel_write::build_sfnt` で書いてサブセットの代わりにし、`head_less_subset_is_expected` に渡す。
- A2 は受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点: HarfBuzz と同じ出力を返す入力で、fuzz が落ちなくなる。
- 利点: 外す条件を元のフォントの形と出力の表の有無で決めるので、それ以外の経路で `head` を失う誤りは、今と同じく違いとして報告される。
- 欠点: S1 の入力では、比べが一つのグリフも確かめずに終わる。
  輪郭の表が出力に無いので、比べようが無い。
- 欠点: CI の落ちた入力そのものを確かめていない。
  三つの経路のほかの理由で `NoHead` になっていたなら、この ADR の後も fuzz は落ち、その入力で改めて経路を調べる。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0206](0206-fuzz-round-trip-checks.md)：fuzz の往復の検査。
- [ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md)：同じ fuzz で見つかった BASE の誤り。
- HarfBuzz 15.1.0 の [src/hb-subset.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc)、[src/OT/glyf/glyf.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)。
- [OpenType の head 表](https://learn.microsoft.com/en-us/typography/opentype/spec/head)。
