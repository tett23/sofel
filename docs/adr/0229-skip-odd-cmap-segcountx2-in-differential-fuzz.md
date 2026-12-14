# ADR 0229: cmap の形式 4 の segCountX2 が奇数のフォントでは、差分 fuzz はサブセット化とシェーピングの違いを認める

Status: superseded-pending [{"part":"不変条件 I1","by":["docs/adr/0230-check-unsorted-table-directories-before-odd-segcountx2.md"],"kind":"supplement","note":"記録が 16 個以上の昇順でない目録のフォントでは UnsortedTableDirectory を返す"}]

## 文脈

定期の fuzz のワークフローを main（aae6b5cc）で動かした実行 [49248959530](https://github.com/tett23/sofel/actions/runs/49248959530) で、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz の `diff_subset` が、入力 `crash-0f226cd57777b8ac2342b442d7267d29c89e767e`（1574 バイト）で落ちた。
sofel のサブセット化は 1232 バイトのフォントを返し、HarfBuzz 15.1.0 の `hb_subset_or_fail` は失敗する。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「segCountX2」は cmap の形式 4 の副表の、区間の数の 2 倍を持つ欄を指す。
OpenType の仕様は、この欄を区間の数（segCount）の 2 倍と定めるので、奇数の値は仕様に合わない。

違いの原因は、奇数の segCountX2 の読み方の違いである。
sofel は segCountX2 を 2 で割った切り捨てを区間の数として読み、副表を使う。
HarfBuzz は、副表の検査（sanitize）では segCountX2 をそのまま使って配列の長さを求める。
この入力では、その長さが cmap の表に足りず、cmap の検査が失敗した（「調査した事項」の節）。

検証器は、奇数の segCountX2 を、今も `seg_count_odd`（`Warning`）として報告する。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) が引くものと同じ）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この ADR は、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と同じく、この方針を「持ち主の方針」と呼ぶ。
sofel は奇数の segCountX2 のフォントでも決まった結果で描け、検証器はすでに専用の `Warning` を報告する。
したがって、この ADR は検証器を変えない。
差分 fuzz は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じく、`seg_count_odd` の `Warning` のあるフォントのサブセット化とシェーピングが HarfBuzz と違っても、違いとして報告しない。

## 調査した事項

### 再現

調べたのは、実行 49248959530 の成果物 `fuzz-hb-artifacts-diff_subset` の入力である（`gh run download -R tett23/sofel 49248959530`）。
入力の先頭の 6 バイト（`00 00 00 00 7f 5f`）がサブセット化の設定で、その後ろの 1568 バイトがフォントである。
フォントの表の記録はタグの順に並ぶ。

cmap（52 バイト）は、二つの記録（プラットフォーム 0、エンコーディング 3 と、プラットフォーム 3、エンコーディング 1）を持ち、どちらもオフセット 20 の形式 4 の副表を指す。
副表の長さは 32 バイト、segCountX2 は 5 である。

fuzz-hb にパスで依存する手元のクレートで、表を一つずつ除いて `compare_subset` に渡すと、COLR、CPAL、fvar、glyf と loca、name、post、OS/2 のどれを除いても違いは残り、cmap を除くと `Ok(Same)` になった。
HarfBuzz（3df40d9b）を `HB_DEBUG_SUBSET` と `HB_DEBUG_SANITIZE` をつけてビルドし直して動かすと、`OT::cmap::subset sanitize failed on source table` と、`CmapSubtableFormat4::sanitize` の `check_range` が 22 バイトを範囲の外として偽を返したことが出た。

フォントの部分を `sofel-validate`（`cargo +1.99.1 build -p sofel-cli --bin sofel-validate`）にかけると、チェックサムの `Warning` のほかに、cmap+0x1a に `segCountX2 5 is odd`（`seg_count_odd`）が二つ（二つの記録の分）出て、`Error` は出ない。
したがって、差分 fuzz はこのフォントを比べる。

元の入力はサブセット化の入力なので、シェーピングの入力を作って確かめた。
長さ `06 20`（1568）、読まれない 1 バイト `00`、フォント、18 バイトのテキスト `20 21 22 23 24 25 26 41 42 43 61 62 63 30 31 32 33 7f`（空白で始まる ASCII の 17 文字と U+007F）、終わりの `00` をつないだ入力を、以下「組み立てた入力」と呼ぶ。
組み立てた入力のフォントとテキストを `compare_shape` に渡すと、18 個のグリフのうち番号 10（`a`）で、sofel はグリフ 1、HarfBuzz はグリフ 0 を返した。
シェーピングにも同じ原因の違いが出る。

### HarfBuzz の読み方

`CmapSubtableFormat4::sanitize` は `check_range (values, 2 + 4 * segCountX2)` で範囲を確かめる（[hb-ot-cmap-table.hh#L734-L741](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L734-L741)）。
`values` は副表の頭の 14 バイトの後ろから始まるので、副表の始まりから cmap の表の終わりまでに `16 + 4 * segCountX2` バイトが要る。
segCountX2 が 5 なら 36 バイトが要るが、この入力では副表の始まり（オフセット 20）から表の終わり（52）までに 32 バイトしか無い。
検査の失敗が cmap の表全体に及んだことは、上の `HB_DEBUG_SUBSET` の出力で確かめた事実である。
cmap の検査が失敗すると、サブセット化は元の表を読めず失敗する（[hb-subset-table.hh#L144-L151](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L144-L151)）。
検査を通った副表を引く accelerator は、`segCount = segCountX2 / 2` と切り捨てて読む（[hb-ot-cmap-table.hh#L549-L553](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L549-L553)）。
つまり、副表の始まりから cmap の表の終わりまでに `16 + 4 * segCountX2` バイトがあるなら、HarfBuzz も奇数の segCountX2 の副表を使う。

### sofel の読み方

sofel の cmap の読み手は、区間の数を `seg_count_x2 / 2` とする（[formats.rs#L188-L190](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/cmap/formats.rs#L188-L190)）。
サブセット化の accelerator も同じく `u16a(s.data, 6) / 2` とする（[cmap_accel.rs#L486-L488](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-subset/src/cmap_accel.rs#L486-L488)）。
区間の数が 2 なら、副表は 16 + 8 × 2 = 32 バイトで足りる。

### 今の検証器

cmap の検証器は、segCountX2 が奇数なら `seg_count_odd` を報告する（[check.rs#L300-L307](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/cmap/check.rs#L300-L307)）。
その重大度は `Warning` である（[diag.rs#L983](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/diag.rs#L983)）。
`allowed_source_difference`（[fuzz-hb/src/lib.rs#L320-L340](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L320-L340)）は、この種類を認めた違いにしない。

## 実装すること

### 差分 fuzz

`allowed_source_difference` に、`seg_count_odd` の `Warning` のあるフォントを認めた違い `Allowed::OddSegCountX2` として足す。
名前は `warning:seg_count_odd` とする。
`allowed_source_difference` は、この種類をほかのどの種類よりも先に調べ、関数の doc comment（[fuzz-hb/src/lib.rs#L316-L319](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L316-L319)）にその順を書き足す。
この種類のフォントでは、サブセット化を比べず、シェーピングの違いも報告しない。
ほかの種類が比べないものは、この種類でもすべて比べないので、ほかの種類と重なるフォントで先にこの種類を返しても、ほかの種類で比べなかった違いを報告することは無い。
`compare_subset`（[fuzz-hb/src/lib.rs#L202-L215](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L202-L215)）は、`GvarGlyphCountBelowNumGlyphs` と同じく、`OddSegCountX2` のフォントを比べなかったものとする。
`compare_shape_results`（[fuzz-hb/src/lib.rs#L455-L466](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L455-L466)）は、`WarnedVariationReference` と同じく、`OddSegCountX2` のときにも、二つの結果が違えば比べなかったものとする。

### 仕様書

`docs/specifications/verification.md` の差分 fuzz の認めた違いの一覧に `warning:seg_count_odd` を足し、このフォントのサブセット化を比べず、シェーピングの違いを報告しないことを書き、一覧の数を直す。
この ADR へのリンクをつける。

### テストの入力

`crash-0f226cd57777b8ac2342b442d7267d29c89e767e` から先頭の 6 バイトの設定を除いた 1568 バイトを、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例に合わせて `crates/sofel-read/tests/fuzz-inputs/adr0229-cmap-odd-segcountx2.bin` に置く。
同じディレクトリの `README.md` に、入力の出どころ、除いた先頭の 6 バイト（`00 00 00 00 7f 5f`）、組み立てた入力の作り方、使うテストを書き足す。
`check_diff_subset` に渡す入力は、テストが先頭の 6 バイトとこのファイルをつないで組み立てる。

## 実装しないこと

- 奇数の segCountX2 の副表を、sofel が HarfBuzz と同じく `16 + 4 * segCountX2` バイトで確かめ、足りなければ cmap を捨てること。
  今まで描けていたフォントの文字がすべてグリフ 0 になり、持ち主の方針に反する。
- `seg_count_odd` を検証器の `Error` にすること。
  sofel は描けるので、持ち主の方針に反する。
- 差分 fuzz が、奇数の segCountX2 で副表の始まりから表の終わりまでが `16 + 4 * segCountX2` バイトに足りるフォントだけを比べること。
  その場合は二つの実装が同じく切り捨てて読むので比べられるが、認めた違いの条件が検証器の種類から離れ、条件の検査を差分 fuzz に重ねて持つことになる。

## 不変条件

- I1: `seg_count_odd` の `Warning` のあるフォントでは、`allowed_source_difference` が `Some(Allowed::OddSegCountX2)` を返し、無いフォントでは返さない。
- I2: `Allowed::OddSegCountX2` のフォントでは、`compare_subset` が `Ok(Compared::Skipped)` を返す。
- I3: `Allowed::OddSegCountX2` のフォントでは、`compare_shape_results` は二つの結果が違っても違いを報告しない。
- I4: 先頭の 6 バイトとテストの入力をつないだもの（元の入力と同じバイト列）を `check_diff_subset` に渡しても、組み立てた入力を `check_diff_shape` に渡しても panic しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `seg_count_odd` の無いフォント（`crates/sofel-read/tests/fuzz-inputs/adr0224-gsub-null-ligature-offset.bin`） | `allowed_source_difference` が `OddSegCountX2` を返さない | I1 |
| `adr0229-cmap-odd-segcountx2.bin` | `OddSegCountX2`、サブセット化は `Skipped` | I1, I2 |
| 組み立てた入力のフォントとテキスト | `compare_shape_results` が違いを報告しない | I3 |
| 先頭の 6 バイトとテストの入力、組み立てた入力 | `check_diff_subset` と `check_diff_shape` が戻る | I4 |

## 受けいれ条件

- A1: I1 から I4 のテストが通る。
- A2: `sh fuzz-hb/run.sh --seeds diff_subset 600` と `sh fuzz-hb/run.sh --seeds diff_shape 600` を手元で動かし、どちらも `seg_count_odd` のあるフォントの違いで落ちないことを確かめ、コマンドと結果を実装のプルリクエストに書く。
  ほかの違いで落ちたら、その入力と違いを書く。
- A3: マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、`fuzz-hb (diff_subset)` と `fuzz-hb (diff_shape)` が `seg_count_odd` のあるフォントの違いで落ちないことを確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- `fuzz-hb/tests/adr0229.rs` に、テストの入力を使う `adr0229_i1_i2_odd_segcountx2_skips_subset`、`adr0229_i3_odd_segcountx2_allows_shape_difference`、`adr0229_i4_crash_input_does_not_panic` を足す。
  `seg_count_odd` の無いフォントには、`crates/sofel-read/tests/fuzz-inputs/adr0224-gsub-null-ligature-offset.bin` を使う。
- 実装の前に、I1 から I4 のテストが落ちることを確かめる。

## トレードオフ

この ADR は、検証器にすでにある `seg_count_odd` を、差分 fuzz の認めた違いの条件に使う。
[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例（検証器の専用の `Warning` の種類と、その種類での差分 fuzz の認めた違い）のうち、種類はすでにあるので、認めた違いだけを足す。
代わりに、奇数の segCountX2 のフォントでは、副表の長さが足りて二つの実装が同じく読む場合も、差分 fuzz がサブセット化とシェーピングを比べない。

## 参考文献

- [OpenType Specification 1.9.1, cmap — Character to Glyph Index Mapping Table](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap)
- [HarfBuzz 15.1.0 `src/hb-ot-cmap-table.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh)、[`src/hb-subset-table.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)
- 定期の fuzz の実行 [49248959530](https://github.com/tett23/sofel/actions/runs/49248959530)
