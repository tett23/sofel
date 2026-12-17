# 文字の性質とシェーピング

[仕様の目次](../specifications.md)

## Unicodeの文字の性質（`sofel-unicode`）

- Unicode 18.0.0（HarfBuzz 15.1.0の表と同じ版）の文字の性質を、確保をせずに `const` の表から引く（[ADR 0019](../adr/0019-unicode-character-data.md)）。HarfBuzzの固定のコミットを上げるときは、同じプルリクエストで `ucd.lock` の版を揃える。
- 性質は、General_Category（値はHarfBuzzの `hb_unicode_general_category_t` の順）、Canonical_Combining_Class、Script（ISO 15924のタグ。Common、Inherited、Unknownは `Zyyy`、`Zinh`、`Zzzz`）、Bidi_Mirroring_Glyph、正規分解の1段と合成（HarfBuzzの `decompose` と `compose` と同じ形。ハングルの音節は計算で扱う。合成の除外は `Full_Composition_Exclusion`）、Extended_Pictographic、Vertical_Orientation（UAX #50）とする。範囲の外（0x110000以上を含む）は、HarfBuzzと同じ既定の値（Cn、0、Unknown、鏡像なし、分解なし）を返し、Vertical_Orientationは `@missing` の `R` を返す。U+10FFFFを超える文字は合成しない。
- `Script::from_iso15924` は、大文字小文字を直し、HarfBuzzの読みかえ（`Aran` などの変種）と、UCDの別名 `Qaai`（Inherited）と `Qaac`（Coptic）を当てる。4文字の英字でなければ `None` とする。
- Vertical_Orientationは、縦書きの文字列を、正立で組む区間と、横に組んで回す区間に分けるために呼び出し側が使う。区間の分割そのものは範囲の外とする。
- 表は `tools/gen-unicode/`（ワークスペースの外のRustのパッケージ）が、`scripts/fetch-ucd.sh` で取得したUCDのテキストのファイル（`ucd.lock` でURLとSHA-256を固定）から生成し、コミットする。性質ごとに2段か3段の表とし、分け方（`k2`、`k3` はそれぞれ0〜8）は合計のバイト数が最小のものを選ぶ。表の下限と上限は既定でない値を持つ最初と最後の文字で決める。生成の道具は、書き出すまえに0〜0x10FFFFのすべての文字で詰めた表と元の値の一致を確かめる。入力が同じなら出力は同じバイト列になる。
- 同じ道具が、記号フォントのcmapの付けかえ（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）に使う、HarfBuzzの `gen-arabic-pua.py` と同じアラビア文字の私用領域の対応の表を `sofel-font` に書く。同じ道具が、シェーパーの分類の表を `sofel-shape` の `src/tables/` に書く（[ADR 0024](../adr/0024-complex-shapers.md) のシェーパーが使う）。HarfBuzz 15.1.0の生成のスクリプトの規則（付けかえ、既定の値、範囲の選び方）を移植し、値の意味はHarfBuzzと揃え、表の形は上の多段の表とする。
  - `indic.rs` の `indic_categories` は `hb_indic_get_categories`（`gen-indic-table.py`）と同じ値を返す。下位のバイトがindic、khmer、myanmarのシェーパーの分類（番号はHarfBuzzの状態機械の `export` の値）、上位のバイトが位置（`ot_position_t`）である。
  - `use_.rs` の `use_category` は `hb_use_get_category`（`gen-use-table.py`。Microsoftの `ms-use/` の付けかえを含む）と同じ値を返す。
  - `arabic.rs` は、`joining_type`（HarfBuzzの表の値そのもので、表に無い文字は `JOINING_TYPE_X` の7）、表示形の表 `SHAPING_TABLE`（`SHAPING_TABLE_FIRST` から `SHAPING_TABLE_LAST` までの各文字の語頭形、語中形、語末形、独立形）、合字の表 `LIGATURE_TABLE`、`LIGATURE_MARK_TABLE`、`LIGATURE_3_TABLE`（1つ目の構成要素と、`(残りの構成要素, 合字)` の並び。HarfBuzzと同じ内容と順で、HarfBuzzの0の詰め物は持たない）、`has_arabic_joining`（`gen-arabic-joining-list.py`。ISO 15924のタグで引く）を持つ。
  - `vowel_constraints.rs` は、`ms-use/IndicShapingInvalidCluster.txt` の列を1つ目の文字の文字体系ごとにまとめた表と、それを引く `vowel_constraint_match` を持つ。HarfBuzzの生成のスクリプトと同じく、一方が他方の先頭である2つの列は短いほうだけを残す。`vowel_constraint_match(script, cps, i)` は、HarfBuzzの `_hb_preprocess_text_vowel_constraints` の繰り返しが位置 `i` で一致させる列の長さ（2か3）を返す。長さ3の列は `i + 2 < cps.len()` のときだけ一致する。呼び出し側は、一致すれば列の最後の文字の前に U+25CC を挟んで `i + 長さ` へ進み、一致しなければ `cps[i]` を出して `i + 1` へ進む。生成の道具は、HarfBuzzの生成のスクリプトが扱えない形の列の組を、誤りとして止める。

## 言語と、文字体系と言語のタグ（`sofel-shape`）

- `Language::new(bytes)` は、HarfBuzzの `hb_language_from_string` と同じ正規化をする（[ADR 0020](../adr/0020-shaping-foundation.md)）。入力の先頭の63バイトを取り、ASCIIの英字を小文字に、`_` を `-` にし、英数字と `-`、`_` 以外のバイトでそこまでとする（`ja_JP.UTF-8` は `ja-jp`）。入力が空か、先頭がNULなら `None`（`HB_LANGUAGE_INVALID`）とする。先頭のバイトが対象の外なら、HarfBuzzと同じく空の言語（`""`）とする。
- 文字体系と言語からOpenTypeのタグへの変換（`ot_tags_from_script_and_language`）と、その逆（`ot_tags_to_script_and_language`、`ot_tag_to_script`、`ot_tag_to_language`）は、HarfBuzz 15.1.0の `src/hb-ot-tag.cc` と同じとする。新しい世代のタグ（`dev3`、`dev2`、`mym2` など）を先に、古いタグ（`kana`、`lao ` など）を後に返す規則、私用の下位タグ `-x-hbsc-`、`-x-hbot-`（16進の8桁か4文字まで）、拡張言語の下位タグ、地域や文字体系の下位タグに依存する例外、2文字と3文字の言語の表、複数のタグを持つ言語、曖昧なタグの言語を含む。
  - タグの数の上限は、HarfBuzzのシェーパーと同じく文字体系に3、言語に3とする（`MAX_TAGS_PER_SCRIPT`、`MAX_TAGS_PER_LANGUAGE`）。`ot_tags_from_script_and_language_max` は上限を引数で取る。
  - 文字体系の `None` は `HB_SCRIPT_INVALID`、言語の `None` は `HB_LANGUAGE_INVALID`、言語のタグの `None` は `dflt` とする。
  - HarfBuzzの `hb_ot_tag_to_script` は、知らないタグを先頭の文字を大文字にしたそのままの値で返す。`ot_tag_to_script` と `ot_tags_to_script_and_language` は、ゼロを `None` とし、それ以外は `Aran`、`Qaai` や ISO 15924 の形でない値も4バイトのまま `Script` に格納する（[ADR 0050](../adr/0050-preserve-opentype-script-values.md)）。`ot_tags_to_script_and_language` の言語に付ける `-x-hbsc-` は、HarfBuzzと同じく元のタグの値から作る。
  - HarfBuzzはC文字列をポインタでたどる。移植は、言語を末尾の先が0のバイト列として読み、位置をその中の添字として扱って、空の下位タグ、言語の無い私用の部分、`limit` が空のポインタの場合も同じ結果にする。HarfBuzzの「最後に見つけた位置」のキャッシュは、結果を変えないので持たない。
- 言語の表（`ot_languages2`、`ot_languages3`、`ot_languages3_blocked`、`ot_languages3_multi*`）と、生成された2つの関数（`hb_ot_tags_from_complex_language`、`hb_ot_ambiguous_tag_to_language`）は、`tools/gen-ot-tag/`（ワークスペースの外のRustのパッケージ）が、`scripts/fetch-testdata.sh` で取得したHarfBuzzの `src/hb-ot-tag-table.hh` から `crates/sofel-shape/src/tag_table.rs` に書き、コミットする。
  - 道具は、コメントを除いた行ごとに、決まった形（配列の要素、`subtag_matches`、`lang_matches`、`strncmp` と `subtag_matches` の組、`strcmp`、1文字目の `switch` の `case`、1つのタグか `possible_tags` の配列の結果、`case` と `hb_language_from_string`）だけを受け付け、知らない形、長さの引数と文字列の長さの不一致、並びの乱れで失敗する。
  - 関数は、分岐の表（1文字目、条件の種類と文字列、結果のタグの列）として書く。`sofel-shape` は表を順にたどり、HarfBuzzの分岐と同じ順で最初に成り立つものを使う。
  - CIは、道具の単体テストと、作りなおした表とコミットしたものの一致を `git diff --exit-code` で確かめる。

## シェーピング（`sofel-shape`）

`sofel_font::Font::feature_tags` は、シェーピングが採用した GSUB または GPOS の FeatureList から機能タグを表ごとに列挙する。`LayoutTable::{Gsub, Gpos}` で表を選び、開始位置と出力配列を渡すと格納数と総数を返す。文字体系や言語で絞らず、レコード順と重複を保つ。表がない場合や検査で表全体を破棄した場合は空列となる。C ABI の `sofel_font_feature_tags` は容量が残数より小さくても部分列を返して成功し、必須ポインタと表タグのエラーでは出力を変えない（[ADR 0075](../adr/0075-layout-feature-tags.md)）。

[ADR 0063](../adr/0063-font-functions-and-synthesis.md) の `SubFont` は親への参照と問い合わせ別の関数を持つ。子に関数がなければ親へ委ね、送り、原点、箱と輪郭の座標を子のスケールへ換算する。`shape_with_subfont` はこの関数で文字からのグリフ検索と配置を行い、合成太字の送りへの加算を `in_place` の指定に従って切り替える。輪郭はルートの `set_outline_func` で供給する。合成斜体と太字は、HarfBuzzと同じ順にその輪郭へ適用する。`sofel-shape` コマンドは `ot` と `fallback` の両方で `--font-slant`、`--font-bold`、`--font-grade` を受け、glyfとCFF/CFF2の輪郭を供給する。縦メトリクスがないフォントでは、HarfBuzzの合成した横方向のフォントの箱から縦送りと縦原点を求める。

### 機能の文字列

- `Feature { tag, value, start, end }` を、HarfBuzzの `hb_feature_from_string` と同じ文法で `Feature::parse(&[u8])` が読み、`hb_feature_to_string` と同じ形で `Feature::format`（と、追記する `Feature::write`）が書く（[ADR 0020](../adr/0020-shaping-foundation.md)）。`kern`、`+kern`、`-kern`、`kern=0`、`aalt=2`、`kern[3:5]`（`;` でもよい）、`kern[3]`（3..4）、`kern[:5]`、`kern[3:]`、`kern[]`、CSSの `"kern" on` と `'kern' 2` を受け付ける。`end` の既定は `u32::MAX` である。
- HarfBuzzの癖もそのまま写す。タグは空白、`=`、`[`、引用符（引用符が無ければ0のバイト）でだけ終わるので、`kern\t` は5バイトのタグとして失敗する。引用符のタグはちょうど4バイトとする。短いタグは空白で埋め、書くときに末尾の空白を落とす。数はCの `int` として読み、負の数は折り返す（`kern[-1]` の開始は `u32::MAX`）。`=` の後の値は読めなければ失敗するが、`=` の無い位置の数でも `on`、`off` でもない英字の列は読み飛ばす（`kern xyz` は `kern`）。
- 書き出しはバイト列で、タグのバイトをそのまま書く。

### 直列化

- `hb-buffer-serialize.cc` と同じ書き出しを、バッファの型によらない関数として置く（[ADR 0020](../adr/0020-shaping-foundation.md)）。`serialize_glyphs(_range)` はグリフの列（`GlyphInfo` と、位置を持てば `GlyphPosition`）を、`serialize_unicode(_range)` は文字とクラスタの列を、`SerializeFormat::{Text, Json}` と `SerializeFlags`（HarfBuzzと同じビット）で書く。範囲の関数は、HarfBuzzの `buf_size` と同じく、残りの大きさより短いグリフだけを書いて、書いた数を返す。`[` と `]` は0番目と範囲の最後のグリフに付く。`serialize_invalid` は内容の無い空のバッファの `!!` と `[]` を書く。
- フォントへの問い合わせは `SerializeFont`（グリフ名、グリフの箱、名前からのグリフ、文字からのグリフ。既定は何も知らない `EmptyFont`、HarfBuzzの `hb_font_get_empty`）にまとめる。名前は `hb_font_glyph_to_string` と同じく127バイトと最初の0のバイトで切り、名前が無ければ `gid<n>` と書く。`glyph_from_string` は名前、10進のグリフID、`gid<n>`、`uni<16進>`（cmap）の順に読む。
- 書き出しは、グリフ名の制御文字を `\u` と4桁の小文字の16進数に置き換える（[ADR 0183](../adr/0183-escape-control-characters-in-glyph-names.md)）。0x01から0x1Fまでと0x7Fの1バイトはそのバイトの値で、U+0080からU+009FのUTF-8の2バイト（`C2 80` から `C2 9F`）は符号位置で書く（ESCは `\u001b`、U+0085は `\u0085`）。置き換えは127バイトで切った後の名前に、テキストとJSONの両方で行い、JSONでは `"` と `\` の前にも `\` を足す。HarfBuzzは制御文字をそのまま書くので、制御文字を含むグリフ名に限り、出力が `hb-shape` と違う。そのほかのバイト（UTF-8として正しくないバイト列を含む）は置き換えず、テキストでは `\` も区切りもエスケープしない。`glyph_to_string` と C の ABI の `sofel_font_glyph_to_string` は名前をそのまま返し、読み込みは `\u00xx` を戻さない。
- 読み込み（`deserialize_glyphs`、`deserialize_unicode`）は、HarfBuzzのRagelの文法と同じ言語を受け付ける手書きの解析器で、結果を呼び出し側のベクタに追記する。受け付けない入力でのRagelの機械の振る舞いも写す。アクション（範囲外の数、名前の解決できないグリフ、文字のバッファのグリフ）が失敗すれば、それまでの項目を残し、終わりの位置（`DeserializeError::consumed`、HarfBuzzの `end_ptr`）を最後に項目を足した位置とする。文法に無いバイトではそのバイトの位置で止まる。項目の途中で入力が終われば、その項目を除いて成功とする。テキストの項目は次の項目が始まるときか入力の終わりで足され、JSONの項目は `,` か `]` と、その後の空白のたびに足される。テキストのグリフ名の後の `<` は名前の続きとグリフの箱の始まりの両方であり、HarfBuzzと同じく両方をたどる。

### 区間の性質とバッファ

- `SegmentProperties { direction, script, language }`（どれも `Option`）の `guess(buffer, default_language)` が、`hb_buffer_guess_segment_properties` と同じく、文字体系をCommon、Inherited、Unknownでない最初の文字から、方向を `script_horizontal_direction`（`hb_script_get_horizontal_direction`。両方向に書く文字体系は `None` で、そのときは左から右）から決め、`ResolvedProperties` を返す。言語は引数の `default_language` で、ロケールは読まない（[ADR 0020](../adr/0020-shaping-foundation.md)）。
- `UnicodeBuffer` は文字、クラスタの値、前後の文脈（各5文字まで）、フラグ（`BufferFlags`、HarfBuzzと同じビット）、クラスタの水準（`ClusterLevel`）、見えないグリフ、見つからないグリフ、見つからない異体字セレクタのグリフ、置きかえの文字、`rand` の乱数の状態（HarfBuzzと同じ `state × 48271 mod 2³¹ − 1`、積は32ビットで折り返す。初期値1）を持つ。`push_utf8`、`push_utf16`、`push_utf32`、`push_codepoints`、`push_latin1` は `hb_buffer_add_utf*` と同じで、クラスタの値は `text` の先頭からの位置、不正な符号の列は `src/hb-utf.hh` と同じ区切りで置きかえの文字になる。`clear` は `hb_buffer_clear_contents` と同じく設定を残して中身を消し、乱数の状態を1に戻す。入力の長さと操作の数の上限は `HB_BUFFER_MAX_*` と同じ定数（`MAX_LEN_FACTOR` など）で決める。
- `UnicodeBuffer::append(source, start, end)` は、Unicodeのバッファの `hb_buffer_append` と同じく、範囲の文字をクラスタの値ごと足し、空のバッファに足すときは範囲の前の文字と元の前の文脈を、いつも範囲の後の文字と元の後の文脈を、各5文字まで文脈にする。`similar` は `hb_buffer_create_similar` と同じく設定（フラグ、クラスタの水準、置きかえの文字、見えないグリフ、見つからないグリフ、見つからない異体字セレクタのグリフ）だけを写す。`number_clusters` は、`hb-shape` が `--utf8-clusters` の無いときにするように、クラスタの値を文字の番号に付けなおす。
- `GlyphBuffer` は `GlyphInfo`（グリフID、クラスタ、`GlyphFlags`）と `GlyphPosition` の列を持つ。`into_unicode` は、設定を残し、作業用バッファに加えて出力配列（`GlyphInfo` と `GlyphPosition`）の確保済み領域も再利用のために戻して空の `UnicodeBuffer` を返す（[ADR 0247](../adr/0247-eliminate-per-line-shape-buffer-and-font-allocations.md)）。`normalize_glyphs` は `hb_buffer_normalize_glyphs`、`from_parts` は読み込んだ列から作る。`diff` と `diff_unicode` は `hb_buffer_diff` と同じ `DiffFlags` を返す。
- 作業用のバッファの要素は、HarfBuzzの `var1`、`var2` の共用体を名前のついた欄に分けた28バイトの構造体である（[ADR 0051](../adr/0051-shaping-buffer-item-size.md)）。HarfBuzzの20バイトに、正規化が選んだグリフの欄（HarfBuzzは `glyph_props`、`lig_props`、`syllable` と重ねる）が加わる。位置は別の配列（20バイト）で、`GPOS` の付着の鎖を持つ。出力の配列は、入力より長くなるまで入力の配列そのものに書く。

### 計画

- AAT の置換を選んだとき、文字体系に専用の OT シェーパーがあれば `dumber` のフックで処理する。既定のシェーパーはそのまま使う。
- `feat` の設定数・範囲を検査し、フォントが持つ機能だけを AAT のセレクターに対応付ける。チェーンのフラグはクラスタの開始・終了位置ごとに決定し、無効区間では状態機械を開始状態に戻す。
- `Font::for_shaping`、C の `sofel_font_create_for_shaping`、`sofel-shape` コマンドは、読み取れるフォントヘッダーがないときに 1 em を 1000 単位として扱う。各表は元のフェイスから読み、`morx` の置換や `trak` の位置調整に使う（[ADR 0060](../adr/0060-aat-shaping.md)）。
- `morx` の言語セレクターは、`ltag` のタグが指定言語全体またはサブタグ境界までの接頭辞と一致したとき、チェーンの有効フラグを更新する。たとえば `sr` は `sr-Latn-RS` に一致し、`srb` には一致しない。
- `morx` を使えない場合は旧 `mort` を調べる。`mort` のチェーンは16ビットの件数とバイトオフセット、状態機械は8ビットの遷移エントリ番号を使う。
- `morx`・`mort` では全チェーンを通してサブテーブルを 1024 個まで受け付ける。バージョン 3 以降の `morx`・`mort`・`kerx` では各サブテーブルのグリフカバレッジのオフセットとビット列の範囲を検査する。
- `sofel-validate` は `kerx` のサブテーブルの件数と宣言長、グリフカバレッジの配列を調べ、範囲外のフィールドを表の先頭からのバイト位置で報告する。
- `sofel-validate` は、表を破棄しても元のデータの検証を続ける（[ADR 0059](../adr/0059-layout-sanitizer-diagnostics.md)）。1回の検証で確認できたすべての破損箇所について、フェイス、表タグ、バイト位置、理由をテキストと JSON に出し、同じ箇所を重複させずに数える。未検査範囲があれば、件数が下限であることと、その範囲と理由を示す。シェーピングが表を無視することは、破損箇所数に含めず、破棄した表ごとに警告する。
- `ankr` のグリフ検索表と座標列はそれぞれのオフセットから読む。参照された座標列が一つでも表の末尾を越えると、シェーピングではその表のアンカーをすべて既定座標 (0, 0) として扱う。
- `kerx` の未知の形式は宣言長を検査して読み飛ばし、同じ表の既知の形式で位置を調整する（[ADR 0060](../adr/0060-aat-shaping.md)）。
- `--unsafe-to-concat` を指定すると、AAT の置換やカーニングを適用するバッファ全体に連結時の再シェーピングを要求するフラグを付ける。入力中のどのグリフからも開始できない置換の状態機械は実行しない（[ADR 0060](../adr/0060-aat-shaping.md)）。
- `morx` の並べ替えは状態表の先頭からグリフを分類し、指定された両端のグリフを、クラスタを統合して並べ替える。文脈置換は状態遷移に従い、マークしたグリフと現在のグリフにそれぞれ置換表を適用する。挿入はマークと現在位置の前後に指定グリフを加える。合字は部品のスタックから置換先を引き、消費したグリフのクラスタを統合する（[ADR 0060](../adr/0060-aat-shaping.md)）。
- `morx` と `mort` の状態機械を駆動する `StateTable::drive` は、1 回の呼び出しごとに 256 枠の直接写像キャッシュで 16 ビットのグリフ番号からクラスへの検索結果を保持する。さらに、`Insert` と `Ligature` 以外の `dont_advance` 遷移で次の反復も `idx < len` の同じ位置に留まり、かつ現在位置のグリフが置き換わらず並べ替えでも移動しないときは、前の反復のクラスを再利用する。`backtrack_len()` が 0 または `idx >= len` のときは `unsafe_to_break_from_outbuffer` を呼ばないため、`safe_boundary` の検査を省く。`Rearrangement` で `verb == 0`、`next == state`、`dont_advance`、`idx < len` かつ `max_ops > 0` の自己ループに入ったときは、1 回目の印と分割禁止の判定および失敗状態を反映した後、残りの反復を省いて `max_ops = -1` とし、次のグリフへ進む（[ADR 0239](../adr/0239-avoid-redundant-aat-lookups-and-dont-advance-spin.md)）。
- 旧 `kern` の形式 0 はグリフ対、形式 2 は左右のクラスから調整量を引く。形式 3 は左右のクラスを組み合わせて調整値のインデックスを引く。形式 1 は状態遷移で位置を最大8件まで積み、値の下位ビットが立つまで位置を取り出して送りとオフセットを調整する。シェーパーが旧カーニングを使う文字体系では、`kerx` を選ばず、選んだ GPOS にカーニング機能がない場合に適用する。
- `kerx` の形式 0 はグリフ対、形式 2 は左右のクラスからカーニング量を引く。形式 6 は左右のクラスから 16 ビットまたは 32 ビットの行列を引き、タプルがある場合はベクター内の調整値を読む。形式 1 は状態遷移に従い、直近 8 個の位置を参照して調整する。形式 4 はアンカーテーブルまたは直接指定された座標を使い、マークしたグリフに現在のグリフを配置する（[ADR 0060](../adr/0060-aat-shaping.md)）。
- `--font-ptem` でポイントサイズを指定すると、`STAT` と `trak` を持つフォントではそのサイズに応じて字間を調整する。
- `ShapePlan::new(instance, props, features)` が、`hb_ot_shape_plan_t` と同じ判断を一度だけ行う（[ADR 0020](../adr/0020-shaping-foundation.md)）。`GSUB` と `GPOS` の文字体系と言語の選択（`hb_ot_layout_table_select_script` の `DFLT`、`dflt`、`latn` への後退と `hb_ot_layout_script_select_language`）、シェーパー（`Shaper`、`hb_ot_shaper_categorize`）、`hb_ot_shape_collect_features` の順の機能、`hb_ot_map_builder_t::compile` と同じマスクのビットの割り当て（大域の値1の機能は31ビット目、ほかはグリフのフラグの後の4ビット目から。足りなければ機能を捨てる）、必須の機能、`F_GLOBAL_SEARCH`、`F_HAS_FALLBACK`、段ごとにlookupの番号の順に並べて重複をまとめたlookupの列、位置の決め方（`GPOS` の有無、マークの幅の0化、フォールバックのマークの配置）である。AATの表と古い `kern` 表は無いものとして判定する。複数の計画でレイアウト表の評価を再利用する `ShapePlan::new_with_tables` は、呼び出し側が `Font::shaping_tables` で得た `ShapingTables` を受け取り、`GDEF`、`GSUB`、`GPOS` の再検査と計画構築内の `GDEF` の重複評価を省いて `ShapePlan::new` と同じ計画を返す（[root ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md)）。
- 計画は `GDEF` のグリフのクラス（HarfBuzzの拒否の一覧に載る表は無いものとする）とマークのグリフの集合を持ち、`GSUB` と `GPOS` については `ShapePlan` が選んだ `Map` のlookupとそこから `SequenceLookupRecord` で循環を含めてたどれるlookupだけ、`Table::new_for_lookups` などにより拡張をたどったサブテーブルのビューと最初のグリフのCoverageの要約（`hb_set_digest_t` と同じ3つの64ビットのマスク）を構築し、未到達のlookupは未構築（`None`）のまま残す（[ADR 0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md)）。構築されるlookupについて、拡張の型がそろわないlookupと読めないサブテーブルは、HarfBuzzと同じく無いものとし、全表構築の `Layout::new` とも結果を一致させる。
  GSUBとGPOSのCoverageを三つの64 bitマスクに要約するときは、全ビットが立った時点でそのCoverageの走査を終える。どのグリフが照合の候補になるかは全範囲を読んだ場合と一致する（[ADR 0042](../adr/0042-stop-at-saturated-coverage-digest.md)）。
- シェーピング計画は、適用する GPOS のトップレベル lookup に含まれる PairPos 形式2について、Coverage 形式1・2をビット集合に、ClassDef 形式2をクラスの配列に展開する。ClassDef の穴と範囲外のグリフはクラス0を返す。展開の上限は1表あたり4,096 GID、索引本体と配列の合計で1計画あたり64 KiBとする。範囲の重なり、順序の乱れ、対象外の形式、上限超過などで展開できない表は直接参照する（[ADR 0210](../adr/0210-index-gpos-pair-coverage-and-classes.md)）。
- シェーピング計画は、GDEF の GlyphClassDef が形式2で、範囲が1件以上あり、開始GIDの昇順に互いに重ならず、各範囲の開始GIDが終了GID以下で、先頭GIDから末尾GIDまでが16,384件以内のとき、グリフクラスを `u16` の配列（1計画あたり最大32 KiB）に展開し、グリフ属性を設定するときに引く。穴と範囲外のグリフはクラス0を返す。形式1、3、4と、展開できない表は ClassDef を直接引く。クラスが3のときのマーク付着クラスは、従来どおり MarkAttachClassDef から引く。スクリプトと言語の選択だけを行う問い合わせはプランを作らないので、索引も作らない（[ADR 0211](../adr/0211-index-gdef-glyph-classes-in-shape-plans.md)）。
- GSUB と GPOS の連鎖コンテキストで使う形式2・4の ClassDef は、シェーピング呼び出しごとに128スロットのキャッシュで検索結果を再利用する。ClassDef のバイト列の先頭と長さ、およびグリフ番号が一致するときに、キャッシュからクラスを返す。範囲に属さないグリフのクラス0も保持する。別のキーが同じスロットを使うときは、ClassDef を引き直して結果を入れ替える（[ADR 0120](../adr/0120-cache-chaining-context-classdefs.md)）。
- `ShapePlan::with_prepared_chain_rules` は、所有するプランを受け取り、連鎖コンテキストのルールを準備したプランを同じ型で返す。対象は、プランが選んだ GSUB の lookup（および GPOS を適用するプランでは GPOS の lookup）と、文脈（`SequenceContext`）および連鎖文脈（`ChainedSequenceContext`）のサブテーブルが含む `SequenceLookupRecord` の lookup 番号から同じ表内で推移的に到達できる入れ子の lookup にある、グリフまたはクラスで最初の入力を選ぶ連鎖コンテキストのサブテーブルである。到達探索は表ごとに訪問済みビットセットで上限づけ、循環する参照を含んでも停止する。各ルール集合について、読み取れたルールをフォントのデータを借りるビューとしてレコード順に保持し、高速経路を選ぶための元のレコード数も保持する。集合ごとの一時配列を確保せず、単一の準備済み集合配列とルール配列へ直接収める。GSUB、GPOS の順に、lookup 番号、サブテーブルの位置、集合番号の順で進み、合計 65,536 ルール、65,536 集合、または合計 8 MiB の上限を超える集合は保持せず、集合数の上限に達したときはそこで追加を終え、ルール数または容量の上限ではその集合全体を捨てて次の集合へ進む。シェーピングでは、適用中の表、lookup、サブテーブルの位置、集合番号で準備した集合を引き、無いときや単純文脈のルール集合（`RuleSet`）を適用するときもヒープ確保を行わずにルール集合をその場で直接走査する。出力は準備しないプランと同じである。通常の `ShapePlan::new` は準備せず、準備済みのプランを再び渡したときは、確保も再計算もせずにそのまま返す。C ABI と CLI には準備の操作を設けない（[ADR 0127](../adr/0127-opt-in-chain-rule-preparation.md)、[ADR 0123](../adr/0123-prepare-chained-context-rule-sets.md)、[ADR 0242](../adr/0242-include-nested-lookups-in-prepared-chain-rules.md)）。
- シェーピング計画は、プランが選んだ GSUB の lookup（および GPOS を適用するプランでは GPOS の lookup）と、`SequenceLookupRecord` から推移的に到達できる入れ子の lookup に含まれる形式 3 と 6 の `SequenceContext`、形式 3 の `ChainedSequenceContext`、および `ReverseChainSingle` の `CoverageArray` を重複排除して事前索引化する（[ADR 0243](../adr/0243-preindex-context-coverages-and-reuse-match-positions.md)）。各カバー表は、グリフ範囲の幅が 4,096 以下のとき 1 計画あたり合計 256 KiB の予算内でビット集合に展開し、範囲超、予算超、または順序の不整合や重複などで展開できないときは事前解析済みの `Coverage` を直接引き、無効なオフセットと空の表は常に不一致として扱う。上限は一意なカバー表 16,384 個とスロット 262,144 個で、上限を超えたサブテーブルは従来の `CoverageArray` を直接参照する。
- `ShapePlan::key` は計画を作った区間の性質、機能、GSUBとGPOSで選んだFeatureVariationsの記録番号を返す。計画は不変で、`Send` と `Sync` を満たす。
- `layout_selection(font, script_tags, language_tags)` は、計画と同じ規則で文字体系と言語を選ぶ。計画と同じテーブル受理判定を行い、受理した `GSUB` と `GPOS` のScriptListを直接読む。シェーピングで使うサブテーブルのビューとCoverageの要約は、計画を作るときに準備する（[ADR 0209](../adr/0209-select-layout-scripts-without-lookup-accelerators.md)）。
- `ShapePlan` は GDEF のマーク集合をグリフ ID の整数配列に展開し、GSUB・GPOS のマークフィルターで所属を引く。上限は1集合1,024要素、1プラン65,536要素とする。上限を超える集合や、正しく展開できない Coverage は元の表で検索する（[ADR 0122](../adr/0122-index-mark-filtering-sets.md)）。
- [ADR 0024](../adr/0024-complex-shapers.md) のシェーパー（hebrew、hangul、thai、arabic、indic、khmer、myanmar、myanmar_zawgyi、USE）をすべて実装した（下の「文字体系ごとのシェーパー」）。シェーパーの差しこみ口（`collect_features`、`override_features`、`data_create`、`preprocess_text`、`postprocess_glyphs`、`decompose`、`compose`、`setup_masks`、`reorder_marks`、`gpos_tag`、正規化の方式、マークの幅の0化の時期、フォールバックの配置、段の間の関数）は、HarfBuzzの `hb_ot_shaper_t` と同じ位置に置く。

### 手順

- `shape(instance, scale, plan, buffer)` と、グリフの箱をフォントの単位で返す関数を受け取る `shape_with_extents` が、`hb_ot_shape_internal` の順に処理する（[ADR 0020](../adr/0020-shaping-foundation.md)）。`shape` は位置に応じたグリフの箱を使う。`Scale` は `HbScale` とppemを持つ。ppemが0ならヒンティングのDevice表を使わないが、VariationIndexは位置に応じて評価する。
  - Unicodeの性質と書記素の続き、点線の円（U+25CC）の挿入、書記素のクラスタへのまとめ、本来の方向への調整（RTLの文字体系の数字の列と地域指示子）、鏡像と、`vert` の無い縦書きでの `unicode::vertical_char_for`。
  - 正規化（`_hb_ot_shape_normalize`）：分解（フォントにある短い形を選ぶ短絡、異体字セレクタ、空白と U+2011 の代わり）、結合クラスでの並べかえ（32個まで）、CGJの扱い、合成。default のシェーパーの `AUTO` は `COMPOSED_DIACRITICS` になる。
    正規化の開始時に256文字以上あり、`SubFont` を指定していないランでは、文字からグリフへの既定の照会結果を512枠の表で再利用できる。欠字の照会結果も同じラン内で再利用する。1024文字以上のランでは、先頭64文字を対象に下位6ビットで引く表を使ってコードポイントの一致を数え、8回以上なら照会結果を再利用する。Unicodeスカラー値以外の入力の照会と、文字と異体字セレクタの組の照会には、表を使わず従来と同じ結果を返す（[ADR 0208](../adr/0208-cache-nominal-glyphs-in-long-shaping-runs.md)）。
  - 分数（U+2044 の前後の数字への `numr`、`frac`、`dnom`）と利用者の機能の範囲のマスク、`GDEF` のクラスか一般カテゴリからの合成。
  - `GSUB` と `GPOS` の適用は `hb-ot-layout-gsubgpos.hh` と同じで、飛ばすグリフの判定、自動のZWJとZWNJ、合字の成分の番号、入れ子（64まで）、操作の数の上限、`UNSAFE_TO_BREAK` と `UNSAFE_TO_CONCAT` の範囲、4つより多い規則の速い経路（フラグの立て方が変わる）、逆向きの連鎖の単一の置換を写す。付着はHarfBuzz 15.1.0と同じく筆記体の鎖を交差方向に足して求める。
  - 既定で無視する文字の非表示（空白のグリフか見えないグリフ）、削除、保持、見つからない異体字セレクタのグリフ、送り幅と縦書きの原点、空白の代わりの幅、マークの幅の0化、フォールバックのマークの配置、逆向きなら反転、クラスタごとのフラグの伝播。
- `shape_fallback` は HarfBuzzの `fallback` のシェーパー（`src/hb-fallback-shape.cc`）である。
- `shape`、`shape_with_extents`、`shape_with_subfont`、`shape_fallback`、`shape_fallback_with_subfont` は、入力バッファが空であればフォント準備やレイアウト走査を行わず、方向設定と予備容量を保った空の `GlyphBuffer` を返す（[ADR 0247](../adr/0247-eliminate-per-line-shape-buffer-and-font-allocations.md)）。非既定座標の可変フォントに対する 128 枠の水平送り幅キャッシュ（[ADR 0049](../adr/0049-hvar-advance-cache.md)）は、構築時に無条件では確保せず、1 回のシェーピング内で水平送り幅を 16 回以上問い合わせたとき、または水平方向のグリフ数が 16 個以上のときに初めて確保して使う。クラスタの結合、トラッキングの加算、フラグの伝播では、一時 `Vec` を作らずバッファを前方から直接巡回する。
- 文脈照合と入れ子の `SequenceLookupRecord` 適用では、照合呼び出しごとにスタック上の固定長配列（上限 64 グリフ）へ入力位置を保持し、再帰呼び出しごとに独立した配列を使うことで、外側の照合位置を保ったままヒープ確保を行わずに適用する（[ADR 0243](../adr/0243-preindex-context-coverages-and-reuse-match-positions.md)）。
- HarfBuzzの `roundf`（`floor ((double) x + 0.5)`）は `sofel_geom::float` を使う（[ADR 0026](../adr/0026-harfbuzz-rounding.md)）。

### 文字体系ごとのシェーパー

[ADR 0024](../adr/0024-complex-shapers.md) のシェーパーは `crates/sofel-shape/src/shapers/` に置き、HarfBuzz 15.1.0の `hb-ot-shaper-*.cc` と同じ規則とする。シェーパーごとの値（分類、位置、音節の番号、ハングルの字母の機能やアラビア文字の結合の動作）は、バッファの要素の名前のついた欄（`shaper_category`、`shaper_position`、`syllable`、`shaper_aux`）に置く。要素は28バイトである。

- hebrew：フォントのGPOSに `mark` が無いとき、正規の合成に無い表示形（U+FB1D〜U+FB4F）へ合成する（`compose_hebrew`）。パタハかカメツ、シェヴァかヒリク、メテグか下のマークの並びで、後ろの2つを入れかえる。`gpos_tag` は `hebr` で、GPOSの文字体系が違えばGPOSを使わない。
- hangul：前処理で、字母の列を音節に合成するか（フォントに音節のグリフがあるとき）、音節を字母に分解して `ljmo`、`vjmo`、`tjmo` のマスクを付ける。声調の印は、幅が0でなければ音節の前へ移し、音節が無ければ点線の円を足す。字母では `calt` のマスクを外す。正規化は `NONE`。
- thai（タイ文字とラオ文字）：前処理で `SARA AM` をNIKHAHITと `SARA AA` に分解し、NIKHAHITを上のマークの前へ移す。文字体系がThaiで、GSUBにThaiの文字体系が無いとき、上下のマークの状態機械でWindowsとMacの私用領域の字形に置きかえる（`thai_pua_shape`）。

- arabic（アラビア文字と、横書きでGSUBに文字体系があるか `Arab` のときのシリア文字）：結合の型（`tables/arabic.rs`。表に無い文字はMn、Me、CfならT、ほかはU）と前後の文脈から、HarfBuzzの状態表で `isol`、`fina`、`fin2`、`fin3`、`medi`、`med2`、`init` のマスクを選び、`SAFE_TO_INSERT_TATWEEL` と `UNSAFE_TO_CONCAT` を立てる。モンゴル文字では、自由な異体字セレクタ（U+180B〜U+180D、U+180F）が前の文字の形を受け継ぐ。機能の段は `stch`（段の後で増えたグリフを伸ばしの部品として記録）、`ccmp` と `locl`、形の機能（1つずつ段を分ける）、`rlig`（アラビア文字ではその後にフォールバック）、`calt`（`rclt` が無ければ段を分ける）、`liga`、`clig`、`mset` の順とする。後処理で、`stch` の部品を、続く語（既定で無視する文字と語の一般カテゴリの文字）の幅を埋めるまで繰り返す（部品は256まで）。マークの並べかえは、UAX #53の変更子の結合のマーク（結合クラス220と230）を先頭へ移し、結合クラスを22と26に付けかえる。
- アラビア文字のフォールバック：文字体系がArabicで、形の機能がフォントに無いとき、計画を作るときに、Unicodeの表示形とcmapから単一の置換4つ（`init`、`medi`、`fina`、`isol`）と合字の置換3つ（`rlig`。3文字の合字と2文字の合字はマークを無視、マークの合字は無視しない）を、GSUBのバイト列として組み立てる。1つも作れなければ、Windows-1256の旧来のフォント（アレフ、ラーム、アレフ・マクスーラ、ヤー、スクーンのグリフが199、225、236、237、250）にHarfBuzzの手書きのlookupを使う。`rlig` の後の段の関数で、空のGDEFで適用する。

- indic（インドの9つの文字体系で、GSUBの文字体系が `DFLT`、`latn`、3版のタグでないとき）：`setup_masks` で `indic_categories` の分類と位置を `shaper_category` と `shaper_position` に置く。機能の段は、音節の区切り（`INDIC_MACHINE`。壊れた音節があれば `HAS_BROKEN_SYLLABLE` を立てる）、`locl` と `ccmp`、最初の並べかえ、基本の機能（`nukt`、`akhn`、`rphf`、`rkrf`、`pref`、`blwf`、`abvf`、`half`、`pstf`、`vatu`、`cjct`。1つずつ段を分ける）、最後の並べかえ、ほかの機能（`init`、`pres`、`abvs`、`blws`、`psts`、`haln`）の順で、すべて音節ごとに適用する。`liga` は切る。文字体系ごとの設定（virama、rephの位置と形、`blwf` を基底の前にも使うか）はHarfBuzzの `indic_configs` と同じとする。GSUBの文字体系のタグの最後が `2` でなければ古い仕様（`deva` など）とし、基底の後の最初のハラントを最後の子音の後へ移し、基底の前の子音に `blwf` を付けない。計画のデータは、計画を作るときに引くviramaのグリフ、機能のマスク、`rphf`、`pref`、`blwf`、`pstf`、`vatu` の段のlookupの番号である。
  - 最初の並べかえ：位置が基底の子音は、viramaとの2通りの並び（virama、子音と、子音、virama）を `blwf`、`vatu`、`pstf`、`pref` のlookupが置きかえるか（`hb_ot_layout_lookup_would_substitute`。新しい仕様ではマラヤーラム文字を除き前後の文脈の無い規則だけを見る）で、下、後ろ、基底の位置に分ける。次に、壊れた音節に点線の円を入れ、音節ごとに基底の子音を後ろから探し（Ra、ハラントが `rphf` に合えばreph。マラヤーラム文字は符号化されたrepha。カンナダ文字はRa、ハラント、ZWJをRa、ZWJ、ハラントとして扱う）、位置で安定に並べかえ、左のマトラの並びを反転し、基底の後で動いたものだけのクラスタをまとめ、reph、半字形、下と後ろの形、`pref` のマスクを付ける。ZWNJは前の `half` を外す。
  - 最後の並べかえ：合字や複数の置換で失われたviramaのハラントの分類を戻し、基底を探しなおし（形を作らなかった `pref` の候補、マラヤーラム文字の形を作らなかった下の形）、前置のマトラを最後の独立したハラントの後へ（タミル文字とマラヤーラム文字では基底の直前へ）、rephを文字体系の位置へ、`pref` の形を基底の前へ移し、語頭の左のマトラに `init` を付ける。
  - 前処理で母音の並びの禁止を行う。正規化は `COMPOSED_DIACRITICS_NO_SHORT_CIRCUIT` で、U+0931、U+09DC、U+09DD、U+0B94は分解せず、マークの後には合成せず、U+09AF U+09BCはU+09DFに合成する。マークの幅は0にせず、フォールバックの配置は無い。
- khmer：`setup_masks` で `indic_categories` の分類を `shaper_category` に置く。機能の段は、音節の区切り（`KHMER_MACHINE`）、並べかえ、`locl` と `ccmp`、基本の機能（`pref`、`blwf`、`abvf`、`pstf`、`cfar`。段を分けずに音節ごとに適用する）、音節の消去、ほかの機能（`pres`、`abvs`、`blws`、`psts`）の順とする。`clig` を有効にし、`liga` を切る。並べかえでは、壊れた音節に点線の円を入れ、子音の音節と壊れた音節で、基底の後の要素に `blwf`、`abvf`、`pstf` のマスクを付け、Coeng、Roを音節の先頭へ移して `pref` を、その後ろの要素に `cfar` を付け（Coengは3つ目まで見る）、前置の母音を先頭へ移す。移すときは、移した範囲のクラスタをまとめる。正規化は `COMPOSED_DIACRITICS_NO_SHORT_CIRCUIT` で、Unicodeの分解の無い分かれた母音（U+17BE、U+17BF、U+17C0、U+17C4、U+17C5）をU+17C1とその母音に分解し、マークの後には合成しない。母音の並びの禁止は無く、マークの幅は0にせず、フォールバックの配置は無い。
- myanmar（GSUBの文字体系が `DFLT`、`latn`、`mymr` でないとき）：`setup_masks` で `indic_categories` の分類を `shaper_category` に置く。機能の段は、音節の区切り（`MYANMAR_MACHINE`）、`locl` と `ccmp`、並べかえ、基本の機能（`rphf`、`pref`、`blwf`、`pstf`。1つずつ段を分け、音節ごとに適用する）、音節の消去、ほかの機能（`pres`、`abvs`、`blws`、`psts`）の順とする。並べかえでは、壊れた音節に点線の円を入れ、子音の音節と壊れた音節で、位置を決めて（kinziのRa、asat、ハラントは基底の後、基底の前の要素とmedial Raは基底の前、前置の母音はその前、下の母音とその後の要素は下と下の後）、クラスタをまとめながら位置で安定に並べかえ、前置の母音の並びを元の順に戻す。正規化は `COMPOSED_DIACRITICS_NO_SHORT_CIRCUIT`、マークの幅はGDEFで早く0にし、フォールバックの配置は無い。
- myanmar_zawgyi（`Qaag`）：機能も並べかえも持たず、正規化は `NONE`、マークの幅は0にせず、フォールバックの配置は無い。
- USE（Universal Shaping Engine。チベット文字、モンゴル文字、シンハラ文字、バリ文字など多くの文字体系で、GSUBの文字体系が `DFLT`、`latn` でないときと、インドの9つの文字体系で3版のタグのとき）：`setup_masks` で、結合する文字体系（`has_arabic_joining`。N'Ko、モンゴル文字、パスパ文字など）ではarabicの結合の型の設定（モンゴル文字の自由な異体字セレクタを含む）を行い、`use_category` の分類を `shaper_category` に置く。機能の段は、音節の区切り、`locl`、`ccmp`、`nukt`、`akhn`、置換の印の消去、`rphf`、置換の印の消去、`pref`、基本の機能（`rkrf`、`abvf`、`blwf`、`half`、`pstf`、`vatu`、`cjct`）、並べかえ、位置の機能（`isol`、`init`、`medi`、`fina`）、ほかの機能（`abvs`、`blws`、`haln`、`pres`、`psts`）の順で、ほかの機能と位置の機能のほかは音節ごととする。
  - 音節の区切り：`USE_MACHINE` は、CGJと、次のCGJでない要素がUnicodeのマークであるZWNJを飛ばして走る（`find_syllables_use`）。壊れた音節があれば `HAS_BROKEN_SYLLABLE` を立てる。音節の始めの3つの要素（符号化されたrepha `R` で始まる音節では1つ）に `rphf` のマスクを付ける。結合しない文字体系では、音節を1つの単位として、前の音節と結合するかで `isol`、`init`、`medi`、`fina` のマスクを付ける（ヒエログリフと音節でないものは結合しない）。
  - `rphf` の段の後で、`rphf` のマスクの続く範囲で置換された最初の要素を `R` に、`pref` の段の後で、置換された最初の要素を `VPre` にする。
  - 並べかえ：壊れた音節に点線の円（分類 `B`、rephaの後）を入れ、ヴィラーマ、サコットで終わる音節、標準、記号、壊れた音節で、rephaを最初の後置の要素（後置の分類か、合字にならなかったハラント）の前か音節の末尾へ、前置の要素（`VPre`、`VMPre`。複数の置換の2つ目以降の成分を除く）を音節の始めか最後のハラントの後へ移し、移した範囲のクラスタをまとめる。
  - 前処理で母音の並びの禁止を行う。正規化は `COMPOSED_DIACRITICS_NO_SHORT_CIRCUIT` で、マークの後には合成しない。マークの幅はGDEFで早く0にし、フォールバックの配置は無い。
- 音節を扱うシェーパーの共通の部分（`shapers/syllabic.rs`、`shapers/vowel_constraints.rs`、`layout/would.rs`）：`insert_dotted_circles` は、指定した型の壊れた音節の先頭（指定した分類のrephaがあればその後）に、フォントの点線の円のグリフを入れる（`hb_syllabic_insert_dotted_circles`）。円は後ろの要素のクラスタ、マスク、音節を受け継ぎ、分類と位置は引数で指定する。`DO_NOT_INSERT_DOTTED_CIRCLE` のとき、壊れた音節が無いとき、フォントに円が無いときは何もしない。母音の並びの禁止（`_hb_preprocess_text_vowel_constraints`）は、`vowel_constraint_match` の並びの最後の文字の前に、その文字を写したU+25CC（書記素の続きではない）を入れる。`lookup_would_substitute` は、HarfBuzzの `would_apply` と同じく、単一、複数、代替、逆向きの連鎖の置換では1グリフがCoverageにあるか、合字では成分がちょうど合うか、文脈と連鎖の文脈では入力の長さと値が合うか（文脈の無い規則だけを見る指定では、前後の文脈を持つ規則は合わない）を、lookupのダイジェストで最初のグリフを確かめてから答え、たどった数をバッファの操作の数の上限から引く。

### 音節の状態機械

- indic、khmer、myanmar、USEのシェーパーが文字の分類の列を音節に区切る状態機械は、`tools/gen-machine/`（ワークスペースの外のRustのパッケージ、外部のクレートに依存しない）が `tools/gen-machine/grammars/<名前>.machine` から `crates/sofel-shape/src/tables/machine_<名前>.rs` に書き、コミットする（[ADR 0024](../adr/0024-complex-shapers.md)）。Ragelとその生成したコードは使わない。
- 文法のファイルは、HarfBuzz 15.1.0の `src/hb-ot-shaper-<名前>-machine.rl` の分類の番号（`export`）と規則を写し、動作を音節の型の番号に置きかえたもの。文法は、和（`|`）、連接（`.` か並べる）、`?`、`*`、`+`、回数（`{n}`、`{n,}`、`{,m}`、`{n,m}`）、括弧、名前の定義、`any`、最長一致の走査子（`main := |* ... => 番号; ... *|;`）を読む。
- 道具は、規則の和のNFA（Thompsonの構成）から部分集合の構成でDFAを作り、Mooreの分割の細分で最小化する。入力は、規則が名指す分類の値ごとの組と、それ以外の値の組の、等しい値の組に分ける。状態0は行き止まり、状態1は始まりとし、ほかは始まりからの幅優先の順に番号を振る。書き出すまえに、長さ3までのすべての入力で、最小化したDFAとNFAの受理する規則が一致することを確かめる。
- 実行（`crates/sofel-shape/src/machine.rs`）は、表を引くだけの手書きの関数で、Ragelの走査子と同じく、いまの位置から規則のどれかに合う最長の空でない列を取り、同じ長さなら先に書いた規則を選ぶ。音節の値は、HarfBuzzと同じく、番号（1〜15で巡回）を上位4bit、型を下位4bitとする。USEは、HarfBuzzの `find_syllables_use` と同じく、CGJと、次のCGJでない文字がUnicodeのマークであるZWNJを飛ばして走らせ、音節は最初の残った文字から次の音節の最初の残った文字の手前まで（最後の音節はバッファの終わりまで）を覆う。

### 手書きのUnicodeの関数

- `sofel_shape::unicode` に、HarfBuzzが手で書いた `modified_combining_class`、`is_default_ignorable`、`space_fallback_type`、`vertical_char_for`、`is_variation_selector`、`is_regional_indicator` を置く（[ADR 0019](../adr/0019-unicode-character-data.md)、[ADR 0020](../adr/0020-shaping-foundation.md)）。全文字の値を `hb-dump --unicode` と比べる。
`sofel-render` は設計座標と名前つきインスタンスを受け付ける。FreeTypeで既定以外のインスタンスになるときは埋め込みビットマップを省き、指定位置の輪郭を描く（[ADR 0027](../adr/0027-variable-fonts.md)）。
