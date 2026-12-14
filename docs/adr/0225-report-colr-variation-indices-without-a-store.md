# ADR 0225: ItemVariationStore の無い COLR で DeltaSetIndexMap が行を指すとき、検証器は新しい Warning を報告し、差分 fuzz は違いを比べない

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz（`fuzz-hb/` の `diff_subset`）が、サブセット化の結果が HarfBuzz 15.1.0 と分かれる入力 `crash-8ef78bd91051a93d208225cabefc136c4159be43`（1006 バイト）を見つけた。
sofel のサブセット化は COLR の `SubsetError::Malformed` を返し、HarfBuzz は COLR を除いた 732 バイトの出力を書く。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断のうち `Severity::Error` と `Severity::Warning` のものを指す。
「変化量の番号」「無い行」は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の定義に従う。
この ADR では、次の言葉も使う。

- **ストア**：COLR の版 1 の ItemVariationStore。
- **写像**：COLR の版 1 の DeltaSetIndexMap。
- **確かめる番号**：[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の「実装すること」の COLR の節が確かめる番号。`validate_paints` が訪れる塗りと、その VarColorStop と、ClipList のすべての ClipBox の形式 2 の `varIndexBase` が 0xFFFFFFFF でないとき、0 ≤ k < n で `varIndexBase + k` が 0xFFFFFFFF 未満のものである（n は同じ節の表の数）。
- **写した行**：確かめる番号を、写像が空でなければ `DeltaSetIndexMap::map` で写した値、空ならその番号自身。[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `VarRows` と、sofel のサブセット化と同じ写し方である。
- **ストアの無い写像**：COLR の版 1 で、`itemVariationStoreOffset` が 0 であり、`varIndexMapOffset` が 0 でなく、写像が `DeltaSetIndexMap::new` で開けるもの。
- **ストアの無い行**：ストアの無い写像を持つ COLR で、0xFFFFFFFF でない写した行。この行は、どのストアからも引けない。

この入力の COLR は、ストアの無い写像を持ち、写した行の二つがストアの無い行である。
sofel のサブセット化は、ストアの無い行を引けないので `Malformed` を返す。
一方、検証器は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) が「実装しないこと」で決めたとおり、ストアが無いときは番号を確かめず、何も報告しない。
[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) は同じ箇所で、この形では差分 fuzz の違いが残りうると見込んでいた。
この入力で、その見込みが当たった。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（ファイルにはまだ無い、レビューでの決定である）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この ADR では、この方針を「持ち主の方針」と呼び、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と同じく二つの約束として読む。
一つ目は、sofel が欠陥のある表でも決まった結果で描けるなら、検証器は `Error` ではなく `Warning` を報告することである。
二つ目は、今まで検証器を通っていたフォントを、検証器の変更で `Error` にせず、今できている操作を失敗させないことである。
ストアが無ければ、sofel の描画は COLR の変化量を 0 として読むので、この表は `Warning` になる（「描画」の節）。

そこでこの ADR は、次の三つを決める。

- 検証器は、確かめる番号がストアの無い行に写るとき、`Warning` の新しい種類 `variation_index_without_store` を報告する。
- 差分 fuzz は、この種類を [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の認めた違い `warning:warned_variation_reference` の条件に加える。
- サブセット化は変えず、今と同じく `Malformed` を返す。

## 調査した事項

sofel はコミット `795d07068bf9ce61a9aa73119f00470c12dc2ebb` で、HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、`fuzz-hb` の `compare_subset`、`hb_subset`、`validate::sfnt`、`sofel_subset::subset` を呼ぶ調べのための一時的なプログラムで、このコミットからビルドした。
差分 fuzz の入力は、先頭の 6 バイト（`SubsetRequest::parse` が読む要求）と、続くフォントからなる。

### 入力と最小の再現

fuzz の入力の先頭の 6 バイトは `00 00 00 00 7f 5f` で、flags 0、グリフ 0 から 127、U+0020 から U+007F の要求である。
続く 1000 バイトのフォントは、HarfBuzz のテストのフォント `test/api/fonts/colr-null-store-sentinel-map.ttf` と同じ長さで、17 バイトだけが違う。
違うのは、OS/2 の 1 バイト（ファイルのオフセット 400）、name の文字列の 8 バイト（653 から 660）、COLR の写像の項目 0 と 1 の 8 バイト（880 から 887、COLR+112 から +119）である。
元のフォントの写像は 10 項目のすべてが 0xFFFFFFFF で、fuzz の入力では項目 0 が (256, 0) に、項目 1 が (0, 364) に変わっている。

この COLR は 152 バイトで、`itemVariationStoreOffset` は 0、写像は COLR+108 にある（形式 0、`entryFormat` 0x3F、10 項目）。
BaseGlyphList のグリフ 1 の塗りは COLR+44 の PaintVarRadialGradient（形式 7）で、`varIndexBase` は 0（COLR+60）である。
その VarColorLine の二つの VarColorStop の `varIndexBase` は 6 と 8 で、ClipBox は形式 1 である。
したがって確かめる番号は 0 から 9 で、写した行は番号 0 が (256, 0)、番号 1 が (0, 364)、ほかは 0xFFFFFFFF になる。

最小の再現として、COLR と head と maxp だけの 184 バイトのフォント `min.ttf` を作った。
COLR の BaseGlyphList はグリフ 0 の記録を一つ持ち、塗りは PaintVarSolid（形式 3、パレットの番号 0xFFFF、アルファ 1.0、`varIndexBase` 0、COLR+49）である。
写像は形式 0、`entryFormat` 0、1 項目で、番号 0 を (0, 0) に写す。
`itemVariationStoreOffset` は 0 である。
要求は先頭の 6 バイト `00 00 00 00 00 00`（グリフ 0、U+0020）とした。

元の入力と、そこから作った変種の結果は次のとおりである。
「検証器」の列は、sfnt の表の目録の `ChecksumMismatch`（`Warning`）を除いた診断である。

| 入力 | 写像とストア | 検証器 | sofel | HarfBuzz | `compare_subset` |
| --- | --- | --- | --- | --- | --- |
| fuzz の入力 | 番号 0 と 1 がストアの無い行を指す | なし | `Malformed`（COLR） | 732 バイト、COLR なし | `Err(Mismatch)` |
| fuzz の入力で、要求の flags に 0x8000（すべての軸を既定に固定）を足す | 同じ | なし | 728 バイト | 728 バイト | `Ok(Same)` |
| fuzz のフォントで、写像の項目 0 と 1 を 0xFFFFFFFF に戻す（変種 B） | すべて 0xFFFFFFFF | なし | 864 バイト | 864 バイト | `Ok(Same)` |
| fuzz のフォントで、`varIndexMapOffset` を 0 にする（変種 C） | 写像なし、ストアなし | なし | 732 バイト、COLR なし | 732 バイト、COLR なし | `Ok(Same)` |
| fuzz のフォントで、写像の項目 0 だけを 0xFFFFFFFF にする（変種 D） | 番号 1 だけがストアの無い行を指す | なし | `Malformed`（COLR） | 864 バイト、COLR あり | `Err(Mismatch)` |
| fuzz のフォントで、塗りの `varIndexBase` を 0xFFFFFFFF にする（変種 E） | 確かめる番号は 6 から 9 で、どれも 0xFFFFFFFF に写る | なし | 864 バイト | 864 バイト | `Ok(Same)` |
| `colr-null-store-sentinel-map.ttf`（書き換える前） | すべて 0xFFFFFFFF | なし | 864 バイト | 864 バイト | `Ok(Same)` |
| `min.ttf` | 番号 0 が (0, 0) | なし | `Malformed`（COLR） | 108 バイト、COLR なし | `Err(Mismatch)` |
| `min.ttf` で、写像の項目を 0xFFFFFFFF にする | すべて 0xFFFFFFFF | なし | 188 バイト | 188 バイト | `Ok(Same)` |
| `min.ttf` で、写像を除く | 写像なし、ストアなし | なし | 108 バイト | 108 バイト | `Ok(Same)` |
| `min.ttf` で、写像を 0 項目にする | 空の写像 | なし | `Malformed`（COLR） | 108 バイト | `Err(Mismatch)` |
| `min.ttf` で、`varIndexBase` を 5 にする | 番号 5 が最後の項目の (0, 0) に写る | なし | `Malformed`（COLR） | 108 バイト | `Err(Mismatch)` |
| `min.ttf` で、`varIndexBase` を 0xFFFFFFFF にする | 確かめる番号なし | なし | 180 バイト | 180 バイト | `Ok(Same)` |
| `min.ttf` で、塗りの `varIndexBase` を 0xFFFFFFFF にし、グリフ 0 の ClipBox の形式 2（`varIndexBase` 0）を足す | ClipBox の番号 0 から 3 が (0, 0) に写る | なし | `Malformed`（COLR） | 180 バイト、COLR あり | `Err(Mismatch)` |
| `min.ttf` で、写像を 2 バイトの項目 2 つと宣言し、項目のバイト列を 1 バイトで終える | 写像が開けない | COLR+53 に `Truncated`（`Error`） | `Malformed`（COLR） | 失敗する | `Ok(Skipped)` |

`min.ttf` には fvar が無いので、すべての軸を固定する要求は sofel でも HarfBuzz でも効かない。
すべての軸を固定する行は、fvar のある fuzz のフォントでだけ確かめた。

### sofel のサブセット化

`plan_store` は、ストアと写像のオフセットがどちらも 0 のときだけ、変化量を扱わずに戻る（[colr.rs#L102-L104](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-subset/src/tables/colr.rs#L102-L104)）。
すべての軸を固定するときも戻る（[#L118-L120](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-subset/src/tables/colr.rs#L118-L120)）。
そうでなければ、残す塗りと ClipBox の番号を写像で写し、0xFFFFFFFF でない行をストアから引き、引けなければ `Malformed` を返す（[#L129-L145](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-subset/src/tables/colr.rs#L129-L145)）。
ストアが無ければ、0xFFFFFFFF でない行はどれも引けない。
写像が空なら、番号をそのまま行とする（[#L105-L108](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-subset/src/tables/colr.rs#L105-L108)）。
この `Malformed` は、[ADR 0109](0109-subset-remaining-unsupported.md) が決めた、引けない変化量の番号の扱いである。

### 検証器

検証器の COLR の確かめは、`VarRows::new` がストアを開けたときだけ、確かめる番号を写して無い行を報告する（[colr.rs#L914-L954](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-read/src/colr.rs#L914-L954)）。
ストアのオフセットが 0 なら `VarRows::new` は `None` を返し、`validate_paints` も ClipBox の確かめも番号を確かめない（[#L459-L460](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-read/src/colr.rs#L459-L460)、[#L486-L488](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-read/src/colr.rs#L486-L488)）。
これは [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の決定どおりで、同じ ADR の境界の表は「COLR のストアのオフセットが 0 で、DeltaSetIndexMap も無い」入力に新しい診断を出さないとする。
写像が開けなければ、検証器は今も `Error` を報告し（上の表の最後の行）、差分 fuzz はそのフォントを比べない。

### HarfBuzz

HarfBuzz は、ストアがあり変化量の番号を集めたときだけ、COLR の番号の写し替えの表 `colrv1_variation_idx_delta_map` を作る（[hb-subset-plan.cc#L142-L156](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc#L142-L156)）。
写像があれば、すべての軸を固定しないかぎり、ストアが無くても写像の番号を写し替える（[#L158-L164](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc#L158-L164)）。
写し替えは、写像が空なら何もせず（[hb-subset-plan-var.cc#L842-L843](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan-var.cc#L842-L843)）、写した行が写し替えの表に無い番号を飛ばす（[#L852-L857](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan-var.cc#L852-L857)）。
ストアが無ければ写し替えの表は空なので、0xFFFFFFFF でない行に写る番号はどれも飛ばされ、写し替えの結果に残らない。
`Variable<T>::subset` は、すべての軸を固定しないとき、`varIdxBase` が 0xFFFFFFFF でなく写し替えの結果に無ければ失敗する（[COLR.hh#L394-L413](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Color/COLR/COLR.hh#L394-L413)）。
その失敗は表のサブセット化の失敗になり、COLR は空になったものとして出力から除かれる（[hb-subset-table.hh#L178-L182](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L178-L182)）。
失敗の経路はコードを読んでの理解で、COLR が出力に無いことは上の表のとおり動かして確かめた。

HarfBuzz が見るのは `varIdxBase` だけで、`varIdxBase + k`（k ≥ 1）の番号は見ない。
そのため、ストアの無い行を指すのが `varIdxBase` でない番号だけなら（変種 D）、HarfBuzz は COLR を残す。
sofel のサブセット化は `varIdxBase + k` の番号もすべて引くので、変種 D でも `Malformed` を返す。
写像もストアも無いとき（変種 C と、`min.ttf` から写像を除いたもの）は、sofel も HarfBuzz も COLR を除き、結果が同じになった。
sofel がこのとき COLR を除く経路は調べていない。

### 描画

ストアが無いとき、sofel の描画は COLR の変化量を 0 として読む。
`Instance::item_delta` は、ストアを開けなければ 0 を返す（[var.rs#L2091-L2107](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-font/src/var.rs#L2091-L2107)）。
COLR の版 1 の塗りの変化量は、HarfBuzz の形の描画（[v1.rs#L101-L124](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-color/src/v1.rs#L101-L124)）でも FreeType の形の描画（[ft_paint.rs#L85-L104](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-color/src/ft_paint.rs#L85-L104)）でも、写像で写した後にこの関数で読む。
ここまではコードを読んでの理解である。
`target/release/sofel-render --ppem 64 --color --glyph 1` で fuzz のフォントのグリフ 1 を既定の位置に描くと、128×128 の画像を書いて正常に終わった（`sofel-render` のコミットは確かめていない）。
既定でない位置の描画は、`sofel-render` に座標を渡す方法が無いので動かしていない。

### 既存のフォント

`target/testdata` の 149 の COLR（版 1 は 99）を Python のスクリプトで調べると、ストアのオフセットが 0 で写像のオフセットが 0 でないものは二つだった。
`colr-null-store-sentinel-map.ttf`（10 項目）と、`test/subset/data/expected/colrv1_partial_instance/sixtyfour_subset.default.all.SCAN=0,XELA=0,YELA=0.ttf`（1 項目）で、どちらも写像の項目のすべてが 0xFFFFFFFF である。
後者は HarfBuzz がすべての軸を固定してインスタンス化した出力の期待で、ストアを除き写像を残している。
どちらも、上の調べのためのプログラムで、sofel と HarfBuzz のサブセット化の結果が同じだった。
写像の項目がすべて 0xFFFFFFFF なら写した行も 0xFFFFFFFF なので、この ADR の診断は `target/testdata` のどのフォントにも出ないと見込む。

## 実装すること

### 診断の種類

`crates/sofel-read/src/diag.rs` の `Kind` に、次の種類を足す。
`Kind::severity`、`Kind::id`、詳細の欄（`outer` と `inner`）、`Display` は、`MissingVariationRow` と同じ形で持つ。

| 種類 | id | 重大度 | 報告する壊れ |
| --- | --- | --- | --- |
| `VariationIndexWithoutStore { outer, inner }` | `variation_index_without_store` | `Warning` | COLR の写した行が 0xFFFFFFFF でないのに、COLR がストアを持たない |

doc コメントは英語で、「COLR の変化量の番号が DeltaSetIndexMap で行に写るが、COLR に ItemVariationStore が無い。描画はその変化量を 0 として読む（root ADR 0225）」の意味を書く。
表示は「variation index maps to row ({outer}, {inner}), but COLR has no ItemVariationStore」の形とする。
`MissingVariationRow` の意味と報告する条件は変えない。

### COLR

- `crates/sofel-read/src/colr.rs` の `validate` は、ストアの無い写像があるとき、確かめる番号のそれぞれについて写した行を求める。
  写した行が 0xFFFFFFFF でなければ、`VariationIndexWithoutStore { outer, inner }`（`outer` は写した行の上位 16 ビット、`inner` は下位 16 ビット）を、その `varIndexBase` の欄の表の先頭からのオフセットで報告する。
  報告の単位とオフセットは、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `MissingVariationRow` と同じく、番号ごとに一つとする。
- 確かめる番号、写した行、報告のオフセットは、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `VarRows` と同じ定義を使い、二つ目の表を置かない。
  たとえば、`VarRows` がストアを `Option` で持ち、ストアが無いときは 0xFFFFFFFF でない写した行に新しい種類を報告する形にできる（実装の例で、決定ではない）。
- ストアのオフセットが 0 でないとき、写像のオフセットが 0 のとき、写像が開けないときは、新しい種類を報告しない。
  ストアのオフセットが 0 でないときの確かめは、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のとおりとする。
- 確かめは確保をしない（[ADR 0027](0027-variable-fonts.md) の「確保はしない」、[ADR 0098](0098-allocation-free-validator-modules.md)）。

### サブセット化

サブセット化は変えない。
ストアの無い行を引く残す塗りか ClipBox があれば、今と同じく `Malformed { tag: COLR }` を返す。
すべての軸を固定するときは、今と同じく出力を返す。

### 差分 fuzz の認めた違い

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) は、認めた違いの新しい条件を、違いを認める ADR で決めるとする。
この ADR は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の認めた違いの条件を広げる ADR である。

- `fuzz-hb/src/lib.rs` の `is_adr0221_warning`（[lib.rs#L254-L265](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/fuzz-hb/src/lib.rs#L254-L265)）が真を返す種類に、`Kind::VariationIndexWithoutStore` を足す。
  関数の名前は `is_warned_variation_reference` に改め、doc コメントを、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) とこの ADR が足した `Warning` の種類を指す文に直す。
- `Allowed::WarnedVariationReference` の doc コメントに、ADR 0225 の種類（COLR がストアを持たないのに写像が行を指す）を足す。
  理由の名前 `warning:warned_variation_reference` と、`compare_subset_results`、`compare_shape_results`、`allowed_source_difference` の振る舞いは変えない。
- したがって、元のフォントに `Error` が無く、新しい種類の診断が一つでもあれば、二つの結果が違うときに `Compared::Skipped`、同じときに `Compared::Same` になる。
  [ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の種類が先に判定される順（[lib.rs#L320-L340](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/fuzz-hb/src/lib.rs#L320-L340)）は変えない。

### 仕様書と記録

- [docs/specifications/fonts.md](../specifications/fonts.md) の 13 行（可変フォントの表）の、`missing_variation_row` を「ストアが開ければ」報告するとする文の後に、COLR がストアを持たず DeltaSetIndexMap が 0xFFFFFFFF でない行を指すときは `variation_index_without_store`（`Warning`）を報告すること、描画はその変化量を 0 として読むことを書く。
- [docs/specifications/verification.md](../specifications/verification.md) の 92 行（`warning:warned_variation_reference`）に、条件の種類としてこの ADR の `variation_index_without_store` を足す。
- 仕様書のどの変更にも、この ADR へのリンクを付ける。
- fuzz の入力のフォントはファイルとして置かない。
  このフォントは HarfBuzz のテストのフォント `colr-null-store-sentinel-map.ttf` を 17 バイト変えたもので、そのライセンスを確かめられないからである（[ADR 0002](0002-license-and-reuse.md)、[ADR 0088](0088-synthetic-test-fixtures.md)。[ADR 0219](0219-copy-cff2-charstrings-verbatim-without-subroutine-calls.md) の実装と同じ扱い）。
  テストは、`scripts/fetch-testdata.sh` が取得する固定版の HarfBuzz のフォントに 17 バイトの変更を書いて作り、`crates/sofel-read/tests/fuzz-inputs/README.md` に、置かない理由と変更の位置と値を記録する（テスト設計）。

### 書き足す ADR のステータス

この ADR は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の二つの部分に書き足す。
一つは「実装しないこと」の「ストアが無いときの確かめ」の項で、COLR の写像がある場合をこの ADR が確かめる。
もう一つは「実装すること」の「差分 fuzz の認めた違い」の節で、`warning:warned_variation_reference` の条件の種類をこの ADR が増やす。
[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のほかの決定（ストアが開けるときの `MissingVariationRow`、写像もストアも無い COLR に何も報告しないこと、GDEF の扱い）は変えない。

この二つは、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) が「確かめない」と決めた範囲を狭め、認めた違いの条件を広げるので、決定の変更として記録する。
ただし、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の決定を置き換えるのではなく、ストアが無い場合を書き足すので、種類は `supplement` とする。
この ADR を採択したら、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のステータスの行の値を、`accepted` から次の値に変える。

```text
superseded [{"part":"実装しないこと（ストアが無いときの確かめ）","by":["docs/adr/0225-report-colr-variation-indices-without-a-store.md"],"kind":"supplement","note":"COLR の DeltaSetIndexMap が開けてストアが無いときは、ADR 0225 が variation_index_without_store を報告する"},{"part":"実装すること（差分 fuzz の認めた違い）","by":["docs/adr/0225-report-colr-variation-indices-without-a-store.md"],"kind":"supplement","note":"warning:warned_variation_reference の条件に variation_index_without_store を足す"}]
```

[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の境界の表の「COLR のストアのオフセットが 0 で、DeltaSetIndexMap も無い → 新しい診断なし」の行は、この ADR の後も成り立つので、書き足しの対象にしない。

## 実装しないこと

- 新しい種類を `Error` にすること。
  描画は変化量を 0 として読むので、持ち主の方針により `Warning` とする。
- サブセット化を HarfBuzz に合わせること。
  [ADR 0109](0109-subset-remaining-unsupported.md) と [ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) と [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) は、引けない変化量の番号に `Malformed` を返すと決めている。
  HarfBuzz の捨て方は、ストアの無い行を指すのが `varIdxBase` か否かで分かれ（変種 D）、合わせる先として一貫しない。
- サブセット化で、ストアの無い行を 0xFFFFFFFF に写し直して出力を返すこと。
  描画と同じ読み方ではあるが、仕様が定めない直し方をサブセット化が決めることになり、HarfBuzz は COLR を除くので差分 fuzz の違いも消えない。
- 写像もストアも無い COLR で、`varIndexBase` が 0xFFFFFFFF でない塗りを報告すること。
  [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の境界の表がこの入力に新しい診断を出さないと決めており、sofel と HarfBuzz はどちらも COLR を除いて同じ結果になる（変種 C）。
  差分 fuzz の違いが無いので、この ADR では扱わない。
  確かめるなら、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のその行を置き換える別の ADR で決める。
- GDEF のストアが無いとき（版が 1.3 より前か、ストアのオフセットが 0）の VariationIndex と ConditionValue の確かめ。
  sofel のサブセット化が GDEF のストアを開けないと `Malformed` を返す経路はある（[gdef.rs#L56-L78](https://github.com/tett23/sofel/blob/795d07068bf9ce61a9aa73119f00470c12dc2ebb/crates/sofel-subset/src/layout/gdef.rs#L56-L78)）が、HarfBuzz の振る舞いを確かめておらず、fuzz の入力も無い。
- MATH、BASE、JSTF の Device と、VARC のストアの確かめ。
  [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じく範囲の外とする。
- `MissingVariationRow` の意味、条件、表示を変えること。
- `Allowed` に新しい理由を足すこと（トレードオフを参照）。

## 不変条件

この節の「新しい診断」は、種類が `VariationIndexWithoutStore` の診断を指す。
「前の実装」は、この ADR を実装する前の sofel（コミット `795d07068bf9ce61a9aa73119f00470c12dc2ebb`）を指す。
I5 と I6 の入力は、`Font::new` で開けて、検証器が `Error` を報告しないフォントとする。

- I1: COLR がストアの無い写像を持つとき、検証器が COLR に報告する新しい診断の多重集合は、確かめる番号のうち写した行 r が 0xFFFFFFFF でないものごとの `(その varIndexBase の欄のオフセット, VariationIndexWithoutStore { outer: r >> 16, inner: r & 0xFFFF })` の多重集合と等しく、どれも重大度は `Warning` である。
- I2: COLR がストアの無い写像を持たないとき（ストアのオフセットが 0 でないか、写像のオフセットが 0 か、写像が開けない）、検証器は新しい診断を報告しない。
- I3: どの入力でも、検証器の診断の列から新しい診断を除いたものは、前の実装の診断の列と等しい。
- I4: どの入力とどの `Input` でも、`sofel_subset::subset` の結果（出力のバイト列か誤り）と、描画とシェーピングの結果は、前の実装と等しい。
- I5: 元のフォントに新しい診断が一つでもあり、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の種類の診断が無いとき、`allowed_source_difference` は `Some(Allowed::WarnedVariationReference)` を返し、`compare_subset_results` と `compare_shape_results` は、結果が違えば `Ok(Compared::Skipped)` を、同じなら `Ok(Compared::Same)` を返す。
- I6: 元のフォントに新しい診断が無いとき、`allowed_source_difference`、`compare_subset`、`compare_subset_results`、`compare_shape`、`compare_shape_results` の結果は前の実装と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 写像もストアも無い（変種 C、`min.ttf` から写像を除いたもの） | 新しい診断なし、`compare_subset` は `Ok(Same)` | I2, I6 |
| ストアが無く、写像の項目がすべて 0xFFFFFFFF（変種 B、`min.ttf` の項目を 0xFFFFFFFF にしたもの、`colr-null-store-sentinel-map.ttf`、`sixtyfour_subset.default.all.SCAN=0,XELA=0,YELA=0.ttf`） | 新しい診断なし、`compare_subset` は `Ok(Same)` | I1, I6 |
| `varIndexBase` が 0xFFFFFFFF（変種 E、`min.ttf` の `varIndexBase` を 0xFFFFFFFF にしたもの） | 新しい診断なし | I1 |
| 最小の再現 `min.ttf`（`varIndexBase` の番号 0 が (0, 0) に写る） | COLR+49 に `{ outer: 0, inner: 0 }` が一つ、`Error` なし、サブセット化は今と同じ `Malformed`、`compare_subset` は `Ok(Skipped)` | I1, I3, I4, I5 |
| fuzz の入力（番号 0 が (256, 0)、番号 1 が (0, 364) に写る） | COLR+60 に `{ outer: 256, inner: 0 }` と `{ outer: 0, inner: 364 }` の二つ、`Error` なし、サブセット化は今と同じ `Malformed`、`compare_subset` は `Ok(Skipped)` | I1, I3, I4, I5 |
| fuzz の入力で、すべての軸を固定する | 上と同じ二つの診断、両方 728 バイトで `compare_subset` は `Ok(Same)` | I1, I4, I5 |
| `varIndexBase` でない番号だけがストアの無い行を指す（変種 D） | COLR+60 に `{ outer: 0, inner: 364 }` が一つ、サブセット化は今と同じ `Malformed`、`compare_subset` は `Ok(Skipped)` | I1, I4, I5 |
| 空の写像（`min.ttf` の写像を 0 項目にしたもの） | 番号 0 をそのまま行とし、COLR+49 に `{ outer: 0, inner: 0 }` が一つ | I1, I5 |
| 写像の項目の数を超える番号（`min.ttf` の `varIndexBase` を 5 にしたもの） | 最後の項目で写し、COLR+49 に `{ outer: 0, inner: 0 }` が一つ | I1, I5 |
| ClipBox の形式 2 の `varIndexBase` 0 だけがストアの無い行を指す | ClipBox の `varIndexBase` の欄に `{ outer: 0, inner: 0 }` が四つ、`compare_subset` は `Ok(Skipped)` | I1, I5 |
| 写像のオフセットが 0 でなく、写像が開けない | 今と同じ `Truncated`（`Error`）だけ、新しい診断なし | I2, I3 |
| ストアが開ける（[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の COLR の入力のすべて） | [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じ `MissingVariationRow` だけ、新しい診断なし | I2, I3 |
| ストアのオフセットが 0 でなく、ストアが開けない | 今と同じ診断だけ、新しい診断なし | I2, I3 |
| COLR の版 0 | 新しい診断なし | I2 |
| [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の既存のテストの入力 | 期待を変えずに通る | I2, I3, I6 |

再現の行と、変種 B から E の行と、`target/testdata` の二つのフォントの行の、サブセット化と `compare_subset` の今の結果は、「入力と最小の再現」の節で確かめた。
新しい診断と、実装の後の `Ok(Skipped)` は、実装が無いので、コードを読んでの期待である。
COLR の版 0 と、ストアが開けない行の入力は、まだ組み立てていない。

## 受けいれ条件

- A1: 不変条件 I1 から I6 のテストが通る。
- A2: 既存のテスト（`crates/sofel-read/tests/adr0221.rs`、`crates/sofel-conformance/tests/adr0221.rs`、`fuzz-hb/tests/adr0221.rs` を含む）が、期待を変えずに通る。
- A3: fuzz の入力 `crash-8ef78bd91051a93d208225cabefc136c4159be43` と、先頭の 6 バイトを付けた `min.ttf` と変種 D を `diff_subset` にかけると、違いを報告しない。
- A4: 実装の時に、`target/testdata` のどのフォントにも新しい診断が出ないことを `sofel-validate` で確かめる。
  出るフォントがあれば、その数と名前を実装のプルリクエストに書き、`Warning` の数を記録するテスト（[ADR 0157](0157-expose-font-validation-and-damage-summary.md) の CLI の期待など）の記録を同じプルリクエストで直す。
- A5: `sh fuzz-hb/run.sh diff_subset 600` を手元で動かし、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- 合成した表のテストは `crates/sofel-read/tests/adr0225.rs` に置き、名前を `adr0225_i<番号>_<内容>` とし、表は [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のテストと同じく `crates/sofel-read/tests/support/build.rs` の道具で組み立てる。
  - `adr0225_i1_i3_dangling_base_index_is_a_warning`：最小の再現の形（ストアなし、写像 1 項目 (0, 0)、PaintVarSolid の `varIndexBase` 0）で、新しい診断が一つ、`Error` が無いことを確かめる。
  - `adr0225_i1_dangling_index_after_the_base`：`varIndexBase` の番号は 0xFFFFFFFF に写り、`varIndexBase + 1` だけがストアの無い行に写る形（変種 D の形）で、その一つだけを報告することを確かめる。
  - `adr0225_i1_no_variation_rows_report_nothing`：写像の項目がすべて 0xFFFFFFFF の形と、`varIndexBase` が 0xFFFFFFFF の形で、新しい診断が無いことを確かめる。
  - `adr0225_i1_empty_map_and_index_past_the_map`：空の写像と、項目の数を超える番号の行を確かめる。
  - `adr0225_i1_clip_box_without_store`：ClipBox の形式 2 の四つの番号を確かめる。
  - `adr0225_i2_no_map_reports_nothing`：写像もストアも無い形で、新しい診断が無いことを確かめる。
  - `adr0225_i2_i3_store_present_keeps_adr0221`：ストアが開ける形で、`MissingVariationRow` が [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) のとおりで、新しい診断が無いことを確かめる。
  - `adr0225_i2_i3_map_that_does_not_open`：写像が開けない形で、`Truncated` だけを報告することを確かめる。
  - `adr0225_i3_kind_severity_and_id`：新しい種類の `Kind::severity` が `Warning`、`Kind::id` が `variation_index_without_store` であることを確かめる。
  - `adr0225_i1_i3_fuzz_input`：固定版の `colr-null-store-sentinel-map.ttf` に 17 バイトの変更を書いて作った fuzz の入力のフォントで、COLR+60 の二つの新しい診断と、ほかの診断が前の実装と同じ（sfnt の `ChecksumMismatch` だけ）であることを確かめる。
- サブセット化のテストは `crates/sofel-subset/tests/adr0225.rs` に置く。
  `adr0225_i4_subsetting_is_unchanged` は、fuzz の入力のフォントと最小の再現を、fuzz の入力と同じ要求でサブセット化して `Malformed { tag: COLR }` を、すべての軸を固定して fuzz のフォントをサブセット化して出力を返すことを確かめる。
  この ADR は描画とシェーピングのコードを変えないので、I4 の描画とシェーピングは、既存のテストが通ること（A2）で確かめる。
- 差分 fuzz のテストは `fuzz-hb/tests/adr0225.rs` に置く。
  - `adr0225_i5_fuzz_input_is_skipped`：fuzz の入力のフォントに先頭の 6 バイト `00 00 00 00 7f 5f` を付けた入力と、最小の再現と、変種 D の形で、`compare_subset` が `Ok(Compared::Skipped)` を返す（A3）。
  - `adr0225_i5_warned_source_is_an_allowed_difference`：最小の再現で、`allowed_source_difference` が `Some(Allowed::WarnedVariationReference)` を返し、`compare_subset_results` と `compare_shape_results` が違う二つの結果で `Compared::Skipped` を、同じ二つの結果で `Compared::Same` を返す。
  - `adr0225_i5_pinned_fuzz_input_is_the_same`：すべての軸を固定する要求で、fuzz の入力が `Ok(Compared::Same)` になる。
  - `adr0225_i6_sentinel_maps_are_the_same`：`colr-null-store-sentinel-map.ttf` と、写像もストアも無い形（変種 C）で、`allowed_source_difference` が `None` を返し、`compare_subset` が `Ok(Compared::Same)` を返す。
- I1 から I3 のテストを先に書き、失敗することを確かめてから実装する。
- fuzz の入力のフォントを使うテストは、テストのデータが無ければ飛ばし、`SOFEL_REQUIRE_TESTDATA` を設定すれば失敗する。
  wasm32-wasip1 ではテストのデータを読めないので、そこでは最小の再現と合成した表のテストが I1 から I3 を確かめる。
- `crates/sofel-read/tests/fuzz-inputs/README.md` に、置かない入力の節（`adr0225` の fuzz の入力）を足し、次のことを書く。
  - `diff_subset` が 2026-12-14 に見つけた入力 `crash-8ef78bd91051a93d208225cabefc136c4159be43`（1006 バイト）から、先頭の 6 バイト `00 00 00 00 7f 5f` を除いたフォント（1000 バイト）であること。
  - HarfBuzz のテストのフォント `colr-null-store-sentinel-map.ttf` の 17 バイト（OS/2 の 1 バイト、name の 8 バイト、COLR+112 から +119 の写像の項目 0 と 1）が変わったものであり、ライセンスを確かめられないのでファイルを置かないこと。テストが書く 17 バイトの位置と値。
  - COLR は 768 バイト目から 152 バイトで、ストアのオフセットが 0、写像は COLR+108 の 10 項目であり、項目 0 が (256, 0)、項目 1 が (0, 364) を指すこと。
  - `tests/adr0225.rs` が新しい診断を、`fuzz-hb/tests/adr0225.rs` が差分 fuzz の skip を確かめるのに使うこと。節の終わりには、既存の節と同じく root ADR 0225 へのリンクを付ける。
- 最小の再現は 184 バイトと小さいので、ファイルに置かず、テストの中で組み立てる。

## トレードオフ

- 利点：持ち主の方針のとおり、描画が読み進めるフォントは検証器を通り続け、ストアの無い行を指す写像は `Warning` として見える。
- 利点：差分 fuzz が、sofel が `Malformed` を返すと決めた入力で違いを報告しなくなる。
- 利点：サブセット化と描画を変えないので、今できている操作が失敗に変わらない。
  ストアの無い行を引く塗りを残すサブセット化は、すべての軸を固定しないかぎり今も `Malformed` なので、`Malformed` を保っても既存のフォントで新しく失敗するものは無い。
- 欠点：検証器を通り `Warning` だけを持つフォントでも、サブセット化は `Malformed` を返す（[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じ）。
- 欠点：`warning:warned_variation_reference` は、元のフォントに新しい診断があれば、その壊れと関係のない違いも skip する（[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じ）。
- 欠点：変化量の番号を引けないことを表す種類が二つになり、利用者はストアの有無で別の id を見る。
- 選ばなかった案：`MissingVariationRow` を使い回す。
  fuzz-hb を変えずに済み、ストアが無いことを「データが 0 個のストア」と読めば無い行の定義にも当てはまる。
  しかし、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) は `MissingVariationRow` を「ストアが開けるとき」の診断と定め（I1）、仕様書もそう書いている。
  使い回すと、その種類の意味を後から変えることになる。
  また、直し方が違う（番号かストアの行を直すか、ストアを足すか写像を除くか）二つの壊れを、利用者が id で見分けられなくなる。
  持ち主は、意味の違う壊れには新しい種類を好む。
- 選ばなかった案：`Allowed` に `warning:variation_index_without_store` を足す。
  比べ方（結果が違うときだけ skip し、サブセット化とシェーピングの両方に効く）も理由（sofel は [ADR 0109](0109-subset-remaining-unsupported.md) の `Malformed`、HarfBuzz は COLR を捨てる）も `warning:warned_variation_reference` と同じで、理由の名前もこの壊れに当てはまる。
  新しい理由を足すと、`allowed_source_difference` の判定の順と `compare_subset_results` の枝が増えるが、比べる範囲は変わらない。
- 選ばなかった案：`varIndexBase` だけを確かめ、HarfBuzz の失敗の条件に合わせる。
  変種 D のように `varIndexBase + k` だけがストアの無い行を指すときも sofel のサブセット化は `Malformed` を返すので、その入力で差分 fuzz の違いが残る。
  確かめる番号を [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と sofel のサブセット化に合わせると、`Malformed` になる入力をすべて覆う。
- 選ばなかった案：`Error` として報告する。
  持ち主の方針に反し、描けるフォントが検証器を通らなくなる。
- 選ばなかった案：サブセット化を、HarfBuzz のように COLR を除くか、ストアの無い行を 0xFFFFFFFF に写し直して成功させる。
  「実装しないこと」に書いた理由による。

## 参考文献

- [ADR 0022](0022-subsetting.md)、[ADR 0027](0027-variable-fonts.md)、[ADR 0098](0098-allocation-free-validator-modules.md)、[ADR 0109](0109-subset-remaining-unsupported.md)、[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)、[ADR 0157](0157-expose-font-validation-and-damage-summary.md)、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md)。
- [docs/specifications/fonts.md](../specifications/fonts.md) の 13 行（可変フォントの表）、[docs/specifications/verification.md](../specifications/verification.md) の 92 行（`warning:warned_variation_reference`）。
- HarfBuzz 15.1.0 の [src/hb-subset-plan.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc)、[src/hb-subset-plan-var.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan-var.cc)、[src/OT/Color/COLR/COLR.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Color/COLR/COLR.hh)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)、[test/api/test-subset-colr.c](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/test/api/test-subset-colr.c)。
- [OpenType の COLR 表](https://learn.microsoft.com/en-us/typography/opentype/spec/colr)、[可変フォントの共通の形式](https://learn.microsoft.com/en-us/typography/opentype/spec/otvarcommonformats)。
