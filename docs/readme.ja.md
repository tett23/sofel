# sofel 日本語版

概要と利用方法の原文は英語の [README](../README.md) です。

HarfBuzz（シェーピング、サブセット化）とFreeType（グリフの読み込み、ヒンティング、ラスタライズ）の役割を1つにまとめた、Rustのフォントエンジン。
フォントの表の読み取りと、その結果から作るキャッシュをシェーピングとラスタライズで共有し、両者より速いことを目指す（[ADR 0001](adr/0001-project-goal-and-scope.md)）。
WOFFとWOFF2、Type1やBDFなどの古い形式、AAT、絵文字（COLR、埋め込みビットマップ、SVGのグリフ）、古いフォントのためのヒンティングとラスタライズ、表の検証、SVGとPDFとGPUへの出力までを範囲とする。

- 高速性を最優先にする。HarfBuzzとFreeTypeを相手に、ネイティブとwasmの両方で計測する（[ADR 0006](adr/0006-performance-measurement.md)）。
- wasm（`wasm32-unknown-unknown`）へのビルドを前提とし、ライブラリは `no_std` で書く（[ADR 0004](adr/0004-wasm-and-no-std.md)）。
- 外部のクレートに依存せず、すべて自分で書く。正しさは、HarfBuzzとFreeTypeの出力と突き合わせて確かめる（[ADR 0005](adr/0005-conformance-tests.md)）。

`wght=500` での位置の生成時間は[可変フォントの計測記録](benchmarks/2026-11-11-variable-location-creation.md)にある。

対応範囲を広げる段階と今後の実装予定は[ロードマップ](roadmap.md)に記す。現在の実装を支えるクレート、適合テスト、性能計測の完了条件は [ADR 0045](adr/0045-foundation-completion-criteria.md) を参照。

## 状態

OpenType タグから得るスクリプト値は、[ADR 0050](adr/0050-preserve-opentype-script-values.md) に従い、HarfBuzz が返す4バイトをそのまま保持する。

シェーピングの作業バッファは、[ADR 0051](adr/0051-shaping-buffer-item-size.md) に従い、グリフ情報を1要素28バイト、位置を1要素20バイトで保持する。

フォントの既定の文字対応を使う長いランでは、正規化中に文字からグリフへの対応を再利用する（[ADR 0208](adr/0208-cache-nominal-glyphs-in-long-shaping-runs.md)）。

2段階目（glyfの輪郭とアンチエイリアスのラスタライズ）まで実装し、6段階目のCFFとCFF2の輪郭、CIDの問い合わせ、PostScriptのフォントの情報（[ADR 0021](adr/0021-cff-outlines.md)）と、CIDとグリフ名を速く引くcharsetの索引（[ADR 0025](adr/0025-cff-charset-index.md)）を実装している。CFF2の輪郭は可変フォントの指定した位置でも取り出せる。

VARC の輪郭は、部品の表示条件、軸座標、変形を評価して指定位置で描く（[ADR 0067](adr/0067-varc-components.md)）。HarfBuzz との比較には、整数の輪郭 API を保ったまま浮動小数点の描画命令を返す経路を使う。読み込み API では FreeType と同じ点、タグ、輪郭終端のスロットを返し、ネイティブと自動ヒンタの指定でも部品をヒンティングしない（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。

サブセット化（[ADR 0022](adr/0022-subsetting.md)）は、sfntの組み立てと直列化、オフセットのあふれを解く再配置、glyf系の表、cmap、name、OS/2、post、hdmx、CFF（名前のキーとCIDのキー）、VORG、GDEF（版1.4の拡張オフセットを含む）、GSUB・GPOS（版1.2を含む）、BASEとレイアウトの閉包、COLR（版0、変化量の表を持たない版1、版1の塗りが残らず版0にできるもの、残す版1の塗りとクリップがすべて静的なもの、軸を固定せず変化量ストアを直接またはマップを介して参照するもの、全軸を既定位置に固定したもの）、CPAL、CBLC、CBDT、sbixとCOLRの閉包、MATHとその閉包、軸を指定しないgvarとGVARの書き出し、glyfとCFF2の可変フォントのすべての軸の既定の値への固定（fvar、avar、STATの読み取りと、CFF2をCFFに変換する `DOWNGRADE_CFF2` を含む）、同じフォントを繰り返しサブセット化するための前処理（`Prepared`）、CFFのcharstringの取り出し、グリフ名での指定（`--glyphs`）と、これらのC ABI（`sofel_subset` など）までを実装し、HarfBuzzのサブセット化のテストのうちこれらの表だけを持つ組でバイト単位で一致する。Golemの使い方（グリフIDと `RETAIN_GIDS`）は、HarfBuzzのテストのフォントのうちこれらの表だけを持つものすべてで `hb-subset` と同じバイト列を出す。軸を指定しない HVAR と VVAR は、複数のItemVariationDataから使う行と領域だけを残し、暗黙・明示の送り幅とサイドベアリングのマップを書ける。明示マップの末尾で繰り返す行番号は1項目にまとめる。軸を指定しないGDEF 1.3のItemVariationStoreは、GSUBのFeatureVariationsが軸範囲の条件だけを持つ場合も含めて、残すキャレット、値の記録、アンカー、MATHの定数・斜体補正・上アクセント・カーニング・組み立てが参照する番号と領域を詰めて書く。参照が0件ならストアを除く。GDEFをそのままコピーするときも、サブセット化するMATHの参照番号を詰める。軸を指定しないでMATHをそのままコピーしてGDEFをサブセット化するときは、MATHの参照番号を元のまま残し、GDEFの行を詰める。CFF2 のヒント除去では、別のグリフから共有サブルーチンを異なるマスク長で呼ぶ場合も、最初に解析したヒントの範囲と追加呼び出しを使う。同じ charstring 内の数値と `blend` で作る stem 引数はヒントとともに除く。描画に使う `blend` は保持する。ヒントを除くときの `vsindex` は HarfBuzz と同じくグリフの先頭に書く。`dotsection` は命令だけを除く。サブルーチン間で渡す引数、`blend` の結果、戻り値をヒントに使う場合も、それらを作る命令列を除く。未実装の範囲は[ロードマップ](roadmap.md)に記す。

軸を指定せず GDEF をサブセット化し、GSUB・GPOS・MATH をそのままコピーするときも、GDEF の変化量ストアを固定版 HarfBuzz と同じく詰めて書く。コピーした表の参照番号は元のまま残る。

CFF のサブセット化では、元の charset の範囲を順に読んで SID と CID を求める（[ADR 0119](adr/0119-stream-cff-subset-charset-ranges.md)）。
CFFのプログラムは連続領域に書き、サブルーチン番号の振り直しに使う配列には合計件数の上限を設ける（[ADR 0133](adr/0133-pack-cff-subset-programs-contiguously.md)）。

軸を指定しない CFF2 では、未使用の行を含む VariationStore と明示的な `vsindex` を固定版 HarfBuzz の出力に合わせて残す。`DESUBROUTINIZE` で使わない `vsindex` は省く。共有 global サブルーチンの local 呼び出しは Font DICT 0 の再採番で書く。このため元と輪郭が異なる場合も固定版と同じ出力を返し、存在しない local を呼ぶ出力になる場合は CFF2 の `Malformed` を返す（[ADR 0102](adr/0102-cff2-pinned-harfbuzz-subroutine-semantics.md)）。

ヒントを残す CFF2 の共有サブルーチンでは、呼び出しごとにマスク長が変わっても、最初に解析した call を再採番して固定版 HarfBuzz と同じバイト列にする。

可変フォントの FreeType 互換メトリクスでは、横と縦の送り幅に指定位置の差分を加える。左と上のサイドベアリングは元のメトリクスを使う（[ADR 0078](adr/0078-freetype-side-bearing-variation-callbacks.md)）。

[ADR 0061](adr/0061-subset-axis-instancing.md) の軸指定では、固定した軸を除き、残る軸の範囲と名前つきインスタンスを更新する。変化量表、レイアウト、色の参照と既定位置の値も同じ軸範囲で書き直す。レイアウトの FeatureVariations では、形式2〜5の条件（ConditionValue、And、Or、Negate）も固定した位置で評価し、残る範囲に合わせて書き直す（[ADR 0115](adr/0115-finish-axis-instancing.md)）。MATHをコピーしたまま軸を指定するときも、GDEFの変化量の表を固定版HarfBuzzと同じバイト列にする。STATがある場合は、指定した軸範囲の外の軸値を除いて残す。avar版1がある場合は、既定位置に固定した軸の写像を除き、残る軸の写像を保つ。avar版1の全軸が-1→-1、0→0、1→1の3点だけの恒等写像なら、非既定位置への固定と範囲指定でも残る軸の写像を保つ。既定値の0を0以外に写す入力は `Unsupported` とする。VARC の部品が参照する軸の変更は、下記の VARC の条件に従う。

軸を指定せず `DESUBROUTINIZE` を使わない CFF2 のサブセット化では、ヒントの除去対象でない明示的な `vsindex` を、描画の `blend` がなくても charstring に残す。

avar版2の部分軸指定では、範囲を変えた軸の座標をavarの写像と変化量ストアで補正する。最終座標が一定になる固定軸だけをfvarから除き、残す固定軸は隠して保持する。HVARとgvarでは、指定した範囲から届かない変化量の領域を除く。

GSUBとGPOSのFeatureVariations版1.1は、残すフィーチャのlookup条件を評価して書き直す。GSUB・GPOSをサブセット化し、条件がGDEFの変化量ストアを参照するときは、使う行を残して参照番号を更新する。軸を固定して条件の差分が分数になる場合は、条件の符号を保つprivate rowを加える。全軸固定では、固定位置で有効なlookupをフィーチャに書く。

また、gvar または GVAR があっても、共有 tuple と全グリフの変化記録が空なら、非既定値への固定と軸の範囲指定を受け付ける。軸を指定した出力から空の gvar または GVAR を除く。

glyf と gvar を持つフォントの全軸を固定すると、単純グリフの輪郭点、合成グリフの部品の位置、送り幅を決める幻の点に変化量を適用する。空のグリフでも送り幅を更新する。avar 版2を持つフォントの全軸固定では、軸間の補正も適用する。gvar の軸を複数固定してほかの軸を残す場合は、固定する軸ごとにタプルの変化量を縮小し、残る軸で領域が一致するタプルをまとめる。軸範囲を狭める場合は、元のタプルを新しい範囲で有効な領域に分け、各領域の変化量を求める。avar 版1がある場合は、範囲内に残る写像の点を新しい軸座標で書き直す。IUP 最適化を指定すると、新しい既定位置の輪郭で補間できる点を調べ、参照点と変化量の合計バイト数が減る場合にその点を省く。HVAR・VVAR の送り幅は、残る軸の範囲に合わせて変化量を書き直す。送り幅がマップを介して変化量を参照する場合は、同じ変化量を持つ行をまとめてマップを更新する。GDEF の変化量ストアも残す軸に合わせて書き直す。MATH が GDEF の変化量ストアを参照する場合も、参照番号を書き直す。GPOS の位置調整と GDEF のキャレットには新しい既定位置での差分を加え、残る変化量への参照を更新する。一部の軸を残す場合は、MVAR の各メトリクスが参照する変化量を新しい軸範囲に合わせて書き直す。MVAR の差分を OS/2、水平・垂直メトリクスのヘッダー、post の対応する値に適用する。cvar の差分は TrueType の制御値に、GDEF・GPOS・BASE の差分はキャレット、字形の配置、基準線の座標に反映する。GSUB の字形置換には固定した位置で有効な条件を使う。一部の軸を残す場合も、置換条件が参照する軸をすべて固定すれば、固定位置で有効な置換を選ぶ。条件が参照する軸を残すときは、軸番号を振り直す。指定範囲のどこでも成り立たない条件があれば、その置換候補を除く。固定した軸で成り立つ条件と、上下限が軸の指定範囲に一致する条件を取り除く。ほかの条件の上下限は新しい軸座標に変換する。新しい既定位置で選んだ置換を基本の機能とし、条件によって元の機能に戻る場合は、その機能が参照する名前も残す。TrueType の軸範囲を変更すると、新しい既定位置での差分を制御値に加え、残る範囲の差分を cvar に書く。BASE の基準線の座標にも新しい既定位置の差分を加え、残る軸の変化量ストアと参照番号を書き直す。COLR の一部の軸を固定すると、固定位置での変化量をペイントとクリップ矩形に加え、残る軸の変化量を ItemVariationStore に書き出す。COLR 版1の可変ペイントは、全軸の固定位置で色、グラデーション、変換、クリップ矩形を計算し、静的な形式で書き出す。

VARC のサブセット化は、残す部品の閉包と参照の再採番、条件と変化量ストアの再配置を行う（[ADR 0067](adr/0067-varc-components.md)）。出力に VARC のグリフが残らない場合は VARC を省き、元の VARC が参照する軸も固定できる。VARC が参照しない軸を既定値に固定する場合は、gvar、GDEF、GSUB などの対象表が存在しないか捨てられ、avar が版2でなければ部分軸固定できる。これらの対象表と avar が最初からない場合は、同じ軸を既定値以外に固定するか範囲を指定することもできる。元のフォントに gvar だけが加わる場合も、gvar を出力から除けば、単純グリフの輪郭とメトリクスに新しい既定位置の変化量を反映する。CFF2 がなく、avar 版2の全軸が恒等写像で軸インデックスマップと変化量ストアが空なら、軸固定時に avar を省く。範囲を変更する1軸が恒等写像で、同じく CFF2、軸インデックスマップ、変化量ストアがない場合は、座標の補正量を avar に書く。他の軸の非線形な写像と、元の輪郭とメトリクスを保つ。この範囲変更では gvar を出力に残せる。VARC が参照しない軸を固定すると、その座標で寄与する gvar タプルの差分を残る軸に写す。差分を持つ点が一部だけの輪郭では補間を行い、同じ軸範囲に写るタプルの差分を合計してから丸める。VARC をそのまま写す指定は、グリフ ID を保持し、軸を変えない場合だけ受け付ける。

`sofel-read` は、sfntの目録、TTC/OTC、dfont（[ADR 0058](adr/0058-dfont-face-selection.md)）、head、maxp/MAXP、hhea/HHEA、hmtx/HMTX、cmap（フォーマット0〜15）、loca、glyf（[ADR 0007](adr/0007-sfnt-read-foundation.md)、[0011](adr/0011-glyf-outlines.md)）と、OS/2、name、post、vhea/VHEA、vmtx/VMTX、VORG（[ADR 0016](adr/0016-font-and-vertical-metrics.md)）、BASE（[ADR 0017](adr/0017-base-baselines.md)）、CFFとCFF2（[ADR 0021](adr/0021-cff-outlines.md)）、GDEF、GSUB、GPOS（[ADR 0020](adr/0020-shaping-foundation.md)）、MATH、fvar、avar、STAT（[ADR 0022](adr/0022-subsetting.md)）、JSTF（版1.0、[ADR 0114](adr/0114-math-conformance-and-jstf-queries.md)）を読み、各表の検証器を持つ。VARC は版1のヘッダ、部品記録、条件、変化量ストアを検査しながら読む（[ADR 0067](adr/0067-varc-components.md)）。 `sofel-validate` も VARC の破損を診断する。

大文字の HHEA と VHEA は、32ビットのメトリクス件数を読む（[ADR 0054](adr/0054-wide-metrics-header-count.md)）。
可変フォントの位置でFreeType互換の生の塗り、停止点、クリップ矩形を読むには `FtPaintGraph` を使う。FreeType互換のCOLRの生の塗りを複数グリフで調べるときは、`RawPaintGraph::new` の結果を再利用できる。
COLRv1の描画は、Rustの `paint`・`paint_recording` とCの `sofel_paint_glyph` に可変フォントの位置を渡して記録できる。
MVARのメトリクス差分は、Rustの `Instance::metrics_variation` とCの `sofel_instance_metrics_variation` で丸める前の値を取得できる。
さらに、[ADR 0027](adr/0027-variable-fonts.md) の可変フォントの表（ItemVariationStore、DeltaSetIndexMap、HVAR、VVAR、MVAR、gvar、GVAR、avar版2、FeatureVariations）を読み、検証する。`sofel-subset` はFeatureVariationsをこのビューから読む。glyfのFreeType互換の送り幅は、位置設定後の初回 `FT_Get_Advances` の値に合わせる（[ADR 0048](adr/0048-freetype-advance-query-state.md)）。
FeatureVariations版1.1以降のlookup条件も読み、軸の位置に合うlookupをシェーピング計画に加える（[ADR 0046](adr/0046-harfbuzz-lookup-variations.md)）。
範囲と実装の順序は [ADR 0001](adr/0001-project-goal-and-scope.md)、クレートの構成は [ADR 0003](adr/0003-crate-layers.md) を参照。
仕様は [docs/specifications.md](specifications.md) にまとめる。フォントの用語と sofel の型名は[用語集](glossary.md)で引ける。
シェーピング計画の生成時間は、[Coverageの走査を打ち切る計測](benchmarks/2026-11-11-shape-coverage-digest.md) に記録している。 GSUB・GPOS の連鎖コンテキストでは、同じ ClassDef の検索結果を1回のシェーピング呼び出し内で再利用する（[ADR 0120](adr/0120-cache-chaining-context-classdefs.md)）。

シェーピング計画は、選んだ GPOS の PairPos 形式2でグリフの所属とクラスを引くための索引を準備し、同じ計画を使うランで再利用する。展開の上限に収まらない表は直接参照する（[ADR 0210](adr/0210-index-gpos-pair-coverage-and-classes.md)）。

同じ計画で多数の行を整形する Rust の呼び出し側は、`ShapePlan::with_prepared_chain_rules` で計画の連鎖コンテキストのルールを最大32,768件まで準備できる。出力は準備しない計画と同じで、通常の計画は準備しない（[ADR 0127](adr/0127-opt-in-chain-rule-preparation.md)）。

フォントが選ぶOpenTypeの文字体系と言語は、`sofel_shape::layout_selection` で調べられる。
シェーピング計画と同じ規則で、受理されたテーブルのScriptListを直接読む。[シェーピングの仕様](specifications/shaping.md)

可変フォントの座標と問い合わせは [ADR 0027](adr/0027-variable-fonts.md)、変化量の評価は [ADR 0029](adr/0029-variation-deltas.md)、評価の修正は [ADR 0030](adr/0030-variation-evaluation-corrections.md) で採択している。C API は位置ごとの ItemVariationStore の行の差分も返す。
`sofel-font::var` には、設計座標と正規化座標からの位置の構築、座標の正規化、ItemVariationStoreの差分の評価の核、軸と名前つきインスタンスの問い合わせ、FreeTypeのMMVarの読み取り、位置ごとのPostScript名を実装した。名前つきインスタンスに専用のPostScript名がない場合は、FreeTypeと同じ規則で名前を組み立てる。
FreeTypeが合成する既定の名前つきスタイルは、名前が欠ける場合も件数と既定番号を再現する（[ADR 0036](adr/0036-freetype-missing-default-named-style.md)）。
C ABIには位置の作成、座標の取得、Variationの文字列変換、軸と名前つきインスタンスの問い合わせ、位置ごとのPostScript名を追加した。
さらに、CFF2の `blend` は指定した位置の係数で評価し、輪郭とグリフの箱に反映する。Private DICTも位置ごとに読みなおす。FreeType の輪郭読み込みでは、座標を指定しなければ変化量を加えず、Variation Store と `fvar` の軸数が違っても既定の輪郭を読む。座標を指定した場合は軸数の不一致をエラーにする（[ADR 0030](adr/0030-variation-evaluation-corrections.md)）。C ABIの `sofel_cff2_blend_vector` は、既定成分と0の列を含む係数列を返す。
さらに、メトリクス、基準線、輪郭、シェーピング、塗りの既存関数には位置の引数を追加した。
C API の `sofel_scale_create_with_ppem` は、シェーピング用スケールに横と縦の ppem を指定する（[ADR 0052](adr/0052-c-shaping-ppem.md)）。従来の `sofel_scale_create` と NULL のスケールでは両軸とも 0 になる。
Rust の `Font::feature_tags` と C の `sofel_font_feature_tags` は、GSUB と GPOS の機能タグを表ごとに、レコード順と重複を保って部分取得する。C では容量 0 と NULL の配列で総数だけを取得できる（[ADR 0075](adr/0075-layout-feature-tags.md)）。
`Font` の表の問い合わせは、`meta` のタグとデータ、GPOS の `size` の値、GDEF のグリフのクラスとクラスのグリフと取り付けの点、`ssXX` と `cvXX` の名前 ID と文字、GSUB の代わりのグリフ、`feat` の機能の種類と設定を返し、`LayoutQueries::optical_bound` は GPOS の光学的な境界を返す。C ABI の `sofel_font_meta_tags` などと `sofel_layout_optical_bound` も同じ値を返す（[ADR 0189](adr/0189-layout-and-aat-query-apis.md)）。
レイアウト問い合わせ（[ADR 0062](adr/0062-layout-query-device-adjustments.md)）は、Rust の `Instance::layout_queries` に位置、スケール、横と縦の ppem を渡す。GPOS、GDEF の合字キャレット、BASE、MATH は同じ Device 評価を使い、MATH の定数、グリフの値、カーニング、異体グリフと組み立て部品を取得する。C ABI の `sofel_layout_ligature_carets` と `sofel_math_*` は列の開始位置、容量、格納件数、総数を分けて返す。`HbScale::with_ptem` と `sofel_scale_create_with_ptem` は、スタイルの光学サイズを問い合わせるためのポイントサイズを渡す。
MATH の値は HarfBuzz の `hb_ot_math_*` と照合し、Cambria Math の定数の入れかえも HarfBuzz と同じく行う。JSTF は、Rust の `Font::jstf` と C の `sofel_jstf_*` で、文字体系、伸ばしのグリフ、言語、段ごとの lookup の番号を引ける（[ADR 0114](adr/0114-math-conformance-and-jstf-queries.md)）。
可変フォントの位置を指定すると、HVARとVVARの送り幅、gvarの幻の点から求める送り幅とグリフの箱、VORGとVVARの縦原点、MVARのメトリクス、BASEのVariationIndexを評価する。FreeTypeの方針ではgvarの輪郭とCFF2の輪郭を位置に応じて描き、HarfBuzzの方針ではFeatureVariationsとGPOSのVariationIndexをシェーピングに適用する。COLRv1の塗りとクリップの箱にも位置を反映する。
`sofel-shape`、`sofel-render`、`sofel-paint` は `--variations` と `--named-instance` で位置を受け付ける。
非既定位置のシェーピングでは、水平送り幅を1回の呼び出し内で128枠のキャッシュに保存する。既定位置ではキャッシュを作らない。Rustの呼び出し側も、特定の `Instance` に結びつく `AdvanceCache` を保持できる。キャッシュは呼び出し側の値で、問い合わせ（`advance_with_scratch`）は `&mut self` で枠を書き換える（[ADR 0049](adr/0049-hvar-advance-cache.md)、[ADR 0003](adr/0003-crate-layers.md)）。計測結果は [HVAR送り幅キャッシュ](benchmarks/2026-11-11-hvar-advance-cache.md) に記録する。
ライセンスと取得元を固定した追加フォントの検証は [ADR 0031](adr/0031-diverse-font-corpus.md) に従って実装した。
文書だけの変更でCIを省く方針は [ADR 0032](adr/0032-documentation-only-ci.md) と [ADR 0034](adr/0034-ci-document-input-classification.md) に従って実装している。
FreeTypeとHarfBuzzとの性能の比較は [docs/benchmarks/](benchmarks/) に記録する（最新は [追加フォント](benchmarks/2026-11-11-extra-fonts.md)、[2段階目](benchmarks/2026-11-10-stage2.md)、[CFFとCFF2](benchmarks/2026-11-10-cff.md)、[charsetの索引](benchmarks/2026-11-10-cff-charset-index.md)、[COLRv0 の描画](benchmarks/2026-12-05-colrv0-streaming.md)、[シェーピング](benchmarks/2026-11-10-shaping.md)、[サブセット化](benchmarks/2026-11-10-subset.md)、[前処理つきのサブセット化](benchmarks/2026-11-10-subset-prepared.md)）。
ライブラリの使い方とHarfBuzz・FreeTypeからの移行は、APIの手引き（[日本語](api.md) / [English](api.en.md)）にまとめる。各Rust項目の説明はrustdocにある。

| クレート | 役割 |
|---|---|
| [`sofel-geom`](../crates/sofel-geom) | FreeTypeと同じ結果を返す固定小数点の演算と、輪郭を受け渡す `Pen`、HarfBuzzと同じ丸め（`sofel_geom::float`）。カラーグリフの塗りの命令を受け渡す `Painter` と塗りの値、変換、どの環境でも同じ結果の三角関数、塗りの補助の関数（[ADR 0023](adr/0023-color-glyphs.md)） |
| [`sofel-unicode`](../crates/sofel-unicode) | Unicode 18.0.0の文字の性質（General_Category、Script、正規分解と合成、Vertical_Orientationなど。[ADR 0019](adr/0019-unicode-character-data.md)） |
| [`sofel-read`](../crates/sofel-read) | sfntの表の読み取りと検証。コピーも確保もせず、どの入力でもpanicしない |
| [`sofel-type1`](../crates/sofel-type1) | PFA・PFB の復号と Type1 の文字対応、送り幅、Multiple Masters のデザイン座標と輪郭補間、AFM・PFM のカーニングを使った横書きのシェーピング、CID-keyed Type 1 の CIDMap・Font DICT・charstring・送り幅、Type42 の埋め込み sfnt・Encoding・CharStrings の読み取り。Type42 の文字とグリフを `sofel render` で描画する（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。各形式の検証器は確保しない（[ADR 0096](adr/0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](adr/0098-allocation-free-validator-modules.md)） |
| [`sofel-font`](../crates/sofel-font) | フォントを一度だけ読み、グリフの数、文字からグリフへの対応、送り幅、フォント全体と縦書きのメトリクス、BASEの基準線とその代わりの値、名前とグリフ名（postとCFFのcharset）をHarfBuzzの方針で返し、HarfBuzzと同じ拡大縮小（`HbScale`）をする。HarfBuzzのCFFとCFF2のアクセラレータ（`HbCff1`、`HbCff2`）を持つ。素の CFF 1 はフェイス番号で Top DICT を選び、`BareCffFace` で文字対応と送り幅を返す。PostScript名と `FT_Face` の値はFreeTypeの方針。TrueType の制御値は指定した軸位置で取得できる |
| [`sofel-outline`](../crates/sofel-outline) | glyfとGLYFの輪郭を、ヒンティングなしでFreeTypeと同じ座標で `Pen` に渡す。素の CFF 1 の輪郭も `draw_bare_cff` で描く。読み込んだ閉じた輪郭は、半径と角の接合を指定して縁取り、両側または片側の境界を取り出す（[ADR 0076](adr/0076-glyph-outline-stroking.md)）。HarfBuzzと同じグリフの箱（glyf、CFF2、CFF。`HbExtents`、[ADR 0021](adr/0021-cff-outlines.md)）を求める |
| [`sofel-shape`](../crates/sofel-shape) | HarfBuzz 15.1.0のOTシェーパーと同じシェーピング（バッファ、区間の性質、計画、正規化、`GSUB` と `GPOS`、フォールバックの位置。[ADR 0020](adr/0020-shaping-foundation.md)）、機能の文字列、直列化、言語と文字体系のタグ。文字体系ごとのシェーパー（hebrew、hangul、thai、arabic、indic、khmer、myanmar、USE。[ADR 0024](adr/0024-complex-shapers.md)）もすべて実装した |
| [`sofel-inflate`](../crates/sofel-inflate) | 出力上限を指定した DEFLATE・zlib・gzip の展開 |
| [`sofel-lzw`](../crates/sofel-lzw) | 出力上限を指定した UNIX compress（LZW、`.Z`）の展開（[ADR 0081](adr/0081-crate-layout-corrections.md)） |
| [`sofel-bzip2`](../crates/sofel-bzip2) | 出力上限を指定した bzip2 の展開（[ADR 0081](adr/0081-crate-layout-corrections.md)） |
| [`sofel-brotli`](../crates/sofel-brotli) | 出力上限を指定した Brotli の展開（WOFF2 のため。[ADR 0003](adr/0003-crate-layers.md)） |
| [`sofel-png`](../crates/sofel-png) | PNG の各色型と Adam7 をアルファ乗算済み BGRA に復号し、8 ビットグレースケールおよび RGBA の静的 PNG を符号化する（[ADR 0066](adr/0066-color-glyph-pixels.md)、[ADR 0159](adr/0159-add-grayscale-and-rgba-png-encoder.md)） |
| [`sofel-svg`](../crates/sofel-svg) | OpenType の SVG の文書を解析し、輪郭と塗りの命令にする。gzip で圧縮された文書も展開する（[ADR 0066](adr/0066-color-glyph-pixels.md)）。静的な塗りの範囲の一般の SVG のファイルを `f64` で読む（[root ADR 0200](adr/0200-read-static-svg-files-in-f64.md)） |
| [`sofel-bitmap`](../crates/sofel-bitmap) | 埋め込みビットマップ（CBLC/CBDT、EBLC/EBDT、`bloc`/`bdat`、sbix）のストライク、その選び方（HarfBuzzとFreeTypeの両方）、グリフの画像のデータとメトリクス、EBDTの画素のFreeTypeと同じ書き込み、CBDT と sbix の PNG の復号（[ADR 0023](adr/0023-color-glyphs.md)） |
| [`sofel-pfr`](../crates/sofel-pfr) | PFR のフェイスの選択、文字対応、送り幅、グリフとビットマップのプログラムの読み取りと、破損の位置の報告。輪郭は `sofel-outline`、埋め込みビットマップは `sofel-bitmap` が扱う（[ADR 0081](adr/0081-crate-layout-corrections.md)） |
| [`sofel-bitmapfont`](../crates/sofel-bitmapfont) | BDF、PCF、Windows FNT と NE・PE32 FON の文字対応、送り幅、固定サイズの画像を読む。BDF は 1、2、4、8 bit、ほかは 1 bit（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。各形式の検証器は確保しない（[ADR 0096](adr/0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](adr/0098-allocation-free-validator-modules.md)） |
| [`sofel-color`](../crates/sofel-color) | カラーグリフ：CPALのパレット、COLR（版0と版1）、SVG、CBDT、sbixをHarfBuzzと同じ命令で `Painter` に渡す。gzip 圧縮された SVG は展開して渡す。SVG の文書は 16 MiB までを描く（[root ADR 0181](adr/0181-bound-ot-svg-documents.md)）。命令の記録（`Recording`）、カラーグリフを含むグリフの箱、フォールバックのための問い合わせ（[ADR 0023](adr/0023-color-glyphs.md)） |
| [`sofel-write`](../crates/sofel-write) | sfntの組み立てと、HarfBuzzと同じ詰め方のオブジェクトの直列化（[ADR 0022](adr/0022-subsetting.md)） |
| [`sofel-subset`](../crates/sofel-subset) | HarfBuzzの `hb-subset` とバイト単位で同じ出力のサブセット化（[ADR 0022](adr/0022-subsetting.md)。書ける表はglyf系、cmap、name、OS/2、post、hdmx、CFF、VORG、GDEF、GSUB、GPOS、BASE、COLR、CPAL、CBLC、CBDT、sbix、MATH、STAT、軸を固定したり範囲を制限したりしたCFF2など。軸はすべて既定の値に固定できる。前処理（`Prepared`）で同じフォントの計画を速く作れる） |
| [`sofel-gpu`](../crates/sofel-gpu) | 輪郭とカラーグリフの塗りを GPU で描くための RGBA16I レコードに変換し、WGSL、GLSL、MSL、HLSL のシェーダーを提供する（[ADR 0068](adr/0068-vector-and-gpu-output.md)） |
| [`sofel-vector`](../crates/sofel-vector) | 配置した輪郭と COLRv0 のレイヤーを SVG または PDF に書く。ビットマップグリフを埋め込み、PDF では COLRv1 の線形・放射・スイープグラデーションを描画する。SVG では COLRv1 の線形・放射・スイープグラデーションとクリップ付きの PNG にも対応する（[ADR 0068](adr/0068-vector-and-gpu-output.md)） |
| [`sofel-raster`](../crates/sofel-raster) | FreeTypeのsmoothのラスタライザと同じ計算で、8bitのアンチエイリアスの画像を作る。COLRv0の層をFreeTypeと同じ整数の計算でBGRAの画像に重ねる（`blend_layer`）。輪郭またはグレースケール画像から符号付き距離場（SDF）を生成できる。モノクロは1画素1ビットで描き、水平・垂直 LCD は Harmony と5タップフィルタに対応する |
| [`sofel-glyph-render`](../crates/sofel-glyph-render) | 1グリフを、FreeTypeと同じ灰色のビットマップか、カラーグリフ（COLRv0、COLRv1、SVG、カラーのビットマップ）の画像に描く。`sofel-render` と C ABI が共有し、wasm でも使える（[ADR 0087](adr/0087-glyph-render-crate.md)、[ADR 0095](adr/0095-glyph-render-math-and-colrv1.md)） |
| [`sofel-woff`](../crates/sofel-woff) | WOFF・WOFF2 の展開と、単一フェイスの sfnt の WOFF・WOFF2 への書き出し |
| [`sofel-container`](../crates/sofel-container) | 外側の包み（gzip、LZW、bzip2 と、WOFF、WOFF2）の、出力上限を指定した展開（[root ADR 0107](adr/0107-container-unwrapping-outside-sofel-font.md)） |
| [`sofel-validate`](../crates/sofel-validate) | 外側の包みの展開から対応全形式の検証とレイアウト損傷まとめを 1 関数で返す（[root ADR 0157](adr/0157-expose-font-validation-and-damage-summary.md)） |
| [`sofel-cli`](../crates/sofel-cli) | 小さな道具（`sofel-validate`、`sofel-render`、`sofel-paint`、`sofel-shape`、`sofel-subset`、`sofel-woff`）。包みの展開には `sofel-container` を呼ぶ |
| [`sofel-capi`](../crates/sofel-capi) | C ABI（ヘッダは [`sofel.h`](../crates/sofel-capi/include/sofel.h)、[ADR 0015](adr/0015-c-abi.md)）。`sofel-cli` にはテストでだけ依存する（[ADR 0087](adr/0087-glyph-render-crate.md)） |
| [`sofel-conformance`](../crates/sofel-conformance) | FreeTypeとHarfBuzzとの突き合わせのテスト（`cargo test` では走らない） |

サブセット化では、65,536グリフを超えるフォントのグリフを選んで小さい ID に振り直せる。GSUB の SingleSubst と GPOS の SinglePos では、形式3・4で記録された置換と位置調整を保持する。Coverage と ClassDef の形式3・4にも対応する。
BDF、PCF、FNT、FON は Rust API の `Font::from_bitmap` で開く。文字対応、送り幅、固定サイズの画像を同じ API で読める。

`sofel-validate` は PCF の構造を検査する。ディレクトリの破損はファイル内のフィールド位置を報告する。

CEF（Compact Embedded Font）は `BareCffFace::new` のフェイス番号 0 で開く。`sofel-render` でもグリフ番号や文字を指定して描画できる。

PFR（Portable Font Resource）は、Rust API の `Font::from_pfr` でフェイス番号を指定して開く。文字対応と送り幅を取得し、輪郭または指定サイズの埋め込みビットマップを取り出せる。`sofel-render` は PFR を通常入力として開き、グリフ番号または文字から PGM に描く。`sofel-validate` は PFR のフェイス構造とグリフプログラムの範囲を検査し、破損したフィールドの位置を報告する。

旧形式を含むフォントは、Rust の `FaceData::open` と `OpenedFace::as_face`、C の `sofel_face_create` から共通のフェイス操作で読める。どちらも展開済みのバイト列を受けとるので、gzip、LZW、bzip2、WOFF、WOFF2 で包まれたフォントは、先に Rust の `sofel_container::unwrap` か C の `sofel_container_unwrap` で展開する（[root ADR 0107](adr/0107-container-unwrapping-outside-sofel-font.md)）。グリフの送り幅とカーニングは指定した ppem における 26.6 ピクセルで返す。輪郭は `sofel-glyph-render::draw_face_outline`、画像は `sofel-glyph-render::render_face`、文字列は `sofel-shape::shape_face` で扱う（[root ADR 0100](adr/0100-common-face-api.md)）。

サブセットの Rust・C API では、プラットフォーム、エンコーディング、言語、名前 ID を指定して名前レコードを追加・置換できる。空文字列を指定するとそのレコードを削除する。

シェーピングのフォント関数を差し替えるときは、`sofel-shape::SubFont` で親からの継承と問い合わせ別の上書きを指定する。子の送り、原点、グリフの箱、輪郭は親子のスケールを換算する。合成太字と斜体はシェーピングと輪郭に反映する。`sofel-shape` コマンドでは、`ot` と `fallback` のどちらでも `--font-slant`、`--font-bold`、`--font-grade` を指定できる（[ADR 0063](adr/0063-font-functions-and-synthesis.md)）。

TrueType の単純グリフと複合グリフには、`Outlines::load_truetype_v35` で NORMAL、LIGHT、MONO、LCD、LCD_V のヒンティングターゲットを選べる。対応する命令を FreeType の v35 インタープリターに合わせて実行し、補正後の輪郭を `Scratch` に格納する（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。 `Outlines::load_truetype_v40` と C API の `sofel_outline_load_truetype_v40` は同じ5種類のターゲットで v40 の補正を適用し、輪郭と補正後の水平アドバンス（26.6 固定小数点）を返す。

`Outlines::load_with_hint` と C API の `sofel_outline_load_with_hint` はロード時にヒンティングなし、TrueType v35、TrueType v40、自動ヒンティングとターゲットを選ぶ。既定の自動ヒンティングは FreeType 2.15.0 の自動ヒンタを HarfBuzz なしの構成で移植したもので、Latin、CJK、Indic、dummy の書記体系をすべて扱う。多数のグリフを読むときは、フォントと位置ごとに `AutoHintCache` を作り、`Outlines::load_auto_hinted`（C では `sofel_autohint_cache_create` と `sofel_outline_load_auto_hinted`）に渡す。

`HintProperties` と `Outlines::load_auto_hinted_with_properties`（C では `sofel_hint_properties_default` と `sofel_outline_load_auto_hinted_with_properties`）は、自動ヒンタの stem の太らせ、x-height の引き上げ、fallback script、default script をロードごとに指定する。CFF/CFF2 の stem の太らせは `Outlines::load_with_hint_properties`（C では `sofel_outline_load_with_hint_properties`）で指定する。Type1 と CID の stem の太らせは Rust の `draw_type1_native_with_properties` と `draw_cid_native_with_properties`、CLI の `sofel hint --engine native --hint-property MODULE:NAME=VALUE` で指定する。C では、Type1、CID、素の CFF と CEF の設定を、共通フェイスの `sofel_face_outline_load_native` に渡す（[ADR 0086](adr/0086-hinting-module-properties.md)、[ADR 0110](adr/0110-hinted-loads-on-common-face.md)）。

Type1、CID、Type42、PFR、素の CFF 1 と CEF の自動ヒンティングは、[ADR 0100](adr/0100-common-face-api.md) の共通フェイスを `AutoHintCache::for_face` と `load_face_auto_hinted` に渡して読む。CLI では `sofel hint --engine auto` で試せる（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。C では、共通フェイスの `sofel_face_autohint_cache_create` と `sofel_face_outline_load_auto_hinted` で読む（[ADR 0110](adr/0110-hinted-loads-on-common-face.md)）。

LCD の画像を FreeType と画素まで合わせるには、`Rasterizer::render_harmony_placed`（C では `sofel_outline_render_harmony`）で描く（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。

GSUB からも style を割り当てる自動ヒンタは、`sofel hint --gsub --ppem P --glyph G FILE` で試せる。Rust では `sofel-shape` の `auto_hint_shaping_data` と `auto_hint_reverse_entries` の結果を `AutoHintCache::with_shaping_data` に渡す。C では `sofel_autohint_cache_create_with_gsub` でキャッシュを作り、`sofel_outline_load_auto_hinted` に渡す。`--gsub` を省くと cmap だけを使う既定の構成になる。default script や fallback script を変えるときは `sofel hint --hint-property`、Rust の `gsub_cache_with_properties`、C の `sofel_autohint_cache_create_with_gsub_properties` を使う（[ADR 0085](adr/0085-autofit-harfbuzz-configuration.md)、[ADR 0086](adr/0086-hinting-module-properties.md)）。

CFF と CFF2 のフォントでは、`load_with_hint` のネイティブ指定は FreeType の Adobe engine のヒンタ（stem のヒントマップ、hintmask と cntrmask、blue zone、FamilyBlues、em box の合成ヒント。stem の太らせは FreeType の既定と同じく行わない）で輪郭点と送り幅を FreeType に合わせる。CFF2 は軸位置でヒンティングする（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。

PFA・PFB の Type1 と CID キーの Type1 では、`draw_type1_native` と `draw_cid_native` が charstring を FreeType の Adobe 経路のスケールで描き、グリッドに合わせた水平アドバンスを返す。呼び出し側が 16.16 形式のサイズスケールとヒンティングターゲットを渡す。blue zone が空のとき、描画開始前に宣言した水平 stem は、単一なら（同じ stem の重複を含む）全ターゲットで画素境界に合わせ、異なる複数なら Adobe のヒントマップで y 座標を補正する。hstem3 の3本もこのマップで扱う。vstem3 を含む縦 stem だけなら x 座標を補正しない。Type1 と CID の BlueValues、OtherBlues、FamilyBlues、FamilyOtherBlues は指定した BlueScale・BlueShift・BlueFuzz・LanguageGroup で適用する。CID では選んだ Font DICT の値を使う。Type1 と CID のグリフに FontMatrix の拡大縮小、斜交、平行移動を適用する。Type1 は FontMatrix の縦倍率から units per em を求める。CIDMap に charstring がない CID は空の輪郭と送りを返す。水平 stem だけを `OtherSubr 3` で置き換える charstring は、置き換え後のヒントマップで描く。ほかの描画途中の stem の追加は既存のヒントマップを変えない。`sofel hint --engine native|none --ppem P --glyph G FILE` は Type1、CID、sfnt のロードエンジンを選び、各ターゲットの描画前スロットを表示する（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。

FreeTypeの合成操作には、`sofel-outline::Scratch` のスロット用の斜体と太字、`sofel-bitmap` の画素形式変換と太字を使う。ビットマップの太字では `embolden_bitmap_slot` が画像とスロットのメトリクス、配置を合わせて更新する。HarfBuzzに合わせた輪郭の命令は、glyfを `Scratch::hb_decompose`、CFFとCFF2を `HbExtents::cff_glyph_path` から得る。画像を含むカラーグリフの合成斜体は、`sofel-color::paint_recording_at_with_slant` が描画命令を変換で包む（[ADR 0063](adr/0063-font-functions-and-synthesis.md)）。

`sofel-validate` は CFF2 の FDSelect フォーマット4を互換性の警告として報告する。ほかにエラーがなければ検証は成功する（[ADR 0056](adr/0056-cff2-fdselect-format4-warning.md)）。CFF2 の Font DICT に長さ0・オフセット0の Private が明示されている場合は、空の辞書として受理する。Private の項目自体がない場合はエラーとする。

CFF の `random` は、描くたびに Private DICT の `initialRandomSeed` から始まるので、輪郭は読む順やスレッドに依らない。`sofel-validate` は、`random` を実行するグリフを値の区間でたどりなおし、`random` の値しだいで INDEX の外のサブルーチンを呼ぶ枝（`cff_random_subroutine_out_of_range`、Error）、確かめきれない枝（`cff_random_unchecked`、Warning）、FreeType が描けない 16.16 の番号や位置（`cff_random_operand_rejected`、Warning）を報告する（[ADR 0082](adr/0082-cff-random-interval-check.md)）。

### `sofel` で文字列を描く

リポジトリのルートで次のコマンドを実行すると、`sofel` をインストールできます。

```sh
cargo install --path crates/sofel-cli --bin sofel
sofel help
```

手元のアウトラインフォントを `font.ttf` に指定すると、一行の文字列を白地に黒の PGM 画像に書き出せます。
同じ見本を繰り返し使うときは UTF-8 のテキストファイルで渡せます。
カラーフォントでは `--color`（必要に応じて `--palette N`）を併用すると、乗算なし RGBA の PAM（`P7`、`RGB_ALPHA`）を標準出力に書き出せます（[ADR 0158](adr/0158-expose-bitmap-strike-and-text-image-apis.md)）。

```sh
sofel render --ppem 48 --text "office & affix" font.ttf > sample.pgm
sofel render --ppem 48 --text-file sample.txt font.ttf > sample.pgm
sofel render --ppem 48 --color --text "Hello 😀" color-font.ttf > sample.pam
```

合字の効果は `--features=-liga` を付けた画像と比較できます。
グリフ番号と配置は `sofel shape`、カラーグリフの描画命令は `sofel paint` で調べられます。
各操作の引数と使用例は `sofel help render` のように操作名を指定して表示します。

### `sofel-render`

BDF の固定サイズの画像は `--ppem`、`--char` または `--glyph` を指定して描ける。画素の深さは 1、2、4、8 bit で、PGM に変換する。BDF は 1 フェイスで、指定サイズのストライクがない場合と `--no-bitmap` を指定した場合は描画に失敗する（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。

PCF の固定サイズの 1 bit 画像も同じ引数で PGM に変換する。PCF は 1 フェイスで、指定サイズのストライクがない場合と `--no-bitmap` を指定した場合は描画に失敗する（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。

Windows FNT と NE・PE32 FON の固定サイズの 1 bit 画像も同じ引数で PGM に変換する。FNT は 1 フェイスで、FON のリソースは `--face` で選ぶ。指定サイズのストライクがない場合、幅0のグリフ、`--no-bitmap` を指定した場合は描画に失敗する（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。

素の CFF 1 の輪郭は `--face` でフェイスを選び、`--char` または `--glyph` で指定して PGM に描く。`sofel render --text` は同じフェイスの文字対応と送り幅を使って一行を描く。文字の対応には PostScript グリフ名を使う（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。
CID-keyed の素の CFF 1 と CEF は、`--glyph` に CID を指定して描画する。
素の CFF 1 と CEF のグリフは、`load_bare_cff_hinted` で FreeType の CFF ヒンタを通してロードでき、`sofel hint --engine native` でスロットを確かめられる（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。

可変フォントの輪郭には `--variations=wght=500` や `--named-instance=0` で位置を指定できる。既定以外の位置では埋め込みビットマップを使わず、輪郭を描く。

1グリフをヒンティングなしで描き、PGM（P5、白地に黒）を標準出力に書く（[ADR 0012](adr/0012-antialiased-rasterizer.md)）。FreeTypeの `FT_Render_Glyph` と同じ画像になる。そのppemの埋め込みビットマップがあれば、FreeTypeと同じく `--no-bitmap` が無いかぎりそれを書く（32bitはPAM。[ADR 0023](adr/0023-color-glyphs.md)）。`--color` では、COLRv0、輪郭でクリップした COLRv1 の線形・放射・扇形グラデーションと、矩形、円、パスを単色や線形・放射グラデーションで塗る OT-SVG のグリフをPAMで書く（[ADR 0072](adr/0072-color-gallery-acceptance.md)）。COLRv1 の単色やグラデーションは、グループを重ねる28種の合成モードで描く。COLRv0の色はFreeTypeの `FT_LOAD_COLOR` と同じで、`--palette N` でパレットを選ぶ。OT-SVG の描画では、文書で選んだグリフの図形とクリップパスを重ね、その範囲を `Painter` の単色またはグラデーションの塗り命令で描く。OT-SVG では同じ文書内の図形を `use` で再利用し、`clipPath` で塗る範囲を指定できる（[ADR 0074](adr/0074-svg-feature-conformance.md)）。

`sofel-outline::Outlines::load_with_hint` は輪郭だけを読み、SVG の文書を選ばない。SVG グリフの画像は `sofel-render --color` と `sofel-glyph-render::render_color` が読み、対象グリフの輪郭が壊れていても有効な SVG 文書を描く。

要求した ppem に一致するストライクがなくても、`--color` は sbix と CBDT の PNG を双線形補間して描く。`--no-bitmap` はこれらの画像を除く。

COLRv1 の矩形クリップは、回転・せん断・反転した場合にも変換後の四辺で切り抜く。

CLI のレイヤー選択と描画制御は独自実装で、画素合成には `sofel-raster` を使う（[ADR 0055](adr/0055-rewrite-cli-color-rendering.md)）。
描く関数は `sofel-glyph-render` にあり、C ABI の `sofel_render_glyph` と `sofel_render_color_glyph` も同じ関数を使う（[ADR 0087](adr/0087-glyph-render-crate.md)）。
カラーのグリフを続けて描くときは、`sofel_glyph_render::ColorScratch` を1つ作り、`render_color_with` に毎回渡す。COLRv1 の表の検証の結果と、クリップや PNG の展開の作業領域をグリフをまたいで使い回す。描く画素は渡さないときと同じである。C ABI では `sofel_color_scratch_create` で作った作業領域を `sofel_render_color_glyph_with` に渡す。別のフォントを、解放したフォントと同じ番地に読み込んで描く前には、`ColorScratch::clear`（C では `sofel_color_scratch_clear`）を呼ぶ（[root ADR 0165](adr/0165-reuse-color-rendering-work-area.md)）。
扇形のグラデーションの角度は `sofel_geom::float::atan2f` で求めるので、どのプラットフォームでも同じ画素になる（[ADR 0095](adr/0095-glyph-render-math-and-colrv1.md)）。

```sh
cargo run --release --bin sofel-render -- --ppem 48 --char U+0041 font.ttf > a.pgm
cargo run --release --bin sofel-render -- --ppem 48 --color --char U+1F600 emoji.ttf > a.pam
```

### `sofel-shape`

HarfBuzz 15.1.0の `hb-shape` と同じオプションと出力で文字列を形にする（[ADR 0020](adr/0020-shaping-foundation.md)）。文字列は行ごとに形にし、1行に1行を書く。ただし、グリフ名の制御文字は、端末を操作させず JSON を正しく保つために `\u001b` の形に置き換えて書く（[ADR 0183](adr/0183-escape-control-characters-in-glyph-names.md)）。シェーピングでは、読み取れるフォントヘッダーがない場合も 1 em を 1000 単位として置換と位置調整を行う。

GDEF のマーク集合は、プランの構築時に作った索引で調べる。索引に収まらない集合は元のフォントの表から引く（[ADR 0122](adr/0122-index-mark-filtering-sets.md)）。

```sh
cargo run --release --bin sofel-shape -- font.ttf 'Hello'
cargo run --release --bin sofel-shape -- --unicodes U+0041,U+0056 --ned --show-flags font.ttf
cargo run --release --bin sofel-shape -- --direction=ttb --features=vrt2 --output-format=json --text-file=ja.txt font.otf
cargo run --release --bin sofel-shape -- --variations=wght=700 --text=Hello variable.ttf
```

AAT の `morx` と旧 `mort` による非文脈置換、並べ替え、マークしたグリフと現在のグリフの文脈置換、挿入、合字に対応する。`feat` を持つフォントでは、指定した OpenType 機能を AAT のセレクターへ変換し、クラスタの範囲ごとに置換を選ぶ。`ltag` を持つフォントでは、指定言語に対応する `morx` の置換を選ぶ。AAT 置換を選ぶ文字体系では、専用の OT シェーパーを HarfBuzz の `dumber` に切り替える。`kerx` の形式 6 によるクラスカーニングと、旧 `kern` の形式 0〜3 に対応する。旧 `kern` では、グリフ対、状態機械、クラスによる位置調整にも対応する。
`--font-ptem` でポイントサイズを指定すると、`STAT` と `trak` を持つフォントではそのサイズに応じて字間を調整する。
`--variations` は軸のタグと設計座標を、`--named-instance` は0から数える名前つきインスタンスを指定する（[ADR 0027](adr/0027-variable-fonts.md)）。言語は `--language`、無ければ `--default-language` で、どちらも無ければ「言語なし」とする（`hb-shape` は `$LANG` を読む）。終了コードは、成功が0、フォントか文字列のファイルを読めないか `-o` のファイルを開けなければ1、使い方の誤りと解釈しないオプション（`--trace` など）が2、`--verify` の検査の失敗が3。オプションの一覧は `sofel-shape --help` で示す。

`hb-shape` の `--font-file`、`-o`、`-n`、`--verbose`、`--ft-load-flags`、`--batch`、`--version`、`--list-shapers`、`--list-font-funcs`、`--list-face-loaders` も受け付ける（[ADR 0190](adr/0190-sofel-shape-remaining-options.md)）。
`--batch` は、標準入力の各行を `;` で区切った引数として行ごとに形にし、出力をつなげて書く。
`--list-font-funcs` と `--list-face-loaders` は `ot` だけを書き、`--ft-load-flags` の値は使わない。

```sh
printf '%s\n' 'font.ttf;--unicodes;U+0041,U+0056' | cargo run --release --bin sofel-shape -- --batch
```

### `sofel-paint`

可変フォントの色の描画には、たとえば `--variations=wght=500` を指定する。`--named-instance=0` は先頭の名前つきインスタンスを選ぶ。FreeTypeの輪郭とラスタライズでは、FreeTypeが末尾に補った既定インスタンスの番号も指定できる。

カラーグリフの塗りの命令を、HarfBuzzの `test/api/test-paint.c` と同じ字下げのテキストで標準出力に書く（[ADR 0023](adr/0023-color-glyphs.md)）。数はCの `%.3g`、`--exact` では `f32` のビットの16進。カラーでないグリフは終了コード1。

```sh
cargo run --release --bin sofel-paint -- --palette 0 --foreground 000000ff --char U+1F600 emoji.ttf
```

### `sofel-subset`

HarfBuzzの `hb-subset` と同じオプションでサブセット化する（[ADR 0022](adr/0022-subsetting.md)）。出力は `hb-subset` 15.1.0とバイト単位で一致させる。 Source Serif の `wght=200:400` の照合では、HarfBuzz の VarData の並べ替えによる差を扱う（[調査記録](research/2026-12-04-source-serif-varstore-order.md)）。部分インスタンス化で、従来の FeatureVariations レコードが残らず、残る lookup variation レコードがすべて既定の lookup だけを選ぶ場合は、FeatureVariations を省く（[ADR 0117](adr/0117-omit-redundant-lookup-variation-records.md)）。HarfBuzz もサブセット化に失敗する入力は、誤りとなる（一覧は `crates/sofel-subset/unsupported.tsv`、[ADR 0109](adr/0109-subset-remaining-unsupported.md)）。壊れた表も誤りとなる。`--variations` は、すべての軸を既定の値に固定する指定（`*=drop`、各軸の `drop` か既定の値）と、上記の条件を満たす部分軸固定を受け付ける。`--preprocess` はフォントを前処理してから計画を作る。前処理つきの出力か誤りは、前処理なしと同じである。HarfBuzz が前処理の有無で違う出力を書く入力では、`hb-subset --preprocess` の出力と一致しない（[ADR 0111](adr/0111-subset-preprocess-invariance-and-varc-record-mismatch.md)）。`--glyphs` はグリフ名（postとCFFの名前、`gidDDD`、`uniXXXX`）で指定し、`--gids` などとはコマンドラインの順に働く。
軸を固定せずにサブセット化した出力は、残したグリフの輪郭と送り幅を、既定・最小・最大の軸位置で元のフォントと照合する。検査では `.notdef` の輪郭を残すフラグを指定し、全グリフと偶数のグリフIDを選ぶ。
全軸を既定値に固定すると、BASE のベースライン座標を保ち、変化量の表とその参照を除く。
軸を固定しない場合も、BASE の座標に VariationIndex の参照がなければ、使われない変化量の表を除く。
適合テストで出力が違えば、表ごとに最初の差の位置を示す。片方だけにある表は、どちらに欠けているかも示す。

TrueType の全軸を固定するときは、`--drop-tables+=glyf` で輪郭の表を出力から除ける。メトリクスの変化量を加えた値が表に収まらず HarfBuzz も出力を拒む場合は `Unsupported` を返す。

CFF2 の全軸を指定した値に固定すると、輪郭と横・縦のメトリクスに変化量を反映する。一部の軸だけを固定する場合と軸の範囲を狭める場合は、残る範囲に合わせて輪郭と Private DICT の変化量を書き直す。`--downgrade-cff2` を併用すると、固定した位置の CFF を書き出す。可変 COLR を併せ持つ場合は、同じ軸指定を色の描画にも適用する（[ADR 0061](adr/0061-subset-axis-instancing.md)）。

軸を固定しない CFF2 は `--desubroutinize` を指定するとサブセット化できる。指定しない場合は、残すグリフがサブルーチンを呼ばなければ未使用のサブルーチンを除き、呼ぶ場合は即値の番号で呼ぶ global/local のサブルーチンを必要な分だけ残して番号を詰める。`blend`、`vsindex` と VariationStore を残す。ヒントを保持する場合は `hintmask` と `cntrmask` のデータバイトを解釈器に従って読み飛ばす。`--no-hinting` では、残すグリフとサブルーチンからヒント命令、マスク、関連する数値と `blend` の引数、`dotsection` を除く。描画開始後の stem と、引数が空のマスクも対象とする。引数が呼び出し元にあるときは、その引数も除く。除去後に空になるサブルーチンは、入れ子の呼び出しも含めて呼び出しごと除く。`vsindex` はヒントの位置に応じて移し、描画に必要なものを残す。同じサブルーチンのマスク長が呼び出しごとに異なるときも、ヒントを保持し、最初の解析で記録した call の位置から再採番する。ヒントを除くときも、最初の呼び出しで読んだマスク長と call の位置を使う。

```sh
sofel-subset --font-file=Roboto.ttf --unicodes=41-5A -o out.ttf
```

フォントを読むコマンド（`sofel-shape`、`sofel-render`、`sofel-paint`、`sofel-subset`、`sofel-validate`）は WOFF 1.0、gzip、UNIX compress（LZW）、bzip2で包んだ入力を署名から識別する。`sofel-woff --format woff2` が書き出す単一フェイスの WOFF2 も読み込める。複数フェイスを格納した WOFF2 コレクション、圧縮 Brotli ブロックを使った WOFF2 や、glyf・loca または hmtx を変換した入力にも対応する。[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)

`sofel-render` は Type 1 の PFA と PFB を `--glyph` またはグリフ名から導いた Unicode の `--char` で開き、対応済みの輪郭命令を PGM に描く。`sofel render --text` でも同じ輪郭を描く（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。

`sofel-render` は CID-keyed Type 1 のファイルを `--glyph` で直接開き、対応済みの Type 1 輪郭命令と Font DICT の `FontMatrix` を適用して PGM に描く。CID ファイルに Unicode cmap はないため、`--char` は受け付けない（[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。
`sofel-validate` は CIDMap とサブルーチンマップの切り詰め、ヘッダの不正な値、16進データの無効なバイトについてファイル内の位置を報告する。

Type 1 の PFA と PFB も検証できる。PFA の暗号化データに無効な16進文字があればその位置を、PFB のセクションが途中で切れていれば最初の欠落位置を表示する。

BDF の検証では、壊れた行の先頭位置を表示する。ビットマップ行が途中で欠落した場合はファイル末尾の位置を表示する。

Type 42 も `sofel-validate` で検証できる。`/sfnts` の16進文字列に無効な文字があれば、その文字のファイル内の位置を報告する。
Windows の FNT と FON も検証できる。複数のフェイスを含む FON では、診断にフェイス番号が付く。

### `sofel-woff`

単一フェイスの TrueType、CFF、CFF2 を Web 配布用に変換する。入力と出力にはファイル名か `-`（標準入力・標準出力）を指定する。[ADR 0070](adr/0070-webfont-encoding.md)

```sh
sofel-woff --format woff font.ttf -o font.woff
sofel-subset --font-file=font.ttf --unicodes=41-5A -o - | sofel-woff --format woff2 - -o subset.woff2
```

### `sofel info`

フェイス名と版、埋め込みライセンス、埋め込みフラグ、OpenType 機能をフォントから読み出す。
TTC・OTC は既定で全フェイスを表示する。
Rust では `sofel_font::inspect::FontInspection` から同じ情報を取得できる。[フォント情報の検査](specifications/fonts.md#フォント情報の検査)

```sh
sofel info font.otf
sofel info --json --face-index 0 font.ttc
```

### `sofel-validate`

sfnt、TTC/OTC、dfont の各表、素の CFF 1、CEF、PCF、PFR を検証する（[ADR 0008](adr/0008-validate-command-and-freetype-comparison.md)、[ADR 0058](adr/0058-dfont-face-selection.md)、[ADR 0065](adr/0065-legacy-faces-and-webfonts.md)）。誤りを1件1行で出し、`--json` ではJSON Linesで出す。

```sh
cargo run --release --bin sofel-validate -- font.ttf
cargo run --release --bin sofel-validate -- --json font.ttf
```

GSUB、GPOS、GDEF に破損があると、その表をシェーピングで無視する場合は警告を出す。元の表を検査して、フェイス、表タグ、バイト位置ごとに破損を数える。参照先を検査できなかった場合は、確認できた件数を下限として示し、未検査の理由を添える（[ADR 0059](adr/0059-layout-sanitizer-diagnostics.md)）。

終了コードは、`Error` が無ければ0、あれば1、使い方の誤りか読めないファイルがあれば2。出力の形とJSONのキーは `sofel-validate --help` で示す。

## 開発

CI は、用途を確認して `ci/documentation-only.rules` の `document` に登録した文書だけの変更では、ビルドとテストを省く（[ADR 0032](adr/0032-documentation-only-ci.md)、[ADR 0034](adr/0034-ci-document-input-classification.md)）。
現在は `docs/` 以下とリポジトリ直下の README、CONTRIBUTING の名前を登録し、テスト入力の `docs/ci-fixtures/input.txt` は `input` に登録している。
入力に一致するパス、未知のパス、規則自体の変更があれば通常の CI を実行する。
新たに文書をビルドやテストの入力にする際は、同じ変更で `input` 規則を追加する。

文書だけの変更でも、文書の検査と ADR、監査、計測記録の保護は実行する。
通常のCIでは、LinuxとmacOSで生成器の検査を、適合テストと並列に実行する（[ADR 0039](adr/0039-generator-ci-parallelism.md)）。
適合テストは、プルリクエストでは Linux だけで 4 つのジョブ（長い 3 つのテストの実行ファイルのテストを分けた 2 つ、残りのテスト、追加の検査）に分けて実行し、main への push では macOS の 2 つのジョブ（長い 3 つの実行ファイルと、残り）も実行する（[ADR 0199](adr/0199-linux-only-conformance-on-pull-requests.md)）。
`ci-result` は、判定と保護、および全ジョブの結果を確認する。

クローン後、gitのhookを有効化する。コミット済みのADRは [adr-guard](https://github.com/tett23/adr-guard) で保護しており、手元に adr-guard の v0.14.0 以降が要る（[ADR 0207](adr/0207-update-adr-guard-to-v0.14.0.md)）。
ADRのステータスの行は新形式（`Status: <トークン>`）で書き、新しいADRは `Status: proposed` でコミットする。採択は、後のコミットでステータスを `accepted` か `accepted-pending` に変えて記録する。

```sh
git config core.hooksPath .githooks
```

設計判断は `docs/adr/` にADRとして記録する。
ADR 番号を含むテスト名は、条件番号とその参照先を `sh scripts/check-test-names.sh` で検査する（[ADR 0089](adr/0089-invariant-numbers-and-test-names.md)、[ADR 0099](adr/0099-test-name-reference-exceptions.md)）。
条件番号を決められない既存テストは [除外一覧](../scripts/test-name-exceptions.tsv) にパス、テスト名、理由を記録し、名前の検査だけを除く。
この検査は文書だけの変更でも CI で実行する。

ツールチェーンは `rust-toolchain.toml` で固定している。テストは次のとおり走らせる。

```sh
cargo test
cargo clippy --workspace --all-targets -- -D warnings
sh scripts/check-deps.sh   # クレートの依存が ADR 0003 の表に沿い、例外のクレートのほかが unsafe を禁じ、統合テストの unsafe が確保を数えるアロケータに限られ、確保しないクレートとディレクトリが確保しないか（jq が要る）
sh scripts/run-tests.sh    # シェルのスクリプトのテスト
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p sofel-geom -p sofel-unicode -p sofel-read -p sofel-font -p sofel-write -p sofel-subset -p sofel-outline -p sofel-bitmap -p sofel-color -p sofel-raster -p sofel-glyph-render -p sofel-cli -p sofel-capi
```

C API でテキスト形式や JSON のグリフ列を読み込んだバッファは、パースエラーの後も、クリアすれば元の設定で再利用できる（[ADR 0053](adr/0053-preserve-buffer-settings-after-glyph-deserialization.md)）。

C ABI（[ADR 0015](adr/0015-c-abi.md)）のテストには、Cのコンパイラと `nm` と jq が要る。Cのテストの期待値 `crates/sofel-capi/tests/c/fixture.h`、`fixture_shape.h`、`fixture_subset.h` はRustのAPIから作り、`cargo test` が最新であることを確かめる（`SOFEL_UPDATE_FIXTURE=1 cargo test -p sofel-capi --test fixture` で書きなおす）。シェーピングとGolemのサブセット化のCのテスト（[ADR 0020](adr/0020-shaping-foundation.md)、[ADR 0022](adr/0022-subsetting.md)）はテストのデータのフォントを読み（場所は `SOFEL_TESTDATA`、既定は `target/testdata`）、データが無ければ飛ばす。`SOFEL_REQUIRE_TESTDATA=1` で飛ばさずに失敗させる。

```sh
sh scripts/test-capi.sh        # ネイティブで走らせ、公開のシンボルとヘッダの一致も確かめる
sh scripts/test-capi.sh tsan   # ThreadSanitizer
sh scripts/test-capi.sh asan   # AddressSanitizer
sh scripts/test-capi.sh wasm   # wasi-sdk で wasm32-wasip1 にビルドし、wasmtime で走らせる
sh scripts/check-capi.sh       # ライブラリの公開の関数がすべてC ABIにあるか、除外の理由があるか
```

GHCのwasmのツールチェーン（Golemと同じもの）でC ABIをリンクして走らせる確かめ（[ADR 0105](adr/0105-ghc-wasm-link-check.md)）は、x86-64のLinuxだけで動き、CIでは `crates/sofel-capi/` などを変えたプルリクエストと `main` へのpushのときに走る。手元では次のとおり走らせる。

```sh
sh tools/ghc-wasm-link/fetch.sh   # ツールチェーンを target/ghc-wasm に入れる
sh tools/ghc-wasm-link/run.sh     # リンクし、wasmtime で走らせ、出力を expected.txt と比べる
SOFEL_REQUIRE_GHC_WASM=1 sh scripts/tests/test-adr0105-i1-i2-ghc-wasm-link.sh
```

ライブラリのクレートは公開の項目すべてにrustdocを書く（`#![warn(missing_docs)]`）。使い方の手引きは [docs/api.md](api.md)。

FreeTypeとの突き合わせ（[ADR 0005](adr/0005-conformance-tests.md)、[0008](adr/0008-validate-command-and-freetype-comparison.md)）には、固定したコミットのHarfBuzzとFreeTypeの取得と、`ft-dump` のビルド（Cのコンパイラが要る）が要る。Vertical_Orientationの照合には、`scripts/fetch-ucd.sh` で取得したUCDのファイルが要る。HarfBuzzとのメトリクスとUnicodeの文字の性質の突き合わせ（[ADR 0016](adr/0016-font-and-vertical-metrics.md)、[ADR 0019](adr/0019-unicode-character-data.md)）、丸めの突き合わせ（[ADR 0026](adr/0026-harfbuzz-rounding.md)）には、HarfBuzzの `src/harfbuzz.cc` を取りこんだ `hb-dump` のビルド（C++のコンパイラが要る）が要る。期待する失敗は `conformance/expected-failures-freetype.txt`、`conformance/expected-failures-otvalid.txt`（[ADR 0020](adr/0020-shaping-foundation.md) のotvalidとの照合）、`conformance/expected-failures-harfbuzz.txt` と `conformance/expected-failures-serialize.txt`（[ADR 0020](adr/0020-shaping-foundation.md) の直列化の照合）に理由を添えて書く。
シェーピングの適合テスト（HarfBuzzの `test/shape` のすべての行と、`hb-dump --shape`、`--shape-random`、`--layout-map` との突き合わせ。[ADR 0020](adr/0020-shaping-foundation.md)）の期待する失敗は、`conformance/expected-failures.txt`、`expected-failures-shape-pairs.txt`、`expected-failures-shape-random.txt`、`expected-failures-layout-map.txt` に、分類（`shaper:<名前>`、`variations`、`aat`、`synthetic`、`cff`、`color`、`out-of-scope:<名前>`）を1つずつ添えて書く。テストは分類がフォントと計画に合うことも確かめる。`--font-ptem` 単独の `trak` は `aat` とし、`variations` に含めない（[ADR 0028](adr/0028-ptem-is-not-opsz.md)）。`SOFEL_SHAPE_VERBOSE=1` で違いを、`SOFEL_SHAPE_SUGGEST=1` で一覧に無い失敗の分類の候補を出す。
シェーピングの適合テストでは、dfont と破損したレイアウト表の固定ケースが HarfBuzz と一致する（[ADR 0058](adr/0058-dfont-face-selection.md)、[ADR 0059](adr/0059-layout-sanitizer-diagnostics.md)）。残る期待失敗は `conformance/expected-failures.txt` に理由とともに記す。

追加フォントの適合テスト（[ADR 0031](adr/0031-diverse-font-corpus.md)）は、OFL 1.1またはApache-2.0の13ファイルを固定し、TTCを含む57フェイスを調べる。バイナリはリポジトリに含めず、`fonts.lock` のSHA-256とバイト数で取得する。各フォントの取得元、著作権表示とライセンス全文は [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) に記録する。`conformance/fonts.tsv` はファイル、ライセンス、検証する機能を結び、`conformance/font-cases.tsv` は可変フォントの各軸の最小・最大を含むシェーピングの入力と座標を固定する。機能がまだ実装されていないケースの理由は `conformance/expected-failures-extra-fonts.txt` にケースIDごとに記す。非既定座標のメトリクスと輪郭は、Arabic、Source Serif、Amstelvarの代表10ケースで実際の位置を渡し、固定版HarfBuzzとFreeTypeにそれぞれ照合する。`conformance/expected-failures-extra-variation.txt` は、この照合の期待失敗を記す。既定座標の一致と区別する。

旧形式の適合テスト（[root ADR 0090](adr/0090-legacy-format-conformance-fonts.md)）では、Spleen 2.3.0 の6形式と cmr10 の PFB、PFM、AFM を同じ一覧から取得する。固定版 FreeType と文字対応、画像、輪郭、カーニングを照合し、現在の期待失敗は0件である。Linux の CI は Brotli を有効にした ft-dump で WOFF2 の表も照合する。

```sh
sh scripts/fetch-fonts.sh
SOFEL_FONTS_OFFLINE=1 sh scripts/fetch-fonts.sh  # キャッシュとライセンスを再検証する
cargo test --release -p sofel-conformance --test extra_registry --test extra_structure --test extra_cmap --test extra_metrics --test extra_outline --test extra_shape --test extra_color --test extra_variation
```

追加テストの固定した参照値は、固定版のFreeTypeとHarfBuzzから生成したテキストである。nativeでは `ft-dump` と `hb-dump` をビルドして参照値を再生成し、wasmでは同じテキストと照合する。フォントやライセンスが一つでも欠ければテストは失敗する。

サブセット化の適合テスト（HarfBuzzの `test/subset` の1123件。[ADR 0022](adr/0022-subsetting.md)）の期待する失敗は、`conformance/expected-failures-subset.txt` に理由（`stage:<段階>`、`deferred:instance`、`deferred:iup`、HarfBuzzの `meson.build` が外していて期待するファイルの無い組の `upstream:disabled`）を添えて書く。各組は `run-tests.py` と同じく前処理の有無で2回走らせ、前処理を使う回の識別子の末尾には `+prepared` を付ける（期待する失敗の理由は前処理の無い回と同じ）。再配置は、固定の種から作ったオブジェクトのグラフ（任意のグラフと、分割や拡張への昇格が要るGSUBとGPOSの表）を `hb-dump --repack` と突き合わせ、出力のバイト列（長さとハッシュ）か失敗の別が一致することを確かめる（`harfbuzz_repack`）。期待する出力の無い組（全フォントでのGolemの使い方とその前処理つき、グリフ名での指定、`repack_tests`）は `hb-dump --subset` の出力と比べ（`harfbuzz_subset_hb`）、期待する失敗は `conformance/expected-failures-subset-hb.txt` に書く。前処理つきの組は、前処理なしの sofel の出力と等しいことも確かめる（[ADR 0111](adr/0111-subset-preprocess-invariance-and-varc-record-mismatch.md)）。`harfbuzz_subset` は `hb-dump` も `ft-dump` も要らず、`wasm32-wasip1` でも走る。

```sh
sh scripts/fetch-testdata.sh
sh scripts/fetch-ucd.sh
sh tools/ft-dump/build.sh
sh tools/hb-dump/build.sh
cargo test --release -p sofel-conformance
```

ラスタの適合テストはFreeTypeの出力をグリフごとに比較する。参照出力の全文や成功した全グリフの識別子は保持しない（[ADR 0037](adr/0037-stream-raster-reference.md)）。
輪郭の適合テストもグリフごとの比較を共用し、命令、overlap、制御箱を照合する（[ADR 0040](adr/0040-stream-outline-reference.md)）。

適合テストを最大2本の実行ファイルで並列に走らせるには、`sh scripts/test-conformance.sh 2` を使う（`jq` が必要。[ADR 0033](adr/0033-ci-latency-and-ligature-iteration.md)）。
第1引数を `1` にすると直列で走る。第2引数の既定値 `cargo` では Cargo が返した順で起動し、`priority` を指定すると、長い適合テストを先に起動する（[root ADR 0121](adr/0121-start-long-conformance-tests-first.md)）。
計測用の HarfBuzz は、元の include の順序を保った最大4個の翻訳単位に分け、native と wasm のビルドを並行したままコンパイラのメモリ使用量を抑える（[ADR 0038](adr/0038-partition-benchmark-harfbuzz-units.md)）。
CI の比較工程は macOS で `2 priority`、Linux で `2 cargo` を指定する。[同一ランナーでの計測](benchmarks/2026-12-05-conformance-queue-orders.md)
参照ツールと計測用の C ライブラリは入力とツールチェーンが一致する場合にキャッシュから復元する。
直列化の適合テストは、入力を一行ずつ書き、HarfBuzz の参照出力も一行ずつ比較して、全文の重複保持を避ける（[ADR 0035](adr/0035-stream-serialization-reference-output.md)）。
カラーグリフの適合テストはHarfBuzzの塗りをグリフごとに読み、各本文を比較する（[ADR 0043](adr/0043-stream-harfbuzz-paint-records.md)）。
SVG の機能別の検査は `sh scripts/test-svg-conformance.sh` で実行する。ギャラリーを生成して入力と出力の全31ケースを表示し、失敗や未実行の観測が残っていれば終了コード 1 を返す（[ADR 0074](adr/0074-svg-feature-conformance.md)）。
シェーピングの適合テストではフォントと文章の組ごとに一致行の数を集計し、不一致行の詳細をカテゴリ判定に使う（[ADR 0041](adr/0041-compact-shape-comparison-results.md)）。
テストと結果の照合は、キャッシュがある場合も実行する。
CI の参照ツールのビルド、適合テストと計測用 C ビルドは、子プロセスを含む合計 RSS の最大観測値をログへ書く。

Unicodeの文字の表（`crates/sofel-unicode/src/tables.rs`、`crates/sofel-font/src/tables/arabic_pua.rs` と、シェーパーの分類の表 `crates/sofel-shape/src/tables/` の `indic.rs`、`use_.rs`、`arabic.rs`、`vowel_constraints.rs`）は生成してコミットする（[ADR 0019](adr/0019-unicode-character-data.md)）。`scripts/fetch-ucd.sh` が `ucd.lock` のUCDのファイルを `target/ucd/` に取得してSHA-256を確かめ、`tools/gen-unicode/` が表を書く。アラビア文字の私用領域の表と、シェーパーの表のHarfBuzzの入力（Microsoftの `src/ms-use/` と状態機械の番号）は、`scripts/fetch-testdata.sh` で取得したHarfBuzzのファイルから読む。CIは作りなおした表とコミットしたものの一致を確かめる。

```sh
sh scripts/fetch-ucd.sh
sh scripts/fetch-testdata.sh
cargo run --release --manifest-path tools/gen-unicode/Cargo.toml
cargo test --manifest-path tools/gen-unicode/Cargo.toml
```

`sofel-shape` の言語のタグの表（`crates/sofel-shape/src/tag_table.rs`）は、`scripts/fetch-testdata.sh` で取得したHarfBuzzの `src/hb-ot-tag-table.hh` から `tools/gen-ot-tag/` が書き、コミットする（[ADR 0020](adr/0020-shaping-foundation.md)）。CIは作りなおした表とコミットしたものの一致を確かめる。

```sh
sh scripts/fetch-testdata.sh
cargo run --release --manifest-path tools/gen-ot-tag/Cargo.toml
cargo test --manifest-path tools/gen-ot-tag/Cargo.toml
```

`sofel-shape` の音節の状態機械の表（`crates/sofel-shape/src/tables/machine_*.rs`）は、HarfBuzzの `*-machine.rl` から写した文法（`tools/gen-machine/grammars/`）から `tools/gen-machine/` が書き、コミットする（[ADR 0024](adr/0024-complex-shapers.md)）。CIは作りなおした表とコミットしたものの一致を確かめる。

```sh
cargo run --release --manifest-path tools/gen-machine/Cargo.toml
cargo test --manifest-path tools/gen-machine/Cargo.toml
```

wasmでは、`wasm32-unknown-unknown` へのビルドと、`wasm32-wasip1` での単体テストを確かめる（[ADR 0004](adr/0004-wasm-and-no-std.md)）。単体テストには [wasmtime](https://wasmtime.dev/) が要る。

```sh
cargo build --release --target wasm32-unknown-unknown -p sofel-read -p sofel-geom -p sofel-unicode -p sofel-font -p sofel-write -p sofel-subset -p sofel-outline -p sofel-bitmap -p sofel-color -p sofel-raster -p sofel-shape -p sofel-vector -p sofel-gpu -p sofel-inflate -p sofel-brotli -p sofel-png -p sofel-svg -p sofel-type1 -p sofel-woff -p sofel-container -p sofel-validate -p sofel-bitmapfont -p sofel-lzw -p sofel-bzip2 -p sofel-pfr -p sofel-glyph-render -p sofel-capi
CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime cargo test --target wasm32-wasip1 -p sofel-read -p sofel-geom -p sofel-unicode -p sofel-font -p sofel-write -p sofel-subset -p sofel-outline -p sofel-bitmap -p sofel-color -p sofel-raster -p sofel-shape -p sofel-vector -p sofel-gpu -p sofel-inflate -p sofel-brotli -p sofel-png -p sofel-svg -p sofel-type1 -p sofel-woff -p sofel-validate -p sofel-bitmapfont -p sofel-lzw -p sofel-bzip2 -p sofel-pfr -p sofel-glyph-render
# サブセット化の適合テストをwasmで（リポジトリと target/testdata が見えるように）
CARGO_TARGET_WASM32_WASIP1_RUNNER="wasmtime --dir=$PWD::$PWD" cargo test --release --target wasm32-wasip1 -p sofel-conformance --test harfbuzz_subset
```

Roboto と Comfortaa のラスタライズについて、12、24、48、96 ppem で全グリフを FreeType と比較した[照合記録](benchmarks/2026-11-11-unexcluded-phantom-point-check.md)がある。

性能の計測（[ADR 0013](adr/0013-benchmark-harness.md)）は、ワークスペースの外の `bench/` で行う。テストのデータの取得のあと、FreeTypeとHarfBuzzを静的ライブラリにビルドする（C++のコンパイラが要る。wasmでは `bench/fetch-wasi-sdk.sh` がwasi-sdkを取得する）。`--once` は各項目を1回だけ走らせ、結果の照合だけを行う。シェーピングの項目（[ADR 0020](adr/0020-shaping-foundation.md)）は、計測の前に全行の結果をHarfBuzzと比べる。サブセット化の項目（[ADR 0022](adr/0022-subsetting.md)）は、計測の前に出力のバイト列のハッシュをHarfBuzzと比べる。記録は `docs/benchmarks/` に置く。

SourceSerifVariable-Romanの `wght=500` でのシェーピングは `--filter 'shaping react-dom.txt wght=500'` で選ぶ。全行の照合とnative・wasmの測定値は [可変位置のシェーピング計測](benchmarks/2026-11-11-variable-shaping.md) に記録した。

可変フォントの変化量は `--filter 'item delta'` で計れる。HVAR の係数を再利用できる場合と計算し直す場合、および既定位置の MVAR を個別に表示する。

HarfBuzz と同じ文字数でサブセット化を計るには、計測の引数に `--filter 'subset unicode range'` を渡す。静的フォント7個について、既定の設定とグリフIDを保つ設定の両方を計る。

追加フォントは `--filter extra` で選べる。cmap・advanceに加え、輪郭、縦advance、MATH定数、カラー形式、シェーピングの代表ケースを比較する（[ADR 0031](adr/0031-diverse-font-corpus.md)）。条件と計測値は [追加フォントの役割別計測](benchmarks/2026-11-11-extra-font-roles.md) に記す。

```sh
sh bench/build-c.sh
cargo run --release --manifest-path bench/Cargo.toml            # Markdownの表を書く
sh bench/build-c.sh wasm32-wasip1
cargo build --release --manifest-path bench/Cargo.toml --target wasm32-wasip1
wasmtime run -W exceptions=y --dir target/testdata bench/target/wasm32-wasip1/release/sofel-bench.wasm
```

手元の機械の負荷に左右されない記録は、CI で取る（[ADR 0080](adr/0080-ci-benchmark-records.md)）。GitHub の Actions の画面か `gh` で、ワークフロー「Benchmark records」を主題を付けて起動する。終わったら artifact を取り、ファイルを変えずに `docs/benchmarks/` に置いてプルリクエストにする。`gh run download` は artifact ごとにディレクトリを作るので、中の記録を移す。

```sh
gh workflow run bench.yml -f subject=stage2-rerun
gh run download <実行の ID> --pattern 'bench-record-*' --dir "$TMPDIR/records"
mv "$TMPDIR"/records/bench-record-*/*.md docs/benchmarks/
```

ファジングには、nightlyのツールチェーンと [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) が要る。CI は `fuzz/nightly.txt` に書いた日付の nightly と、cargo-fuzz 0.13.2 を使う（[ADR 0178](adr/0178-pin-ci-tools-and-ignore-agent-files.md)）。対象は `fuzz/fuzz_targets/` の39個で、次のものを受け持つ。

- 表の読み取りと検証器：`cmap`、`metrics`、`os2`、`name`、`post`、`vorg`、`base`、`math`、`gdef`、`gsub`、`gpos`、`cff`、`gvar`、`variation_store`、`feature_variations`、`location`。
- ファイル全体と輪郭：`font`、`outline`（輪郭、ラスタライズ、ストローク、`sofel-glyph-render` の描画）。
- シェーピング、直列化、部分集合、再配置：`shape`、`deserialize`、`subset`（サブセットの輪郭と送り幅を元のフォントと比べる往復の検査を含む）、`repack`。
- 表の書き直し：`rebuild`（表の目録の表を `build_sfnt` で書き直し、読み直して比べる。種は `font` と同じ）（[ADR 0206](adr/0206-fuzz-round-trip-checks.md)）。
- ほかの形式の検証器とコンテナ：`type1_validators`、`bitmap_validators`、`container`。
- ヒンティングと PostScript 系のフェイス：`hint`（TrueType の v40、v35、mono、自動ヒンタ、CFF のヒンタ）、`type1`（PFA、PFB、CID、Type 42）、`pfr`（[ADR 0177](adr/0177-fuzz-targets-for-untrusted-paths.md)）。
- ビットマップとカラー：`bitmap_face`（BDF、PCF、FNT）、`bitmap`（sbix、CBDT、EBDT）、`color`（COLR）、`png`（`decode` に加え、`decode_rgba` と `decode_for_paint`。[ADR 0203](adr/0203-fuzz-uncovered-entry-points.md)）、`svg`（[ADR 0177](adr/0177-fuzz-targets-for-untrusted-paths.md)）。
- 共通のフェイスの入口：`face`（`FaceData` で開いた sfnt、Type 1、ビットマップなどの面を `render_face` と `draw_face_outline` で描く。[ADR 0184](adr/0184-fuzz-limits-seeds-and-dictionaries.md)）。
- 直接は届かなかった入口：`validate`（`sofel_validate::validate_with_limit` でコンテナの展開から全形式の検証まで。種は `face` と同じ）、`cvar`（`apply_cvar_hb`）、`attach`（Type 1 のフェイスに付ける AFM と PFM）、`text`（軸の設定、軸の範囲、用字系のタグ、コマンドラインの引数の解析）（[ADR 0203](adr/0203-fuzz-uncovered-entry-points.md)）。

`hint` と `type1` は、まだ実装していない [ADR 0175](adr/0175-bound-autohint-cmap-mappings.md) の実装の後に CI に加える（[ADR 0177](adr/0177-fuzz-targets-for-untrusted-paths.md)）。それまでは、手元でだけ動かす。

対象は、手元でも CI でも `fuzz/run.sh [--seeds] <対象> <秒>` で動かす（[ADR 0184](adr/0184-fuzz-limits-seeds-and-dictionaries.md)、[ADR 0186](adr/0186-fuzz-default-rss-limit-and-per-change-artifacts.md)）。このスクリプトは、すべての対象に同じ資源の上限（`-timeout=10`、`-rss_limit_mb=2048`、`-malloc_limit_mb=256`、`-max_len=20000`）と、対象ごとの `fuzz/dict/` の辞書を渡す。新しい入力は `fuzz/corpus/<対象>` に、失敗した入力は `fuzz/artifacts/<対象>` に書く。どちらのディレクトリもリポジトリに足さない。CI では、変更ごとの実行でも定期の実行でも、失敗した入力を成果物 `fuzz-artifacts-<対象>` に残す。

`--seeds` を付けると、`target/testdata` の HarfBuzz の試験用のフォントと `crates/sofel-bitmapfont/tests/data` を、種の入力（libFuzzer が変異の元にする初めの入力）として読む。種の入力を読む対象は、`font`、`outline`、`hint`、`color`、`bitmap`、`bitmap_validators`、`bitmap_face`、`face`、`validate`、`rebuild` である。`target/testdata` は、先に `sh scripts/fetch-testdata.sh` で取得しておく。`SOFEL_TESTDATA` を設定すると、`target/testdata` の代わりにそのディレクトリを読む。種のディレクトリが無ければ、スクリプトは誤りで終わる。

```sh
sh fuzz/run.sh cmap 60
sh scripts/fetch-testdata.sh
sh fuzz/run.sh --seeds outline 600
```

サブセット化とシェイピングを HarfBuzz と比べる差分 fuzz は、`fuzz-hb/` の `diff_subset` と `diff_shape` の二つの対象である（[ADR 0205](adr/0205-differential-fuzz-against-harfbuzz.md)）。先に `sh fuzz-hb/build-c.sh` で、`target/testdata/harfbuzz` の HarfBuzz を `target/fuzz-hb-c/` にビルドする。対象は `fuzz-hb/run.sh [--seeds] <対象> <秒>` で動かす。資源の上限は `fuzz/run.sh` と同じで、辞書は `fuzz/dict/sfnt.dict` である。`--seeds` を付けると、`fuzz-hb/build-seeds.sh` が HarfBuzz の試験用のフォントに前置きを付けた種を `fuzz-hb/seeds/<対象>/` に作って渡す。新しい入力は `fuzz-hb/corpus/<対象>` に、失敗した入力は `fuzz-hb/artifacts/<対象>` に書く。CI では定期の実行だけで動かし、失敗した入力を成果物 `fuzz-hb-artifacts-<対象>` に残す。

```sh
sh scripts/fetch-testdata.sh
sh fuzz-hb/build-c.sh
cargo +"$(cat fuzz/nightly.txt)" test --manifest-path fuzz-hb/Cargo.toml
sh fuzz-hb/run.sh --seeds diff_shape 600
```

## License

テストのために一から作った最小の入力と、それを固定版の HarfBuzz または FreeType に渡した参照出力は同梱する。フォント形式のファイルは `crates/*/tests/data/` または `crates/*/tests/support/` に置き、同じディレクトリの `README.md` にファイルごとの作り方を記録する。`sh scripts/check-fixtures.sh` と CI が置き場所と見出しを検査する（[ADR 0088](adr/0088-synthetic-test-fixtures.md)）。

MIT（[LICENSE](../LICENSE)、[ADR 0002](adr/0002-license-and-reuse.md)）。流用したコードの著作権表示は [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) に載せる。

Unicode Character Databaseから生成した表を含む `sofel-unicode` と `sofel-shape` は、Unicode License v3にも従う（`MIT AND Unicode-3.0`）。

FreeTypeの計算を移植した部分を含むクレート（`sofel-geom` など）は、FreeType License（FTL）にも従う（`MIT AND FTL`）。FTLの求めにより、次の文を載せる。

> Portions of this software are copyright © 2026 The FreeType Project (https://freetype.org). All rights reserved.

`sofel-gpu` の GPU のシェーダーは、Eric Lengyel の Slug のアルゴリズムにもとづく HarfBuzz のシェーダーを流用している（[ADR 0002](adr/0002-license-and-reuse.md)、[ADR 0068](adr/0068-vector-and-gpu-output.md)）。

> The GPU outline shaders are based on the Slug algorithm by Eric Lengyel (https://github.com/EricLengyel/Slug). Copyright © 2017 Eric Lengyel.

### フォントごとの描画見本

リポジトリ直下で `sh scripts/render-font-gallery.sh` を実行し、`target/font-gallery/index.html` をブラウザーで開く。
Rust のツールチェーンと、適合テストと同じフォント取得環境を使う。生成器とそのテストは `tools/font-gallery` の Rust プログラムである。
各フェイスの単字と、その書体に合う文字列を一枚の PNG で見比べられる。
sbix の見本は 109 ppem のストライクを使い、グリフ 19 の単字と `simple_linear` の合字 26 をそれぞれ 128 × 128 画素で表示する。
CFF の COLRv1、OT-SVG、可変 COLRv1 の見本は 48 ppem で表示する。Noto Color Emoji の CBDT 版と COLRv1 版は、109 ppem で 😀 と 👩‍💻 を並べる。
`derived-cff-random` と `derived-rand` の見本は、ビルドのたびに固定したフォントから作る派生フォントで描く。`derived-cff-random` は CFF の `random` 演算子を使う `R` を4つ並べ、どれも同じ形になる。`derived-rand` は Caveat に OpenType の `rand` 機能を足したもので、同じ文字の繰り返しに異体字が混ざる。派生フォントは `target/derived-fonts/` に置かれ、描画見本の出力と CI のアーティファクトには入らない（[sofel ADR 0083](adr/0083-cff-random-gallery-sample.md)、[sofel ADR 0084](adr/0084-opentype-rand-gallery-sample.md)）。
CI では Actions の対象の実行からコミット SHA 付きのフォントギャラリーをダウンロードし、展開したディレクトリの `index.html` を開く。
保存期間は14日間である（[sofel ADR 0069](adr/0069-font-render-gallery.md)）。
