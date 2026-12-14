# ADR 0221: 無い行を指す変化量の番号と VARC の壊れを、描画が読み進めるものは `Warning`、読めないものは `Error` として検証器で報告する

Status: superseded [{"part":"実装しないこと（ストアが無いときの確かめ）","by":["docs/adr/0225-report-colr-variation-indices-without-a-store.md"],"kind":"supplement","note":"COLR の DeltaSetIndexMap が開けてストアが無いときは、by の ADR が variation_index_without_store を報告する"},{"part":"実装すること（差分 fuzz の認めた違い）","by":["docs/adr/0225-report-colr-variation-indices-without-a-store.md"],"kind":"supplement","note":"warning:warned_variation_reference の条件に variation_index_without_store を足す"}]

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz は、検証器が `Error` を報告しないフォントでだけ、sofel と HarfBuzz 15.1.0 のサブセット化を比べる。
この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断のうち `Severity::Error` と `Severity::Warning` のものを指す。
`diff_subset` を 900 秒動かすと、10 の入力で結果が分かれた。
9 つでは sofel が `SubsetError::Malformed` を返して HarfBuzz が出力を書き、1 つでは sofel が出力を書いて HarfBuzz が失敗した。

どの入力でも、表は仕様に反している。
sofel のサブセット化は、その壊れを見つけ、[ADR 0109](0109-subset-remaining-unsupported.md) と [ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) のとおりに `Malformed` を返す。
HarfBuzz は、壊れた部分か表の全体を黙って捨てて出力を書くか、sanitize で拒む。
[ADR 0022](0022-subsetting.md) は、壊れた表で HarfBuzz と一致させることを範囲の外とする。
ところが検証器はこれらの壊れを報告しないので、差分 fuzz は比べなくてよい入力を比べ、違いとして報告する。

検証器の重大度について、2026-12-14 のレビューで持ち主は「描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい」と決めた。
この方針はまだファイルに書かれていないので、この ADR が、この ADR の診断について記録する。
sofel の描画とシェーピングは、見つかった壊れの多くを定まった結果で読み進め、VARC の部品が読む変化量を読めないときだけ、その部品かグリフを描けない（「描画とシェーピングの振る舞い」の節）。
そこでこの ADR は、読み進める壊れを新しい `Warning` の種類で、描画が読めない壊れを新しい `Error` の種類で報告すると決める。
サブセット化は変えず、HarfBuzz の捨て方にも合わせない。
`Warning` だけのフォントは差分 fuzz の比べに残るので、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の決まりに従い、この ADR が認めた違いを一つ足す。

この ADR では、次の言葉を使う。

- **変化量の番号**：ItemVariationStore か MultiItemVariationStore の項目を指す 32 ビットの値。上位 16 ビットを outer、下位 16 ビットを inner と呼ぶ。
- **無い行**：outer がストアのデータの数以上か、inner がそのデータの項目の数（ItemVariationData の `itemCount`、MultiVarData では delta sets の INDEX の数）以上である変化量の番号。
- **GDEF のストア**：GDEF の版 1.3 の ItemVariationStore。
- **VARC のストア**：VARC の MultiItemVariationStore。その中の MultiVarData を**データセット**と呼ぶ。
- **INDEX**：CFF2 の形の INDEX（4 バイトの数、`offSize`、数＋1 個のオフセット、データ）。
- INDEX の項目 i が**読めない**：オフセット i+1 がオフセット i より小さいか、最後のオフセットより大きい。sofel の `HbIndex::get` が `None` を返す条件である（[hb.rs#L237-L259](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/cff/hb.rs#L237-L259)）。
- **部品の変化量の番号**：VARC の部品の記録の `axisValuesVarIndex` と `transformVarIndex`。
- **描画が読むレコード**：Coverage の添字 i が glyphRecords の数より小さい、i 番目のレコード。
- **描画が読む変化量**：描画が読むレコードの部品の変化量の番号 (outer, inner) のうち、outer が VARC のストアのデータセットの数より小さいもの。そのデータセットを**描画が読むデータセット**、その delta sets の INDEX の項目 inner を**描画が読む項目**、そのデータセットの領域の番号のうち SparseVarRegionList の数より小さいものが指す領域を**描画が読む領域**と呼ぶ。

## 調査した事項

sofel はコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` で、HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、このコミットからビルドした `diff_subset` と `hb-dump --subset`、2026-12-13 にビルドした `target/debug/sofel-subset` と `target/debug/sofel-render`（コミットは確かめていない）である。
差分 fuzz の入力は、先頭の 6 バイト `00 00 00 00 7f 5f`（flags 0、グリフ 0 から 127、U+0020 から U+007F）と、続くフォントからなる。

### 入力と最小の再現

10 の入力は七つの形に分かれる。
形ごとに、HarfBuzz のテストのフォント（`test/api/fonts/` か `test/subset/data/fonts/`）を書き換えて最小の再現を作った。
再現に先頭の 6 バイトを付けて `diff_subset` と `hb-dump --subset --gids=0-127 --unicodes=20-7F` にかけると、下の表の結果になった。
書き換える前の五つのフォントでは、`diff_subset` は違いを出さなかった。

| 再現の名前 | fuzz の入力（`crash-` の後の 8 桁） | 元のフォント | 書き換え（ファイルの先頭からのオフセット） | sofel | HarfBuzz |
| --- | --- | --- | --- | --- | --- |
| `colr_varidx` | 92882a39、96420936 | `colr-negative-radii.ttf` | 1799（COLR+603）を 0xFF から 0x9D に | `Malformed`（COLR） | 844 バイト。COLR が無い |
| `gsub_cond` | 3b0e8ba0 | `feature-variation-precision-GSUB-legacy-large-third.ttf` | 1258（GSUB+142）を 0x00 から 0x09 に | `Malformed`（GSUB） | 1116 バイト。GSUB が 12 バイト短い |
| `gdef_caret` | ff69eba7 | `AnekBangla-subset.ttf` | 2025（GDEF+69）を 0x00 から 0xFF に | `Malformed`（GDEF） | 5248 バイト。GDEF が 28 バイト短い |
| `varc_region` | 49ab3bb7、c4cf9dae、e4b00813 | `varc-6868.ttf` | 2826（VARC+954）を 0x00 から 0x30 に | `Malformed`（VARC） | 5216 バイト。VARC が無い |
| `varc_index1` | c553710c | `varc-condition-no-variation-index.ttf` | 1105（VARC+121）を 0x0F から 0x14 に | `Malformed`（VARC） | 2524 バイト |
| `varc_cov` | e8124621 | `varc-coverage-longer.ttf` | なし | `Malformed`（VARC） | 2584 バイト |
| `varc_region_offsets` | cf1a2619 | `varc-condition-no-variation-index.ttf` | 1011（VARC+27）を 0x04 から 0x00 に、1042 と 1043（VARC+58、+59）を `00 16` から `64 6d` に | 2228 バイト | 失敗する |

書き換えた値の意味は、表のバイト列を読んで確かめた。

- `colr_varidx`：VarColorStop の `varIndexBase` が 0xFFFFFFFF から 0x9DFFFFFF になる。COLR に DeltaSetIndexMap は無く、ストアのデータは一つ（180 項目）である。
- `gsub_cond`：ConditionValue（形式 2）の `varIdx` が 0 から 0x00090000 になる。GDEF のストアのデータは一つ（2 項目）である。
- `gdef_caret`：CaretValue の形式 3 が指す VariationIndex が (0, 3) から (0xFF, 3) になる。
- `varc_region`：データセット 1 の領域の番号が 4 から 12292 になる。領域の数は 39 である。
- `varc_index1`：データセット 0 の delta sets の INDEX のオフセットが `1, 15, 19, …` から `1, 20, 19, …` になり、項目 1 が読めない。
- `varc_cov`：Coverage は 8 グリフ、glyphRecords は 7 項目である（[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) が調べたフォント）。
- `varc_region_offsets`：Coverage を空にし、SparseVarRegionList（VARC+48、領域 3 つ）の 2 番目の領域のオフセットを、276 バイトの VARC の外を指す 0x646D にする。Coverage が空でないと sofel も HarfBuzz も失敗し、違いは出ない。

### サブセット化と検証器

sofel のサブセット化は、残す番号の無い行（[colr.rs#L121-L145](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/colr.rs#L121-L145)、[gdef.rs#L56-L128](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/gdef.rs#L56-L128)）、使うデータセットの範囲外の領域の番号と逆順の INDEX（[varc_complex.rs#L331-L363](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/varc_complex.rs#L331-L363)、[#L564-L566](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/varc_complex.rs#L564-L566)）、レコードの無いグリフ（[#L761-L764](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/varc_complex.rs#L761-L764)）で `Malformed` を返す。
GDEF の VariationIndex の (0xFFFF, 0xFFFF) も無い行として扱う（コードを読んでの理解）。
使わない領域は読まないので、`varc_region_offsets` では出力を書く（[#L397-L408](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/varc_complex.rs#L397-L408)）。
`retained_variation_indices` は、先に GDEF の検証器をかけ、`Error` が一つでもあれば `None` を返す（[gdef.rs#L89-L95](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/gdef.rs#L89-L95)）。

HarfBuzz の扱いは壊れの種類ごとに違う。
COLR と VARC は表ごと捨て（[hb-subset-table.hh#L178-L182](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L178-L182)）、ConditionValue とキャレットは写像に無い部分を落とし（[hb-ot-layout-common.hh#L4472-L4473](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L4472-L4473)、[#L6312-L6320](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L6312-L6320)）、VARC の INDEX の読めない項目は空のバイト列として読み（[hb-open-type.hh#L1461-L1488](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh#L1461-L1488)）、VARC の Coverage はレコードの数で切り詰める（[VARC-subset.hh#L28-L30](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Var/VARC/VARC-subset.hh#L28-L30)）。
`MultiItemVariationStore::sanitize` は、SparseVarRegionList、各領域（2 バイトの数と 32 ビットのオフセットの配列）、各軸（8 バイト）、各データセット（形式、領域の番号の配列、delta sets の INDEX）が表に収まることを確かめ、通らない表はサブセット化を失敗させる（[hb-ot-layout-common.hh#L3918-L3930](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L3918-L3930)、[hb-subset-table.hh#L139-L151](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L139-L151)）。
GSUB と GDEF で消えたのがどの条件とキャレットかは確かめていない。

一方、検証器はどの壊れも報告しない。
COLR の検証器は `varIndexBase` をストアと突き合わせず（[colr.rs#L455-L514](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/colr.rs#L455-L514)）、GDEF と GPOS の検証器は Device を開けるかだけを確かめ（[walk.rs#L366-L370](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/layout/walk.rs#L366-L370)）、FeatureVariations の検証器は ConditionValue を確かめず GDEF のストアも受け取らない（[feature_variations.rs#L558](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/feature_variations.rs#L558)、[validate.rs#L531-L561](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/validate.rs#L531-L561)）。
VARC の検証器は `Varc::new` の失敗を報告するだけで（[varc.rs#L13-L27](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L13-L27)）、`MultiItemVariationStore::new` は SparseVarRegionList の頭と各データセットの先頭 7 バイトしか確かめない（[varc.rs#L602-L636](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L602-L636)）。
`Varc::new` は glyphRecords の各項目を引くので、glyphRecords の読めない項目だけは今も `invalid_varc` になる（[varc.rs#L102-L107](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L102-L107)）。

### 描画とシェーピングの振る舞い

持ち主の方針を当てるため、各々の壊れに出会ったときの描画とシェーピングを調べた。
特に断らないかぎり、コードを読んでの理解である。

- 無い行（COLR、GDEF、GPOS、GSUB）：`item_delta` は 0 を返す（[var.rs#L2486-L2518](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/var.rs#L2486-L2518)）。塗り、キャレット、位置の調整は変化量 0 で読まれ、ConditionValue は `defaultValue` だけで決まる（[variations.rs#L159-L169](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-shape/src/layout/variations.rs#L159-L169)）。HarfBuzz も 0 を返す（[hb-ot-layout-common.hh#L3580-L3581](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L3580-L3581)）。
- VARC の範囲外の領域の番号：`region_scalar` は 0 を返す（[varc.rs#L685-L690](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L685-L690)）。`varc_region` の U+6868 を `sofel-render --ppem 64` で既定の位置に描くと、元のフォントと同じバイト列になった。
- VARC の INDEX の最初のオフセット：sofel も HarfBuzz も、1 でなくても同じ場所から項目を読む（[hb.rs#L237-L253](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/cff/hb.rs#L237-L253)）。
- VARC の Coverage の長さ：レコードの無いグリフは部品を一つも出さず、空のグリフとして描かれる（[varc.rs#L137-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L137-L141)）。
- VARC のストアの読めない部分：`add_delta` は、データセットの形式が 1 でないとき、項目 inner が読めないとき、データセットの領域の頭か軸の記録が表に収まらないときに `None` を返す（[varc.rs#L646-L724](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/varc.rs#L646-L724)）。軸の記録は、積が 0 になると読むのをやめるので、座標によっては読まれない。部品の変化量で `None` が返ると、HarfBuzz の形の描画ではグリフ全体が、FreeType の形の読み込みではその部品が失敗する（[varc_draw.rs#L317-L324](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-outline/src/varc_draw.rs#L317-L324)、[#L757-L771](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-outline/src/varc_draw.rs#L757-L771)）。
- `varc_index1` では、gid 2 の部品の `transformVarIndex` (0, 1) が読めない項目 1 を読む（調べのための一時的なプログラムで確かめた）。U+AC01 を `sofel-render --ppem 64` で描くと、墨の画素が元のフォントの 880 から 516 に減り、部品が一つ落ちたと読める。

まとめると、無い行、範囲外の領域の番号、INDEX の最初のオフセット、Coverage の長さでは、描画とシェーピングは定まった結果で読み進める。
INDEX の読めない項目、データセットの形式と範囲、領域と軸の範囲では、描画が読むときだけ部品かグリフを描けない。

### 先例と影響の見込み

HVAR、MVAR、ItemVariationStore、CFF、レイアウトの表には、同じ形の壊れを `Error` として報告する種類（`VariationIndexOutOfRange`、`RegionIndexOutOfRange`、`FirstOffsetNotOne`、`OffsetsNotSorted`、`CoverageCountMismatch`）がある。
HVAR と MVAR は、ストアが開けるときだけ確かめ、0xFFFFFFFF（MVAR は (0xFFFF, 0xFFFF)）を除く（[hvar.rs#L162-L183](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/hvar.rs#L162-L183)、[mvar.rs#L147-L161](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/mvar.rs#L147-L161)）。
`Kind::severity` は種類ごとに一つの重大度を返すので（[diag.rs#L815-L937](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L815-L937)）、これらの種類を `Warning` として使うことはできない。

VARC の構造の確かめを Python のスクリプトで写し（データセットの範囲は写していない）、`target/testdata` の VARC を持つ 22 のフォントにかけた。
報告が出たのは `varc-coverage-longer.ttf` だけで、このフォントには `Warning` だけが出る。
したがって、この ADR の `Error` は 22 のフォントのどれにも出ないと見込む。
`Warning` が出るフォントの数は調べていない。

## 実装すること

### 診断の種類

`crates/sofel-read/src/diag.rs` の `Kind` に、次の種類を足す。
どの種類も、`Kind::severity`、`Kind::id`、詳細の欄、`Display` を、既存の種類と同じ形で持つ。

| 種類 | id | 重大度 | 報告する壊れ |
| --- | --- | --- | --- |
| `MissingVariationRow { outer, inner }` | `missing_variation_row` | `Warning` | COLR、GDEF、GPOS、GSUB の変化量の番号が、COLR か GDEF のストアの無い行を指す |
| `SparseRegionIndexOutOfRange { index, count }` | `sparse_region_index_out_of_range` | `Warning` | VARC のデータセットの領域の番号が SparseVarRegionList の数以上である |
| `VarcIndexFirstOffsetNotOne { found }` | `varc_index_first_offset_not_one` | `Warning` | VARC の INDEX の最初のオフセットが 1 でない |
| `VarcIndexOffsetsNotSorted { index }` | `varc_index_offsets_not_sorted` | `Warning` | VARC の INDEX に、前より小さいオフセットがある |
| `VarcCoverageExceedsRecords { coverage, count }` | `varc_coverage_exceeds_records` | `Warning` | VARC の Coverage のグリフの数が glyphRecords の数より大きい |
| `VarcStoreOutOfBounds { offset, length, available }` | `varc_store_out_of_bounds` | `Warning` | VARC のストアの領域、軸、データセットが表に収まらない |
| `VarcDataSetUnknownFormat { found }` | `varc_data_set_unknown_format` | `Warning` | VARC のデータセットの形式が 1 でない |
| `VarcDeltaUnreadable { outer, inner }` | `varc_delta_unreadable` | `Error` | 描画が読む変化量を、描画が読めない |

以下、「この ADR の `Warning` の種類」は表の `Warning` の七つを指す。
既存の種類は変えず、この ADR の確かめには使わない。

### COLR

- `crates/sofel-read/src/colr.rs` の `validate` で、ストアのオフセットが 0 でなく `Colr::variation_store` が開けるときに、次の `varIndexBase` を確かめる。
  - `validate_paints` が訪れる塗りのうち、`varIndexBase` を持つ形式（3、5、7、9、13 の VarAffine2x3、15、17、19、21、23、25、27、29、31）。
  - 訪れた形式 5、7、9 の塗りの VarColorLine の各 VarColorStop。
  - ClipList のすべての記録が指す ClipBox の形式 2。
- 番号の数 n は sofel のサブセット化と同じとし、形式 3、21、25 は 1、15、17、29 は 2、23、27 は 3、9、19、31 は 4、5、7、13 は 6、VarColorStop は 2、ClipBox の形式 2 は 4 とする。
- `varIndexBase` が 0xFFFFFFFF でないとき、0 ≤ k < n で `varIndexBase + k` が 0xFFFFFFFF 未満のものを番号とする。
  DeltaSetIndexMap が開けて空でなければ、`DeltaSetIndexMap::map` で写す。
  写した値が 0xFFFFFFFF でなく無い行なら、`MissingVariationRow { outer, inner }` を、その `varIndexBase` の欄の表の先頭からのオフセットで報告する。

### GDEF、GPOS、GSUB

- `Walker` に、GDEF のストアを任意で持たせる。
  `device` は、開いた表が VariationIndex（`deltaFormat` 0x8000）で、ストアがあり、(`deltaSetOuterIndex`, `deltaSetInnerIndex`) が無い行なら、`MissingVariationRow` を VariationIndex の表のオフセットで報告する。
  sofel のサブセット化が無い行として `Malformed` にするので、(0xFFFF, 0xFFFF) も除かない。
- `gdef::validate` と `gdef::validate_with_glyphs` は、GDEF 自身のストアを `Walker` に渡し、CaretValue の形式 3 の VariationIndex を確かめる。
- `validate::sfnt` は、GDEF のストアを GPOS の検証に渡し（`LayoutCounts` に足す）、ValueRecord と Anchor の形式 3 の VariationIndex を確かめる。
  `gpos::validate` と `gpos::validate_with_glyphs` の公開の形は変えず、GDEF を知らないこの二つでは確かめない。
- `feature_variations::validate` に GDEF のストアを任意で渡す引数を足し、`validate.rs` の `layout_variations` はそれを渡す。
  ConditionSet と LookupVariationRecord の条件のうち、ConditionValue（形式 2）の `varIdx` が 0xFFFFFFFF でなく無い行なら、`MissingVariationRow` を条件の表のオフセット＋4 で報告する。
- `validate::sfnt`、`validate::sfnt_with_layout_damage`、`validate::sfnt_layout_damage` は、どれも同じ GDEF のストアを渡し、同じ診断を出す。
- `sofel-subset` の `retained_variation_indices` は変えない。
  GDEF の検証器の `Error` だけを数えるので、`Warning` だけを足すこの ADR では結果が変わらない。

### VARC

`crates/sofel-read/src/varc.rs` の `validate` で、`Varc::new` が成功したときに、VARC の表の全体について次を確かめる。
`Varc::new` が失敗したときの報告は今のままとし、次の確かめはしない。

- 構造の確かめ（どれも `Warning`）は、描画が読むかどうかによらず、表の形だけで決める。
  - Coverage のグリフの数が glyphRecords の INDEX の数より大きければ、`VarcCoverageExceedsRecords { coverage, count }` を Coverage の表のオフセットで報告する。
    INDEX の数のほうが大きいときは報告しない（`varc-records-longer.ttf` の出力は HarfBuzz とバイト単位で同じである。[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)）。
  - glyphRecords、axisIndicesList（オフセットが 0 でなければ）、開ける各データセットの delta sets の INDEX で、数が 0 でなく最初のオフセットが 1 でなければ、`VarcIndexFirstOffsetNotOne { found }` を INDEX のオフセットで報告する。
    最初のオフセットが 1 で前より小さいオフセットがあれば、最初のものについて `VarcIndexOffsetsNotSorted { index }` を INDEX のオフセットで報告する。
    確かめの順と、一つの INDEX に一つまでという報告の数は、CFF の検証器と同じとする。
  - VARC のストアについて、HarfBuzz の `MultiItemVariationStore::sanitize` と同じ範囲（「サブセット化と検証器」の節）が表に収まるかを確かめる。
    収まらなければ、`VarcStoreOutOfBounds { offset, length, available }` を、外を指すオフセットの欄か、収まらない配列の先頭のオフセットで報告する。
    データセットの形式が 1 でなければ、`VarcDataSetUnknownFormat { found }` をデータセットのオフセットで報告する。
  - データセットの領域の番号が SparseVarRegionList の数以上なら、`SparseRegionIndexOutOfRange { index, count }` をその番号の欄のオフセットで報告する。
- 描画の確かめ（`Error`）では、描画が読むレコードの部品を `Varc::components` の順に訪れ、描画が読む変化量ごとに次を確かめる。
  - 描画が読むデータセットの形式が 1 でないか、その領域の番号の配列か delta sets の INDEX が収まらない。
  - inner が delta sets の INDEX の数より小さく、描画が読む項目が読めない。
  - 描画が読む領域の、頭とオフセットの配列か、0 でないオフセットが指す軸の記録が収まらない。

  どれかが成り立てば、`VarcDeltaUnreadable { outer, inner }` を、成り立った欄のオフセットで、部品ごとに報告する。
  この条件は、`add_delta` がどこかの座標で `None` を返し部品が描けない条件から、inner が INDEX の数以上のときと値の列が足りないときを除いたものである（コードを読んでの理解）。
- これらの確かめは `validate` の中だけで行い、`Varc::new` と `MultiItemVariationStore::new` は変えない。
- 確かめは確保をしない（[ADR 0027](0027-variable-fonts.md) の「確保はしない」、[ADR 0098](0098-allocation-free-validator-modules.md)）。

### 差分 fuzz の認めた違い

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) は、新しい認めた違いを、違いを認める ADR で決めるとする。
この ADR がその ADR である。

- `fuzz-hb/src/lib.rs` の `Allowed` に `WarnedVariationReference` を足す。
  理由の名前は `warning:warned_variation_reference` とし、元のフォントにこの ADR の `Warning` の種類の診断があることを、既存と同じく英語の doc コメントに書く。
- `allowed_source_difference(source: &Font<'_>) -> Option<Allowed>` を足す。
  元のフォントを `validate::sfnt` にかけ、この ADR の `Warning` の種類の診断が一つでもあれば `Some(Allowed::WarnedVariationReference)` を返す。
- `compare_subset_results` は、今 `Err(Mismatch)` を返す三つの場合（出力が違い `allowed_subset_difference` が `None`、sofel だけが失敗し HarfBuzz の出力に `Error` が無い、HarfBuzz だけが失敗した）で、`allowed_source_difference(source)` が `Some` なら `Ok(Compared::Skipped)` を返す。
- `compare_shape` の比べの部分を `compare_shape_results(source: &Font<'_>, ours: &[Glyph], theirs: &[Glyph]) -> Result<Compared, Mismatch>` に分ける。
  `compare_shape_results` は、`compare_shaped` が `Err(Mismatch)` を返し `allowed_source_difference(source)` が `Some` なら `Ok(Compared::Skipped)` を、ほかは `compare_shaped` の結果を返す。
  `compare_shaped` は変えない。
- 結果が同じ入力は、今と同じく `Compared::Same` を返し、`Error` のあるフォントは、今と同じく `valid_font` で `Compared::Skipped` になる。

### 仕様書と記録

- [docs/specifications/fonts.md](../specifications/fonts.md) の 13 行（可変フォントの表）に、`missing_variation_row`（`Warning`）を報告する場合を書く。
- 同じファイルの 14 行（VARC のビュー）の、診断の種類を三つとする文を直し、足す確かめと八つの種類を書く。
- 同じファイルの 92 行（重大度の定義）に、描画とシェーピングが定まった結果で読み進める壊れを、この ADR の種類では `Warning` とすることを足す。
  同じ行の「`Error` の無い表は、ビューを作れ、範囲内の読み取りが `None` を返さない」には、`Error` の無い VARC でも、描画が読まない INDEX の項目と領域の読み取りは `None` を返しうることを添える。
- [docs/specifications/verification.md](../specifications/verification.md) の 89 行の、認めた違いを一つとし、シェーピングには無いとする文を直し、サブセット化とシェーピングの両方に効く `warning:warned_variation_reference` を足す。
- 仕様書のどの変更にも、この ADR へのリンクを付ける。
- fuzz の入力 cf1a2619 から先頭の 6 バイトを除いたフォント（2709 バイト）を `crates/sofel-read/tests/fuzz-inputs/adr0221-fuzz-varc-region-offsets.bin` に置き、同じディレクトリの README.md（なければ作る）に記録を足す（テスト設計）。

## 実装しないこと

- サブセット化を HarfBuzz に合わせること。[ADR 0109](0109-subset-remaining-unsupported.md) と [ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) の `Malformed` を保つので、`Warning` だけのフォントでもサブセット化は `Malformed` を返しうる。
- 描画とシェーピングを変えること。HarfBuzz は読めない delta sets の項目を空のバイト列として読むと読める（[hb-ot-layout-common.hh#L3451-L3479](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L3451-L3479)、描いて比べてはいない）が、描画をこれに合わせるかは別の ADR で扱う。
- `Varc::new`、`MultiItemVariationStore::new`、`Colr::new` などのビューを厳しくすること。描画と、`varc-coverage-longer.ttf` の U+AC00 のサブセット化（[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) の I3）が変わる。
- 既存の `Error` の種類の重大度を変えること。
- ストアが無いときの確かめ。COLR のストアのオフセットが 0 のときと、GDEF の版が 1.3 より前かストアのオフセットが 0 のときは、番号を確かめない（HVAR と MVAR と同じ）。この形では差分 fuzz の違いが残りうる（コードを読んでの期待で、入力は見つかっていない）。
- MATH、BASE、JSTF の Device の確かめ。MATH はサブセット化で `Malformed` になる（[plan.rs#L929-L941](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/plan.rs#L929-L941)）が、fuzz の入力にこの形は無い。
- VARC の部品の変化量の番号と VARC の ConditionValue が VARC のストアの無い行を指すことの確かめと、描画が読む項目の値の列が足りないことの確かめ。fuzz の入力にこの形は無く、別の ADR で扱う。
- 領域や軸のオフセットが 0 のときの読み方を変えること。HarfBuzz は null の領域を軸の無い領域として読むが、sofel は SparseVarRegionList の先頭を領域として読む。検証器は 0 を null として通す。
- ヒンティングの Device（形式 1 から 3）の確かめを変えること。

## 不変条件

この節の「新しい診断」は「実装すること」の確かめが出す診断を、I1 から I8 の「報告する」はその種類の診断がその表とオフセットで少なくとも一つあることを指す。

- I1: COLR のストアが開けるとき、「実装すること」の COLR の節の番号のどれかが無い行なら、検証器は COLR に `MissingVariationRow`（`Warning`）をその `varIndexBase` の欄のオフセットで報告する。
- I2: GDEF のストアが開けるとき、GDEF の CaretValue の形式 3 と、GPOS の ValueRecord と Anchor の形式 3 が指す VariationIndex のどれかが無い行なら、検証器はその表に `MissingVariationRow`（`Warning`）を VariationIndex の表のオフセットで報告する。GPOS は、GDEF のストアを渡す呼び出しに限る。
- I3: GDEF のストアが開けるとき、FeatureVariations の検証器が訪れる ConditionValue の `varIdx` が 0xFFFFFFFF でなく無い行なら、検証器はその表に `MissingVariationRow`（`Warning`）を条件のオフセット＋4 で報告し、三つの `validate::sfnt*` の報告は同じである。
- I4: `Varc::new` が成功するとき、データセットの領域の番号が SparseVarRegionList の数以上なら、検証器は VARC に `SparseRegionIndexOutOfRange`（`Warning`）を報告する。
- I5: `Varc::new` が成功するとき、glyphRecords、axisIndicesList、delta sets の INDEX のどれかで、数が 0 でなく最初のオフセットが 1 でなければ `VarcIndexFirstOffsetNotOne` を、そうでなく前より小さいオフセットがあれば `VarcIndexOffsetsNotSorted` を（どちらも `Warning`）、検証器は VARC にその INDEX のオフセットで報告する。
- I6: `Varc::new` が成功するとき、Coverage のグリフの数が glyphRecords の数より大きいときに限り、検証器は VARC に `VarcCoverageExceedsRecords`（`Warning`）を報告する。
- I7: `Varc::new` が成功するとき、VARC のストアが範囲の確かめに通らなければ、検証器は VARC に `VarcStoreOutOfBounds` か `VarcDataSetUnknownFormat`（どちらも `Warning`）を報告する。
- I8: `Varc::new` が成功するとき、描画が読む変化量が描画の確かめの条件を満たすときに限り、検証器は VARC に `VarcDeltaUnreadable { outer, inner }`（`Error`）を報告する。描画が読むレコードの無い表では、ストアがどう壊れていても報告しない。
- I9: どの入力でも、検証器の診断は、この ADR の前の診断に、I1 から I8 の条件が成り立つ欄の新しい診断を足したものであり、新しい診断のうち `Error` は `VarcDeltaUnreadable` だけである。
- I10: どの入力とどの `Input` でも、`sofel_subset::subset` の結果（出力のバイト列か誤り）と、描画とシェーピングの結果は、この ADR の前と同じである。
- I11: 元のフォントに検証器の `Error` が無く、この ADR の `Warning` の種類の診断が一つでもあるとき、`compare_subset`、`compare_subset_results`、`compare_shape_results` は、結果が違えば `Ok(Compared::Skipped)` を、同じなら `Ok(Compared::Same)` を返す。`compare_shape` も、HarfBuzz がフォントを受け付けないとき（今と同じ `Err(Mismatch)`）を除き同じである。
- I12: 元のフォントにこの ADR の `Warning` の種類の診断が無いとき、`compare_subset` と `compare_shape` の結果はこの ADR の前と同じであり、`compare_shape_results` の結果は `compare_shaped` の結果と同じである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| COLR の `varIndexBase` が 0xFFFFFFFF | 新しい診断なし | I1, I9 |
| COLR のストアのデータが一つ（180 項目）、PaintVarSolid（n＝1）の `varIndexBase` が 179（ちょうど収まる） | 新しい診断なし | I1, I9 |
| 同じストアで、VarColorStop（n＝2）の `varIndexBase` が 179（一つあふれる） | `MissingVariationRow { outer: 0, inner: 180 }` | I1 |
| `varIndexBase` が 0xFFFFFFFE で n＝2 | 0xFFFFFFFE だけを確かめ、`MissingVariationRow { outer: 0xFFFF, inner: 0xFFFE }` | I1 |
| DeltaSetIndexMap が、無い行の番号をある行か 0xFFFFFFFF に写す | 新しい診断なし | I1, I9 |
| 空の DeltaSetIndexMap か、項目の数を超える番号が最後の項目で無い行に写る | `MissingVariationRow` | I1 |
| どのグリフも使わない ClipBox の形式 2 の `varIndexBase` が無い行 | `MissingVariationRow` | I1 |
| COLR のストアのオフセットが 0 で、DeltaSetIndexMap も無い | 新しい診断なし | I9 |
| GDEF のストアのデータが一つ（`itemCount` 4）、キャレットの VariationIndex が (0, 3)（ちょうど収まる） | 新しい診断なし | I2, I9 |
| 同じストアで、VariationIndex が (0, 4)（一つあふれる）、(1, 0)、(0xFFFF, 0xFFFF) | GDEF に `MissingVariationRow` | I2 |
| GDEF の版が 1.2 で、キャレットが VariationIndex を指す | 新しい診断なし | I9 |
| GPOS の ValueRecord の `xAdvDevice` が無い行の VariationIndex を指す | GPOS に `MissingVariationRow` | I2 |
| GPOS の ValueRecord の Device が形式 1 | 新しい診断なし | I9 |
| ConditionValue の `varIdx` が 0xFFFFFFFF | 新しい診断なし | I3, I9 |
| GDEF のストアのデータが一つ（2 項目）、`varIdx` が (0, 1)（ちょうど収まる） | 新しい診断なし | I3, I9 |
| 同じストアで `varIdx` が (0, 2)（一つあふれる） | GSUB に `MissingVariationRow` | I3 |
| 同じ GSUB で、フォントに GDEF が無い | 新しい診断なし | I9 |
| GPOS の LookupVariationRecord の条件が無い行の ConditionValue | GPOS に `MissingVariationRow` | I3 |
| VARC の領域が 39、領域の番号が 38（ちょうど収まる） | 新しい診断なし | I4, I9 |
| 同じ VARC で番号が 39（一つあふれる） | `SparseRegionIndexOutOfRange { index: 39, count: 39 }`、`Error` なし | I4, I9 |
| INDEX の数が 0 か、数が 1 でオフセットが `1, 1` | 新しい診断なし | I5, I9 |
| INDEX のオフセットが `0, 1` か `2, 3` | `VarcIndexFirstOffsetNotOne { found: 0 }` か `{ found: 2 }` | I5 |
| delta sets の INDEX のオフセットが `1, 20, 19, …` で、項目 1 を描画が読む（`varc_index1`） | `VarcIndexOffsetsNotSorted { index: 2 }` と `VarcDeltaUnreadable { outer: 0, inner: 1 }` | I5, I8 |
| 同じ INDEX で、項目 1 を描画が読まない | `VarcIndexOffsetsNotSorted { index: 2 }`、`Error` なし | I5, I8 |
| 参照されない axisIndicesList の項目のオフセットが逆順 | `VarcIndexOffsetsNotSorted`、`Error` なし | I5, I8 |
| glyphRecords のオフセットが逆順 | 今と同じ `invalid_varc` だけ | I9 |
| Coverage 7 でレコード 7（ちょうど）か 8（`varc-records-longer.ttf` の形） | 新しい診断なし | I6, I9 |
| Coverage 8、レコード 7（`varc-coverage-longer.ttf`） | `VarcCoverageExceedsRecords { coverage: 8, count: 7 }`、`Error` なし | I6, I9 |
| 領域のオフセットが 0 か、軸の数 0 の領域の 2 バイトか SparseVarRegionAxis の 8 バイトが表の終わりにちょうど収まる | 新しい診断なし | I7, I9 |
| 領域の数の欄が 1 バイトしかなく、描画が読む領域でない | `VarcStoreOutOfBounds`、`Error` なし | I7, I8 |
| 同じ領域が描画が読む領域である | `VarcStoreOutOfBounds` と `VarcDeltaUnreadable` | I7, I8 |
| `varc_region_offsets`（領域のオフセットが表の外で、Coverage が空） | `VarcStoreOutOfBounds`、`Error` なし | I7, I8 |
| 描画が読まないデータセットの形式が 2 | `VarcDataSetUnknownFormat { found: 2 }`、`Error` なし | I7, I8 |
| 描画が読むデータセットの形式が 2 | `VarcDataSetUnknownFormat { found: 2 }` と `VarcDeltaUnreadable` | I7, I8 |
| 再現の `colr_varidx`、`gsub_cond`、`gdef_caret`（(0xFF, 3)）、`varc_region`、`varc_cov` | 順に COLR、GSUB、GDEF の `MissingVariationRow`、`SparseRegionIndexOutOfRange`、`VarcCoverageExceedsRecords`。`Error` なし | I1, I2, I3, I4, I6, I9 |
| 書き換える前の五つのフォント | 新しい診断なし | I9 |
| 再現の七つを全グリフでサブセット化する | 今と同じ結果（六つは `Malformed`、`varc_region_offsets` は出力） | I10 |
| `varc-coverage-longer.ttf` を U+AC00 でサブセット化する | 今と同じ出力（`hb-dump --subset` と同じバイト列） | I10 |
| `gdef_caret` で、無い行のキャレットを持つリガチャのグリフを残さない | 今と同じ結果 | I10 |
| `varc_index1` を除く再現の六つに先頭の 6 バイトを付けて `compare_subset` にかける | `Ok(Compared::Skipped)`（認めた違い） | I11 |
| `varc_index1` で同じことをする | `Ok(Compared::Skipped)`（`Error` による） | I8, I11 |
| 書き換える前の五つのフォントで同じことをする | 今と同じ `Ok(Compared::Same)` | I12 |
| `Warning` のある元のフォントで、同じ二つの出力を `compare_subset_results` にかける | `Ok(Compared::Same)` | I11 |
| `Warning` の無い元のフォントで、違う二つの出力を `compare_subset_results` にかける | 今と同じ `Err(Mismatch)` | I12 |

再現の行の入力は「入力と最小の再現」の節で確かめたが、ほかの行の入力はまだ組み立てていない。
どの行の期待も、実装が無いので、コードを読んでの期待である。

## 受けいれ条件

- A1: 不変条件 I1 から I12 のテストが通る。
- A2: 既存のテストと適合のテストが、期待失敗を足さずに通る。
  実装の時に、`target/testdata` のどのフォントにもこの ADR の `Error` が出ないことを確かめ、出るフォントがあれば実装を止めて別の ADR で扱いを決める。
  `Warning` が出るフォントの数と種類は実装のプルリクエストに書き、`Warning` の数を記録するテスト（`crates/sofel-conformance/tests/otvalid.rs` など）が変わるときは、同じプルリクエストで記録を直す。
- A3: 10 の fuzz の入力と 7 つの最小の再現で、`compare_subset` が `Compared::Skipped` を返し、`diff_subset` が落ちない。
- A4: `sh fuzz/run.sh validate 600`、`sh fuzz/run.sh subset 600`、`sh fuzz-hb/run.sh diff_subset 600`、`sh fuzz-hb/run.sh diff_shape 600` を手元で動かし、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- 合成した表のテストは `crates/sofel-read/tests/adr0221.rs` に置き、名前を `adr0221_i<番号>_<内容>` とし、表は `crates/sofel-read/tests/support/build.rs` の道具で組み立てる。
  I1 から I8 は、診断の種類、重大度、表のタグ、オフセットを確かめる。
  I8 は、同じ壊れを描画が読む表と読まない表の組で、`VarcDeltaUnreadable` が前者にだけ出ることを確かめる。
  I9 は、新しい診断なしの行で、診断の一覧が書き換える前の一覧と等しいことと、新しい種類の `Kind::severity` と `Kind::id` が「診断の種類」の表のとおりであることを確かめる。
  I1 から I8 のテストを先に書き、失敗することを確かめてから実装する。
- HarfBuzz のフォントを使うテストは `crates/sofel-conformance/tests/adr0221.rs` に置き、「入力と最小の再現」の書き換えをテストの中で当てて再現を作る。
  再現に期待の診断が出ることと、元のフォントに新しい診断が出ないこと（I9）を確かめる。
  I10 は、再現の七つを全グリフでサブセット化した結果、`gdef_caret` でリガチャのグリフを除いた結果、`varc_index1` と `varc_region` の VARC のグリフを `Outlines::draw` と `Outlines::load` で描いた結果を、実装の前に記録した結果と比べる。
  `varc-coverage-longer.ttf` の U+AC00 の出力は、`adr0111_varc.rs` の既存のテストが確かめる。
- 差分 fuzz のテストは、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) のテストと同じく `fuzz-hb/tests/adr0221.rs` に置く。
  - `adr0221_i11_reproductions_are_skipped`：再現と `adr0221-fuzz-varc-region-offsets.bin` に先頭の 6 バイトを付け、`compare_subset` が `Compared::Skipped` を返す（A3）。
  - `adr0221_i11_warned_source_is_an_allowed_difference`：`gsub_cond` で、`allowed_source_difference` が `Some(Allowed::WarnedVariationReference)` を返し、`compare_subset_results` と `compare_shape_results` が違う二つの結果で `Compared::Skipped` を、同じ二つの結果で `Compared::Same` を返す。
  - `adr0221_i12_unwarned_source_still_mismatches`：書き換える前の `feature-variation-precision-GSUB-legacy-large-third.ttf` で、`allowed_source_difference` が `None` を返し、`compare_subset_results` と `compare_shape_results` が違う二つの結果で今と同じ `Err(Mismatch)` を返す。
  - `adr0221_i12_original_fonts_are_the_same`：書き換える前の五つのフォントで、`compare_subset` が `Compared::Same` を返す。
- `crates/sofel-read/tests/fuzz-inputs/README.md` には、`adr0221-fuzz-varc-region-offsets.bin` が、`diff_subset` が 2026-12-14 に見つけた `crash-cf1a261928aebddb5ec37ee56566a87ea8bf5ad4`（2715 バイト）から先頭の 6 バイトを除いたフォントであることを書く。
  あわせて、VARC は 984 バイト目から 276 バイトで Coverage が空であり、SparseVarRegionList（VARC+48）の 2 番目と 3 番目の領域のオフセット 0x646D と 0x616E001C が表の外を指すこと、`tests/adr0221.rs` が `VarcStoreOutOfBounds` があり `VarcDeltaUnreadable` が無いことを確かめるのに使うことを書く（[root ADR 0221](../../../../docs/adr/0221-report-missing-variation-rows-and-broken-varc-stores.md)）。

## トレードオフ

- 利点：持ち主の方針のとおり、描画とシェーピングが読み進めるフォントは検証器を通り続け、壊れは `Warning` として見える。
- 利点：差分 fuzz が、sofel が `Malformed` を返すと決めた壊れた入力で違いを報告しなくなる。
- 利点：ビューとサブセット化を変えないので、描画、シェーピング、サブセット化の結果は変わらず、`retained_variation_indices` に例外も要らない。
- 欠点：検証器を通るフォントでも、サブセット化が `Malformed` を返す。
- 欠点：`warning:warned_variation_reference` は、元のフォントに `Warning` があれば、その壊れと関係のない違いも skip する（COLR の `Warning` があるフォントの GSUB の違いなど）。
- 欠点：VARC の描画の確かめは部品をすべて訪れるので、検証器が重くなる。
- 欠点：同じ形の壊れでも、表によって重大度が違う（既存の `Error` の種類と、この ADR の `Warning` の種類）。
- 欠点：COLR の番号の数の表が検証器とサブセット化の二か所に置かれる。
- 選ばなかった案：既存の種類で `Error` として報告する。持ち主の方針に反し、`varc-coverage-longer.ttf` のように描けるフォントが検証器を通らなくなる。
- 選ばなかった案：VARC の INDEX の逆順、ストアの範囲、データセットの形式を、描画が読むかによらず `Error` にする。描画が読まない壊れは描画に影響しない。
- 選ばなかった案：サブセット化を HarfBuzz に合わせる。[ADR 0109](0109-subset-remaining-unsupported.md) と [ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) の決定を覆し、壊れた入力から黙って情報を落とす。
- 選ばなかった案：認めた違いを違いの形で決める。HarfBuzz の捨て方が壊れの種類ごとに違うので、条件が壊れの数だけ要る。
- 選ばなかった案：`Warning` のあるフォントを `valid_font` で skip する。結果が同じ入力まで比べなくなる。

## 参考文献

- [ADR 0022](0022-subsetting.md)、[ADR 0027](0027-variable-fonts.md)、[ADR 0067](0067-varc-components.md)、[ADR 0098](0098-allocation-free-validator-modules.md)、[ADR 0109](0109-subset-remaining-unsupported.md)、[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)、[ADR 0134](0134-inspect-font-licenses-and-layout-features.md)、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)、[ADR 0206](0206-fuzz-round-trip-checks.md)。
- [docs/specifications/fonts.md](../specifications/fonts.md) の 92 行（重大度の定義）、[docs/specifications/verification.md](../specifications/verification.md) の 88 行から 90 行（認めた違い）。
- HarfBuzz 15.1.0 の [src/hb-ot-layout-common.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh)、[src/hb-open-type.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)、[src/OT/Var/VARC/VARC-subset.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Var/VARC/VARC-subset.hh)。
- [OpenType の COLR 表](https://learn.microsoft.com/en-us/typography/opentype/spec/colr)、[VARC 表](https://github.com/harfbuzz/boring-expansion-spec/blob/main/VARC.md)、[可変フォントの共通の形式](https://learn.microsoft.com/en-us/typography/opentype/spec/otvarcommonformats)。
