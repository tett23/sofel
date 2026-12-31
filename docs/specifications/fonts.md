# フォント、テーブル、可変軸

[仕様の目次](../specifications.md)

## 表の読み取り（`sofel-read`）

- 基本の型は `Tag`、`GlyphId`（`u32`。24bitのグリフIDを扱う）、`Fixed`、`F2Dot14`、`LongDateTime` とし、生の値だけを持つ（[ADR 0007](../adr/0007-sfnt-read-foundation.md)）。
- 表のビューは、作るときにヘッダと配列の範囲を一度だけ検査する。作れないほど壊れていれば `Err(ReadError)` を返す。作れたビューの読み取りは、範囲外の入力に `None` を返し、既定の値で埋めない。既定の値の方針は `sofel-font` で決める。
- どの入力でもpanicしない。clippyの `indexing_slicing`、`arithmetic_side_effects` などを拒否にして強制し、ファジングで確かめる。シェーピングのファジングの対象（[ADR 0020](../adr/0020-shaping-foundation.md)）は、任意のバイト列のフォントと文字列と機能の文字列で計画を作ってシェーピングする `shape`（グリフの数がバッファの長さの上限以下であること、`MonotoneGraphemes` と `MonotoneCharacters` でクラスタが単調であること）と、直列化を読んで書きなおし、読みなおして同じになることを確かめる `deserialize` である。GDEF、GSUB、GPOSは `gdef`、`gsub`、`gpos` で確かめる。
- 読める形式と表：sfnt（`0x00010000`、`OTTO`、`true`、`typ1`）、TTC/OTC、head、maxp、MAXP、hhea、HHEA、hmtx、HMTX、cmap（フォーマット0、2、4、6、8、10、12、13、14、15）、loca、LOCA、glyf、GLYF（[ADR 0011](../adr/0011-glyf-outlines.md)）、OS/2（版0〜5。版5を超える版は版5の欄まで）、name（形式0と1）、post（版1、2、2.5、3、4とMacの標準の258の名前）、vhea、VHEA、vmtx、VMTX（hheaとhmtxのビューを表の名前だけ変えて使う）、VORG（版1と2）（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）、BASE（版1.0と1.1。Axis、BaseTagList、BaseScriptList、BaseScript、BaseValues、BaseCoordの形式1〜4、MinMaxとFeatMinMax、Deviceの表の見出し（形式1〜3とVariationIndex）。[ADR 0017](../adr/0017-base-baselines.md)）、CFF、CFF2（[ADR 0021](../adr/0021-cff-outlines.md)）、GDEF（版1.0、1.2、1.3と、HarfBuzzの32bitのオフセットを足した1.4）、GSUBとGPOS（版1.0、1.1、1.2）（[ADR 0020](../adr/0020-shaping-foundation.md)）、MATH（版1.0。MathConstants、MathGlyphInfo、MathItalicsCorrectionInfoとMathTopAccentAttachment、MathKernInfoとMathKern、MathVariants、MathGlyphConstruction、MathGlyphAssembly。[ADR 0022](../adr/0022-subsetting.md)）。glyfの検証器は、各グリフをlocaの項目から次の項目までとして読み、locaの壊れた箇所はlocaの検証器が報告する。
- cmap の対応の列挙（[ADR 0202](../adr/0202-bound-cmap-mappings-on-group-formats.md)）：`Subtable::mappings_from(c)` は、文字 `c` から subtable の範囲を順にたどり、範囲の中の文字を一つずつ `Subtable::glyph` で引いたときに、グリフ番号が0でない `(文字, グリフ)` の組を返す。`Subtable::mappings()` は `mappings_from(0)` と同じ列を返す。グループが昇順でない subtable や重なる subtable でも、列はこの手順のとおりである。format 8、12、13 では、反復子は文字を一つずつ引かず、一度の二分探索で、対応の無い文字の区間をまとめて飛ばす。そのため、グループの数を n とすると、どの開始の文字からでも、対応を返さない引きは合わせて n × (2n + 1) 回以下である。引いた回数は `Mappings::probes` で読める。format 0、2、4、6、10 では、範囲の文字を一つずつ引く。
- 大文字の `HHEA` と `VHEA`（[ADR 0054](../adr/0054-wide-metrics-header-count.md)）のメトリクス件数はオフセット34から32ビットで読む。38バイト未満はデータ不足とする。小文字の `hhea` と `vhea` の件数は16ビット、`MAXP` のグリフ数は24ビットを保つ。
- 可変フォントの表（[ADR 0027](../adr/0027-variable-fonts.md)）：ItemVariationStoreの差分の行（8、16、32bitと`LONG_WORDS`）、DeltaSetIndexMapの形式0と1、HVARとVVARの送り幅やサイドベアリングの写像、MVARのタグ順の値、gvarとGVARの共有の組と圧縮した点や差分、avar版2のDeltaSetIndexMapとItemVariationStoreを読む。`Font` は事前検証済みの `VarTables`（`PreparedHvar`、`PreparedVvar`、`Gvar`、`has_mvar`）を `Copy` な値のまま保持し、`HVAR` や `VVAR` の各データブロックを `PreparedItemData` と `ActiveCol`（`#[inline]` な `item_delta_from_prepared`）で評価して毎グリフの表再解析を省き、`Hmtx::long_advance` と `DeltaSetIndexMap::map_pair` で境界検査とパックおよびアンパックを省く（[ADR 0421](../adr/0421-specialize-hvar-advance-and-gvar-tuple-scans.md)）。`gvar` の `apply_gvar_ft` と `apply_gvar_hb` は `FtScratch` と `HbScratch` 内の再利用バッファと、`PackedPoints::read_into` による共有点の 1 パス展開および連続タプル走査でヒープ確保を行わずに展開する（[ADR 0254](../adr/0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)、[ADR 0421](../adr/0421-specialize-hvar-advance-and-gvar-tuple-scans.md)）。BASE、GDEF、COLRのItemVariationStoreとCOLRのDeltaSetIndexMapも同じビューで開く。検証器は、オフセットや数の矛盾、範囲外の番号、未知の条件の形式を診断し、`sofel-validate` から呼ばれる。COLR の `varIndexBase`（DeltaSetIndexMap で写した後）、GDEF の CaretValue の形式3と GPOS の ValueRecord と Anchor の VariationIndex、GSUB と GPOS の FeatureVariations の ConditionValue が、COLR か GDEF の ItemVariationStore の無い行（`outer` がデータの数以上か、`inner` がそのデータの `itemCount` 以上）を指すときは、ストアが開ければ `missing_variation_row`（Warning）を報告する（[ADR 0221](../adr/0221-report-missing-variation-rows-and-broken-varc-stores.md)）。0xFFFFFFFF の番号は除き、VariationIndex の (0xFFFF, 0xFFFF) は除かない。GPOS の VariationIndex は、GDEF のストアを渡す `validate::sfnt` などの呼び出しだけが確かめる。描画とシェーピングは、無い行の差分を0として読む。COLR の版1がストアを持たず（`itemVariationStoreOffset` が0）、開ける DeltaSetIndexMap が `varIndexBase` から求める番号を 0xFFFFFFFF でない行に写すときは、その番号ごとに `variation_index_without_store`（Warning）を報告する（[ADR 0225](../adr/0225-report-colr-variation-indices-without-a-store.md)）。描画はその変化量を0として読み、サブセット化は、すべての軸を固定するときを除き、その行を引く塗りか ClipBox を残すと `Malformed` を返す。gvarとGVARのglyphCountがグリフの数（MAXPがあればMAXPの、なければmaxpの`numGlyphs`）より小さければ`gvar_glyph_count_below_num_glyphs`（`Warning`）を、大きければ`glyph_count_mismatch`（`Warning`）を報告する（[ADR 0222](../adr/0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)）。小さいとき、sofelはglyphCount以上の番号のグリフに変化を当てず、HarfBuzzはglyphCountを読まずにグリフの数だけのオフセットを読むので、既定でない位置の輪郭とサブセット化の結果は読み手によって変わりうる。それでもsofelは決まった結果で描くので、描画できる表は`Error`にせず`Warning`とする持ち主の方針により、`Warning`とする。avarの検証器は、写しを一つ以上持つ軸のsegment mapに、-1を-1に、0を0に、1を1に写す写しのどれかが無ければ一つ、fromCoordinateが前の写し以下の写しごとに一つ、toCoordinateが前の写しより小さい写しごとに一つ、`avar_segment_map_invalid`（`Warning`）を軸のsegment mapの先頭のオフセットで報告する（[ADR 0227](../adr/0227-report-invalid-avar-segment-maps-as-a-warning.md)）。詳細の`reason`は、写しが無いとき0、fromCoordinateのとき1、toCoordinateのとき2で、並びの乱れでは乱れた写しの番号を`pair`に持つ。写しが0個の軸は報告しない。sofelは、このsegment mapでも座標をHarfBuzzの`map_float`のとおりに写して決まった結果で描くので、同じ持ち主の方針により`Warning`とする。座標を与えない空の`Location`（既定のインスタンス）はavarを通さないので、0を0に写さないsegment mapのフォントでは、sofelの既定のインスタンスとHarfBuzzの既定の位置は違いうる。
  - FreeType 側の `ft_deltas_parts` と `ft_gvar_deltas_points` は `Gvar::scan_tuples` と `TupleScanner::next_active` により非ゼロスカラーのタプルだけを 1 パスで走査する（[ADR 0433](../adr/0433-streamline-glyf-load-and-gvar-tuple-streaming.md)）。
  - `ft_gvar_deltas_points` と `ft_deltas_at_points` はフォント単位の点と幻の点のスライスを直接受け取り、IUP 補間時にのみ 16.16 シフトを行う（[ADR 0433](../adr/0433-streamline-glyf-load-and-gvar-tuple-streaming.md)）。
- VARC のビュー（[ADR 0067](../adr/0067-varc-components.md)）は、版1のヘッダ、Coverage、CFF2 INDEX の部品記録、軸の番号、条件、MultiItemVariationStore を開く。ヘッダと各表のオフセットを検査し、範囲外なら `ReadError` を返す。検証器はビューを開けない表を Error として報告し、`sofel-validate` からも呼ばれる。ビューを開けない表の診断の `kind` は、長さ不足なら `truncated`、未知の版なら `unknown_version`、それ以外の構造不正なら `invalid_varc` とし、ほかの確かめはしない。ビューを開ける表では、[ADR 0221](../adr/0221-report-missing-variation-rows-and-broken-varc-stores.md) の確かめを足す。Coverage のグリフの数が glyphRecords の数より大きい（`varc_coverage_exceeds_records`）、glyphRecords、axisIndicesList、各データセットの delta sets の INDEX の最初のオフセットが1でない（`varc_index_first_offset_not_one`）か前より小さいオフセットがある（`varc_index_offsets_not_sorted`）、MultiItemVariationStore の SparseVarRegionList、領域、軸、データセットが表に収まらない（`varc_store_out_of_bounds`）、データセットの形式が1でない（`varc_data_set_unknown_format`）、データセットの領域の番号が SparseVarRegionList の数以上である（`sparse_region_index_out_of_range`）ときは、描画が読むかによらず Warning を報告する。領域と軸のオフセットの0は null として通す。Coverage の添字が glyphRecords の数より小さいレコードの部品の `axisValuesVarIndex`（軸の値を持つ部品に限る）と `transformVarIndex` のうち、ストアにデータセットがあり、その差分を描画が読めない（データセットの形式か範囲、読む項目、読む領域と軸が壊れている）ものは、部品ごとに `varc_delta_unreadable`（Error）を報告する。この ADR が足す八つの種類のうち、残りの `missing_variation_row` は可変フォントの表の項に書いた。ビューを開ける表では、[ADR 0231](../adr/0231-report-unsorted-varc-coverage-as-a-warning.md) の確かめも足す。Coverage の形式 1 の glyphArray と形式 2 の rangeRecord の startGlyphID を前から調べ、グリフ ID が一つ前の要素以下の要素ごとに、その要素の位置で `varc_coverage_not_sorted`（Warning）を報告する。描画とサブセット化は Coverage を二分探索で引くので、その要素より後のグリフは記録を見つけないことがある。描画はそのグリフを VARC を使わずに描き、サブセット化は `Malformed` を返す。
- [ADR 0016](../adr/0016-font-and-vertical-metrics.md) の表の検証器は、OS/2の版と長さの不一致、`usWeightClass` が1〜1000の外、`fsSelection` でREGULARとITALICかBOLDが同時、`usFirstCharIndex` > `usLastCharIndex`、nameの領域の外の文字列と言語タグ、記録の並び（プラットフォーム、エンコーディング、言語、名前ID）の乱れ、UTF-16BE（プラットフォーム0と3）の奇数長、postの版2の領域を越える文字列と範囲外の名前の番号、廃止の版2.5、VORGのグリフIDの昇順の乱れと重複とグリフの数以上のIDを報告する。nameの文字列が表の外にある記録は、ビューでは `None` を返す（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）。
- `CFF ` と `CFF2`（[ADR 0021](../adr/0021-cff-outlines.md)）：ヘッダ、INDEX（16bitと32bitの数）、DICTの字句、Top DICTとFont DICTとPrivate DICT（FreeType 2.15.0の `cfftoken.h` の全項目を、FreeTypeの既定の値、64bitの `FT_Long` の数の変換、項目の型の切り詰め、同じ演算子は後が勝つ、スタックの上限（Top DICTで96、Private DICTで97、CFF2では513と514）のまま読む。DICT走査は `cff::dict::Operands<'s, 'a>` が呼び出し側の被演算子配列を借り、通常は48要素のスタックで済ませる（[ADR 0407](../adr/0407-lookup-indexes-and-fixed-costs-of-font-queries.md)））、charset（予め定められた3つとフォーマット0〜2。`nLeft` のあふれはFreeTypeと同じく切りつめる）、encoding（予め定められた2つ、フォーマット0と1と補遺）、FDSelect（フォーマット0、3、4）、CFF2の `blend`（係数はFreeTypeの `cff_blend_build_vector`）を読む。Item Variation Storeは共通のモジュール `item_variation` に置く。charstringの解読器は、FreeTypeのAdobe engine（`psintrp.c`、`pshints.c`）から太らせを外して移植したもので、スタックの型、サブルーチン（入れ子16）、送り幅、ステムとマスク、flex、seac、算術の演算子、CFF2の `blend` と `vsindex`、長さ0の線を捨てる経路の規則を保つ。末尾で途切れた数値やエスケープ命令は、FreeType の読み込みと同じく不足バイトを0として解読する。公開の字句解析器 `CharStringTokens` は途切れをエラーとして返す。ヒンティングなしの `decode` と、ヒントマップと blue zone で y を写す `decode_hinted`（[ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md)）がある。`PathSink::COLLECT_GEOMETRY` を `false` にした `NullSink` では、輪郭座標の蓄積、ヒントマップ構築、太らせ計算、回転方向モーメンタムの加算、輪郭出力を省きつつ、すべての検査と `winding_momentum` を除く戻り値（幅、ヒント数、終端、未知の演算子）を保つ（[ADR 0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md)）。検証器は、ヘッダ、INDEX、Name INDEXの数、DICT（オペランドの過多と不足、壊れた実数、FreeTypeが拒む値はError、未知の演算子、版で許されない演算子、重複はWarning）、CharStringsの数（0はError、`maxp` との違いはWarning）、charset、encoding、FDArray（257以上はError）、FDSelect（フォーマット4はWarning）、Variation Store（`fvar` と軸の数が違えばError）、ローカルのサブルーチン、全グリフのcharstring（誤りはグリフIDと位置つきのError、未知の演算子はWarning）を確かめる。FDSelectのフォーマット4を除き、Errorの無い表はFreeTypeが開ける。
- CFF2 の FDSelect フォーマット4（[ADR 0056](../adr/0056-cff2-fdselect-format4-warning.md)）は `fd_select_format4` の Warning として報告する。範囲や番兵が壊れていれば Error も報告する。ほかに Error がなければ `sofel-validate` は終了コード0を返す。FreeType 互換の輪郭取得はフォーマット4を拒む。CFF2 の Font DICT に Private が明示され、長さとオフセットがともに0なら空の辞書として受理する。Private の項目がない場合は `missing_private` の Error とする。
- CFFの `random` を実行するグリフの区間による確かめ（[ADR 0082](../adr/0082-cff-random-interval-check.md)）：検証器は、種から始めた道筋で `random` を一度でも実行したCFFのグリフを、値を区間で持つ解釈器でもう一度たどる。`random` は (0, 1] を積み、算術は区間の端をFreeTypeの演算（`FT_MulFix`、`FT_DivFix`、`FT_SqrtFixed`）で求め、32bitを超える端は無限大とする。比較、論理の演算子と `ifelse` の結果が一つに決まらなければ、結果ごとに別の枝としてたどる（`ifelse` は最初の引数の枝が先、比較と論理は結果0の枝が先）。
  - 値はFreeTypeの型（整数か16.16か）も持つ。`random` と算術の結果は16.16で、整数の値も `ifelse`、`dup`、`exch`、`index`、`get` を通ると16.16になる。
  - 幅を持つ区間を番号や位置に使う `callsubr`、`callgsubr`、`put`、`get`、`index`、`roll` は、区間の下端の床から上端の天井までの各整数を、小さい順に別の枝としてたどる（`roll` は数の小さい順、同じ数では量の小さい順）。各枝では、その整数がINDEXの外か（`callsubr`、`callgsubr`）、スタックの深さの外か（`index`、`roll`）を確かめ、次に型を確かめる。端が無限大の区間は枝に分けず、`callsubr` と `callgsubr` では `cff_random_subroutine_out_of_range`、ほかでは `cff_random_unchecked`（3）とする。
  - 幅を持つ区間は、いつも16.16である。16.16の値はFreeTypeが受け付けないので、最初の枝（最も小さい整数）が範囲の中なら、その枝で `cff_random_operand_rejected` を見つける。そのため、2つめ以降の整数の枝には進まない。たとえば、108個のサブルーチンで `random callsubr` は、番号0の枝（位置107、INDEXの中）で `cff_random_operand_rejected` を報告し、番号1の枝（位置108、INDEXの外）には届かない。
  - グリフごとに、たどる順で最初に見つけたもの一つだけを報告する。診断は次の3つである。
    - `cff_random_subroutine_out_of_range`（Error）：ある枝の `callsubr` か `callgsubr` の番号に偏りを足した位置がINDEXの外にある。端が無限大の番号を含む。
    - `cff_random_unchecked`（Warning）：確かめきれない。理由を `reason` の値で示す（下の表）。
    - `cff_random_operand_rejected`（Warning）：整数を求める演算子が16.16の値を受ける。`operator` はその演算子である。
  - `cff_random_unchecked` の `reason` の値は、[ADR 0092](../adr/0092-cff-random-check-corrections.md) の表のとおり次の5つである。C ABIでは `SOFEL_CFF_RANDOM_*` の名前を持つ。

    | 値 | 意味 |
    | --- | --- |
    | 0 | `div` の除数の区間が0を含む |
    | 1 | `sqrt` の区間が負の数を含む |
    | 2 | `index` の位置の区間がスタックの深さ以上の値を含む、または `roll` の数の区間が負か深さを超える値を含む |
    | 3 | 無限大の端を持つ区間を `mul`、`div`、または位置に使う |
    | 4 | 上限を超える：すべての枝を合わせた実行の数（数と演算子をそれぞれ一つと数える）が100000を超える。ほかの理由では4にしない（[ADR 0092](../adr/0092-cff-random-check-corrections.md)） |

  - 診断の `position` は、ほかのcharstringの診断と同じく、グリフのcharstringか実行中のサブルーチンの中のバイト位置とする。診断のオフセット（`CFF ` の表の先頭からの位置）は、グリフのcharstringの中で見つけたときはその位置、サブルーチンの中で見つけたときはグリフのcharstringの先頭とする。種から始めた道筋の診断は変えない。CFF2、seacの部品、`random` を実行しないグリフはたどらない。
  - 幅0の値（両端が同じ数）どうしの演算は、FreeTypeと同じ値と型を求める。幅0の除数の0は `cff_random_unchecked` にせず、FreeTypeと同じく割る。端が0に開いた除数（たとえば `1 random div` の (0, 1]）は診断にせず、結果の端を無限大にする。0を含む幅を持つ除数（たとえば `1 random 0.5 sub div` の (−0.5, 0.5]）は `cff_random_unchecked`（0）とする（[ADR 0092](../adr/0092-cff-random-check-corrections.md)）。
  - 待っている枝の数に上限は無い（[ADR 0092](../adr/0092-cff-random-check-corrections.md)）。`sofel-read` は割り当てをしないので、枝は深さ優先でたどり、いまの道筋を分かれ目ごとの選んだ側の1bitの列として持つ。分かれ目の演算子は幅を持つ値を少なくとも1つ減らし、ほかの演算子は幅を持つ値を多くとも1つしか増やさない（`random`、`dup`、`index`、`get`）。そのため、1本の道筋は分かれ目ごとにほかの数えた演算子を少なくとも1つ実行し、分かれ目は50000以下である。列は固定の6250バイトに収まる。
  - 枝が終わると、最も深い「2つめの結果をまだたどっていない」分かれ目の2つめの結果へ進む。その分かれ目の状態は、その分かれ目か、それより手前の分かれ目で保存した状態から、bitの列に従ってたどりなおして求める。たどりなおしは同じ結果を再び求めるだけなので、実行の数に数えない。保存する状態は8個で、いまの道筋の先端から離れるほど間引く。保存の数は速さだけを変え、診断を変えない。wasi-sdkの既定のスタック（64KiB）で動くよう、wasm32での確かめの関数のスタックの領域を21280バイトに抑える。これは、待っている枝を16個まで持った前の実装の21424バイトより小さい。
- CFF2の座標つきの解釈（[ADR 0027](../adr/0027-variable-fonts.md)、[ADR 0030](../adr/0030-variation-evaluation-corrections.md)）：FreeType の輪郭読み込みでは、`Instance::ft_blend_weights` から元の列順で係数を渡す。係数が0の列も残し、Private DICTとcharstringを位置ごとに評価する。HarfBuzz側の箱は、`f32` の領域係数と `f64` の差分の積和を使う。C ABIの `sofel_cff2_blend_vector` は、既定成分の65536を先頭に置き、必要な長さを返す。出力配列が短ければ変更しない。HarfBuzzのCFF2の箱は、fvar軸のあるフォントの既定位置でも全軸の0座標で領域を評価する。FreeType の輪郭読み込みでは、座標を指定しなければ差分の係数を0にする。この場合は Variation Store と `fvar` の軸数の不一致だけでは失敗しない。座標を指定した場合は軸数の不一致をエラーにする。メタデータの `Instance::blend_scalars` と検証器は、座標を指定しない場合も軸数の不一致を報告する。
- CFFのcharsetの索引（[ADR 0025](../adr/0025-cff-charset-index.md)、[ADR 0436](../adr/0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md)）：`Charset::num_ranges` はフォーマット1と2の範囲のうち、FreeTypeと同じくグリフの数を覆うまでの数（フォーマット0と予め定められたcharsetは0）。`Charset::index_into` は、呼び出し側の配列に各範囲の最初のグリフIDを書き、それを借りる `CharsetIndex`（`Copy`、`Send`、`Sync`）を返す。配列が短ければ何も書かずに要る長さを返す。確保はしない。`CharsetIndex::sid` は範囲の最初のグリフIDを二分探索し、`CharsetIndex::sid_with_hint` はヒントの範囲番号 `k` が範囲内なら、`glyph < starts[k]` のときは前方 `..k` を二分探索し、`glyph >= starts[k]` のときは `k`、`k + 1`、`k + 2` までを順に確かめた後に `k + 2..` を二分探索し、`k` が範囲外なら全範囲を二分探索して一致範囲へヒントを更新する。`CharsetIndex::glyph` は範囲を順に見る。`CharsetIndex::cursor` が返す `sofel_read::cff::CharsetCursor<'a>` は現在の範囲 `[start, end)` と先頭SIDを保持し、昇順参照で `CharsetCursor::sid` を定数時間で返す。値は0xFFFFでの切りつめを含め、`CharsetIndex::sid`、`CharsetIndex::sid_with_hint`、および `CharsetCursor::sid` は常に `Charset::sid` と等しく、`CharsetIndex::glyph` は常に `Charset::glyph` と等しい。
- BASEの検証器は、表に収まらないオフセットの先、タグで引く記録（BaseTagList、BaseScriptList、BaseLangSys、FeatMinMax）がタグの昇順でないこと、BaseValuesの座標の数とBaseTagListのタグの数の不一致、未知のBaseCoordの形式を `Error` に、`defaultBaselineIndex` がタグの数以上であることを `Warning` にする。ビューの `find` は、並びが乱れていてもHarfBuzzと同じ記録を返すように、HarfBuzzの二分探索（`hb_bsearch_impl`）と同じ順に調べる（[ADR 0017](../adr/0017-base-baselines.md)）。
- MATHの検証器（[ADR 0022](../adr/0022-subsetting.md)）は、表に収まらないオフセットの先とDeviceの表、Coverageの壊れた形と並び、Coverageの番号で引く配列（MathItalicsCorrectionInfo、MathTopAccentAttachment、MathKernInfo、MathVariantsの縦と横）の長さとCoverageのグリフの数の不一致を `Error` に、変種と部品のグリフIDがグリフの数以上であることと `partFlags` の予約のビットを `Warning` にする。GDEF、GSUB、GPOSと同じく、たどる回数に表の大きさに比例する上限を設ける。
- JSTFの検証器（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)）は、版が1.0でない表を `unknown_version`（`Error`）、見出しかJstfScriptRecordが表に収まらない表を `truncated`（`Error`）とし、ほかを調べない。版1.0の表では、表に収まらないオフセットの先（JstfScript、ExtenderGlyph、JstfLangSys、JstfPriority、JstfModList、JstfMax、JstfMaxのlookup）と、昇順に並ばないJstfScriptRecordとJstfLangSysRecordのタグ、GSUBとGPOSのlookupの数（表が無ければ0）以上のlookupの番号と、グリフの数以上の伸ばしのグリフID（`extender_glyph_out_of_range`）を `Error` にする。伸ばしのグリフIDは、ほかの表のグリフIDと違って `Warning` にしない。FreeTypeのotvalidが拒むからである（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)のI3）。JstfMaxのlookupは、GPOSのLookupListのlookupと同じく調べる。
- AATの表の検証器（[ADR 0192](../adr/0192-aat-table-validators-and-gxvalid.md)）は、`sofel_read::aat_validate` の `feat`、`bsln`、`trak`、`just`、`mort`、`morx`、`kern`、`opbd`、`prop`、`lcar` と、`kerx::validate` である。
  `feat` から `lcar` までの10は、FreeTypeのgxvalidが既定の水準で拒むものを `Error` に、より厳しい水準だけで拒むものを `Warning` にする。
  `Error` にするのは、表に収まらない読み取り（`truncated`）、未知の版と形式、gxvalidが許さない値（`aat_invalid_value`）、`name` の表に無いか範囲の外の名前ID（`name_id_missing`）、輪郭の点の数以上の制御点（`control_point_out_of_range`）、重なる部分（`subtables_overlap`）である。
  `Warning` にするのは、グリフの数を超えるグリフID（0xFFFFを除く。`glyph_id_out_of_range`）と、lookupの二分探索の見出しの不一致、機能と設定の並びの乱れ、Appleの機能の登録との食い違い、行の頭を指さない状態の移り先（`aat_strict_value`）と、並びの乱れたlookupの行（`aat_lookup_not_sorted`）である。
  並びの乱れたlookupの行は、形式2と4で、lastGlyphが前の行のlastGlyphとfirstGlyphの大きいほうより小さい行か、lastGlyphがfirstGlyphより小さい逆さの区間の行と、形式6で、グリフが前の行のグリフより小さい行である。検証器は、その行の位置に、行の番号（0から数える）を持つ `aat_lookup_not_sorted` を、一つの行に一つだけ報告する（[ADR 0228](../adr/0228-report-unsorted-aat-lookup-segments-as-a-warning.md)）。sofelとHarfBuzzは二分探索の中点の取り方が違い、このlookupでは違う行を引きうるが、sofelは決まった結果で描くので、描画できる表は`Error`にせず`Warning`とする持ち主の方針により、`Warning`とする。
  lookupは形式0、2、4、6、8を読み、gxvalidと同じく、逆順の範囲は入れかえて読み、終わりの印（0xFFFF）を飛ばす。
  状態表は、gxvalidと同じく、クラス、状態、項目を先頭から順に調べ、状態の移り先はたどらない。
  このため、自分を指す状態表でも止まる。
  `mort` と `morx` は、鎖と部分表の見出し、部分表の型（0から5。`mort` の型3は未知）、各型の状態表と項目と付属の表を調べる。
  `kern` は、版0と版1の見出しと、形式0の対の並び、形式1の状態表と値の表、形式2のクラスの表と配列、形式3の配列を調べる。
  `just` は、見出しと、方向ごとの幅の差のクラスタ、後処理の動作、クラスの状態表を調べる。
  制御点は、`glyf` の輪郭の点の数（合成グリフは部品の点の数の和）と比べ、`glyf` の無いフォントでは比べない。
  gxvalidの誤りは真似ない。
  排他的な機能の設定が偶数であることは拒まず、`feat` の未使用のビットが0であることも `Warning` にしない。
  状態表の状態が2つより少ないことと、`morx` の版3は拒まない（HarfBuzzはどちらも読む）。
  `morx` の文脈置換の32ビットの置換表のオフセットは32ビットで読み、挿入の表は挿入のグリフの表から数え、合字の動作の索引は動作の表の長さと比べる。
  鎖の最後の機能が機能を切るものであることは調べない。
  古い `kern` の形式1の状態表は部分表の見出しの後から読み、形式2のクラスの範囲は16ビットのまま比べる。
  `just` の幅の差の対は24バイトずつ読み、分解と無条件の加字の動作に余分なバイトを読み飛ばさない。
  たどる値の数は表の長さの16倍に16384を足した数までとし、超えると `work_limit_exceeded` を報告して止める。
  `kerx::validate` は、`Kerx::new` が拒むものをすべて `Error` にし、1つの表の中の誤りをすべて報告する。
  長さ0の表は、FreeTypeと同じく無い表として扱い、報告しない。
- `cff::hb`（[ADR 0021](../adr/0021-cff-outlines.md)）：HarfBuzz 15.1.0が `CFF ` と `CFF2` を読む手順を、FreeTypeの読み方とは別に持つ。サニタイザの範囲の確かめ（`check_point`、`check_range`。オフセットは符号つきで、表の前を指せば失敗）と、範囲ごとに減る操作の予算（表の長さの64倍、16384以上、2^30 − 1以下。尽きれば以後の確かめはすべて失敗）、`CFFIndex` の `sanitize` と `operator []`（逆順や最後を越えるオフセットは空の文字列、オフセット0は1バイト前から）と `get_size`（64bitの和を `int` のオフセットにするときの下位32bit）、charset（フォーマット0〜2をフェイスのグリフの数ちょうどで確かめ、切りつめない）、encoding（補遺は要素が0個なら誤り）、FDSelect（CFFは0と3、CFF2は4も。範囲の始まりはフェイスのグリフの数未満、FDはFDArrayの数未満、番兵はフェイスのグリフの数以下でCFF2ではCharStringsの数以上）、CFF2のItem Variation Storeの確かめと `get_region_index_count`、DICTの解釈器（513の `double` のスタック、`pop_int` の `int` の範囲と0への切り捨て、`pop_uint` の負の誤り、BCDの実数は `hb_number_parser_t` と同じ `double` の計算）である。
- レイアウトの表（[ADR 0020](../adr/0020-shaping-foundation.md)）：
  - 共通の構造（`sofel_read::layout`）は、ScriptList、Script、LangSys、FeatureList、Feature、LookupList（GSUBとGPOSの版1.2の `lookupList2` は32bitのオフセット）、Lookup、Coverage（形式1〜4）、ClassDef（形式1〜4）、文脈と連鎖文脈のサブテーブル。形式3と4のCoverage、形式3と4のClassDefは24bitのグリフID（ClassDefの形式3はクラスも24bit）を持ち、`ClassDef::get` は `u32` を返す。形式1と2のCoverageとClassDefは、構築のときに長さを確かめたレコードの列を、形式1は2バイト、形式2は6バイトの固定長の配列のスライスとして借り、検索はHarfBuzzと同じ中点の二分探索で、見つけたレコードの値をそのまま使う。フォントのバイト列は写さず、確保もしない（[ADR 0131](../adr/0131-specialize-validated-layout-record-reads.md)）。版1.2は、32bitのオフセットが0でなければそれを、0なら16bitのオフセットを使う。版1.1のFeatureVariationsは、Conditionの形式1〜5とFeatureTableSubstitutionを読む（[ADR 0027](../adr/0027-variable-fonts.md)）。Featureの引数のオフセットは、HarfBuzz 15.1.0と同じく、`size` も含めてFeatureの表から数える（HarfBuzz 15.1.0は、FeatureListから数える古いフォントの例外を持たない）。
  - GSUBは型1〜8、GPOSは型1〜9のすべての形式を読む。24bitの形式は、HarfBuzz 15.1.0の `MediumTypes` と同じ幅とする（文脈の形式4は規則の集合への24bitのオフセットと16bitの規則へのオフセット、形式5は24bitのオフセットと16bitのクラス、連鎖文脈の形式4は24bit、形式5は16bitの数と24bitのオフセット）。文脈の形式6（24bitのCoverageのオフセット）もHarfBuzzと同じく読む。Deviceは形式1〜3の補正（`Device::delta_pixels`、HarfBuzzの `get_delta_pixels`）を読み、VariationIndexの補正は0とする。
  - サブテーブルが直接持つCoverageとClassDef、MarkArray、AnchorMatrix、LigatureArrayは、オフセットが0か読めないとき空のものとして読む。HarfBuzzは壊れたオフセットを0に書きかえ（neuter）、空のNullの表として読むためである。ほかのオフセットをたどる関数は、空のオフセットに `Ok(None)` を、読めない先に `Err` を返す。拡張のサブテーブル（GSUBの型7、GPOSの型9）は `gsub::subtable`、`gpos::subtable` が中身の型へたどり、拡張の先が拡張なら `Err` とする。拡張のlookupの全サブテーブルが同じ型でなければHarfBuzzはlookupごと使わないので、`Lookup::extension_types_agree` で調べる。
  - シェーピング時のレイアウトサニタイズ（`sofel_read::layout::sanitize::assess`、[ADR 0059](../adr/0059-layout-sanitizer-diagnostics.md)）は、GSUB、GPOS、GDEFを表の長さの64倍（最低16384、最大2^30 − 1）の操作予算のもとでHarfBuzz 15.1.0の `sanitize` と同じ範囲まで検査し、通らない表を破棄する（`Admission::Discarded`）。GSUBの単一置換（`SingleSubst` 形式1と3）およびGPOSの単一配置（`SinglePos` 形式1と3）の到達可能な副表では、HarfBuzzの `get_population() >> 1` に合わせて、`Coverage` が覆うグリフ数の半分（形式1と3は記録数、形式2と4は先頭が末尾以下の各範囲のグリフ数の和）を予算から引く（[ADR 0238](../adr/0238-reject-invalid-coverage-in-single-layout-sanitization.md)）。`coverage` オフセットが `0`、範囲外、途切れ、または `1..=4` 以外の形式の `Coverage` を指す場合は、覆うグリフ数を `u32::MAX`（`NOT_COVERED`）として `u32::MAX >> 1` を予算から引き、予算超過として表全体を破棄する。`SingleSubst` の形式2と4や `SinglePos` の形式2と4など、HarfBuzzが `get_population() >> 1` を調べない副表には、この予算消費を課さない。
  - `gdef::is_blocklisted` は、HarfBuzzの `GDEF::is_blocklisted` の40の組（GDEF、GSUB、GPOSの表の長さ）をそのまま持つ。
  - 検証器は、表に収まらないオフセットの先、未知の形式とlookupの型、Featureの番号とlookupの番号が数以上、Coverageの並びの乱れと範囲の重なり、範囲の `startCoverageIndex` の不一致、ClassDefの範囲の重なり、Coverageに対応する配列の長さの不一致、拡張の型の不一致と入れ子、文脈のlookupの記録の位置が入力の長さ以上、入力の無い文脈と成分の無い合字、マークの絞り込みの集合の番号がGDEFの集合の数以上、PairSetの2つ目のグリフの乱れを `Error` に、lookupのフラグとValueFormatの予約のビット、Coverageの同じグリフの重複を `Warning` にする。GSUBのLigatureSetのnullのLigatureのオフセットは、その欄の位置に `null_ligature_offset`（`Warning`）として報告する（[ADR 0224](../adr/0224-report-null-ligature-offsets-as-a-warning.md)）。HarfBuzzはこのオフセットを成分の無い合字として読み、そのサブセット化はCoverageとLigatureSetの数の合わないLigatureSubstを書くが、sofelはこのオフセットを読み飛ばす。読み手によってサブセット化の結果は変わるが、sofelは決まった結果で読むので、描画できる表は`Error`にせず`Warning`とする持ち主の方針により、`Warning`とする。ScriptListのScriptRecordとScriptのLangSysRecordの並びで、タグが一つ前の記録のタグ以下の記録（同じタグの繰り返しを含む）は、その記録の位置に `layout_tags_not_sorted`（`Warning`）として報告する（[ADR 0226](../adr/0226-report-unsorted-layout-script-tags-as-a-warning.md)）。sofelはこれらの記録を、並びが乱れていてもHarfBuzzと同じ二分探索で引き、決まった記録を返すので、同じ方針により`Warning`とする。BASE、JSTF、MVARのタグの並びの乱れは、今までどおり `tags_not_sorted`（`Error`）である。たどったオフセットと調べた記録の数を、表の1バイトあたり64（最低16384）の予算から引き、使いきるか1000件を報告したら `WorkLimitExceeded`（`Error`）で止める。文脈のlookupの参照の循環は報告しない。`validate::sfnt` は、GSUBとGPOSのマークの絞り込みの集合の番号を、GDEFのマークのグリフの集合の数（GDEFが無ければ0）と比べる。
  - グリフIDの確かめ（[ADR 0191](../adr/0191-layout-glyph-id-range-checks.md)）：`validate::sfnt` は、GDEF、GSUB、GPOSの次の位置のグリフIDを、グリフの数と比べる。
    位置は、Coverageの形式1と3の各グリフ、Coverageの形式2と4の各範囲の終わり、ClassDefの形式1と3の最後のグリフ（`startGlyphID` にクラスの数を足して1を引いた値で、クラスの数が1以上のとき）、ClassDefの形式2と4の各範囲の終わりである。
    GSUBでは、Singleの形式1と3で覆う各グリフに差分を足した値、Singleの形式2と4の置きかえ先、MultipleとAlternateの置きかえ先、LigatureのLigatureGlyph、ReverseChainSingleの置きかえ先も比べる。
    Singleの差分の加算は、形式1では65536の剰余で折り返す。
    覆う範囲の中で値が折り返すときは、その範囲の最大値を65535として比べるので、グリフの数が65535以下なら確かめに落ちる（[ADR 0198](../adr/0198-layout-glyph-count-without-16-bit-cap.md)）。
    GPOSとGDEFのグリフIDは、CoverageとClassDefを通してだけ比べる。
    グリフの数は、`MAXP` があればその数、無ければ `maxp` の数とし、65535で頭打ちにしない（[ADR 0198](../adr/0198-layout-glyph-count-without-16-bit-cap.md)）。
    これはMATHの検証器と同じ選び方である。
    `MAXP` と `maxp` がどちらも無いか読めないときは、この確かめをしない。
    グリフの数以上のグリフIDは、`layout_glyph_id_out_of_range`（`Error`）として、表のタグ、表の中のオフセット、グリフID、グリフの数とともに報告する。
    MATHのグリフIDの `glyph_id_out_of_range` は `Warning` のままだが、レイアウトの表のグリフIDは、FreeTypeのotvalidが拒むので `Error` にする。
    各表の `validate` はグリフIDを比べず、グリフの数を受け取る `validate_with_glyphs` が比べる。
    シェーピングとサブセット化は、この `Error` のある表も今までどおり使う。
  - otvalidとの照合の例外（[ADR 0191](../adr/0191-layout-glyph-id-range-checks.md)、[ADR 0198](../adr/0198-layout-glyph-count-without-16-bit-cap.md)）：次の4つは、otvalidの誤りか、グリフの数の取り方の違いによる食い違いとして、期待失敗の一覧（`conformance/expected-failures-otvalid.txt`）に理由とともに書く。
    1つ目は、クラスの数が0のClassDefの形式1で、otvalidは `startGlyphID` によっては拒むが、空のClassDefは仕様に合う。
    2つ目は、Singleの形式1で差分を足した値が剰余で折り返し、どの値もグリフの数より小さいもので、otvalidは折り返しだけで拒む。
    3つ目は、CFFのsfntでCFFのCharStringsの数と `maxp` の数が違うフォントで、otvalidはCharStringsの数を使う。
    4つ目は、`MAXP` の数が65535を超えるフォントで、2バイトの形式のグリフID 65535 をotvalidが拒み、sofelが報告しないもので、otvalidはグリフの数を65535で頭打ちにする。
    24ビットの形式をotvalidが未知の形式として拒む食い違いは、この例外に含めない。
- 検証器は各表の `validate(data, report)` で、`Diagnostic`（タグ、オフセット、重大度、種類）を1つずつ渡す。重大度は `Error`（ビューを作れない、または読み取りの結果が仕様の意図と異なる）と `Warning`（仕様に反するが読み取りに影響しない）とする。`Error` の無い表は、ビューを作れ、範囲内の読み取りが `None` を返さない。ただし、`Error` の無い VARC でも、描画が読まない INDEX の項目と領域の読み取りは `None` を返しうる（[ADR 0221](../adr/0221-report-missing-variation-rows-and-broken-varc-stores.md)）。[ADR 0221](../adr/0221-report-missing-variation-rows-and-broken-varc-stores.md) の種類では、描画とシェーピングが定まった結果で読み進める壊れ（無い行、範囲外の領域の番号、INDEX のオフセット、Coverage の長さ、描画が読まないストアの部分）を `Warning` とし、描画が部品の差分を読めない壊れだけを `Error` とする。

## フォント（`sofel-font`）

- `Font::new(data, index)` は、sfntとTTC/OTCのフォントを開き、head、グリフの数、横書きのメトリクス、文字の対応に使うcmapのサブテーブルを一度だけ読む（[ADR 0010](../adr/0010-font-foundation.md)）。不変で、内部可変のキャッシュを持たない。
- グリフの数は `MAXP` を `maxp` より優先する。メトリクスは `HHEA`/`HMTX` を `hhea`/`hmtx` より優先する。
- cmapのサブテーブルは、HarfBuzzの `find_best_subtable` と同じく選ぶ（[ADR 0220](../adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md)）。cmapの版が0でなければ、HarfBuzzと同じく表を無いものとし、文字の対応のサブテーブルも異体字のサブテーブルも持たない。版が0なら、HarfBuzzと同じ順（(3,0)、(3,10)、(0,6)、(0,4)、(3,1)、(0,3)、(0,2)、(0,1)、(0,0)、(1,0)、(1,任意)）の項目ごとに、符号化の記録を表に書かれた順のままHarfBuzzの二分探索（`hb_bsearch_impl`）で1つ探す。(1,任意) はplatformIDだけを比べる。見つけた記録のオフセットが0なら次の項目に進み、0でなければその記録をそのまま使う。そのサブテーブルが読めないときと、形式が14か15のときも、ほかの記録には進まず、文字を対応させない。そのため、記録が昇順に並ばないフォントでは、読める記録があっても文字を引けないことがある。選んだサブテーブルからの文字の検索（`Subtable::glyph_hb`）は、形式4、12、13で配列の並びに沿ってHarfBuzzの二分探索（`hb_bsearch_impl`）を使い、形式4の `endCode` 先行の比較（`endCode`、`startCode` の順）と `rangeOffset / 2` による配列索引計算もHarfBuzz 15.1.0に合わせる（[ADR 0237](../adr/0237-match-harfbuzz-cmap-binary-search-in-font-lookup.md)）。FreeTypeの経路が使う `Subtable::glyph` は半開区間の二分探索とFreeTypeの規則を保つため、区間やグループが重なったり昇順に並ばなかったりするサブテーブルでは `Subtable::glyph` と違う区間を引きうる。グリフの数以上のグリフIDは対応なしとする。HarfBuzzと同じく、記号フォント（(3,0)）では、対応の無い文字を、OS/2（版0）のフォントのページが無ければU+0000〜U+00FFをU+F000〜U+F0FFとして、簡体と繁体のアラビア文字のページならHarfBuzzのPUAの表で引きなおす。(1,0) では、ASCIIの外の文字をMacRomanに変換して引く（HarfBuzzと同じく、符号位置の下位16bitで表を引く）。ほかのMacのエンコーディングはASCIIだけを引く（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）。
- `Font::cmap_index` は、256文字ごとの頁表を持つ呼び出し側所有の `CmapIndex` を構築する（[ADR 0407](../adr/0407-lookup-indexes-and-fixed-costs-of-font-queries.md)）。記号フォントとMacRomanの下位16bitの読み替えも含めて頁へ展開し、`CmapIndex::nominal_glyph` は任意の `u32` で `Font::nominal_glyph` と同じ結果を返す。
- シェーピングは、HarfBuzzの `hb_font_get_nominal_glyph`（`ot` のフォントの関数）と同じ `Font::nominal_glyph_raw` と `variation_glyph_raw` を使う（[ADR 0020](../adr/0020-shaping-foundation.md)）。グリフの数以上のグリフIDもそのまま返し（送り幅は0、輪郭は無い）、HarfBuzzが引かないフォーマット2と8のサブテーブルからは何も返さない。`nominal_glyph` と `variation_glyph` は、これまでどおりフォーマット2と8も引き、グリフの数以上のIDを対応なしとする（[ADR 0010](../adr/0010-font-foundation.md)）。
- 送り幅はHarfBuzzと同じく、表が覆うグリフ（`numberOfHMetrics` と表の長さから決まる。`numberOfHMetrics` がグリフの数より大きい壊れたフォントでは、グリフの数以上のIDも含む）には表の値を、その外には0を返す。hmtxのデータが全く無ければ `unitsPerEm / 2`（`Font::hb_units_per_em`）を返す。`unitsPerEm` が16〜16384の外のときと、headがHarfBuzzのheadの確かめ（表の目録の `head` が54バイト以上あり、版のmajorが1で、`magicNumber` が0x5F0F3CF5であること。HarfBuzzの `head::sanitize` と同じ条件）を通らないときは、`unitsPerEm` を1000とみなす。HarfBuzzと同じく `bhed` は読まない。確かめを通ったheadは `Font::hb_head` が返し、`Font::new` と `Font::for_shaping` のどちらで開いても同じ規則で作る。FreeTypeの読み方の `Font::head` と `Font::units_per_em` は、これと別に、確かめを通らないheadも読む（[ADR 0220](../adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md)）。横のヘッダー（`HHEA` か `hhea`）が無いか、版のmajorが1でないか、固定の長さより短いフォントでは、長いメトリクスが0個でHarfBuzzの `has_data` が偽になるので、HarfBuzzと同じく、どのグリフにも `unitsPerEm / 2` を返す（[ADR 0010](../adr/0010-font-foundation.md)、[ADR 0204](../adr/0204-invalid-hhea-vhea-like-harfbuzz.md)）。
- `ft_left_side_bearing` は、輪郭の `pp1.x` のために、FreeTypeの `tt_face_get_metrics` と同じ読み方で左のサイドベアリングを返す（[ADR 0018](../adr/0018-phantom-point-shift.md)）。送り幅（HarfBuzzの方針）とは別の読み方である。`numberOfHMetrics` 未満のグリフIDは長い記録から（記録が表に収まらなければ0）、以上はサイドベアリングの配列から（グリフの数によらず、表の外なら0。最後の送り幅が読めなければ0）引く。hheaかhmtxが無ければ0。表は、`GLYF` があれば `HHEA` と `HMTX`、無ければ `hhea` と `hmtx`（`hhea` が無ければ `HHEA` と `HMTX`）を使う。
- 可変フォントでも、FreeType の左と上のサイドベアリングは元のメトリクスから求める。HVAR と VVAR の送り幅には指定位置での差分を適用する（[ADR 0078](../adr/0078-freetype-side-bearing-variation-callbacks.md)）。
- フォント全体と縦書きのメトリクスは、HarfBuzz 15.1.0と同じ値をフォントの単位で返す（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）。表の位置は `Font::new` で一度だけ見つける。
  - `h_extents`：OS/2（`usWeightClass`、`usWidthClass`、`usFirstCharIndex`、`usLastCharIndex` のどれかが0でないもの）に `USE_TYPO_METRICS` があれば `sTypo*`、なければhhea（`HHEA` があればそれ）。アセンダは絶対値、ディセンダは絶対値の負。どれかが無ければ、アセンダを `y_scale × 0.8`（0へ切り捨て）、ディセンダをアセンダ − `y_scale`、行間を0とする。`v_extents` はvhea（`VHEA`）で、代わりの値はアセンダ `x_scale / 2`。
  - `v_advance`：vmtx（`VMTX` が送り幅を持てばそれ）の送り幅の負、vmtxが無ければ `h_extents` のディセンダ − アセンダ。
  - `v_origin`：xは横の送り幅の半分。yは、VORGがあればその値（記録が無ければ既定の値）、vmtxとglyfがあればglyfの上の幻の点（`yMax` + 上のサイドベアリング。複合グリフはHarfBuzzと同じく、USE_MY_METRICSの最後の部品の幻の点を使う。循環の検出もHarfBuzzの `hb_decycler_t` と同じにする。グリフを読めなければ `unitsPerEm`）、どちらでもなければ呼び出し側が渡す箱で `y_bearing + (フォントの高さ + 箱の高さ) >> 1`（箱が無ければアセンダ）。
  - `glyf_extents`：`x_bearing` はhmtxの左のサイドベアリング（HarfBuzzの読み方）、`y_bearing` は `max(yMin, yMax)`、幅は `|xMax − xMin|`、高さは `−|yMax − yMin|`。空のグリフは0。glyfの数（locaの項目の数 − 1とグリフの数の小さいほう）以上のIDは `None`。locaの形は `Font::hb_head` の `indexToLocFormat` で決め、`Font::hb_head` が無ければHarfBuzzと同じく短い形とする。FreeTypeの読み方の幻の点と輪郭は、`Font::head` の `indexToLocFormat` で読む（[ADR 0220](../adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md)）。非可変位置かつ `VARC` 表の無いときの `Instance::glyf_control_box` と `Instance::varied_glyf_control_box` は、空字形（`contours == 0`）ではヘッダを読まずに `Rect::default()` を返し、単純 `glyf` 字形では点列や部品列の組み立てや `gvar` 評価を省いて `GlyfPoints` で復号した点の境界と `glyf` ヘッダ `xMin` に対する左サイドベアリング差分から計算する（[ADR 0430](../adr/0430-reduce-color-and-glyph-name-lookup-overhead.md)）。CFFとCFF2の箱は `sofel-outline` の `HbExtents` が受け持つ（[ADR 0021](../adr/0021-cff-outlines.md)）。
  - `metrics_position` と `metrics_position_with_fallback` は `hb_ot_metrics_tag_t` のすべての値を返す。postはHarfBuzzと同じく版1、2、3だけを使う。
  - `fs_type` はFreeTypeの `FT_Get_FSType_Flags`：OS/2が読めて版が0xFFFFでなければ `fsType`、そうでなければ0。
- 名前（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）：
  - `names` と `name_utf8`/`16`/`32` はHarfBuzzの `hb_ot_name_list_names` と `hb_ot_name_get_utf*` と同じ。言語はプラットフォーム3と1の言語IDをHarfBuzzの表で、プラットフォーム0は `ltag` で引く。名前IDと言語の組ごとに、エンコーディングの点の良い記録を選ぶ（(3,10)、(0,6)、(0,4)、(3,1)、(0,3)、(0,2)、(0,1)、(0,0)、(3,0)、(1,0) の順。ほかは使わない）。どれか1つの記録の文字列が表の外にあれば、HarfBuzzと同じく名前を1つも返さない。言語の照合は、完全に一致するものを先に、無ければフォントの言語が要求の接頭（`en` と `en-us`）になるものを、HarfBuzzの二分探索と同じ手順で探す。言語の指定が無ければ英語とする。UTF-16BEとASCII（Macの記録。0x80以上はU+FFFD）を変換し、呼び出し側の配列に終端の0の分を残して書く。確保しない。
  - `sfnt_name` と `sfnt_name_count` はFreeTypeの `FT_Get_Sfnt_Name`：長さが0の記録、文字列が記録（と言語タグの記録）より前か表の外にある記録、形式1の無効な言語タグを指す記録を除いた生の記録。`sfnt_names` は同じ記録を同じ順に、確保せず一度の走査で返す。C ABIには出さない（[ADR 0170](../adr/0170-sfnt-names-iterator.md)）。
  - `sfnt_lang_tag` はFreeTypeの `FT_Get_Sfnt_LangTag` と同じく、形式1の `name` の表の言語タグを、UTF-16BEのバイト列で返す（[ADR 0193](../adr/0193-freetype-face-property-queries.md)）。
    言語のIDが0x8000より大きく、0x8000を引いた値が言語タグの数より小さいときだけ引ける。
    文字列が言語タグの記録の終わりより前から始まるときと、表の終わりを越えるときは、長さ0のバイト列を返す。
    表が無いか形式1でなければ `LangTagError::NotFormat1` を、ほかのIDでは `LangTagError::OutOfRange` を返す。
    C ABIは `sofel_font_sfnt_lang_tag` である。
  - `postscript_name` はFreeTypeの `sfnt_get_ps_name`：上の記録のうち名前ID 6の、Windows（3、0か1。言語0x409の最後のもの、無ければ最初のもの）の文字のうちPostScript名に使えるもの、1文字も残らなければApple（1、0。言語0の最後のもの、無ければ最初のもの）。
  - `glyph_name` はHarfBuzzの `hb_font_get_glyph_name`（postの版1と2。版1は258個の標準の名前。版2の文字列は65535個まで、表の終わりを越える文字列からは使わない）。
    - postに名前が無ければ、HarfBuzzのCFFのアクセラレータが有効でCIDキーでないフォントで、charsetのSIDの文字列（391未満は標準の文字列、ほかはString INDEX）を返す。空の文字列は名前なしとする（[ADR 0021](../adr/0021-cff-outlines.md)）。
    - `glyph_from_name` は呼び出し側が持つ索引 `GlyphNames`（`glyph_names_len` 語の配列）で引く。CFFの名前にはグリフごとに2語を含み、`post` の対象グリフ数（版1は258、版2は `numGlyphs`）と有効な CFF のグリフ数の和が 1 以上 1,048,576 以下のときは末尾に名前から字形を引くハッシュ表を置く（[ADR 0407](../adr/0407-lookup-indexes-and-fixed-costs-of-font-queries.md)）。
    - `GlyphNames` は構築時に解決した `post` 表と文字列プールの先頭以降を保持し、`glyph_name` の繰り返し問い合わせで `post` 表の再探索を省く。`ft_glyph_name` では `offsets` の範囲内で文字列プール参照（`ft_post_string_indexed`）のみを再利用し、`ft_post_glyph_name` は引き続き `self.table(post::TAG)` を参照する（[ADR 0430](../adr/0430-reduce-color-and-glyph-name-lookup-overhead.md)）。
    - さらに `GlyphNames` は `post` の版 1.0 と版 2.0 の有無フラグ（`has_post_names`）を保持して不要な `post` 版判定を省き、`HbCff1::string` はサニタイズ済み CFF INDEX 型 `HbIndex` に保持した `data_base`（データ領域開始の 1 バイト手前のオフセット）と `last`（末尾オフセット）を再利用して隣接オフセット対を一度に読む `HbIndex::get_pair` 経由で文字列を取り出す（[ADR 0431](../adr/0431-simd-bgra-blend-and-cff-string-lookup.md)）。
    - ハッシュ表で決まらない名前（0のバイトを含む名前、65535を超える字形番号、ハッシュ表を使わない範囲）は二分探索にフォールバックする。postの名前はHarfBuzzと同じく `hb_qsort_inline` で並べて二分探索し、同じ名前のグリフが複数あればHarfBuzzと同じものを返す。CFFの名前は、HarfBuzzの `gname_t::cmp`（短いほうの長さまでの `strncmp`、次に短いほうが先）で並べ、同じ名前はグリフIDの小さい順とし、一致したグリフのSIDを持つ最初のグリフ（`sid_to_glyph`、SIDは16bit）を返す。HarfBuzzの `qsort` の順とは一致しないことがあるが、決定性を優先する（[ADR 0021](../adr/0021-cff-outlines.md)）。
- HarfBuzzのCFFとCFF2のアクセラレータ（`HbCff1`、`HbCff2`、[ADR 0021](../adr/0021-cff-outlines.md)）：HarfBuzzの `accelerator_templ_t` と同じ確かめを同じ順に、同じ操作の予算で行い、HarfBuzzのアクセラレータが無効（`is_valid` が偽）になるときちょうど作れない。表はHarfBuzzの `hb_face_reference_table` と同じく、ファイルの外にはみ出す部分を切って読む。CFFは、Name INDEX、Top DICT INDEX（数0は誤り）、Top DICT、予め定められていないcharset、CIDキーならFDArrayとFDSelect（予め定められたcharsetは誤り）、そうでなければ予め定められていないencoding、String INDEX、Global Subrs（壊れていれば無しとする）、CharStrings（数が `Font::num_glyphs` と違えば誤り）、各Private DICT（ローカルのサブルーチンは壊れていれば無し）を確かめる。CFF2は、Top DICT、Global Subrs、Variation Store（壊れていれば無し）、CharStrings、FDArray（いずれも無ければ誤り）、グリフの数（少ないのは `VARC` の表があるときだけ許す）、FDSelect、各Private DICT（`vsindex` を含む）を確かめる。値は呼び出し側が持つ `Copy` の値で確保をしない。CIDキーのフォントとCFF2では、Font DICTとPrivate DICTをグリフごとに読みなおす（最後のFont DICTのローカルのサブルーチンだけは、予算の尽きた結果を写すため作るときの値を持つ）。
  - FreeTypeの `FT_Get_Glyph_Name` と `FT_Get_Name_Index` は結果が違う（名前の無いグリフは `.notdef`、版1は258グリフのときだけ、版2.5を読む、文字列は0のバイトか表の終わりで切れる）ため、`ft_glyph_name` と `GlyphNames::ft_glyph_from_name` を別に持つ。
- FreeTypeの値：`ft_face_metrics` は `sfnt_load_face` の `FT_Face` の値（アセンダ、ディセンダ、高さ、最大の送り幅、下線の位置と太さ、`bbox`。値は16bitで巻き戻る。輪郭の無いフェイスとCBLC/CBDTのフェイスは0）。glyfの `ft_h_advance` と `ft_v_advance` は、位置設定後でグリフをまだ読んでいないfaceの初回 `FT_Get_Advances`（拡大縮小なし、縦は `FT_LOAD_VERTICAL_LAYOUT` も指定）の対応する値を返す。結果が `u16` に収まらなければ `None` とし、問い合わせ順で値は変わらない（[ADR 0048](../adr/0048-freetype-advance-query-state.md)）。
- FreeTypeのグリフのスロットとcharmap（[ADR 0103](../adr/0103-freetype-glyph-metrics-and-charmaps.md)）：`Instance::ft_glyph_metrics` は、CFFのドライバーの `random-seed` の設定を0にして（Golemと同じ）開いたフェイスで `FT_Load_Glyph`（`FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING`）の後の `face->glyph->metrics` の8つの値（`FtGlyphMetrics`）を、輪郭の制御の箱と読み方（glyf、VARC、CFF）から作る。輪郭は `sofel_outline::Outlines::ft_glyph_metrics` が読んで渡す。幅、高さ、横のbearingは制御の箱から作る。glyfの横の送り幅は幻の点1と2の差で、縦の値は、vmtxがあれば幻の点3と4から、無ければOS/2の `sTypoAscender − sTypoDescender`（MVARの後）かhheaの値から作る。CFFの送り幅はhmtx（`numberOfHMetrics` が0ならcharstringの幅）で、FontMatrix、その平行移動、CIDのサブフォントの拡大縮小を掛ける。VARCのグリフの送り幅はhmtxとvmtx（またはその代わりの値）の値で、縦のbearingは0である。glyfとlocaの無いglyfのフォントと、glyfもCFFもCFF2も無いsfntのフォント（CBDT、sbix、EBDTだけのものなど）では、FreeTypeと同じく、どのグリフも輪郭の無いグリフとして読み、空のグリフの値を返す（[ADR 0106](../adr/0106-ft-glyph-metrics-corrections-and-ft-dump-seed.md)）。CFFの `random` はグリフごとに `initialRandomSeed` から始まるので、値は読む順によらない。`Font::ft_charmaps` は、FreeTypeの `face->charmaps` を同じ順に返す。FreeTypeが読まないencoding record（表の外のオフセット、知らない形式、`FT_VALIDATE_DEFAULT` の検証で捨てるもの）は含めない。DMAPから足すcharmap、UnicodeかシンボルのcharmapがなくpostにグリフのUnicodeを表す名前があるときに作る（3、1）、CFFのドライバーがグリフ名から作る（3、1）とEncodingから作るプラットフォーム7を含め、作ったcharmapの形式は −1 とする。
- charmapを指定して文字を引く（[ADR 0104](../adr/0104-upstream-api-features-without-counterpart.md)）：`Font::ft_charmap_glyph(charmap, code)` と `Font::ft_charmap_next(charmap, code)` は、`Font::ft_charmaps` の番号 `charmap` のcharmapを `FT_Set_Charmap` で選んだ後の `FT_Get_Char_Index` と `FT_Get_Next_Char` の結果を返す。charmapは状態として選ばず、呼び出しのたびに番号で渡す。グリフはFreeTypeの `face->num_glyphs`（`OTTO` のフォントではCFFのドライバーの数。ただし、CFF2とVARCがありCFFの数が `maxp` の数以下なら `maxp` の数。ほかは `maxp` の数）以上なら0とみなし、`ft_charmap_next` はその文字を飛ばす。0xFFFFFFFFの次は無い。番号が一覧の数以上か、FreeTypeの `FT_Set_Charmap` が選べない形式14と15のcharmapを指すときは `InvalidCharmap` を返す。サブテーブルを読むcharmapは、`sofel_read::cmap::Subtable` の対応を引く。`ft_charmap_next` は、`Subtable::mappings_in` で次の対応を探す。形式8と12では、グリフ番号があふれるかグリフの数に達したグループの残りを、形式13では、グリフ番号が0かグリフの数以上のグループを、FreeTypeの `char_next` と同じく一度に飛ばす。そのため、これらの形式では、一回の呼び出しで調べる文字の数は、グループの数に1を足した値以下である（[ADR 0175](../adr/0175-bound-autohint-cmap-mappings.md)）。グリフ名から作った（3、1）は、`psnames` の `ps_unicodes_init` と同じ表（postかCFFのcharsetの名前のUnicodeの値と、`Delta` など10の名前の補い。変種の印のビットを含めて並べる）を作り、`ps_unicodes_char_index` と `ps_unicodes_char_next` と同じ二分探索で引く。CFFのEncodingから作ったプラットフォーム7は、0から255の文字のグリフ（`encoding->codes`）を引く。
- CFFとCFF2（[ADR 0021](../adr/0021-cff-outlines.md)）：`Font::is_cff`、`is_cff2` は表があり、ファイルで切った長さが0でないこと。`Cff::new` はFreeTypeのCFFの駆動と同じく `CFF2`、`CFF ` の順に表を選び、FreeTypeがフェイスを開けないときにだけ失敗する（ヘッダ、INDEX、Name INDEXの数、DICT、`CharStrings` の有無、Variation Store、FDArrayの数（256以下）、Font DICTとPrivate DICTとローカルのサブルーチン、FDSelect（フォーマット0と3。CFF2のフォーマット4は誤り）、charset、encoding）。FreeTypeは表の後ろもファイルの終わりまで読むので、同じく読む。`Cff` は呼び出し側が持つ値で、Font DICTとPrivate DICTはグリフごとに読む（`Cff::subfont`）。
  - CIDの問い合わせはFreeTypeに合わせる。`is_cid_keyed` はTop DICTの `ROS`、`cid` はcharsetの値（CIDキーでない、またはグリフIDが範囲外なら誤り）、`ros` は登録者と順序のSIDの文字列（0xFFFFと範囲外は `None`）と、整数に切り捨てた補遺。
  - FreeTypeの文字列は、String INDEXをNULで終わる写しに並べたもので、空の文字列は写されないため次の空でない文字列として読まれる。これも同じにする。
  - グリフ名：`charset_name` はCIDキーでないCFFのcharsetの名前。FreeTypeの手順（`Font::ft_glyph_name`、`GlyphNames::ft_*`）では、フェイスがグリフ名の印（sfntの読み込みで、読めた `post` が版3.0でないとき、またはCIDキーでないCFF）を持つときだけ名前を返し、CFFではcharsetの値の文字列（CIDキーのフォントではCIDの番号のSID）、文字列が無ければ空の名前、CFF2では `post` の手順（グリフの数はCharStringsの数）を使う。名前からグリフへは、グリフIDの順に線形に探す。`build_name_index` と `glyph_from_name` は、名前の順（同じ名前はグリフIDの小さい順）の索引を呼び出し側の配列に作り、二分探索する。`build_name_index` はcharsetを1回だけ順に読む。
  - charsetの索引（[ADR 0025](../adr/0025-cff-charset-index.md)、[ADR 0436](../adr/0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md)）：`cid`、`charset_name`、`ft_glyph_name`、`build_name_index`、`glyph_from_name` は、それぞれ `CharsetIndex` を受け取る版（`cid_with` など）を持ち、さらにCID取得には `sofel_read::cff::CharsetCursor` を使う `cid_with_cursor` と範囲番号ヒントを使う `cid_with_hint` を持つ。結果はいずれも索引の無い版と等しい。索引の無い版は、フォーマット1と2でグリフの前の範囲を毎回読むので、繰り返し引くなら索引を作る（範囲の数の配列を1回読む）。`Cff` は索引を持たない。
  - `ps_font_info` は `FT_Get_PS_Font_Info` の9つの値（CFF2では誤り）、`ps_fs_type` はTop DICTの `PostScript` の文字列の `/FSType <数> def` の数（数字、空白、CR、LF以外が混じるか、あふれれば0）。
- `HbScale` はHarfBuzzの `hb_font_t` の拡大縮小を写す。`x_mult` は、HarfBuzzの `changed` の `(int64_t) x_scale * 0x10000 / upem` で `upem` が `float` のため、`x_scale × 0x10000`（`int64_t`）を `float` にして `upem`（`float`）で割り、0へ切り捨てる（整数の割り算ではない。[ADR 0026](../adr/0026-harfbuzz-rounding.md)）。整数の値は `(v × mult + 32768) >> 16`、小数の値はHarfBuzzの `roundf`（`sofel_geom::float::hb_roundf32`、`floor((double) x + 0.5)`）、箱は `scale_glyph_extents`（角を `f32` で拡大し、左上を切り下げ、右下を切り上げ）で拡大縮小する。FMAは使わない。代わりの値は拡大縮小した `x_scale`、`y_scale` から求める。
- 基準線（[ADR 0017](../adr/0017-base-baselines.md)）：
  - 方向は `Direction`（横と縦）とし、シェーピングの4つの方向はこれに写す。基準線のタグは `Tag` で受け取り、`baseline` にHarfBuzzの `hb_ot_layout_baseline_tag_t` の9つの値を持つ。
  - BASEは、HarfBuzz 15.1.0の検査（`sanitize`）に通るときだけ使う。HarfBuzz 15.1.0は壊れたオフセットを0に書きかえないため、表に収まらない表、未知のBaseCoordの形式、版1以外、形式1でないItemVariationStoreのどれか1つで表全体を使わない。HarfBuzzと同じく、配列を調べるたびにそのバイト数を、表の1バイトあたり64（最低16384）の予算から引き、使いきれば表全体を使わない。
  - `baseline` はHarfBuzzの `hb_ot_layout_get_baseline`：方向の軸のBaseScriptListから文字体系のタグを、無ければ `DFLT` を引き、BaseValuesが無ければ（記録のBaseScriptが空でも）引けない。BaseTagListで基準線のタグを引き、その位置のBaseCoordの `coordinate` を、横書きは `em_scale_y`、縦書きは `em_scale_x` で拡大縮小する。形式2と4の参照のグリフの点は使わず、形式3のDeviceの差分は、ppemと可変フォントの座標を持たないため0とする。言語のタグは使わない。
  - `baseline_with_fallback` はHarfBuzzの `hb_ot_layout_get_baseline_with_fallback`：`romn` は0。`math` は横書きでU+2212（無ければ `-`）のグリフの箱があれば `y_bearing + height / 2`、無ければx-height（`metrics_position_with_fallback`）の半分。`idtp` と `ideo` は、反対側の端がBASEにあればそれに±1 em（横は `y_scale`、縦は `x_scale`）、無ければその方向の `h_extents` か `v_extents` のアセンダとディセンダ。`icft` と `icfb` は仮想ボディの上下から高さの10分の1だけ内側。`Idce` と `Icfc` は上下の和の半分（64bitで足し、0へ切り捨て）。`hang` は横書きで、HarfBuzzの `hb_ot_tag_to_script` で写した文字体系の文字（デーヴァナーガリーのU+0915など21個）のグリフの箱の `y_bearing`、無ければ `x_scale` か `y_scale` の6/10。ほかのタグは0。グリフの箱は呼び出し側が渡す関数で求める。文字体系の表は、[ADR 0019](../adr/0019-unicode-character-data.md) の文字体系の型ができるまでの一時のもの。
  - `layout_font_extents` はHarfBuzzの `hb_ot_layout_get_font_extents`：BaseScriptが既定のMinMaxかBaseLangSysの記録を持てば、言語のMinMax（無ければ既定のMinMax。空のMinMaxと空の座標は0）の最大をアセンダ、最小をディセンダ、行間を0として `true`。持たなければその方向の `h_extents` か `v_extents` と `false`。FeatMinMaxは使わない。
- レイアウトの問い合わせ（[ADR 0062](../adr/0062-layout-query-device-adjustments.md)）では、`Instance::layout_queries` に `HbScale` と横・縦の ppem を渡す。Device のピクセル補正は対象方向の ppem とスケールを使い、VariationIndex は GDEF または BASE の ItemVariationStore と位置の座標を使う。基準線と MinMax の値は横書きで縦方向、縦書きで横方向の補正を受ける。合字キャレットは GDEF の列を返し、MATH の定数、イタリック補正、アクセント、伸長形、カーニング、異体グリフ、組み立て部品、最小重なりを取得する。対象グリフのアクセントの記録がなければ、横送り幅の半分を返す。`style_value` は同じ位置の fvar、STAT、OS/2、head、post と GPOS の `size` feature を参照し（headの `macStyle` は `Font::hb_head` から読み、HarfBuzzのheadの確かめを通らないheadでは0とする。[ADR 0220](../adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md)）、fvar に軸がない光学サイズでは `HbScale` のポイントサイズを STAT より優先する。
  - MATH表は、HarfBuzz 15.1.0の検査（`OT::MATH::sanitize`）に通るときだけ使う（[ADR 0091](../adr/0091-math-extended-shape.md)）。版のメジャーが1で、MathConstants、MathGlyphInfo（MathItalicsCorrectionInfo、MathTopAccentAttachment、ExtendedShapeCoverage、MathKernInfoとMathKern）、MathVariants（MathGlyphConstructionとMathGlyphAssembly）の各構造と配列、MathValueRecordのDeviceの表、Coverage（形式1〜4）が、オフセットをたどって表に収まらなければならない。BASEと同じく壊れたオフセットを0に書きかえず、1つでも収まらなければ表全体を使わない。配列を調べるたびにそのバイト数を、表の1バイトあたり64（最低16384）の予算から引き、使いきれば表全体を使わない。未知の形式のCoverageとDeviceの表は検査に通り、Coverageは空の集合として読む。検査は `MATH` 表があるとき `Font::new` と `Font::for_shaping` の構築時に 1 回だけ行い（無ければ 0 回）、検査に通った `MATH` 表を `Font` に保持して、問い合わせ時には再検査せずその値を返す（[ADR 0261](../adr/0261-cache-sanitized-math-table-on-font.md)）。MATHの問い合わせ（表の有無、定数、イタリック補正、アクセント、伸長形、カーニング、異体グリフ、組み立て部品、最小重なり）はすべてこの判定を共有し、検査に通らない表は無いものとして値を返す。伸長形の判定はグリフの数を確かめず、ExtendedShapeCoverageだけで決める。
  - MATHの値は、HarfBuzz 15.1.0の `hb_ot_math_*` と同じ値を返す（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)）。MATH表が25722バイトで、MathConstantsの `displayOperatorMinHeight` が2500、`delimitedSubFormulaMinHeight` が3000のときは、HarfBuzzと同じくCambria Mathとみなし、`math_constant` の2（`delimitedSubFormulaMinHeight`）と3（`displayOperatorMinHeight`）を入れかえて返す。`math_kerning` は、HarfBuzzと同じく、拡大縮小とDeviceの補正を当てた各記録の高さの並びから、引数の補正の高さを二分探索で引く（`y_scale` が負なら大小を逆にする）。等しい高さがあればその次の値を、無ければ挿入の位置の値を返すので、高さが昇順に並ばない表でもHarfBuzzと同じ値になる。
- JSTFの問い合わせ（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)）は、大きさと位置によらないので `Font` に置く。`Font::jstf` は、版1.0のJSTFがあるときだけ `Jstf` を返し、表が無いとき、版が1.0でないとき、見出しかJstfScriptRecordが表に収まらないときは `None` を返す。HarfBuzzの版1.1の拡張（64KiBを超える表のための32ビットのオフセットの一覧）は読まない。
- 表の問い合わせ（[ADR 0189](../adr/0189-layout-and-aat-query-apis.md)、[ADR 0196](../adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md)）は、大きさによらないので `Font` に置き、HarfBuzz 15.1.0の同じ名前の関数と同じ値を返す。列を返す関数は、`feature_tags` と同じく開始位置と出力の配列を受けて、書いた数と総数の組を返す。総数は開始位置と容量によらず、範囲の外の番号は空の列か `None` か0になり、パニックしない。
  - `meta_tags` は `meta` の記録のタグを記録の順に返し、`meta_entry` はタグの最初の記録のデータを返す。版が1でない表と、データが表に収まらない記録を持つ表は、HarfBuzzと同じく無いものとする（`sofel_read::meta`）。
  - `size_params` は、シェーピング用に検査したGPOSの `size` feature のうち設計サイズが0でない最初のものの5つの値を返し、`style_value` の光学サイズもこれを使う。FeatureParamsのオフセットが0の `size` は、設計サイズが0のものとして飛ばす。FeatureListかFeatureVariationsの置きかえ先のfeatureのどれか1つのFeatureParamsが検査に落ちる（設計サイズが0の `size`、範囲かサブファミリーの名前IDを持ち、それらがOpenTypeの規則に合わない `size`、表に収まらない `cvXX` など）GSUBとGPOSは、HarfBuzzと同じく表ごと使わず、その表を引く問い合わせは表の無いフォントと同じ結果を返す（[ADR 0196](../adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md)）。Extensionのlookupで部分表の型がそろわない表も、同じく使わない。
  - `Font::shaping_tables` は `GDEF`、`GSUB`、`GPOS` のシェーピング用検査（[ADR 0196](../adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md)）を1回ずつ評価して `Copy` 型の `ShapingTables` にまとめ、`ShapePlan::new_with_tables` などの複数呼び出しで表スライスを再利用できるようにする（[root ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md)）。
  - `glyph_class` はシェーピングが使うGDEF（検査と、HarfBuzzのGDEFの除外の一覧を通ったもの）のGlyphClassDefのクラスを返し、GDEFが無ければ0を返す。`glyphs_in_class` はクラスのグリフを昇順の重ならない区間で返す。クラス0は、ClassDefが0と明示したグリフだけを含む。形式2の区間のうち先頭が末尾より後のものに出会うと、HarfBuzzと同じくそこで集めるのをやめる。`attach_points` はAttachListの輪郭の点の番号を返す。
  - `feature_name_ids` は `ssXX` と `cvXX` のFeatureParamsの `name` のIDを、`feature_characters` は `cvXX` の文字を返す。文字は、Unicodeの範囲の外でも格納された24ビットの値のまま返す。
  - `glyph_alternates` はGSUBのlookupでグリフを覆う最初のSingleかAlternateの部分表から代わりのグリフを返す。HarfBuzzと同じく、Singleの部分表は開始位置によらず容量が0でなければ代わりのグリフを1つ書いて総数1を返し、グリフを覆わないSingleの部分表の後では何も書かずに総数だけを返す。
  - `LayoutQueries::optical_bound` は、GPOSのlookupでグリフを覆う最初のSinglePosの部分表の値に、シェーピングと同じ拡大縮小、Device、可変の補正を当てて、行の端の光学的な境界を返す。`TextDirection` が `Ltr` なら横の配置、`Rtl` なら横の送りから横の配置を引いた値、`Ttb` なら縦の配置、`Btt` なら縦の送りから縦の配置を引いた値を返す。
  - `aat_feature_types`、`aat_feature_name_id`、`aat_feature_selectors` は `feat` の機能の種類、`name` のID、設定を返す（`sofel_read::feat`）。名前IDは格納された16ビットのまま返す（HarfBuzzは0x8000以上を符号拡張する）。既定のセレクタは、排他の種類では既定の番号の設定の値とし、番号が設定の数以上なら0xFFFF（HarfBuzzのNullの設定の値）とし、排他でない種類では0xFFFFとする。各設定を切る値は、既定のセレクタが0xFFFFならその設定の値に1を足した値の下位16ビット、そうでなければ既定のセレクタとする（[ADR 0196](../adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md)）。設定の値が0xFFFFのとき、HarfBuzzは0x10000を返し、sofelは0を返す。
  - 文字体系と言語は、HarfBuzzの内部の `OT::JSTF` と同じく、記録のタグを二分探索で引く。`scripts` と `languages` は、記録の順のタグを返す（`languages` は既定の言語を含めない）。`priority_count` と `priority` は、言語が `None` なら既定のJstfLangSysを、タグならその記録のJstfLangSysを引く。記録の無い文字体系と言語では、`priority_count` は0を、`priority` は `None` を返す。番号が段の数以上のときも、`priority` は `None` を返す。`extender_glyphs` は伸ばしのグリフIDを表の順に返し、記録の無い文字体系と、ExtenderGlyphの無い文字体系では空を返す。
  - `JstfPriority::lookups` は、縮めか伸ばしか（`JstfSide`）とGSUBかGPOSの有効か無効か（`JstfModKind`）で選んだJstfModListのlookupの番号を表の順に、`max_lookup_count` はJstfMaxのlookupの数を返す。オフセットが0の表と、オフセットの先を読めない表は、空として読む。HarfBuzzの検査は、表の中を指すが読めない先のオフセットを0に書きかえ、表の外を指すオフセットを持つ表を丸ごと捨てる。sofelは後者の表も捨てずに読める範囲を読む。
  - C ABIは、`sofel_jstf_has_data`、`sofel_jstf_scripts`、`sofel_jstf_extender_glyphs`、`sofel_jstf_languages`、`sofel_jstf_priority_count`、`sofel_jstf_priority_lookups`、`sofel_jstf_max_lookup_count` の7つである。一覧を返す関数は、`sofel_math_kernings` と同じく `start` から写し、`*stored` と `*total` を書く。既定の言語はタグの0で表す。縮めと伸ばしは `SOFEL_JSTF_SHRINKAGE` と `SOFEL_JSTF_EXTENSION`、表は `SOFEL_TAG('G','S','U','B')` と `SOFEL_TAG('G','P','O','S')`、有効は1、無効は0で選び、ほかの値は `SOFEL_ERROR_INVALID_ARGUMENT` を返す。
  - JSTFをシェーピングに当てること（段ごとにlookupを有効や無効にしてシェーピングしなおすこと、JstfMaxのlookupを当てること）はしない。HarfBuzzもFreeTypeもしないので、照合の基準が無い。
- hheaの代わりに `HHEA` を使う条件と `HHEA` の `numberOfLongMetrics` の幅（24bit）は、[ADR 0007](../adr/0007-sfnt-read-foundation.md) の読み方のままとする（HarfBuzzとFreeTypeは32bitで読む）。
- リソース形式は、先頭の 4 バイトが `00 00 01 00` で、データ領域とリソースマップを持つ Mac のファイルである（dfont と、データフォークにリソース形式の内容を持つスーツケースを、同じ規則で読む）。リソース形式では、型レコードの種類でフェイスの開き方が決まる（[ADR 0058](../adr/0058-dfont-face-selection.md)、[ADR 0194](../adr/0194-resource-map-post-type1-and-info-dfont.md)）。
  - `POST` 型レコードを持たないリソース形式では、最初の `sfnt` 型レコードの参照リストの順に、各 `sfnt` のリソースの本体を単独の sfnt として開く。ID では並べかえず、フェイスの数は参照の数で、範囲の外の番号は `IndexOutOfRange` とする。リソースの長さと本体がデータ領域を越えるときは読み取りの誤りとする。
  - `POST` 型レコードを持つリソース形式（Type 1 のフォントを `POST` のリソースに持つ Mac の LWFN）は、Type 1 のフォントを 1 つ持つ。`sofel-read` の `Dfont::post_resources` が最初の `POST` 型レコードの参照を確保せずに列挙し、`sofel-type1` の `post::to_pfb` が FreeType 2.15.0 の `Mac_Read_POST_Resource` と同じ規則で PFB の区切りの形につなぐ。各リソースは、4 バイトの長さ、2 バイトの印、本体の順に並び、長さは印の 2 バイトを含む（2 以下なら本体は 0 バイト）。参照は ID を符号つき 16 ビットの値として昇順に並べ（同じ ID は列挙の順を保つ）、種類 1 の区切りを開いた状態から始める。印の上位のバイトが 0 のリソースは飛ばし、開いている区切りの種類と同じならその区切りに本体をつなぎ、違えば新しい区切りを始め、5 ならつなぐのを終える。最後に PFB の終わりの印（`80 03`）を書く。
  - 次のリソースと入力は読み取りの誤りとする：長さが 0x00FFFFFF を超えるリソース、長さに 6 を足した合計が 0x00FFFFFF を超える入力、区切りが、各リソースの長さに 6 を足した値の合計に 2 を足した大きさの領域を越える入力、本体がデータ領域を越えるリソース。本体がデータ領域を越えるリソースは、FreeType はファイルの残りから読むが、sofel は [ADR 0058](../adr/0058-dfont-face-selection.md) の境界の規則に従う。
  - `FaceData` は、`POST` 型レコードを持つリソース形式を、つないだ PFB から Type 1 のフェイス（`OpenedFace::Type1`、`Face::font_format` は `Type 1`）として開く。フェイスの数は 1 で、0 でない番号は `IndexOutOfRange` とする。
  - `POST` 型レコードを持つリソース形式では、`sfnt` 型レコードがあっても使わない。`Dfont::num_fonts` は 0 で、`Font::new` はどの番号でも `FontError::IndexOutOfRange` を返す。

## フォント情報の検査

`sofel_font::inspect::FontInspection::new` は、展開済みの単体 sfnt（TTF、OTF）、TTC・OTC、または dfont を開く。
dfont のフェイスは、`POST` 型レコードを持たないリソース形式の `sfnt` のリソースで、番号は「フォント（`sofel-font`）」の節のリソース形式の項と同じ規則で決まる。`POST` 型レコードを持つリソース形式は、`sfnt` 型レコードがあっても `FileError::Unsupported` とし、フェイスを 1 つも持たない dfont は TTC・OTC と同じく `FileError::EmptyCollection` とする（[root ADR 0194](../adr/0194-resource-map-post-type1-and-info-dfont.md)）。
`face_count` はフェイス数を返し、`inspect_face` は 0 始まりのフェイス番号を受け取って、名前、版、ライセンス情報、OpenType 機能を返す。
`inspect_license` は同じライセンス情報を返し、レイアウト表の検査を省く。
フェイス番号が範囲外の場合と、範囲内のフェイスのディレクトリが読めない場合は別のエラーになる。[root ADR 0134](../adr/0134-inspect-font-licenses-and-layout-features.md)

`name` 表の ID 0、4、5、13、14 を対象とし、同じ言語の複数レコードも元の順序で返す。
各レコードを厳格にデコードし、レコードの欠落、文字列範囲の破損、未対応エンコード、不正な文字列を区別する。
対応するエンコードは Unicode と Windows の UTF-16BE、および Macintosh Roman である。
`OS/2.fsType` は、取得できた 16 ビットの値（0 を含む）、表の欠落、読み取り不能を区別して返す。

`GSUB` と `GPOS` は表ごとに、元の機能タグ、スクリプトとその言語システムの必須機能および任意機能、読み込み時の採否、破損の診断を返す。
機能の参照には FeatureList のインデックスがあり、解決できる参照には対応するタグが付く。
sofel の読み込み時の検査を通った機能は、採用した表の機能一覧から取得する。
この採否は表単位で、実際にどの機能が適用されるかはシェーピングする文字列や設定で決まる。

## フォント全体の検証とレイアウト損傷まとめ

`sofel_font::validate::validate_unwrapped` は展開済みのバイト列を受け取り、対応する全形式（Windows Bitmap、BDF、PCF、PFA、PFB、裸 CFF、Type 42、PFR、CID Type 1、CEF、sfnt、TTC と OTC、dfont）を判定して `FileValidation` を返す。
`sofel_font::validate::validate_sfnt` は単一の sfnt フェイスを検証し、診断の列と、GDEF、GSUB、GPOS のいずれかを持つフェイスに限って `LayoutDamageSummary` を返す。
外側の包み（gzip、LZW、bzip2、WOFF、WOFF2）を含む生バイト列の検証は、`sofel_validate::validate` が `0x7fff_ffff` バイトを上限として展開し、`validate_unwrapped` へ渡す。[root ADR 0157](../adr/0157-expose-font-validation-and-damage-summary.md)

`sofel_validate::validate_with_limit` は展開上限のバイト数を明示して同じ処理を行い、展開失敗時は `font: None` と `DIRECTORY` タグの `InvalidFontContainer` 診断 1 件を返す。展開には `sofel_container::unwrap_cow` を用い、外側の圧縮も WOFF も WOFF2 も無い入力では全バイト列の複製を作らずに借りて検証する（[root ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md)）。
診断の `font` は TTC、OTC、dfont、PFR の 2 番目以降のフェイス、および FON のフェイス番号つきの診断では 0 始まりの番号になり、単一フォントと入れ物やヘッダの診断では `None` になる。
`LayoutDamageSummary` は `locations` に `(table, offset)` ごとの重複ない原因種別を集計し、`unchecked` と `limits` がともに空のときだけ `complete()` が真を返す。
`FileValidation` の `total_layout_damage` は TTC、OTC、dfont のうちレイアウト表を持つフェイスが 1 件以上ある場合だけ集計を返す。

`validate_unwrapped` は、診断を集め終えてから一度だけ並べ直し、`FileValidation` の `diagnostics` を種類の名前（`Kind::id`）、フォントの番号（`None` を先に、その後は小さい順）、表のタグ（4 バイトの値の順）、オフセット、メッセージ（`Kind` の `Display`）、残りの欄（`Kind` の `Debug`）の順に並べる（[root ADR 0232](../adr/0232-sort-validation-diagnostics-by-kind-name-first.md)）。
`Error` と `Warning` は区別せずに混ぜて並べ、重大度はキーに入れない。
したがって、検証の結果の順は検証器が診断を見つける順（表を調べる順）に依らない。
この比較は `sofel_font::validate::diagnostic_order` で、並べ直しは `sofel_font::validate::sort_diagnostics` で使える。
検証器 `sofel_read::validate::sfnt` が `report` に渡す順と、`validate_sfnt` が返す診断の列の順は決めない。

## 可変フォントの位置と問い合わせ

[ADR 0027](../adr/0027-variable-fonts.md) の表の読み取りと検証器は実装済みである。
`sofel-font::var` には、設計座標と正規化座標からの位置の構築、avar版1と版2の写像、[ADR 0029](../adr/0029-variation-deltas.md) と [ADR 0030](../adr/0030-variation-evaluation-corrections.md) に従うItemVariationStoreの差分の評価の核、fvarの軸と名前つきインスタンスの問い合わせ、FreeTypeのMMVarの読み取り、位置ごとのPostScript名を実装している。MVARはタグに対応する丸め前の差分を `Instance::metrics_variation` で取得でき、横・縦のスケールを適用した値もRustとC ABIから取得できる。FreeTypeが既定のインスタンスを合成した場合は、名前のIDが0でもその番号と設計座標を使える。同じタグを持つ軸が複数ある場合、タグによる指定はHarfBuzz側では該当する全軸に、FreeType側では先頭の該当軸に適用する。FreeTypeの正規化座標が全軸で0になると、設計座標の問い合わせはfvarの既定値を16.16固定小数点のまま返す。名前つきインスタンスに専用のPostScript名がない場合は、接頭辞とサブファミリー名から生成する。
ItemVariationStore の行の評価は、C ABI の `sofel_instance_item_delta_hb` と `sofel_instance_item_delta_ft` からも呼べる。ストアや行がなければ0を返し、不正なストアの列挙値は `SOFEL_ERROR_INVALID_ARGUMENT` を返す。NULL の位置は静的な既定位置とする（[ADR 0030](../adr/0030-variation-evaluation-corrections.md)）。
`Location` の構築時は正規化座標、設計座標、既定判定と座標有無のフラグ、FreeType の設定エラー、および元フォントの識別情報だけを求め、Variation Store と `gvar` 共有タプルの係数は事前計算しない（[ADR 0248](../adr/0248-defer-variation-store-and-gvar-scalars-in-location.md)）。
未準備の `Location` をそのまま渡した問い合わせは都度係数を求めて同じ値を返し、繰り返し照会するときは `Location::prepare`、`Location::prepare_store`、`Location::prepare_gvar` による明示的な準備、または `GlyphScratch`、`FtAdvanceScratch`、`FtScratch`、`Outlines` のキャッシュで係数を再利用する（[ADR 0421](../adr/0421-specialize-hvar-advance-and-gvar-tuple-scans.md)）。
C ABIは [ADR 0027](../adr/0027-variable-fonts.md) の位置の作成、座標の取得、Variationの文字列変換、軸と名前つきインスタンスの問い合わせ、位置ごとのPostScript名を実装している。
メトリクス、基準線、輪郭、シェーピング、塗りの既存C ABI関数は位置の引数を受け取る。
メトリクスではHVARとVVARの送り幅、VORGとVVARの縦原点、MVARのフォント全体のメトリクス、FreeTypeの縦送り幅に位置を適用する。
基準線とレイアウトのフォント全体の値では、BASEのVariationIndexに位置を適用する。
レイアウトの問い合わせでは [ADR 0062](../adr/0062-layout-query-device-adjustments.md) に従い、GPOS、GDEF、BASE、MATH の Device 補正に対象方向の ppem または位置の座標を使う。Rust と C ABI は合字キャレットと MATH の値・列を公開する。MATH の値は HarfBuzz と照合する。JSTF は、版1.0の表を読んで問い合わせる関数を公開する（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)）。
`meta`、GPOSの `size`、GDEFのクラスと取り付けの点、`ssXX` と `cvXX` の名前、GSUBの代わりのグリフ、GPOSの光学的な境界、`feat` の問い合わせを、RustとC ABIで公開する（[ADR 0189](../adr/0189-layout-and-aat-query-apis.md)）。
gvarの幻の点による送り幅と箱、glyfとCFF2の座標つき輪郭、FeatureVariationsを使うシェーピング、COLRv1の座標つき塗りを実装している。
FreeTypeが合成する既定の名前つきインスタンスは、必要なnameレコードが欠ける場合も件数と既定番号に含める。nameレコードが欠けた末尾のスタイルは名前IDと全座標がゼロである（[ADR 0036](../adr/0036-freetype-missing-default-named-style.md)）。
`sofel-shape` は位置によるFeatureVariations、GPOSのVariationIndex、送り幅と縦原点を使う。`sofel-shape` のCLIは `--variations` と `--named-instance` で位置を指定する。

## WOFF と圧縮フォントの読み込み

`sofel_woff::decode_woff2` は、Brotli の圧縮・非圧縮ブロックを使った単一フェイスの WOFF2 を sfnt に戻す。WOFF2 コレクションからはフェイスの順序と共有表を保った TTC を復元する。変換した glyf と loca から単純グリフと複合グリフの輪郭、命令、グリフのオフセットを復元する。hmtx の変換で省略された左サイドベアリングは、復元後の glyf と loca から求める。CLI は外側の圧縮を展開した後に WOFF2 の署名を識別する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel_woff::decode_woff` は出力サイズの上限を受け取り、WOFF 1.0 の表を物理順に展開して sfnt を返す。検証器は WOFF の不正なフィールドか圧縮表の入力オフセットを報告する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

包みの展開は `sofel_container::unwrap(data, limit)` が行う。先頭のバイト列で外側の圧縮を判別し、`BZh` なら bzip2、`1F 9D` なら UNIX compress（LZW）、`1F 8B` なら gzip を1段展開する。その結果（外側の圧縮が無ければ入力）が `wOFF` か `wOF2` で始まれば、WOFF か WOFF2 をもう1段展開する。どちらの包みも無い入力は、写しをそのまま返す。各段の出力は呼び出し側が渡す上限まで受け入れ、上限をちょうど満たす出力は成功し、1バイトでも超えると上限の誤りになる。誤りはバイトの位置と理由を持つ。bzip2 はブロックとメンバーの CRC を検査し、破損を検出した入力オフセットを報告する。gzip の誤りと、外側の圧縮の中の WOFF と WOFF2 の誤りは位置0で、後者の理由は `invalid WOFF in decompressed font data` とする。3段以上（WOFF の中の gzip、gzip の中の gzip など）は展開しない。フォントを読み込む CLI は、上限 `0x7fff_ffff` でこの関数を呼び、誤りを診断として報告する。C ABI では `sofel_container_unwrap` が同じ展開を行い、結果を `sofel_bytes_t` で返す。包みの破損と上限超えの誤りは `SOFEL_ERROR_INVALID_FONT` である（[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)）。なお、呼び出し側でゼロコピーに扱いたい場合は `sofel_container::unwrap_cow(data, limit)` を用い、外側の圧縮も WOFF も WOFF2 も無い入力では `limit` にかかわらず `Cow::Borrowed(data)` を、包みがある入力では展開した `Cow::Owned` を返す（[root ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md)）。

## 固定サイズのビットマップフェイス

旧形式の適合テストは、Spleen 2.3.0 の BDF、PCF、FON、WOFF、WOFF2、dfont と、Computer Modern の cmr10 PFB、PFM、AFM を `fonts.lock` と `conformance/fonts.tsv` から取得する。取得時はバイト数と SHA-256 を検査し、tar.gz からは一覧に書いた通常ファイルだけを展開する。`legacy_faces` は固定版 FreeType とフェイス数、文字対応、送り、ストライク、画像、輪郭、カーニング、Web フォントの復元表を照合する。WOFF2 の表比較では `head.checkSumAdjustment` を [root ADR 0070](../adr/0070-webfont-encoding.md) に従って除外し、復元 sfnt 全体のチェックサムを別に検査する。Spleen FON の幅0のグリフ、cmr10 の Unicode 対応と Type1 の flex を含む輪郭は FreeType と一致し、`conformance/expected-failures-legacy.txt` に残る項目は無い（[root ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)、[root ADR 0090](../adr/0090-legacy-format-conformance-fonts.md)）。

`Font::from_bitmap` は BDF、PCF、Windows FNT、FON の署名を識別し、指定した番号のフェイスを開く。
フェイスから文字に対応するグリフ番号、ストライクのサイズ、グリフの送り幅と画像を取得する。
`sofel-render` もこの形式判定とフェイス操作を使う（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。FNT の幅0のレコードはフェイスを開くときに受け付けるが、そのグリフの画像の取得では FreeType のグリフ読込エラーに合わせて `None` を返す。

FON では NE または i386 PE32 のフォントリソースを読む。
PE32 では `RT_FONT` の名前・言語ディレクトリを順にたどり、各データ項目にフェイス番号を付ける。
リソースやフォントの宣言長が対象のセクションを越える場合はエラーを返す。

## BDF フェイス

`sofel-bitmapfont::BdfFont` は BDF の文字対応、送り、単一の固定サイズの 1、2、4、8 bit 画像を読む。符号位置でグリフを並べ、グリフ番号 0 には `DEFAULT_CHAR` が指定する画像を使う。`sofel-render` は BDF を通常のファイル入力から開き、`--char` と `--glyph` のどちらでも PGM を出す。宣言した文字数、画像の行数、16 進数と画像の長さを検査する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

## PCF フェイス

`sofel-bitmapfont::pcf::PcfFont` は PCF の文字対応、送り、単一の固定サイズの 1 bit 画像を読む。文字表のグリフ番号は FreeType と同じく 1 から始まり、グリフ番号 0 には既定文字の画像を使う。`sofel-render` は PCF を通常のファイル入力から開き、`--char` と `--glyph` のどちらでも PGM を出す。表の範囲、文字表、ビットマップのオフセットと長さを検査する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`PcfFont::ppem_26_6` が返すストライクの横と縦の 26.6 の ppem は、FreeType の `pcf_load_font` と同じ式で、性質の表の POINT_SIZE、PIXEL_SIZE、RESOLUTION_X、RESOLUTION_Y から 64 ビットの整数で計算する。性質の値は絶対値を使い、無い性質は 0 とする。以下の MulDiv(a, b, c) は `(a * b + c / 2) / c` を表す。点の大きさは、POINT_SIZE が 0x504C2 を超えれば 0x7FFF とし、そうでなければ MulDiv(POINT_SIZE, 64 * 7200, 72270) とする。PIXEL_SIZE、RESOLUTION_X、RESOLUTION_Y は 0x7FFF を超えれば 0x7FFF に切り詰める。縦の ppem は PIXEL_SIZE の 64 倍とし、それが 0 なら、RESOLUTION_Y が 0 のときは点の大きさ、0 でないときは MulDiv(点の大きさ, RESOLUTION_Y, 72) とする。横の ppem は、RESOLUTION_X と RESOLUTION_Y がどちらも 0 でなければ MulDiv(縦の ppem, RESOLUTION_X, RESOLUTION_Y) とし、そうでなければ縦の ppem と同じにする。`u32` に収まらない ppem は `u32::MAX` とする。この計算はどの性質の値でも panic せず、横か縦の ppem が 0 のときだけフェイスを開くのに失敗する（[ADR 0182](../adr/0182-pcf-sizes-like-freetype.md)）。

`sofel-validate` は PCF の署名を素の CFF より先に判別し、フォントの構造を検査する。ディレクトリの件数、切り詰め、必須表の範囲、ビットマップオフセットが壊れている場合は該当フィールドのファイル内位置を `PCF ` の診断として返す。その他の表内部の構造不正は位置 0 を返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

## 共通フェイス API

`sofel-font::FaceData::new` は展開済みの入力を複製し、`FaceData::open` は番号で `OpenedFace` を開く。`OpenedFace::as_face` の `Face` は、sfnt、素の CFF と CEF、Type1、CID、Type42、PFR、BDF、PCF、FNT、FON の文字対応、グリフ数、送り幅、ペアカーニング、固定ストライクを問い合わせる。

`FaceData` は入力（展開済み）と Type1 の復号結果を持ち、`OpenedFace` は形式別の解析結果を持ち、`Face` はそれらを借りる。`FaceData` は外側の gzip、LZW、bzip2、WOFF、WOFF2 を展開しない。包まれた入力は `FaceData::new` では受理されても、`FaceData::face_count` と `FaceData::open` の形式の判別で失敗するので、呼び出し側が先に `sofel_container::unwrap` で展開する（[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)）。`FaceData::face_count` はフェイスの件数を返し、件数以上の番号を `FaceData::open` に渡すと失敗する。共通フェイスは既存の `Font` と `sofel_font_t` を置き換えず、可変フォントの座標の指定を受け取らない。ヒンティングつきのロードは、下に書く C ABI の3つの関数で受け付ける（[ADR 0100](../adr/0100-common-face-api.md)、[ADR 0110](../adr/0110-hinted-loads-on-common-face.md)）。

サイズは正方形ピクセルの `ppem`（1 以上の `u16`）と、省略できる固定ストライク番号で指定する。ストライクの横と縦の 26.6 ppem は、それぞれ `(値 + 32) / 64` で整数へ丸めて要求 ppem と比べる。ストライク番号を指定したときは、丸めた横と縦の両方が要求 ppem と一致しなければ失敗する。省略したときは、ビットマップだけのフェイス（BDF、PCF、FNT、FON、輪郭の無い sfnt と PFR）はこの条件を満たす最初のストライクを選び、無ければ失敗する。輪郭を持つフェイスでは輪郭を使う。画像は拡大縮小せず、選んだストライクの画像をそのまま返す。Type42 は FreeType の Type42 ドライバと同じく、埋め込み sfnt のストライクを公開しない（[ADR 0100](../adr/0100-common-face-api.md)）。

共通フェイスの送り幅、カーニング、輪郭座標、シェーピングの位置は、符号付き整数の 26.6 ピクセルで返す。フォント単位の値は、`FT_DivFix(ppem * 64, UPM)` の 16.16 スケールに `FT_MulFix` を掛けて換算する。固定画像の整数ピクセルの送り幅（BDF、PCF、FNT、FON と、sfnt の EBDT と CBDT のストライク）は 64 倍し、PFR の埋め込み画像の 26.6 ピクセルの送り幅はそのまま使う。sbix のストライクの送り幅は、`hmtx` の値をストライクの ppem で換算する。UPM がゼロのときと、スケールや換算の結果が `i32` に収まらないときは失敗する。形式別 API の単位は変えない（[ADR 0100](../adr/0100-common-face-api.md)）。

`Face::kerning` は形式ごとのペア情報を `FT_Get_Kerning`（`FT_KERNING_UNFITTED`）と同じ値で返し、ピクセル格子へ丸めない。sfnt では `TT_CONFIG_OPTION_GPOS_KERNING` が無効の FreeType と同じく旧 `kern` 表の直接のペアだけを引き、GPOS は使わない。Type42 は埋め込み sfnt の `kern` 表を、Type1 は付加した AFM または PFM のペアを、PFR は物理フォントレコードの extra item のうち種類4（ペアのカーニング）を引く。素の CFF と CEF、CID、BDF、PCF、FNT、FON は、FreeType と同じくペア情報を持たないので常に `(0, 0)` を返す。登録の無い有効なペアは `(0, 0)`、範囲外のグリフは失敗する。`OpenedFace::attach_afm` と `attach_pfm` は Type1 の付加メトリクスを置き換え、ほかの形式では失敗する（[ADR 0100](../adr/0100-common-face-api.md)）。

FreeType のフェイスの問い合わせのうち、属性、文字集合、トラックカーニング、形式名を引く関数を持つ（[ADR 0193](../adr/0193-freetype-face-property-queries.md)）。
`Face::font_format` は、FreeType の `FT_Get_Font_Format` と同じ形式名を返す。
sfnt は版が `OTTO` なら `CFF`、ほかは `TrueType` で、素の CFF と CEF は `CFF`、Type1 は `Type 1`、CID は `CID Type 1`、Type42 は `Type 42`、PFR は `PFR`、BDF は `BDF`、PCF は `PCF`、FNT と FON は `Windows FNT` である。
`sofel-bitmapfont` の BDF と PCF の読み取りは、すべての属性を名前、型、値の組として残す。
`BitmapFace::bdf_property` は、`FT_Get_BDF_Property` と同じ型と値を `BdfProperty` の `Atom`、`Integer`、`Cardinal` で返す。
BDF の型は FreeType の既知の属性の表で決め、表に無い名前は `Atom` とする。
BDF の `Atom` の値は、前後の空白と、その内側の前と後ろの `"` を 1 つずつ外したもので、空なら `Atom(None)` とする。
BDF の `Integer` と `Cardinal` は、FreeType と同じく 32 ビットに切り詰める。
BDF で同じ名前が 2 度あれば後の値を、PCF では先の値を返す。
PCF は文字列を `Atom` に、ほかを `Integer` にし、属性が 256 件を超えれば誤りにせず先頭の 256 件を残す。
`BitmapFace::bdf_charset_id` は、`CHARSET_ENCODING` と `CHARSET_REGISTRY` の組を返す。
BDF では両方が値のある `Atom` のとき、PCF では両方が文字列のときに組があり、PCF の空の文字列の組は `Some((b"", b""))` である。
組が無いときは、FreeType が NULL の組を返すのに合わせて `None` を返す。
`BitmapFace::ft_charmaps` は、BDF と PCF のフェイスで FreeType と同じ 1 つの charmap を、形式 −1 と `FtCharmapSource::Bitmap` で返す。
registry が大文字と小文字を問わず `iso` で始まり、続きが `10646` か、`8859` で encoding が `1` か、`646.1991` で encoding が `IRV` なら (3, 1) とし、ほかの組なら (0, 0) とする。
組が無ければ、BDF は (7, 0)、PCF は (0, 0) とする。
FNT のフェイスと FON の中のフェイスでも、FreeType の Windows FNT のドライバと同じく、1 つの charmap を形式 −1 と `FtCharmapSource::Bitmap` で返す（[ADR 0197](../adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md)）。
ヘッダーの文字集合が 77（`FT_WinFNT_ID_MAC`）なら (1, 0)、ほかの値なら (0, 0) とする。
この charmap で文字を引く関数は持たない。
`TrackKerning::track_kerning` は、`Type1Face` に付加した AFM の `TrackKern` の行から、`FT_Get_Track_Kerning` と同じ 16.16 のポイントの値を返す。
degree が一致する最後の行を使い、大きさがその行の最小より小さければ最小の値を、最大より大きければ最大の値を、その間は `FT_MulDiv` で補間した値を返す。
一致する行が無いときと、AFM を付加していないときは `None` を返す。
付加した AFM にペアカーニングが 1 つも無いときも、FreeType がその AFM のデータを残さないのに合わせて `None` を返す（[ADR 0197](../adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md)）。
FreeType は値を 64 ビットの `long` に持つので、32 ビットを超える値は `i32::MIN` か `i32::MAX` に飽和させる（[ADR 0197](../adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md)）。
`TrackKerning` がトレイトなのは、`Type1Face` が `sofel-geom` に依存しない `sofel-type1` の型だからである。
この値は、最小と最大の大きさが等しい行で、大きさがそれに等しいときに起こりうる（`FT_MulDiv` の分母が 0 で `0x7FFFFFFF` になり、最小の値を足すため）。
`TrackKern` の解析の誤り（数が負、数が残りのバイト数の 1/20 を超える、値が足りない行、数を超える行など）では、FreeType と同じく AFM の付加全体を誤りとし、ペアカーニングも付けない。
C ABI では、`sofel_face_font_format`、`sofel_face_bdf_property`、`sofel_face_bdf_charset_id`、`sofel_face_bitmap_charmaps`、`sofel_face_track_kerning` が同じ値を返す。

輪郭は `sofel_glyph_render::draw_face_outline` が、FreeType の `FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP` に相当する条件で、各形式の既存の座標変換と丸めを使って描く。ビットマップだけのフェイスは、ppem に合うストライクがあれば `FaceRenderError::Render(RenderError::Outline(OutlineError::NoGlyphData))` で、無ければ送り幅と同じストライクの誤り（`FaceError::InvalidStrike`）で失敗する。画像は `sofel_glyph_render::render_face` が、選んだストライクか輪郭から、`sofel_render_glyph` と同じ 8 ビットのグレーで返す。`sofel_shape::shape_face` は、sfnt では通常のシェーピングを使う。レイアウト表の無い形式では、`shape_fallback` の fallback のシェーパーと同じ文字順、方向、クラスタの扱いで、共通フェイスの文字対応と送り幅を使い、`kern` 機能が有効な横組みでは `Face::kerning` の横の値を送りに足す。`kern` は既定で有効で、機能の指定で無効にできる。縦組みのフォールバックには横のペアカーニングを足さない（[ADR 0100](../adr/0100-common-face-api.md)）。

C ABI の `sofel_face_t` は、展開済みの入力の複製、Type1 の復号結果、形式別の解析結果を持つ読み取り専用のハンドルである。`sofel_face_create` と `sofel_face_count` は展開済みのバイト列を受けとり、包まれたバイト列には `SOFEL_ERROR_INVALID_FONT` を返す。包みは先に `sofel_container_unwrap` で展開する（[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)）。作った後に入力を解放してよく、スレッドの間で共有してよい。`sofel_face_with_metrics` は、元のハンドルを変えずに、AFM（`SOFEL_METRICS_AFM`）か PFM（`SOFEL_METRICS_PFM`）を付加した新しいハンドルを返し、元のハンドルと付加データを解放した後も使える。ストライクを指定しないときは `UINT32_MAX` を渡す。`sofel_face_render_glyph` は容量が足りないとき必要な長さを書き、画素の配列を書き換えない。`sofel_face_outline_draw` は、ビットマップだけのフェイスで、ppem に合うストライクがあれば `SOFEL_ERROR_NO_GLYPH_DATA` を、無ければ `SOFEL_ERROR_INVALID_ARGUMENT` を返す。Rust と C は同じ入力で同じ結果と成否を返す（[ADR 0100](../adr/0100-common-face-api.md)）。

共通フェイスのヒンティングつきのロードは、C ABI の3つの関数で受け付ける（[ADR 0110](../adr/0110-hinted-loads-on-common-face.md)）。どの関数も既定の位置だけを扱い、`sofel_font_t` の関数と違って位置の引数を持たない。

- `sofel_face_outline_load_native` は、Type1 と CID を `draw_type1_native_with_properties` と `draw_cid_native_with_properties` で描き、FreeType の PostScript のローダーと同じく、輪郭の最後の点が最初の点と同じなら落として作業領域に入れる（`Scratch::load_commands`）。素の CFF と CEF は `load_bare_cff_hinted` で読む。sfnt、Type42、PFR、ビットマップだけのフェイスには `SOFEL_ERROR_UNSUPPORTED` を返す。
- `sofel_face_autohint_cache_create` は、`AutoHintCache::for_face` で自動ヒンタのキャッシュを作り、`sofel_autohint_cache_destroy` で壊す。sfnt、ビットマップだけのフェイス、FreeType が拒む設定では NULL を返す。
- `sofel_face_outline_load_auto_hinted` は、Type1、CID、Type42、PFR、素の CFF と CEF を `load_face_auto_hinted` で読む。キャッシュは同じフェイスから作ったものを使い、違う組は検出しない。キャッシュと違う `fallback-script` を渡すと、そのロードのために style の割当てを作りなおす。sfnt とビットマップだけのフェイスには `SOFEL_ERROR_UNSUPPORTED` を返し、輪郭の無い PFR も `load_face_auto_hinted` と同じく `SOFEL_ERROR_UNSUPPORTED` になる。

ロードの2つの関数は、`properties` が NULL なら FreeType の既定の値を使い、FreeType が拒む設定、範囲の外のターゲット、0 の ppem には、ロードをせずに `SOFEL_ERROR_INVALID_ARGUMENT` を返す。対象でないフェイスの判定は、これらの引数の判定より先に行う。誤りでは `cbox`、`overlap`、`advance` を書かない。範囲の外のグリフと輪郭の無い PFR では、作業領域の輪郭が空になる。読んだ輪郭は `sofel_outline_decompose` でペンに渡す。結果は Rust の関数の結果と同じである（[ADR 0110](../adr/0110-hinted-loads-on-common-face.md)）。

`sofel render` と `sofel render --text` の旧形式の入口は共通フェイスを使う。既定の画像の優先順位と `--no-bitmap` の扱いは変えず、使うストライクを共通入口へ明示する（[ADR 0100](../adr/0100-common-face-api.md)）。

適合テストは、固定版 FreeType 2.15.0 の `ft-dump` を参照にして、[ADR 0090](../adr/0090-legacy-format-conformance-fonts.md) の実フォント（cmr10 の PFB と AFM と PFM、Spleen の BDF、PCF、FON、dfont、WOFF、WOFF2）と、不足する形式の合成入力（素の CFF、CEF、CID、Type42、PFR）を照合する。照合するのは、全フェイスと全グリフの文字対応、送り幅、ペアカーニング、ppem 1、8、20、72 の輪郭、sfnt の固定ストライクの画像と送り幅である。C ABI と CLI は、これらに合成の FNT と FON を加えた入力の全グリフで、Rust の共通操作と比べる（[ADR 0100](../adr/0100-common-face-api.md)）。

## PFR フェイス

`Font::from_pfr` は PFR の論理フェイス番号を受け取り、物理フォントの文字対応と送りを返す。
送りは物理フォントの書字方向に沿った値で、輪郭の em 単位に丸める。
`draw` は単純グリフと複合グリフの輪郭をフォント単位でペンに渡す。
`bitmap` は指定サイズのストライクからモノクロ画像と配置位置、送りを返す。
一致するビットマップがないときは `None` を返す。
宣言したセクションやグリフプログラムの範囲が入力からはみ出す場合はエラーを返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。
`sofel-render` は PFR の論理フェイス番号とグリフ番号または文字を受け取り、指定したサイズに一致するストライクがあれば埋め込みビットマップを PGM に描く。ストライクがない場合はヒンティングなしの輪郭をラスタライズする（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-validate` は PFR の各論理フェイスについて、セクションとグリフプログラムの範囲を検査する。破損したフィールドのファイル内オフセットを `PFR ` の診断として返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

## Type1 フェイス

`sofel-type1::source::Type1Source` は PFA の16進 eexec と PFB の ASCII・バイナリセクションを読み、秘密辞書を復号する。`sofel-type1::face::Type1Face` は文字コードからグリフ番号への対応、グリフ名、charstring から読んだ送り幅を返す。AFM または PFM を付加すると、グリフ対のカーニングを返す。PFB のセクション長、PFA の16進表記、charstring の長さと AFM・PFM のペア表を検査する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-render` は PFA と PFB を通常入力として開き、`--glyph` またはグリフ名から導いた Unicode の `--char` の Type 1 輪郭をヒンティングなしで PGM に描く。`sofel render --text` では Type1 フェイスの `SubFont` で形にして同じ輪郭を描く。`sofel-outline::draw_type1` は Type 1 の hsbw、sbw、移動、線、曲線、局所サブルーチンを読み、未対応命令または破損した charstring をエラーにする。`closepath` のあとも charstring の現在位置を保持する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。
`seac` は FreeType 2.15.0 の Adobe engine と同じく、StandardEncoding の文字コードからグリフ名を引き、グリフの順に名前の一致する最初のグリフを土台とアクセントにする。土台は原点から、アクセントは `adx` に `seac` を持つグリフの側面のベアリングを足して `asb` を引いた位置と `ady` から描く。文字コードが 0〜255 の外、名前に合うグリフが無い、`seac` の入れ子はエラーにする（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

Type 1 と CID の charstring の解釈には、FreeType 2.15.0 の Adobe engine と同じ二つの上限がある（[ADR 0176](../adr/0176-type1-charstring-limits.md)）。
ここで字句は charstring の数と演算子の一つずつを指し、`escape`（12）とそれに続く1バイトは一つの字句である。
一回の読み込みは、`draw_type1`、`draw_type1_native`、`draw_type1_native_with_properties`、`draw_cid`、`draw_cid_native`、`draw_cid_native_with_properties` の一回の呼び出しを指す。
一つ目の上限は字句の数で、主の charstring の字句の重みの和が 20,000,000 以上になると `OutlineError::InvalidCharString` を返す。
重みは、輪郭の演算子（数でも、`hstem`、`vstem`、`hsbw`、`callsubr`、`return`、`escape`、`endchar` でもない演算子）を1、ほかの字句を2と数える。
`seac` を実行したグリフでは、`seac` までの字句を、輪郭の演算子を0、ほかの字句を1と数え、土台とアクセントはそれぞれ0から数える。
`draw_type1_native` と `draw_cid_native` のように一回の読み込みで charstring を二度解釈するときも、解釈ごとに0から同じ重みで数える。
二つ目の上限はサブルーチンの入れ子の段の数で、主の charstring を0段として16段までを描き、17段目に入る `callsubr` で `InvalidCharString` を返す。
`seac` の土台とアクセントは、0段から数える。
一回の読み込みは、各サブルーチンを高々一度だけ復号し、復号したサブルーチンをその読み込みの間だけ持つ。
CFF の解釈器も、字句の数を同じ 20,000,000 に限り、20,000,000個目の字句で誤りにする。
Type 1 と CID の一回の読み込みは、FreeType の `ps_builder` と同じく、輪郭の始まり、線、曲線、閉じる線のたびに点と輪郭の数を確かめ、どちらかが 65535 を超えると `InvalidCharString` を返す（[ADR 0179](../adr/0179-bound-composite-glyphs-and-outline-points.md)）。

Type 1 の Multiple Masters では、`Type1Face::multiple_masters` が軸の名前・範囲・既定位置を返す。`Type1Face::set_design_coordinates` は 16.16 固定小数のデザイン座標を選び、`sofel-outline::draw_type1` は OtherSubr 14〜18 の補間を選択した位置で行う。デザインマップと既定位置は FreeType 2.15.0 の Type 1 の計算に合わせる（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

横書きでは、Type1 フェイスを `SubFont::from_type1` に渡し、`shape_with_subfont` で文字列を組む。グリフ名から Unicode に対応するグリフを選び、送り幅と付加済みの AFM・PFM のカーニングを使う。送り幅とカーニングの拡大縮小には FontMatrix から求めた units per em を使い、AFM・PFM のカーニング値には行列を重ねて適用しない。`kern=0` を指定した範囲ではカーニングを適用しない（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-type1::cid::CidFace` は CID-keyed Type 1 のバイナリまたは16進データを読み、CIDMap から CID の Font DICT と charstring の範囲を選ぶ。各 Font DICT の `lenIV` に従って charstring とローカルのサブルーチンを復号する。`FontMatrix` は FreeType と同じく `yy` の絶対値で正規化し、輪郭と送り幅に適用する。`yy` が0なら変換は零行列になる。フェイスの units per em は、`yy` の絶対値が標準の 0.001 と異なる Font DICT の値を読み込み順で更新する。CIDMap とサブルーチンマップの長さを開くときに、charstring とサブルーチンのオフセットを問い合わせ時に入力範囲内で検査する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。
`sofel-outline::draw_cid` は CID の Type 1 charstring から、移動・直線・三次曲線の基本命令をヒンティングなしで描画する。未対応の命令を含む charstring はエラーを返す。
`sofel-render --glyph` は CID-keyed Type 1 を通常のファイル入力から開き、対応済みの輪郭を PGM に描く。Unicode cmap を持たない CID フォントに対する `--char` はエラーを返す。

`sofel-validate` は CID-keyed Type 1 を識別し、CIDMap とサブルーチンマップが切り詰められた場合は最初の欠落位置を、16進データに無効なバイトがある場合はそのバイト位置を、ヘッダの数値が不正な場合は値の位置を、FontMatrix が不正な場合はフィールドの位置を、ファイル先頭からのオフセットとして報告する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-validate` は、Type 1、CID キーの Type 1、Type 42、BDF、PCF、FNT、FON を、解析の関数ではなく各形式の検証器で確かめ、検証器の理由を `invalid_font_container` の説明として出す（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)）。Type 42 では、ラッパーに誤りが無いときだけ、埋め込み sfnt をつないで通常の sfnt と同じ手順で検証する。

`sofel-validate` は PFA と PFB のソースを読み、Type 1 フェイスを構築できるか検査する。PFA の不正な16進文字と PFB の途中で切れたセクションの診断は、それぞれのファイル先頭からのオフセットを返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-validate` は BDF を識別し、ファイル先頭から破損した行の先頭までのバイト数をタグ `BDF ` のオフセットとして返す。入力が途中で尽きた場合はファイル長を、不正な UTF-8 がある場合は最初の不正なバイトの位置を返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-validate` は Type 42 のラッパーを解析し、埋め込み sfnt を通常の sfnt と同じ手順で検証する。ラッパーの診断はタグ `T42 ` とファイル先頭からのオフセットを返す。埋め込み sfnt の各表の診断では、その表の先頭からのオフセットを返す（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。
Windows ビットマップフォントの検証では、単独の FNT または FON に収録された各フェイスを読み込む。FON のフェイス内で高さフィールドがゼロの場合、診断のオフセットは FON の先頭からそのフィールドまでのバイト数となる（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-type1::type42::Type42Source` は Type42 の `/sfnts` 配列の16進文字列または `RD` バイナリを連結し、展開長と sfnt の表範囲を検査する。`/Encoding` と `/CharStrings` から Type42 のグリフ番号を読み、`.notdef` を先頭に置く。Unicode の文字対応は PostScript のグリフ名を Adobe Glyph List と `uniXXXX`・`uXXXXX` によって変換し、8ビットの Encoding は別に問い合わせる。`Font::from_type42` が返す `Type42Face` は Type42 のグリフ番号を埋め込み TrueType のグリフ番号へ変換し、送りを返す。輪郭を読むときは `embedded_glyph` と `inner_font` の組を使う（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

共通 `Face::Type42` は固定ストライクを公開せず、明示的なストライク番号を受け取る操作は失敗する。`sofel render` は、従来の画像優先順を保つため、Type42 のグリフ番号を埋め込み sfnt のグリフ番号へ変換した後に、埋め込み sfnt の固定ストライクを使う（[ADR 0100](../adr/0100-common-face-api.md)）。

`sofel render` は Type42 の `--glyph` を PostScript のグリフ番号として読み、`--char` と `--text` の Unicode は PostScript のグリフ名から引く。描画には対応する埋め込み TrueType グリフを使う。

## 素の CFF フェイスと CEF

`sofel-font::Cff::from_bare` は sfnt に包まれていない CFF 1 をフェイス番号で開く。Name INDEX の位置で Top DICT を選び、CharStrings のグリフ数、charset のグリフ名、Encoding を既存の CFF ビューで問い合わせる。`BareCffFace` は Adobe Glyph List を使った Unicode の文字対応、8ビットの Encoding、グリフ名、charstring の送り幅を返す。`sofel-outline::draw_bare_cff` はそのグリフの輪郭をヒンティングなしで描く。`sofel-render` の通常ファイル入力は素の CFF 1 を判別し、`--glyph` または `--char` で輪郭を PGM に描く。`sofel render --text` は `SubFont` の文字対応と送り幅の関数を使って一行をシェーピングし、同じ輪郭で描く。`sofel-validate` は素の CFF 1 の全フェイスを検査し、破損位置を CFF 表からのオフセットで報告する。範囲外のフェイス番号、必須の INDEX や CharStrings の欠落を拒む。共通操作には `FaceData::open` から得た `OpenedFace::as_face` を使う（[ADR 0100](../adr/0100-common-face-api.md)）。
CID-keyed の素の CFF 1 と CEF では、フェイスのグリフ数は最大 CID に 1 を加えた値とする。送り幅と輪郭の問い合わせは CID を charset で CharStrings の索引に変換する。charset にない CID の問い合わせは失敗し、Unicode の文字対応は空になる。
`sofel-outline::load_bare_cff_hinted` は、素の CFF 1 と CEF のグリフを、sfnt の CFF と同じ FreeType 2.15.0 の Adobe engine のヒンタでロードする。倍率は Top DICT の unitsPerEm（FreeType が FontMatrix から求めてフェイスの `units_per_EM` に入れる値）でピクセルサイズを割って求め、送り幅は charstring の幅に FontMatrix を適用して拡大縮小してから整数画素に丸める。`HintProperties` の `cff` フィールドで `no-stem-darkening` と `darkening-parameters` をロードごとに指定でき、FreeType が拒む値はロードの前に拒む（[ADR 0086](../adr/0086-hinting-module-properties.md)）。輪郭はヒンティングターゲットに依らない。C では、共通フェイスの `sofel_face_outline_load_native` がこのロードを使い、ターゲットは値の範囲だけを確かめる（[ADR 0110](../adr/0110-hinted-loads-on-common-face.md)）。`sofel hint --engine native` と `--engine none` は素の CFF 1 と CEF のファイルを読み、`--engine auto` は共通フェイスの自動ヒンタで読む（[ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md)）。

CEF（Compact Embedded Font）は `head` がなく `CFF ` 表を持つ `OTTO` ディレクトリから開く。
`BareCffFace::new` はフェイス番号 0 を受け付け、CFF のグリフ名から文字を対応付ける。
`sofel-render` はこのフェイスの送りと輪郭を使う。
`sofel-validate` はディレクトリの範囲とチェックサム、CFF の内容、任意の `cmap` 表を検査する（[ADR 0065](../adr/0065-legacy-faces-and-webfonts.md)）。

## Web フォントの書き出し（`sofel-woff`）

`sofel_woff::encode` は単一フェイスの sfnt と出力形式を受け取り、WOFF または WOFF2 のバイト列を返す。表のタグ、範囲、パディング、チェックサムとフォント全体のチェックサムを検査する。コマンドは変換を終えてから出力先を開く。[ADR 0070](../adr/0070-webfont-encoding.md)

WOFF は表を元の物理順に並べ、zlib で短くなる表だけを圧縮する。WOFF2 は DSIG を除き、head.flags のビット11を立て、全表を変換なしで一つの Brotli ストリームに格納する。
