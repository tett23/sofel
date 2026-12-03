# ADR 0111: 前処理の有無で同じ結果に揃え、VARC のレコードの欠けを `Malformed` にする（[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)と[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0109](0109-subset-remaining-unsupported.md) の実装（PR #419）で、`Unsupported` の箇所の外に、HarfBuzz 15.1.0 と出力が違う入力が2つ見つかった。

1つ目は、文字を1つも対応づけない cmap を持つ CFF2 のフォントを、前処理つきでサブセット化する場合である。
調べると、この入力では、sofel の前処理つきの出力が、前処理なしの出力と違っていた。
[ADR 0022](0022-subsetting.md) と `docs/specifications.md:539` は、前処理の有無で同じバイト列を求める。
一方、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) は、前処理した計画のときに、CFF2 の閉包を HarfBuzz の前処理つきの経路と同じたどり方で求めると決めた。
この2つが食い違っている。

2つ目は、VARC の Coverage がレコードの数より多くのグリフを挙げる `varc-coverage-longer.ttf` である。
sofel は、残すグリフによって、壊れたデータの誤り（`Malformed`）ではなく `Failed` を返す。

この ADR は、前処理の有無で結果を揃える側に [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) を改め、2つ目の入力の誤りを決める。

## 調査した事項

調べたのは main の `535a2c89`（2026-12-03）である。
HarfBuzz の出力は `hb-dump --subset`、sofel の出力は `sofel-subset` で得た。

### 前処理の有無

- 入力は、`crates/sofel-subset/tests/cff2_shared_global.rs` の `adr0102_a1_export_first_visit_inputs` が書き出す `cff2-first-visit-hb15.otf` である。
  cmap は (3,1) の形式4の部分表を1つ持ち、その中身は 0xFFFF の終端の区間だけである。
- `--gids=1,2` で、4つの出力は次のとおりだった。
  - HarfBuzz、前処理なし：cmap は `00000000`（部分表の数が0）、CFF2 は127バイト。
  - HarfBuzz、前処理つき：cmap の表が無く、CFF2 は120バイト。
  - sofel、前処理なし：HarfBuzz の前処理なしの出力とバイト単位で同じ（352バイト）。
  - sofel、前処理つき：344バイトで、前処理なしの出力と違う。cmap は `00000000`、CFF2 は120バイトで、HarfBuzz の前処理つきの出力とは cmap の有無だけが違う。
- 同じ入力で `--no-hinting` を加えると、sofel の出力は前処理の有無で同じだった。
- sofel の前処理つきの CFF2 が違うのは、前処理した計画のときに、一度だけたどる閉包を使うためである（`crates/sofel-subset/src/tables/cff/cff2.rs:694` の `drop_hints || plan.prepared.is_some()`）。
  これは、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) による [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の読みかえ（`docs/adr/0108-implementation-readings-of-0102-0104-0107.md:37`）のとおりである。
  `docs/specifications.md:548` も、`NO_HINTING` か前処理を使う場合にこのたどり方を使うと書く。
- 同じ条件は、[ADR 0109](0109-subset-remaining-unsupported.md) の `Unsupported` の判定にもある（`crates/sofel-subset/src/plan.rs:881-899` の `flags.has(Flags::NO_HINTING) || prepared.is_some()`）。
  そのため、番号を付けなおせない CFF2 の呼び出しで `Unsupported` を返す入力の集合も、前処理の有無で違いうる。
- cmap が前処理の有無で違うのは HarfBuzz の側である。
  HarfBuzz の `hb_subset_preprocess` は、元のフォントを `keep_everything` でサブセット化し、その結果の面を後のサブセット化の元にする（`src/hb-subset-input.cc:1128-1150`）。
  1回目は部分表を書かずに `00000000` の cmap を作る（`src/hb-ot-cmap-table.hh:496`、`:1770-1777`）。
  2回目は、部分表の無い cmap を空として捨てる（`src/hb-ot-cmap-table.hh:2086`、`src/hb-subset-table.hh:178-182`）。
  sofel は、前処理しても元のフォントの cmap を読む（`docs/specifications.md:539`）。
- [ADR 0022](0022-subsetting.md) は、前処理つきの結果のバイト列が前処理の無いときと同じであることを求める（`docs/adr/0022-subsetting.md:102`）。
- HarfBuzz との突き合わせ（`crates/sofel-conformance/tests/harfbuzz_subset_hb.rs:140-159`）は、前処理つきの sofel を `hb-dump --subset --preprocess` の出力と比べる。
  期待される失敗の一覧には、前処理つきの HarfBuzz が前処理なしと違う組が、`upstream:preprocess-malformed` として1件だけある（`conformance/expected-failures-subset-hb.txt:13` の `hb-dump/golem/bad-gsub.otf:keep+prepared`）。
  `cff2-first-visit-hb15.otf` は、この突き合わせの組に無い。
- `cff2_shared_global.rs` には、前処理つきの結果を HarfBuzz の前処理つきの出力に合わせるテストが2つある。
  - `adr0102_i4_first_visit_closure_matches_harfbuzz`（`:337-378`）は、前処理つきの CFF2 の表を `data/cff2-first-visit-preprocess-hb15.otf` と比べ、gid 2 の輪郭が `(70, 20)` に変わることを確かめる。
    そのコメント（`:356-357`）と `crates/sofel-subset/tests/data/README.md:512` は入力に cmap が無いと書くが、入力には上の cmap がある。
  - `adr0102_i5_first_visit_invalid_reference_is_rejected`（`:380-399`）は、`cff2-first-visit-invalid-hb15.otf` で、ヒントを残した前処理つきは `Malformed`、前処理なしは成功することを確かめる。
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の I4 と I5（`docs/adr/0102-cff2-pinned-harfbuzz-subroutine-semantics.md:79-80`）は「固定版 HarfBuzz」と比べるが、前処理つきの場合にどちらの出力と比べるかを書いていない。上のテストは、前処理つきの HarfBuzz と比べている。

### VARC のレコードの欠け

- `test/api/fonts/varc-coverage-longer.ttf` の VARC の Coverage は8グリフ（1、2、3、5、7、8、9、10）を挙げるが、glyphRecords の INDEX はレコードを7つしか持たない。
  そのため、gid 10 にはレコードが無い。
  gid 9 の部品が gid 10 なので、gid 9 を残すと gid 10 も閉包に入る。
- HarfBuzz は、VARC を書くときに Coverage をレコードの数で切り詰めて読み（`src/OT/Var/VARC/VARC-subset.hh:29-30`）、gid 10 を VARC から黙って除く。
  閉包（`VARC::closure_glyphs`、`src/OT/Var/VARC/VARC.cc:154-190`）は切り詰めず、Coverage の添字で glyphRecords を引く（`:167-171`）。
- HarfBuzz の API のテスト `test_subset_varc_mismatched_coverage_and_records`（`test/api/test-subset-varc.c:214-233`）は、このフォントを U+AC00 だけでサブセット化し、出力のグリフが6つであることを確かめる。
- sofel は、`--unicodes=AC00` では HarfBuzz とバイト単位で同じ出力を書く。
  `--gids=9` と `--gids='*'` では、`sofel-subset: subsetting VARC failed` を出して終了の状態1で終わる。
  HarfBuzz は、同じ引数で出力を書く。
- 誤りを作るのは、`crates/sofel-subset/src/tables/varc_complex.rs:762` の `.ok_or_else(failed)` である。
  レコードの無いグリフでは、`rewrite_record` が None を返す。
  単純な経路の `crates/sofel-subset/src/tables/varc.rs:61-64` は、同じ場合に `Malformed`（VARC）を返す。
- sofel の描画は、レコードの無いグリフを空のレコードとして読む（`crates/sofel-outline/src/varc_draw.rs:568` の `varc.record(glyph).unwrap_or(&[])`）。
- [ADR 0022](0022-subsetting.md) は、壊れた表について HarfBuzz と一致させることを範囲の外とし、ビューを作れない表を `Malformed` とする（`docs/adr/0022-subsetting.md:261`）。
  [ADR 0109](0109-subset-remaining-unsupported.md) も、壊れた Device を、HarfBuzz が出力を書く場合でも `Malformed` とした。
- 同じ API のテストのもう1つのフォント `varc-records-longer.ttf`（レコードが Coverage より多い）は、`--unicodes=AC00` で sofel も出力を書き、HarfBuzz とバイト単位で同じだった。

## 実装すること

### [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) の修正

- [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) の [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の読みかえ（`:37`）から、「前処理した計画のとき」を除く。
  一度だけたどる閉包は、ヒントを捨てるときだけに使う。
- `cff2.rs:694` の閉包と、`plan.rs:892` の `Unsupported` の判定は、前処理した計画かどうかを見ない。
  これにより、前処理つきの結果（出力のバイト列か誤り）は、前処理なしの結果と同じになる（[ADR 0022](0022-subsetting.md) の `:102`）。
- cmap の扱いは変えない。
  前処理つきでも、前処理なしと同じく `00000000` の cmap を書く。

### [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の I4 と I5 の比べ先

- I4 と I5 の「固定版 HarfBuzz」は、前処理つきの場合も、前処理なしの HarfBuzz の出力とする。
- `adr0102_i4_first_visit_closure_matches_harfbuzz` から前処理つきの場合を外し、`data/cff2-first-visit-preprocess-hb15.otf` と `tests/data/README.md` のその節を消す。
- `adr0102_i5_first_visit_invalid_reference_is_rejected` の、ヒントを残した前処理つきで `Malformed` を期待する行を外す。
- 前処理つきの場合は、下の I1 のテストで確かめる。

### HarfBuzz との突き合わせ

- 前処理つきの sofel は、これまでどおり `hb-dump --subset --preprocess` の出力と比べる。
- HarfBuzz の前処理つきの出力が前処理なしの出力と違うために一致しない組は、期待される失敗の一覧に書く。
  理由は `upstream:preprocess-differs` とし、いまの `upstream:preprocess-malformed` もこれに改める。
  一覧の頭の説明も、壊れた表に限らず、HarfBuzz が前処理の有無で違う出力を書く組を挙げると直す。
  `cff2-first-visit-hb15.otf` は突き合わせの組に無いので、この ADR で一覧の行は増えない。
- `docs/specifications.md` の `:539` に、HarfBuzz が前処理の有無で違う出力を書く例として、文字を対応づけない cmap と CFF2 の閉包を足し、sofel はどちらでも前処理なしの結果を返すと書く。
  `:548` から「か前処理（`Prepared`）」を除く。

### VARC のレコードの欠け

- VARC を書くサブセット化で、Coverage が挙げるグリフのうちレコードの無いグリフを書くことになったら、複雑な経路でも `SubsetError::Malformed`（`tag` は VARC）を返す。
  `Failed` は返さない。
- レコードの無いグリフが閉包に入らないサブセット化は、いまと同じく出力を書く。

### ADRのステータス

この ADR の実装のプルリクエストで、次のステータスの行を改める。

- [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)：`superseded [{"part":"ADR 0102 の読みかえのうち前処理した計画","by":["docs/adr/0111-subset-preprocess-invariance-and-varc-record-mismatch.md"]}]`
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)：いまの変更の配列に、`{"part":"I4、I5 の前処理つきの比べ先","by":["docs/adr/0111-subset-preprocess-invariance-and-varc-record-mismatch.md"]}` を足す。

## 実装しないこと

- 前処理つきで、HarfBuzz の前処理つきの出力に合わせること。
- Coverage をレコードの数で切り詰めて、HarfBuzz と同じ出力を書くこと。
- `varc-records-longer.ttf` の扱いを変えること。
- CFF1 の閉包のたどり方を変えること。
  [ADR 0109](0109-subset-remaining-unsupported.md) の調べでは、CFF1 の CID フォントは変える必要が無かった（`docs/specifications.md:527`）。

## 不変条件

- I1: 同じフォントから作った前処理を使うサブセット化の結果（出力のバイト列か誤り）は、どの入力とオプション（インスタンス化を含む）でも、前処理なしの結果と等しい。
- I2: VARC を書くサブセット化で、Coverage が挙げるグリフのうちレコードの無いグリフが閉包に入るものは、`SubsetError::Malformed`（VARC）を返す。
- I3: `varc-coverage-longer.ttf` で、レコードの無い gid 10 が閉包に入らないサブセット化は、HarfBuzz と同じバイト列を書く。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `cff2-first-visit-hb15.otf`、`--gids=1,2`、前処理つき | 前処理なしと同じ352バイト、cmap は `00000000` | I1 |
| `cff2-first-visit-hb15.otf`、`--gids=1,2`、ヒントを捨てて前処理つき | ヒントを捨てた前処理なしと同じバイト列 | I1 |
| `cff2-first-visit-invalid-hb15.otf`、`--gids=1,2`、ヒントを残して前処理つき | 前処理なしと同じく成功 | I1 |
| `varc-coverage-longer.ttf`、`--gids=9` | `Malformed`（VARC） | I2 |
| `varc-coverage-longer.ttf`、全グリフ | `Malformed`（VARC） | I2 |
| `varc-coverage-longer.ttf`、`--unicodes=AC00` | HarfBuzz と同じバイト列 | I3 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。
テストの名前は `adr0111_i<n>_...` の形とする。

- I1：`cff2_shared_global.rs` に、上の表の3つの場合で、前処理つきの結果が前処理なしの結果と等しいことを確かめるテストを足す。
  ヒントを残す2つの場合は、いまの実装では結果が違う（344バイトと352バイト、`Malformed` と成功）ので失敗する。
  前処理つきの適合テスト（`+prepared` の組）も、前処理なしの sofel の出力と等しいかを確かめる。
- I2：`crates/sofel-subset/tests/` で、`varc-coverage-longer.ttf` を `--gids=9` と全グリフでサブセット化し、`Malformed`（VARC）を確かめる。
  いまは `Failed` を返すので失敗する。
- I3：同じフォントを `--unicodes=AC00` でサブセット化し、`tools/hb-dump/` の出力と比べる。

## トレードオフ

- 前処理つきの sofel は、HarfBuzz が前処理の有無で違う出力を書く入力で、HarfBuzz の前処理つきの出力と一致しない。
  代わりに、前処理の有無で結果が変わらず、前処理を速さのためだけに使える。
- `varc-coverage-longer.ttf` を `--gids=9` や全グリフでサブセット化すると、HarfBuzz は出力を書くが、sofel は誤りを返す。
  HarfBuzz の API のテストの U+AC00 の場合は、I3 のとおり同じ出力を書く。
  代わりに、壊れたデータの扱いを [ADR 0022](0022-subsetting.md) と [ADR 0109](0109-subset-remaining-unsupported.md) に揃えられる。
- 同じフォントでも、残すグリフによって出力と誤りが分かれる。
  代わりに、壊れたレコードを読まないサブセット化では、HarfBuzz と同じ出力を保てる。

## 参考文献

- [ADR 0022](0022-subsetting.md)、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)、[ADR 0109](0109-subset-remaining-unsupported.md)
- HarfBuzz 15.1.0 `src/hb-subset-input.cc`、`src/hb-ot-cmap-table.hh`、`src/hb-subset-table.hh`、`src/OT/Var/VARC/VARC-subset.hh`、`src/OT/Var/VARC/VARC.cc`、`test/api/test-subset-varc.c`
- PR #419（2026-12-03）
