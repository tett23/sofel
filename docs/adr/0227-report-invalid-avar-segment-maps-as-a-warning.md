# ADR 0227: 仕様に合わない avar の segment map に、検証器は Warning を報告し、差分 fuzz はシェーピングの違いを認める

Status: accepted-pending

## 文脈

定期の fuzz のワークフローを main（795d0706）で動かした実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761) で、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz の `diff_shape` が、入力 `crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906`（2353 バイト）で落ちた。
テキスト `A` のグリフ 1 の送り幅が、sofel では 600、HarfBuzz 15.1.0 では 609 である。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「segment map」は avar の軸ごとの、`positionMapCount` とそれに続く AxisValueMap の並びを、「写し」はその一つの組（fromCoordinate と toCoordinate）を指す。
「仕様に合わない segment map」は、写しを一つ以上持ち、次のどれかにあたるものを指す。

- -1 を -1 に、0 を 0 に、1 を 1 に写す三つの写しのどれかが無い。
- ある写しの fromCoordinate が、一つ前の写しの fromCoordinate 以下である。
- ある写しの toCoordinate が、一つ前の写しの toCoordinate より小さい。

違いの原因は、既定の位置の作り方の違いである。
HarfBuzz の `hb_font_create` は、座標を指定しない場合も `hb_font_set_variations(font, nullptr, 0)` を呼び、すべての軸の既定の値を avar に通して正規化する。
sofel の差分 fuzz は、[ADR 0027](0027-variable-fonts.md) の「既定のインスタンス」である空の `Location`（`Location::default_ref()`）でシェーピングする。
空の `Location` は avar を通さないので、正規化した座標はすべて 0 である。
仕様に合う segment map は 0 を 0 に写すので、二つは同じ座標になる。
この入力の segment map は 0 を 0 に写す写しを持たず、HarfBuzz は 0 を 0 でない値に写す。
その値から HVAR の差分が乗り、送り幅が 9 増える。
[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) も、差分 fuzz のシェーピングについて、この形を「avar の版 2 などで既定の位置が 0 以外の座標に写るフォントでは表れうるが、確かめていない」と予見していた（[0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md#L80](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/docs/adr/0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md#L80)）。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) が引くものと同じ）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この方針は、ファイルにはまだ無い、レビューでの決定である。
この ADR は、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と同じく、この方針を「持ち主の方針」と呼び、二つの約束として読む。
一つ目は、sofel が欠陥のある表でも決まった結果で描けるなら、検証器は `Error` ではなく `Warning` を報告することである。
二つ目は、今まで検証器を通っていたフォントを、検証器の変更で `Error` にしないことである。
sofel は、仕様に合わない segment map のフォントでも、HarfBuzz と同じ `map_float` の手順で決まった座標を求めて描く（「調査した事項」の節）。
したがって、一つ目の約束に従えば、検証器はこれを `Warning` として報告する。
差分 fuzz は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じく、この `Warning` のあるフォントのシェーピングが HarfBuzz と違っても、違いとして報告しない。
サブセット化は今のまま比べる。

## 調査した事項

### 再現

調べたのは、実行 49236232761 の成果物 `fuzz-hb-artifacts-diff_shape` の入力である（`gh run download -R tett23/sofel 49236232761`）。
フォントは HVAR、MVAR、avar（版 2）、fvar、gvar を持つ可変フォントで、6 個の軸を持つ。
入力を検証器にかけると、チェックサムの `Warning` のほかに診断は出ない。
差分 fuzz は、`Error` の無いフォントを、認めた違いにあたる `Warning` が無ければ比べるので、このフォントを比べる。

avar の軸 0（`wght`）の segment map は 5 個の写しを持ち、順に (-1 → -1)、(-0.5 → -0.3531)、(1.5226 → 1.75)、(0.5 → 0.65)、(1 → 1) である。
0 を 0 に写す写しが無い。
番号 3 の写し（0 から数える）は、fromCoordinate（0.5）が番号 2（1.5226）より小さく、toCoordinate（0.65）も番号 2（1.75）より小さい。

sofel-font に path で依存する使い捨てのプログラムで、二つの位置のグリフ 1 の送り幅を比べた。
`Location::default_ref()` では 600 だった。
`Location::new(&font, None, &[])`（座標を指定しない `Location::new`）では、正規化した座標が `[2733, 0, 547, 547, 0, 820]`（2.14 の固定小数、2733 / 16384 ≈ 0.1668）になり、送り幅は HarfBuzz と同じ 609 だった。
プログラムは、二つの `Location` で `font.instance(location).advance(GlyphId(1))` と `location.coords_normalized` を出すだけのもので、`cargo +1.99.1 run` で動かした。

### HarfBuzz の既定の位置

`hb_font_create` は、名前つきインスタンスを指定しないとき、`hb_font_set_variations(font, nullptr, 0)` を呼ぶ（[hb-font.cc#L2145-L2160](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-font.cc#L2145-L2160)）。
`hb_font_set_variations` は、指定の無い軸に fvar の既定の値を入れ、`hb_ot_var_normalize_coords` で正規化する（[hb-font.cc#L3099-L3144](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-font.cc#L3099-L3144)）。
この正規化が avar の segment map を当てる。
差分 fuzz の C の側は、この `hb_font_create` でフォントを作る（[fuzz-hb/c/shim.c#L84](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz-hb/c/shim.c#L84)）。

HarfBuzz の `SegmentMaps::map_float` は、写しが 2 個以上あるとき、値と等しい fromCoordinate が無ければ、値より大きい fromCoordinate を前から探し、その前の写しとの間で補間する（[hb-ot-var-avar-table.hh#L152-L244](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-avar-table.hh#L152-L244)）。
注釈は、これを仕様を広げた「error recovery」の手順と書く。
この入力の軸 0 では、0 は (-0.5, 1.5226) の区間で補間され、約 0.1668 になる。
avar の版 2 の ItemVariationStore が、この座標からほかの軸の座標も 0 でない値にする。

### sofel の既定の位置

空の `Location` は既定のインスタンスを表す（[ADR 0027](0027-variable-fonts.md)）。
`Instance::advance` は、`Location` の `hb_nonzero` が偽なら hmtx の送り幅をそのまま返す（[var.rs#L1296-L1301](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-font/src/var.rs#L1296-L1301)）。
差分 fuzz のシェーピングは `Location::default_ref()` を使う（[fuzz-hb/src/lib.rs#L408-L414](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz-hb/src/lib.rs#L408-L414)）。

座標を与えたときの sofel の正規化は、HarfBuzz の `map_float` を写した `map_float_direction` で segment map を当てる（[var.rs#L1050-L1122](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-font/src/var.rs#L1050-L1122)）。
上の再現の `Location::new` の結果が HarfBuzz と一致したのは、このためである。

### 今の検証器

avar の検証器は、版、頭の長さ、軸の数と fvar の軸の数の食い違い、版 2 の DeltaSetIndexMap と ItemVariationStore を調べる（[avar.rs#L186-L243](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/avar.rs#L186-L243)）。
segment map の写しの並びと、-1、0、1 の写しの有無は調べない。

### FreeType

FreeType 2.15.0（testdata.lock の 37515cf5）の `ft_var_load_avar` は、写しを読むだけで、並びも -1、0、1 の写しも確かめない（[ttgxvar.c#L430-L461](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/truetype/ttgxvar.c#L430-L461)）。
座標の写しは、値より大きい fromCoordinate を前から探して補間する（[ttgxvar.c#L2460-L2480](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/truetype/ttgxvar.c#L2460-L2480)）。

### OpenType の仕様

OpenType の avar の節は、写しを持つ segment map について "it must include at least three value maps: -1 to -1, 0 to 0, and 1 to 1" と書き、そのどれかが無ければ、その軸の座標を変えないと書く。
写しは fromCoordinate の昇順に並べ、toCoordinate は前の写しの値以上とし、それに反する写しは "may be ignored" と書く。
HarfBuzz、FreeType、sofel のどれも、必須の写し（-1、0、1）が無い場合と並びの乱れた場合に、この仕様のとおりには振る舞わない。

## 実装すること

### 診断の種類

`Kind` に、`Warning` の種類 `AvarSegmentMapInvalid { axis: u32, pair: Option<u32>, reason: AvarSegmentMapReason }` を足す。
`AvarSegmentMapReason` は `MissingRequiredMap`（-1、0、1 の写しのどれかが無い。`pair` は `None`）、`FromNotIncreasing`、`ToDecreasing`（`pair` は乱れた写しの番号）の三つの値を持つ。
名前の文字列は `avar_segment_map_invalid`、表示の文は `axis {axis}: {reason}; coordinates are mapped as HarfBuzz does` の形とする。

### 検証器

avar の検証器は、写しを一つ以上持つ軸ごとに、次を報告する。
診断のオフセットは、その軸の segment map の先頭（`positionMapCount` の位置）とする。

- -1、0、1 の写しのどれかが無ければ、`MissingRequiredMap` を一つ。
- fromCoordinate が前の写し以下の写しごとに、`FromNotIncreasing` を一つ。
- toCoordinate が前の写しより小さい写しごとに、`ToDecreasing` を一つ。

写しが 0 個の軸は報告しない。
仕様は写しの無い軸を許すからである。

### 差分 fuzz

`allowed_source_difference`（[fuzz-hb/src/lib.rs#L320-L340](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz-hb/src/lib.rs#L320-L340)）に、`avar_segment_map_invalid` の `Warning` のあるフォントを認めた違い `Allowed::InvalidAvarSegmentMap` として足す。
名前は `warning:avar_segment_map_invalid` とする。
`compare_shape_results`（[fuzz-hb/src/lib.rs#L452-L464](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz-hb/src/lib.rs#L452-L464)）は、`WarnedVariationReference` と同じく、`InvalidAvarSegmentMap` のときにも、二つの結果が違えば比べなかったものとする。
`compare_subset`（[fuzz-hb/src/lib.rs#L200-L215](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz-hb/src/lib.rs#L200-L215)）は変えず、このフォントのサブセット化も比べる。
サブセット化で同じ原因の違いが出るかは確かめていないので、比べる範囲を狭めない。

### 仕様書

`docs/specifications/fonts.md` の可変フォントの検証器の記述に、仕様に合わない segment map を `avar_segment_map_invalid`（`Warning`）として報告し、座標の写しは HarfBuzz の `map_float` のとおりであることを書く。
`docs/specifications/verification.md` の差分 fuzz の認めた違いの一覧に `warning:avar_segment_map_invalid` を足し、「次の四つである」の数を直す。
どちらもこの ADR へのリンクをつける。

### テストの入力

`crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906` のフォントの部分を、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例に合わせて `crates/sofel-read/tests/fuzz-inputs/adr0227-avar-without-zero-map.bin` に置く。
同じディレクトリの `README.md` に、入力の出どころ、除いた前後のバイトとテキスト（`A`）、使うテストを書き足す。

## 実装しないこと

- 差分 fuzz の sofel の側を、`Location::default_ref()` から `Location::new(&font, None, &[])` に変えること。
  HarfBuzz と同じ手順になり、この入力の違いは消える。
  ただし、差分 fuzz は、空の `Location` の経路を HarfBuzz と照合しなくなる。
  描画と PDF の出力は空の `Location` を使うので、差分 fuzz はその経路を照合し続ける。
- 空の `Location` が avar を通すように、[ADR 0027](0027-variable-fonts.md) の既定のインスタンスの意味を変えること。
  仕様に合うフォントでは結果が変わらず、仕様に合わないフォントのためだけに、`Location` のすべての使い手の前提を変えることになる。
- 仕様のとおりに、-1、0、1 の写しの無い軸の座標を変えない、または乱れた写しを無視すること。
  HarfBuzz と FreeType のどちらとも分かれる。
- 仕様に合わない segment map のフォントを、サブセット化が `Malformed` で拒むこと。
  sofel は描けるので、持ち主の方針に反する。
- 差分 fuzz のサブセット化を、このフォントで比べないこと。
  サブセット化で同じ原因の違いが出ることを確かめていないからである。
  見つかれば、別の ADR で決める。
- [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義を、持ち主の方針に合わせて書き直すこと。
  [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) と同じく、持ち主の方針を明文にする別の ADR で扱う（未決事項）。
- 仕様に合う segment map で、avar の版 2 の ItemVariationStore が既定の位置を 0 でない座標に写すフォント（すべての軸のピークが 0 の領域を持つものなど）を扱うこと。
  そのようなフォントがあるか、HarfBuzz と sofel で違いが出るかは確かめていない。
  見つかれば、別の ADR で決める。

## 不変条件

- I1: 写しを一つ以上持つ軸の segment map に -1、0、1 の写しのどれかが無ければ、検証器はその軸に `avar_segment_map_invalid`（`MissingRequiredMap`、`Warning`）を一つ報告する。
- I2: fromCoordinate が前の写し以下の写しごとに、検証器は `FromNotIncreasing` の `avar_segment_map_invalid` を一つ報告する。
- I3: toCoordinate が前の写しより小さい写しごとに、検証器は `ToDecreasing` の `avar_segment_map_invalid` を一つ報告する。
- I4: 仕様に合う segment map と、写しが 0 個の segment map には、検証器は `avar_segment_map_invalid` を報告しない。
- I5: `avar_segment_map_invalid` の `Warning` のあるフォントでは、`allowed_source_difference` が `Some(Allowed::InvalidAvarSegmentMap)` を返し、`compare_shape_results` は二つの結果が違っても違いを報告しない。
- I6: `crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906` を `check_diff_shape` に渡しても panic しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 写しが 0 個の軸 | 診断なし | I4 |
| (-1 → -1)、(0 → 0)、(1 → 1) だけの軸 | 診断なし | I4 |
| (-1 → -1)、(1 → 1) の 2 個の軸 | `MissingRequiredMap` が一つ | I1 |
| (-1 → -1)、(0 → 0)、(0 → 0.1)、(1 → 1) | 番号 2 に `FromNotIncreasing` が一つ | I2 |
| (-1 → -1)、(0 → 0)、(0.5 → 0.6)、(0.7 → 0.5)、(1 → 1) | 番号 3 に `ToDecreasing` が一つ | I3 |
| (-1 → -1)、(0 → 0)、(0.5 → 0.5)、(0.7 → 0.5)、(1 → 1)（toCoordinate が等しい） | 診断なし | I4 |
| `crash-046ca2c4…` | 軸 0 に `MissingRequiredMap`、番号 3 の `FromNotIncreasing` と `ToDecreasing`、`check_diff_shape` が戻る | I1, I2, I3, I5, I6 |

## 受けいれ条件

- A1: I1 から I6 のテストが通る。
- A2: `sh fuzz-hb/run.sh --seeds diff_shape 600` を手元で動かし、`avar_segment_map_invalid` のあるフォントの違いで落ちないことを確かめ、コマンドと結果を実装のプルリクエストに書く。
  ほかの違いで落ちたら、その入力と違いを書く。
- A3: マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、`fuzz-hb (diff_shape)` が `avar_segment_map_invalid` のあるフォントの違いで落ちないことを確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- `crates/sofel-read/tests/` に、avar の表を組み立てて検証器にかけるテスト `adr0227_i1_missing_required_map`、`adr0227_i2_from_not_increasing`、`adr0227_i3_to_decreasing`、`adr0227_i4_valid_maps_are_quiet` を足す。境界の入力の表の行を、それぞれ一つ以上含める。
- `fuzz-hb/tests/adr0227.rs` に、テストの入力を使う `adr0227_i5_i6_invalid_avar_is_allowed` を足す。
  `allowed_source_difference` の戻り値と、`check_diff_shape` が戻ることを確かめる。
- 実装の前に、I1、I2、I3、I5、I6 のテストが落ちることを確かめる。

## トレードオフ

差分 fuzz の手順を HarfBuzz に合わせる案は、変更が小さく、検証器も変えない。
この ADR は、それを採らず、検証器の `Warning` と認めた違いを足す。
差分 fuzz が確かめたいのは sofel の既定のインスタンスの振る舞いで、それを HarfBuzz の既定の位置の作り方に置きかえると、空の `Location` の経路を確かめなくなるからである。
また、持ち主の方針の「おかしいということは検証したい」に従い、仕様に合わない segment map を検証器で見えるようにする。
代わりに、仕様に合わない segment map のフォントでは、差分 fuzz がシェーピングの違いを見落とす。

診断の種類を一つにまとめ、三つの理由は種類の欄に持たせる。
三つの理由はどれも同じ segment map の欠陥で、呼び出し側が絞り込む名前を増やさないためである。

## 参考文献

- [OpenType Specification 1.9.1, avar — Axis Variations Table](https://learn.microsoft.com/en-us/typography/opentype/spec/avar)
- [HarfBuzz 15.1.0 `src/hb-ot-var-avar-table.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-avar-table.hh)、[`src/hb-font.cc`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-font.cc)
- [FreeType 2.15.0 `src/truetype/ttgxvar.c`](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/truetype/ttgxvar.c)
- 定期の fuzz の実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761)
