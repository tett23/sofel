# ADR 0220: sofel-font の HarfBuzz に合わせる読み取りで、head と cmap を HarfBuzz の sanitize と二分探索のとおりに読む

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の `diff_shape` の fuzz の対象は、sofel のシェイピングを HarfBuzz 15.1.0 の `hb_shape` と比べる。
比べるのは、検証器（`sofel_read::validate::sfnt`）が重大度 `Error` の診断を一つも報告しないフォントだけである（[fuzz-hb/src/lib.rs#L130-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L130-L141)、[#L376-L385](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L376-L385)）。

この対象が見つけた入力のうち 42 個は、根本の原因で三つに分かれる。

- 原因 1（28 個）：cmap の版が 0 でない。
  HarfBuzz は cmap を無いものとして扱い、どの文字もグリフ 0 になる。
  sofel は版を見ずに引く。
- 原因 2（12 個）：head の `magicNumber` が 0x5F0F3CF5 でない。
  HarfBuzz は head を無いものとして扱い、`unitsPerEm` を 1000 とする。
  sofel は格納された `unitsPerEm` を使う。
- 原因 3（2 個）：cmap の符号化の記録が (platformID, encodingID) の昇順に並んでいない。
  HarfBuzz は記録を二分探索で引き、並びが乱れていると見つけ損なう。
  sofel は記録を先頭から順に見る。

三つとも、FreeType は受けいれる。
FreeType は cmap の版を読まず（[ttcmap.c#L4362-L4374](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/sfnt/ttcmap.c#L4362-L4374)）、head の `magicNumber` が違っても追跡の記録を出すだけである（[ttload.c#L270-L276](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/sfnt/ttload.c#L270-L276)）。
検証器は、原因 2 の `BadMagicNumber` と原因 3 の `RecordsNotSorted` を `Warning` とし、原因 1 には何も報告しない。
仕様書は `Error` を「ビューを作れない、または読み取りの結果が仕様の意図と異なる」ものと定める（[docs/specifications/fonts.md](../specifications/fonts.md) の 92 行）。
FreeType の読み取りはこれらのフォントで仕様の意図どおりに進むので、`Error` に上げる理由は無い。

そこで、[ADR 0204](0204-invalid-hhea-vhea-like-harfbuzz.md) が hhea と vhea で決めたのと同じく、HarfBuzz と比べる経路だけを HarfBuzz に合わせる。
この ADR は、`sofel-font` の HarfBuzz に合わせる読み取りが、head と cmap を HarfBuzz の sanitize と探索のとおりに読むと決める。

## 調査した事項

sofel はコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76`、HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）、FreeType は `testdata.lock` のコミット `37515cf56ba3349656049edbed89ffc6f6466f2d` で読んだ。
動かしたのは、release でビルドした `diff_shape`、`tools/hb-dump/build.sh` で作った `hb-dump --cmap`、`sofel-read` と `sofel-font` だけに依存する使い捨てのプログラム（検証器の診断、`nominal_glyph_raw`、`hb_units_per_em`、`Instance::advance` を出す）である。

### 用語

- **HarfBuzz の経路**：`sofel-font` の読み取りのうち、HarfBuzz の `ot` のフォントの関数と同じ値を返すと決めたもの。
  文字からグリフの四つの関数（`Font::nominal_glyph`、`nominal_glyph_raw`、`variation_glyph`、`variation_glyph_raw`）、`Font::hb_units_per_em` とそれを使う送り幅と拡大縮小、HarfBuzz の手順のグリフの箱と幻の点（`hb_glyf.rs`、`HbScale::glyf_extents`、`HbScale::v_origin_scaled`、`Instance::glyf_extents`）、`style_value` である。
- **FreeType の経路**：FreeType と同じ値を返すと決めた読み取り。
  `Font::head`、`Font::units_per_em`、`Font::ft_*`、`ft_glyf.rs`、輪郭の読み込みとヒンティングである。
- **HarfBuzz の head の確かめ**：表の目録の `head`（`bhed` ではない）が 54 バイト以上あり、版の major が 1 で、`magicNumber` が 0x5F0F3CF5 であること。
  HarfBuzz の `head::sanitize`（[hb-ot-head-table.hh#L104-L111](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-head-table.hh#L104-L111)）と同じ条件である。
- **記録の二分探索**：HarfBuzz の `find_subtable` が、cmap の符号化の記録を表に書かれた順のまま二分探索すること（下の「HarfBuzz の cmap の探索」）。

### 再現と境界の入力の実測

最小のフォントを作り、`diff_shape` と `hb-dump --cmap` にかけた。
フォントは head、hhea、hmtx、maxp、cmap を持ち、`unitsPerEm` は 2048、cmap は U+0041 と U+0042 をグリフ 1 と 2 に対応させる形式 4 の一つのサブテーブルを持つ。
変えないフォントでは、sofel と HarfBuzz は同じ結果を返した。
次の表のフォントでは、どれも検証器は `Error` を報告しなかった。

| フォント | sofel | HarfBuzz |
| --- | --- | --- |
| cmap の版が 1、2、0xFFFF | "A" はグリフ 1 | グリフ 0 |
| 記録が (4,3)、(3,1) の順 | グリフ 1 | グリフ 0 |
| 記録が (3,1)→1、(0,3)→2 の順 | グリフ 1 | グリフ 1 |
| 記録が (1,1)→1、(1,2)→2、(1,3)→3 の順（昇順） | グリフ 1 | グリフ 2 |
| 記録が (3,1)→1、(3,1)→2、(3,1)→3 の順 | グリフ 1 | グリフ 2 |
| 記録が (0,3)→形式 4、(3,1)→形式 14 の順 | グリフ 1 | グリフ 0 |
| `magicNumber` が 0x12345678 か 0x5F0F3CF4、hmtx なし | 送り幅 1024 | 送り幅 500 |
| head の版が 1.1、hmtx なし | 送り幅 1024 | 送り幅 1024 |
| `unitsPerEm` が 15、hmtx なし | 送り幅 500 | 送り幅 500 |
| `unitsPerEm` が 16、hmtx なし | 送り幅 8 | 送り幅 8 |

検証器は、cmap の版が 2 のフォントに診断を出さず、記録が (4,3)、(3,1) の順のフォントに `RecordsNotSorted` を、`magicNumber` が 0x12345678 のフォントに `BadMagicNumber` を、どれも `Warning` として出した。
昇順の (1,1)、(1,2)、(1,3) の行と同じ記録が三つの行は、三つの原因に無かった違いで、検証器は `Warning` も出さない。
`RecordsNotSorted` は前の記録より小さい記録だけを報告し、等しい記録を報告しないからである（[check.rs#L93-L97](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/cmap/check.rs#L93-L97)）。

fuzz の入力でも、原因を一つずつ直すと違いが消えた。
`crash-bbcad6fc6cf824231e00e24becadef35a703cc24`（cmap の版 0x7900）は版を 0 にすると、原因 2 の 12 個はどれも `magicNumber` を直すと、`crash-2f31ace51828e18aab5d88c0020eb9a786854515`（記録が (2048,3)、(3,1) の順）は記録を並べ替えると、HarfBuzz と同じになる。

head が 53 バイトのフォント（実測）と版の major が 2 のフォント（コードを読んでの期待）では、`Font::new` が `FontError::NoHead` を返すので、`diff_shape` は比べない（[head.rs#L24-L38](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/head.rs#L24-L38)）。
`Font::for_shaping` は、このとき `unitsPerEm` 1000 の代わりの head を使う（[lib.rs#L570-L583](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L570-L583)）。

### sofel の cmap の読み取り

`Cmap::new` は版を読むが、確かめない（[cmap/mod.rs#L55-L80](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/cmap/mod.rs#L55-L80)）。
`Font::open` の `best_subtable` は、HarfBuzz の順の各項目について記録を先頭から順に見て、サブテーブルが読めて形式 14 と 15 でない最初の記録を選び、選んだ項目で文字の付けかえ（`Remap`）を決める（[lib.rs#L332-L374](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L332-L374)、[#L634-L653](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L634-L653)）。
`uvs_subtable` は、(0,5) の記録を順に見て、最初の形式 15 か最後の形式 14 を選ぶ（[#L520-L536](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L520-L536)）。
四つの関数はどれもこの選択を使う（[#L779-L850](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L779-L850)）。
シェイピングは `_raw` の二つを使い、基準線とメトリクスの代わりの値の計算と `sofel-render` と `sofel-paint` の `--char` は `nominal_glyph` を使う。

FreeType の経路は、この選択を使わない。
`Font::ft_charmap_glyph` は FreeType の charmap を使い、自動ヒンターは sfnt では自分の Unicode の cmap を引く（[autofit/mod.rs#L766-L775](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-outline/src/autofit/mod.rs#L766-L775)）。
そのため、四つの関数を変えても FreeType の経路は変わらないと見込む（コードを読んでの判断で、FreeType の適合テストは動かしていない）。

### HarfBuzz の cmap の探索

`cmap::sanitize` は、版が 0 でなければ cmap を拒む（[hb-ot-cmap-table.hh#L2491-L2498](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2491-L2498)）。
拒んだ表は長さ 0 の blob になり、アクセラレータは何も選ばずに戻る（[#L2175-L2179](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2175-L2179)）。
そのため、`get_nominal_glyph` はどの文字にも偽を返し、異体字のサブテーブルも Null のままである。

記録の配列は `SortedArray16Of<EncodingRecord>` で、sanitize は並びを確かめない。
`find_best_subtable` は、(3,0)、(3,10)、(0,6)、(0,4)、(3,1)、(0,3)、(0,2)、(0,1)、(0,0)、(1,0)、(1,0xFFFF) の順に `find_subtable` を呼び、最初に null でない結果を選ぶ（[#L2121-L2168](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2121-L2168)）。
`find_subtable` は記録を二分探索し、見つけた記録のオフセットが 0 なら null を返す（[#L2456-L2468](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2456-L2468)）。
サブテーブルの形式は見ないので、形式 14 の記録を選ぶと `CmapSubtable::get_glyph` が偽を返し（[#L1596-L1612](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L1596-L1612)）、次の項目には進まない。

二分探索の `hb_bsearch_impl` は、`min = 0`、`max = 件数 - 1` から始め、`mid = (min + max) / 2`（符号なしで足して 2 で割る）の記録と鍵を比べる（[hb-algs.hh#L1404-L1436](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-algs.hh#L1404-L1436)）。
鍵が小さければ `max = mid - 1`、大きければ `min = mid + 1` とし、等しければその記録を返す。
比べの `EncodingRecord::cmp` は platformID を比べ、等しければ、鍵の encodingID が 0xFFFF でないときだけ encodingID を比べる（[#L1730-L1741](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L1730-L1741)）。
そのため、鍵 (1,0xFFFF) は platformID が 1 のどの記録とも等しく、どれを返すかは `mid` のたどり方で決まる。
実測の (1,1)、(1,2)、(1,3) の行と同じ (3,1) が三つの行は、どちらも `mid = 1` の記録を返した。
`find_variation_selector_subtable` は記録を順に見るので（[#L2470-L2487](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2470-L2487)）、異体字では版のほかに違いが無い。

### sofel と HarfBuzz の head

sofel の `Font::open` は、glyf も CFF も sbix も無いフォントでは `bhed` を先に読み、無ければ `head` を読む（[lib.rs#L598-L606](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L598-L606)）。
`Head::new` は 54 バイトと版の major が 1 であることだけを確かめる。
`Font::hb_units_per_em` は、この head の `unitsPerEm` が 16 から 16384 の外のときだけ 1000 を返し、`magicNumber` も表が `bhed` かどうかも見ない（[#L852-L862](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L852-L862)）。
`style_value` は `macStyle` で ital を決め、OS/2 が無いときは wdth と wght も決める（[layout_query.rs#L225-L231](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/layout_query.rs#L225-L231)）。
glyf のビューは `indexToLocFormat` と `glyphDataFormat` で loca の形を決め、`Font::open` が `Font::head` の head から一つだけ作って、HarfBuzz の経路と FreeType の経路の両方が使う（[#L691](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/lib.rs#L691)）。

HarfBuzz は、`head::sanitize` が拒んだ表を、全部のバイトが 0 の Null の表として読む（[hb-machinery.hh#L325-L342](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-machinery.hh#L325-L342)）。
`bhed` は読まない（ソースに `bhed` の語は無い）。
Null の head から、HarfBuzz の経路は次の値を得る。

- `get_upem` は 1000 を返し（[hb-ot-head-table.hh#L50-L55](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-head-table.hh#L50-L55)）、hmtx が無いときの横の送り幅はその半分の 500 である（[hb-ot-hmtx-table.hh#L276](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-hmtx-table.hh#L276)）。
- `macStyle` は 0 で、ital は OS/2 の斜体の印だけで決まり、OS/2 が無ければ wdth と wght は 100 と 400 になる（[hb-style.cc#L99-L128](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-style.cc#L99-L128)）。
- `indexToLocFormat` は 0 で、glyf のアクセラレータは loca を短い形で読む（[OT/glyf/glyf.hh#L220-L224](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L220-L224)）。

`macStyle` と loca の形の違いは、コードを読んでの期待で、動かしていない。
原因 2 の `crash-649604de2d2df8eea58957d8aeb052b53411d75d` は `unitsPerEm` が 1000 で hmtx を持ち、違いはマークの位置（sofel は x、y のずれ 0、HarfBuzz は 250、-62）にある。
`magicNumber` を直すと違いは消えるが、Null の head のどの欄が位置を変えるのかは突き止めていない（未確認）。

### サブセット化の cmap と head

`sofel-subset` の cmap のアクセラレータは、版が 0 の表だけを受け、記録の二分探索とオフセット 0 の扱いを HarfBuzz と同じく写している（[cmap_accel.rs#L53-L139](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/cmap_accel.rs#L53-L139)）。
そのため、サブセット化には原因 1 と 3 が無いと見込む（コードを読んでの期待で、`diff_subset` では動かしていない）。
head については、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) が決めた HarfBuzz の head の確かめを、`sofel-subset` が三か所に書いている（[glyf.rs#L45-L58](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/glyf.rs#L45-L58)、[#L521](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/glyf.rs#L521)、[mod.rs#L404-L413](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/mod.rs#L404-L413)）。
サブセット化の hmtx の既定の送り幅は `hb_units_per_em` から作る。

## 実装すること

### HarfBuzz の head のビュー

- `Font` に HarfBuzz の head のビューを持たせ、`pub fn hb_head(&self) -> Option<Head<'a>>` で公開する。
  表の目録の `head` を `Head::new` で読み、`magicNumber` が 0x5F0F3CF5 のときだけ `Some` とする。
  `bhed` は読まない。
  `Font::new` と `Font::for_shaping` のどちらで開いても、同じ規則で作る。
- `Font::head` と `Font::units_per_em` は変えない。
- `Font::hb_units_per_em` は、`hb_head` が `None` なら 1000 を返す。
  `Some` なら、今と同じく `unitsPerEm` が 16 から 16384 の外のとき 1000 を返す。
- `style_value` は、`macStyle` を `hb_head` から読み、`None` なら 0 とする。
- `Font` に、HarfBuzz の経路の glyf のビューを、`Font::head` から作るビューとは別に持たせる。
  `indexToLocFormat` と `glyphDataFormat` は `hb_head` から読み、`None` なら 0 とする。
  `hb_glyf.rs`、`HbScale::glyf_extents`、`HbScale::v_origin_scaled`、`Instance::glyf_extents` はこのビューを使い、`ft_glyf.rs` と輪郭の読み込みは今のビューのままとする。
  二つのビューの作り方が同じになるフォント（`hb_head` が `Some` で、`Font::head` も `head` の表から読んだもの）では、同じ値を二度作らなくてよい。
- `sofel-subset` の HarfBuzz の head の確かめ（`head_sanitizes` と `tables::head` の条件）を、`Font::hb_head` の有無で置き換える。
  サブセット化の振る舞いは変えない。

### HarfBuzz の cmap のビュー

- `Font::open` は、cmap の版が 0 でなければ、文字の対応のサブテーブルも異体字のサブテーブルも無いものとし、`Remap` を `None` とする。
- 文字の対応のサブテーブルは、HarfBuzz の順の各項目について、記録の二分探索で一つの記録を探して選ぶ。
  - 二分探索は、表に書かれた順の記録の上で、`min`、`max`、`mid` を `hb_bsearch_impl` と同じ式で動かす。
  - 比べは、platformID を比べ、等しければ、項目の encodingID が 0xFFFF でないときだけ encodingID を比べる。
  - 見つけた記録のオフセットが 0 なら、その項目では見つからなかったものとし、次の項目に進む。
  - 見つけた記録のオフセットが 0 でなければ、その記録で選択を終える。
    サブテーブルが読めないときと、形式が 14 か 15 のときも、ほかの記録に進まず、文字の対応のサブテーブルを無いものとする。
  - `Remap` は、選択を終えた項目で今と同じく決める。
- 二分探索は確保をせずに行う（[ADR 0010](0010-font-foundation.md) の「確保なし」）。
  記録を番号で引く関数が要れば、`sofel_read::cmap::Cmap` に足してよい。
- 異体字のサブテーブルの選び方は、版の確かめのほかは変えない。
- 四つの関数の注釈に、版と二分探索のことを書く。

### 検証器

- 検証器は変えない。
  `BadMagicNumber` と `RecordsNotSorted` は `Warning` のままとし、cmap の版には今と同じく何も報告しない。

### 仕様書

[docs/specifications/fonts.md](../specifications/fonts.md) の次の箇所に書き、この ADR へのリンクを付ける。

- 98 行（cmap のサブテーブルの選び方）：版が 0 でない cmap を無いものとすること、記録を HarfBuzz の二分探索で引き、見つけた記録をそのまま使うこと。
- 100 行（`unitsPerEm` を 1000 とみなす条件）：HarfBuzz の head の確かめを通らない head でも 1000 とすること。
- 138 行（`style_value`）：HarfBuzz の head の確かめを通らない head の `macStyle` を 0 とすること。

### 回帰テストの入力

- `crates/sofel-font/tests/fuzz-inputs/` を作り、fuzz の入力と、その記録の README.md を置く（テスト設計を参照）。

## 実装しないこと

- 検証器の重大度を変えることと、cmap の版や等しい記録に新しい診断を足すこと。
  どれも FreeType は受けいれ、読み取りは仕様の意図どおりに進む。
  診断（`Warning`）を足すかは、別の ADR で決める。
- FreeType の経路と、`sofel-read` の `Cmap` と `Head` の読み方を変えること。
  `sofel-read` は表を書かれたとおりに読む層で、HarfBuzz に合わせる判断は `sofel-font` で行う（[ADR 0010](0010-font-foundation.md)）。
  記録を番号で引く関数を足すことは、読み方を変えないので、この限りでない。
- HarfBuzz の `cmap::sanitize` の残りを写すこと。
  記録の配列が収まらない cmap と、サブテーブルが sanitize を通らない cmap を、HarfBuzz は表ごと拒むが、どちらも検証器が `Error`（`Truncated`、`OffsetOutOfBounds` など）を報告するので、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の比べから外れる。
- `sofel-subset` の cmap のアクセラレータを変えること。
  サブテーブルが sanitize を通らないとき、`sofel-subset` はそのサブテーブルだけを Null とし、HarfBuzz は表ごと拒む違いは残る。
- `crash-649604de…` のマークの位置の違いの仕組みを突き止めること（A3 で、この ADR の直しで消えるかを確かめる）。
- HarfBuzz の `hb_ot_fetch` が読む head の箱の欄（`xMin` など）に対応する読み取りを足すこと。

## 不変条件

I1 から I4 は cmap を持つフォントについて、I5 から I10 はすべてのフォントについて述べる。
「前の実装」は、コミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` の実装を指す。
「参照の探索」は、HarfBuzz の `find_best_subtable`、`find_subtable`、`hb_bsearch_impl` を「HarfBuzz の cmap の探索」の節のとおりに写し、選んだ記録の番号（または無し）を返す、テストに置く関数を指す。

- I1: cmap の版が 0 でなければ、どの文字 `c` とセレクタ `s` についても、`nominal_glyph(c)`、`nominal_glyph_raw(c)`、`variation_glyph(c, s)`、`variation_glyph_raw(c, s)` は `None` である。
- I2: cmap の版が 0 のとき、文字の対応に使う記録は、参照の探索が返す記録と等しい。
  参照の探索が無しを返せば、`nominal_glyph_raw` はどの文字でも `None` である。
- I3: cmap の版が 0 で、I2 の記録のサブテーブルが読めないか形式 14 か 15 なら、`nominal_glyph_raw` はどの文字でも `None` である。
- I4: cmap の版が 0 で、記録が (platformID, encodingID) の狭義の昇順に並び、platformID が 1 の記録が一つ以下で、HarfBuzz の順のどの項目に合う記録もオフセットが 0 でなく、そのサブテーブルが読めて形式 14 と 15 でないとき、四つの関数は、どの文字でも前の実装と同じ値を返す。
- I5: `hb_head` が `None` なら、`hb_units_per_em()` は 1000 であり、hmtx のデータが無いフォントの既定の位置の `Instance::advance` はどのグリフでも 500 である。
- I6: `hb_head` が `Some` なら、`hb_units_per_em()` は、その `unitsPerEm` が 16 から 16384 にあればその値、なければ 1000 である。
- I7: `Font::head()` と `Font::units_per_em()` は、どの入力でも前の実装と同じ値を返す。
- I8: 検証器の診断の列は、どの入力でも前の実装と同じである。
- I9: `hb_head` が `None` なら、`style_value` の ital は OS/2 の `fsSelection` の斜体の印だけで決まり、OS/2 が無ければ ital、wdth、wght は `macStyle` によらず 0、100、400 である。
- I10: `hb_head` が `None` のとき、HarfBuzz の経路の glyf のビューは `indexToLocFormat` によらず loca を短い形で読み、FreeType の経路の glyf のビューは前の実装と同じ形で読む。

期待の欄の「実測」は調査した事項で確かめた値で、「読み」はコードを読んでの期待である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| cmap の版が 0、記録 (3,1) が一つ | 今と同じ対応 | I2, I4 |
| cmap の版が 1（0 の次）、2、0xFFFF | どの文字も `None`（実測） | I1 |
| cmap の版が 1 で、(0,5) の形式 14 を持つ | 異体字も `None`（読み） | I1 |
| cmap の版が 0、記録が 0 個 | どの文字も `None`（読み） | I2 |
| 記録が (4,3)、(3,1) の順 | どの文字も `None`（実測） | I2 |
| 記録が (3,1)→1、(0,3)→2 の順 | "A" はグリフ 1（実測、今と同じ） | I2 |
| 記録が (1,1)→1、(1,2)→2、(1,3)→3 の順 | "A" はグリフ 2（実測） | I2 |
| 記録が (1,1)→1、(1,2)→2 の順 | "A" はグリフ 1（読み、`mid = 0`） | I2 |
| 記録が (3,1) で三つ | "A" はグリフ 2（実測） | I2 |
| 記録が (0,3)→形式 4、(3,1)→形式 14 の順 | どの文字も `None`（実測） | I3 |
| (0,3) が正しく、(3,1) のオフセットが 0 | (0,3) の対応（読み。検証器は `OffsetOutOfBounds` を報告する） | I2 |
| head が 54 バイト、版 1.0、`magicNumber` が正しい | `hb_units_per_em` は今と同じ | I6, I7 |
| `magicNumber` が 0x5F0F3CF4（1 だけ違う）か 0x12345678、hmtx なし、`unitsPerEm` 2048 | `hb_units_per_em` 1000、送り幅 500（実測） | I5, I7 |
| head の版が 1.1、hmtx なし | 送り幅 1024（実測、今と同じ） | I6 |
| `unitsPerEm` が 15、16 | 1000、16（実測、今と同じ） | I6 |
| head が 53 バイト（一つ足りない）か、版の major が 2 | `Font::new` は `NoHead`（今と同じ）、`Font::for_shaping` の `hb_units_per_em` は 1000（読み） | I5, I7 |
| head が無く、正しい `bhed` を持つビットマップだけのフォント | `hb_units_per_em` は 1000、`units_per_em` は `bhed` の値（読み） | I5, I7 |
| `magicNumber` が壊れ、OS/2 が無く、`macStyle` が 0x0063（太字、斜体、縮小、拡大） | ital 0、wdth 100、wght 400（読み） | I9 |
| `magicNumber` が壊れ、OS/2 の斜体の印が 0、`macStyle` が斜体 | ital 0（読み） | I9 |
| `magicNumber` が壊れ、`indexToLocFormat` が 1 で glyf を持つ | HarfBuzz の経路は loca を短い形で読む（読み） | I10 |
| 上のどのフォントでも | 検証器の診断は今と同じ | I8 |

「読み」の行の HarfBuzz の値は、テストを書くときに `hb-dump` か `fuzz-hb` の `compare_shape` でも確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I10 のテストが通る。
- A2: `sofel-font`、`sofel-shape`、`sofel-subset`、`sofel-outline` の既存のテストと、HarfBuzz と FreeType の適合テストが、期待失敗を足さずに通る。
  `target/testdata` のフォントに、cmap の版が 0 でないもの、記録の二分探索が前の実装と違う記録を選ぶもの、HarfBuzz の head の確かめを通らない head を持つものがあるか、あれば結果が変わるかを、実装のプルリクエストに書く。
- A3: `fuzz-hb/artifacts/diff_shape/` のうち原因 1 から 3 の 42 個を `diff_shape` にかけ、違いが消えた数と残った数を、残ったものの原因の見込みと `crash-649604de…` の結果とともに、実装のプルリクエストに書く。
- A4: `sofel-subset` の [ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) と [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテストが、head の確かめを置き換えた後も通る。

## テスト設計

- テストは `crates/sofel-font/tests/adr0220.rs` に置き、名前は `adr0220_i<番号>_<内容>` とする（`adr0220_i1_nonzero_cmap_version_maps_nothing` など）。
  I1 のテストを先に書き、失敗することを確かめてから実装する。
- 最小のフォントは、テストの中で表のバイト列を組んで `sofel_write::build_sfnt` で作る。
  境界の表の各行は、該当するバイトを書き換えて作る。
- I1 は、版の行で、U+0000 から U+FFFF と、(0,5) の行では U+FE00 のセレクタについて、四つの関数が `None` を返すことを確かめる。
- I2 は、境界の表の cmap の行と、記録を 0 個から 4 個まで、platformID を {0, 1, 3, 4}、encodingID を {0, 1, 2, 3, 0xFFFF} から選んだすべての並び（重複と乱れた並びを含む）で、選ぶ記録が参照の探索と等しいことを確かめる。
  各記録には "A" を記録ごとに違うグリフに対応させる形式 4 のサブテーブルを付け、`nominal_glyph_raw('A')` で選んだ記録を見分ける。
- I3 は、選ぶ記録のサブテーブルを形式 2、8、14、15 と読めないものにして確かめる。
  形式 2 と 8 では、今と同じく `nominal_glyph_raw` が `None` で `nominal_glyph` が引くことも確かめる。
- I4 と I8 は、実装の前に記録した値と比べる。
  I4 は `target/testdata` の HarfBuzz のテストのフォントのうち条件を満たすものの四つの関数の値を、I8 は境界の表のすべてのフォントの診断の列を比べる。
- I5、I6、I7 は、head の行で `hb_units_per_em`、hmtx の無いフォントの `Instance::advance(GlyphId(1))`、`Font::head()` のバイト列と `units_per_em()` を確かめる。
- I9 は `macStyle` の二つの行で `style_value` を確かめる。
- I10 は、`indexToLocFormat` が 1 の head と長い loca と glyf を持つフォントの、`magicNumber` を壊したものと壊さないもので、`Instance::glyf_extents` と `ft_glyf` の箱を確かめる。
- fuzz の入力は、`diff_shape` の入力のまま `crates/sofel-font/tests/fuzz-inputs/` に置き、元の名前、入力の形、原因、使うテストを同じディレクトリの README.md に書く。
  `fuzz-hb/artifacts/` はコミットしないので、これを入力の記録とする。
  - `crash-bbcad6fc6cf824231e00e24becadef35a703cc24`（3177 バイト、原因 1）を `adr0220-fuzz-cmap-version.bin` に。
  - `crash-14b40871a5bb23d402a4f39ccc863923fa9a3c0d`（15392 バイト、原因 2）を `adr0220-fuzz-head-magic.bin` に。
  - `crash-2f31ace51828e18aab5d88c0020eb9a786854515`（3667 バイト、原因 3）を `adr0220-fuzz-unsorted-records.bin` に。

  `adr0220.rs` は、頭の 3 バイトの後からフォントを切り出し、I1、I5、I2 のテストに使う。
- 調査した事項の三つの最小の再現（cmap の版が 2、記録が (4,3)、(3,1) の順、`magicNumber` が 0x12345678）も、`diff_shape` の入力の形で同じディレクトリに置く。
- `fuzz-hb/tests/adr0220.rs` に、三つの fuzz の入力と三つの最小の再現を `compare_shape` にかけ、`Compared::Same` を返すことを確かめるテストを置く。

## トレードオフ

- 利点：原因 1 から 3 の 42 個と、検証器が何も言わない platformID 1 の記録が複数あるフォントと同じ記録を重ねたフォントで、シェイピングが HarfBuzz と同じになる見込みである。
- 利点：HarfBuzz の head の確かめが `Font::hb_head` の一か所になり、`sofel-subset` の三か所の写しが消え、サブセット化の hmtx の既定の送り幅も HarfBuzz と同じになる。
- 利点：FreeType の経路と検証器は変わらないので、FreeType との一致は保たれる。
- 欠点：`Font` が head と glyf のビューを二つずつ持つ。
  HarfBuzz の経路が誤って `Font::head` を読んでも、違いは壊れた head でだけ出るので、見つけにくい。
- 欠点：版が 0 でない cmap を持つフォントでは、`sofel-render --char` と `sofel-paint --char` が文字を引けなくなる。
  `Font::nominal_glyph` を HarfBuzz の順の読み取りと決めた（[ADR 0010](0010-font-foundation.md)）ことに合わせた結果で、FreeType の引き方が要る呼び出し元は `Font::ft_charmap_glyph` を使う。
- 欠点：記録の並びが乱れたフォントでは、読める記録があっても、シェイピングは文字を引き損なう。
- 選ばなかった案：検証器が cmap の版と記録の乱れと `magicNumber` を `Error` にする。
  FreeType が受けいれ、描画できるフォントを壊れたものと呼ぶことになり、仕様書の `Error` の定めと合わない。
- 選ばなかった案：`Font::new` が、HarfBuzz の確かめを通らない head や cmap を持つフォントを開かない。
  FreeType の経路まで使えなくなる。
- 選ばなかった案：二分探索で見つからないときに、今の順の探索に戻る。
  HarfBuzz と違う結果になり、[ADR 0020](0020-shaping-foundation.md) の「HarfBuzz 15.1.0 の OT シェーパーと同じ結果を出す」に反する。
- 選ばなかった案：`_raw` の二つだけを変える。
  四つの関数が別のサブテーブルを選びうることになり、`nominal_glyph` の「HarfBuzz の順」という決まりとも食い違う。

## 参考文献

- [ADR 0010](0010-font-foundation.md)、[ADR 0016](0016-font-and-vertical-metrics.md)、[ADR 0020](0020-shaping-foundation.md)：`sofel-font` の土台、cmap の選び方と文字の付けかえ、シェイピングの土台と `nominal_glyph_raw`。
- [ADR 0027](0027-variable-fonts.md)、[ADR 0062](0062-layout-query-device-adjustments.md)、[ADR 0104](0104-upstream-api-features-without-counterpart.md)：`Instance` と `hb_glyf`、`style_value`、`Font::ft_charmap_glyph`。
- [ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md)、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md)：サブセット化の HarfBuzz の head の確かめ。
- [ADR 0204](0204-invalid-hhea-vhea-like-harfbuzz.md)、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)：HarfBuzz の経路だけを sanitize に合わせた先例と、HarfBuzz との差分の fuzz。
- HarfBuzz 15.1.0 と FreeType のソース（本文に、コミットのハッシュを含む URL で引いた）。
- [OpenType の cmap 表](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap)、[head 表](https://learn.microsoft.com/en-us/typography/opentype/spec/head)。
