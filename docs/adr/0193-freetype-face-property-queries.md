# ADR 0193: BDF と PCF の属性、文字集合、トラックカーニング、フォントの形式名、言語タグを引く API を足す

Status: superseded [{"part":"実装すること > Rust の API","by":["docs/adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md"],"kind":"supplement","note":"track_kerning を TrackKerning トレイトのメソッドにし、ft_charmaps の対象に Windows FNT を足す"},{"part":"不変条件 > I3","by":["docs/adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md"]}]

## 文脈

sofel は、FreeType のフェイスの問い合わせの多くに当たる関数を持つ（[ADR 0016](0016-font-and-vertical-metrics.md)、[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)）。
一方で、次の FreeType の関数に当たる公開の API が無い。

- `FT_Get_BDF_Property` と `FT_Get_BDF_Charset_ID`（BDF と PCF の属性と文字集合）
- `FT_Get_Track_Kerning`（AFM のトラックカーニング）
- `FT_Get_Font_Format`（ドライバごとの形式名）
- `FT_Get_Sfnt_LangTag`（`name` の表の形式 1 の言語タグ）

どの ADR も、これらを意図して外してはいない。
[ADR 0104](0104-upstream-api-features-without-counterpart.md) が外したのは `FT_*` と互換の層で（`0104:68`）、sofel 独自の名前で同じ値を返すことは閉じていない。

## 調査した事項

調べたのは、sofel の main の `aea364a6` と、`target/testdata/freetype` の `37515cf5`（2.15.0）である。
FreeType の振る舞いはソースを読んで調べ、BDF と PCF のフォントで FreeType を動かしてはいない。

### BDF と PCF の属性

- sofel の BDF の読み取りは、属性のうち `POINT_SIZE`、`PIXEL_SIZE`、`RESOLUTION_X`、`RESOLUTION_Y`、`DEFAULT_CHAR` だけを取り出し、ほかを捨てる（`crates/sofel-bitmapfont/src/noalloc/bdf.rs:104-112`）。
  PCF の読み取りは、整数の属性を名前で 1 件ずつ引き、文字列の属性では `None` を返す（`crates/sofel-bitmapfont/src/noalloc/pcf.rs:165-200`）。
  `CHARSET_REGISTRY` と `CHARSET_ENCODING` を読むコードは無い。
- FreeType の BDF は、既知の属性の名前ごとに、型を ATOM（文字列）、INTEGER、CARDINAL のどれかに決めている（`src/bdf/bdflib.c:63-147`）。
  CARDINAL は `DEFAULT_CHAR`、`DESTINATION`、`RELATIVE_SETWIDTH`、`RELATIVE_WEIGHT`、`RESOLUTION_X`、`RESOLUTION_Y`、`WEIGHT` である。
  表に無い名前は ATOM とする（`:662`）。
  ATOM の値は、前後の空白（0x20）をすべて外し、その内側の `"` を前と後ろで 1 つずつ外す（`:547-604`）。
  空の ATOM の値は、値が無いもの（NULL）とする（`:693-698`）。
  同じ名前の属性が 2 度あるときは、後の値で置きかえる（`:622-648`）。
  `_XFREE86_GLYPH_RANGES` は読み飛ばす（`:1168-1170`）。
- `FT_Get_BDF_Property` の BDF の実装（`src/bdf/bdfdrivr.c:887-937`）は、INTEGER を 32 ビットの符号つき整数に、CARDINAL を 32 ビットの符号なし整数に切り詰めて返す（`:911`、`:923`）。
  名前が無いときは `Invalid_Argument` を返す。
- PCF の実装（`src/pcf/pcfdrivr.c:582-621`）は、文字列の属性を ATOM、それ以外をすべて INTEGER として返し、CARDINAL を返さない。
  同じ名前の属性が 2 度あるときは、先の属性を使う（`src/pcf/pcfread.c:465`）。
  属性が 256 件を超えるときは、先頭の 256 件に切り詰める（`pcfread.c:532-536`）。
  sofel の PCF の読み取りは、256 件を超えると誤りにする（`crates/sofel-bitmapfont/src/noalloc/pcf.rs:174-176`）。
- `FT_Get_BDF_Charset_ID` は、`CHARSET_REGISTRY` と `CHARSET_ENCODING` の組を返す（`bdfdrivr.c:644-660`、`:941-951`、`src/pcf/pcfread.c:1685-1697`）。
  BDF は、両方が値のある ATOM のときに組を返す。
  PCF は、両方が文字列のときに組を返し、空の文字列の組も返す。
  組が無いときは、NULL の組を返して成功とする。
- 同じ組で、FreeType は charmap を 1 つ作る。
  registry が大小を問わず `iso` で始まり、続きが `10646` か、`8859` で encoding が `1` か、`646.1991` で encoding が `IRV` のとき、Unicode の charmap（platform 3、encoding 1）とする。
  組があって Unicode でないときは、符号化の無い charmap（platform 0、encoding 0）とする。
  組が無いときは、BDF では Adobe Standard の charmap（platform 7、encoding 0）、PCF では符号化の無い charmap とする（`bdfdrivr.c:687-714`、`pcfdrivr.c:340-376`）。
- sofel の `ft_charmaps`（`crates/sofel-font/src/ft_slot.rs:384-405`）は sfnt の `Font` のメソッドで、cmap の `format` と `FtCharmapSource` を持つ `FtCharmap` を返す。
  `BitmapFace`（`crates/sofel-font/src/bitmap_face.rs:80-119`）には charmap の関数が無い。

### トラックカーニング

- sofel の AFM の読み取りは `KernPairs` だけを読み、`TrackKern` を読まない（`crates/sofel-type1/src/noalloc/afm.rs:44-54`）。
- FreeType の AFM の解析（`src/psaux/afmparse.c:597-690`）は、`StartTrackKern N` の後の各行から、degree（整数）、最小の大きさ、最小の値、最大の大きさ、最大の値（16.16 の固定小数点）を読む。
  N が負、N が残りのバイト数の 1/20 を超える、値が足りない行、N を超える行は、解析の誤りとする（`:624-632`）。
  解析の誤りでは、AFM の付加全体が誤りになり、ペアカーニングも付かない（`afmparse.c:898`、`src/type1/t1afm.c:272`、`:290`）。
- `FT_Get_Track_Kerning`（`src/base/ftobjs.c:3713-3738`、Type 1 の実装は `src/type1/t1afm.c:369-401`）は、degree が一致する行をすべて見て、最後に一致した行を使う。
  大きさが最小より小さければ最小の値を、最大より大きければ最大の値を返す。
  その間は、`FT_MulDiv`（四捨五入、分母が 0 なら `0x7FFFFFFF` に符号を付けた値）で補間し、最小の値を足す（`t1afm.c:393-396`、`src/base/ftcalc.c:175-176`）。
  単位は、16.16 の固定小数点のポイントである。
  一致する行が無いときは、成功を返して出力を書かない。
- 対象は `FT_Attach_File` で付けた AFM だけで、PFM には無い（`include/freetype/freetype.h:4058-4061`）。
- 固定した照合用のフォントの `cmr10.afm` には `TrackKern` が無い。

### フォントの形式名

- `FT_Get_Font_Format` は、ドライバごとに `TrueType`、`Type 1`、`BDF`、`PCF`、`Type 42`、`CID Type 1`、`CFF`、`PFR`、`Windows FNT` のどれかを返す（`include/freetype/internal/services/svfntfmt.h:36-45`）。
  sfnt は、版のタグが 0x00010000、0x00020000、`true` などなら `TrueType`（`src/truetype/ttobjs.c:690-699`）、`OTTO` なら `CFF`（`src/cff/cffobjs.c:527`）である。
- sofel のフェイスの種類は、`Face`（`crates/sofel-font/src/face.rs:132`）、`OpenedFace`（`crates/sofel-font/src/face_data.rs:189`）、`BitmapFace`（`crates/sofel-font/src/bitmap_face.rs:69`）にあり、形式名を決めるのに要る区別はそろっている。
  形式名を返す関数は無い。

### 言語タグ

- sofel-read は、`name` の表の言語タグの記録を読む関数を持つ（`crates/sofel-read/src/name.rs:179-215`）。
  `sofel-font` の `Font` と C ABI には、FreeType の意味で言語タグを引く関数が無い。
- `FT_Get_Sfnt_LangTag`（`src/base/ftsnames.c`）は、sfnt でなければ `Invalid_Argument`、`name` の表が形式 1 でなければ `Invalid_Table` を返す。
  引けるのは、言語の ID が 0x8000 より大きく、0x8000 を引いた値が言語タグの数より小さいときだけである。
  文字列が言語タグの記録の終わりより前から始まるときと、表の終わりを越えるときは、長さを 0 とする（`src/sfnt/ttload.c:972`、`:992-997`）。
- HarfBuzz のテストのフォントに、形式 1 の `name` の表を持つものは無い（`target/testdata/harfbuzz/test` の .ttf と .otf の `name` の形式を数えて 0 件）。
  結果は UTF-16BE のバイト列である。

### 照合

- `tools/ft-dump` は、上の 4 つの関数をどれも呼ばない。
  BDF、PCF、Type 1 のドライバは、すでにリンクしている（`tools/ft-dump/ftmodule.h:10-18`）。
  AFM を付けて読む `--legacy-kerning FILE [AFM_OR_PFM]`（`tools/ft-dump/ft-dump.c:42`、`:2370-2405`）がある。
- sofel には、`Fixed` という名前の型が `sofel_read`（`crates/sofel-read/src/types.rs:49`）と `sofel_geom`（`crates/sofel-geom/src/fixed.rs:23`）の 2 つにある。

## 実装すること

### Rust の API

- `sofel-bitmapfont` の BDF と PCF の読み取りで、すべての属性を、名前、型、値の組として残す。
  型、ATOM の値の外し方、重複の扱い（BDF は後の値、PCF は先の値）、`_XFREE86_GLYPH_RANGES` の除外、32 ビットへの切り詰め、PCF の 256 件への切り詰めは、FreeType と同じにする。
  PCF の属性が 256 件を超えても、誤りにせず、先頭の 256 件を残す。
- `sofel_font` の `BitmapFace` に、次を足す。
  - `bdf_property(name) -> Option<BdfProperty>`：FreeType と同じ型と値を返す。
    `BdfProperty` は、`Atom(Option<&[u8]>)`、`Integer(i32)`、`Cardinal(u32)` のどれかとする。
    `Atom(None)` は、BDF の値の無い ATOM である。
    PCF のフェイスは、`Atom` と `Integer` だけを返す。
    BDF と PCF でないフェイスと、無い名前は `None` を返す。
  - `bdf_charset_id() -> Option<(&[u8], &[u8])>`：encoding と registry の組を返す。
    FreeType が NULL の組を返す場合は `None` とし、PCF の空の文字列の組は `Some((b"", b""))` とする。
- `BitmapFace` に `ft_charmaps() -> Vec<FtCharmap>` を足し、BDF と PCF のフェイスでは、FreeType と同じ規則で決めた 1 つの charmap を返す。
  platform と encoding の ID は FreeType と同じ (3,1)、(0,0)、(7,0) とし、`format` は −1 とする。
  `FtCharmapSource` に、新しい値 `Bitmap` を足す。
- Type 1 の AFM の読み取りで `TrackKern` を読み、`Type1Face` に `track_kerning(point_size: Fixed, degree: i32) -> Option<Fixed>` を足す。
  `Fixed` は `sofel_geom::Fixed` とする。
  一致する行が無いときと、AFM を付けていないときは `None` を返す。
  `TrackKern` の解析の誤りでは、FreeType と同じく AFM の付加全体を誤りとし、ペアカーニングも付けない。
  これは、`TrackKern` を読まずに付加を成功させている今の振る舞いを変える。
- `Face` に、フェイスの形式名を返す `font_format() -> &'static str` を足す。
  対象は、sfnt、素の CFF、Type 1、CID、Type 42、PFR、BDF、PCF、Windows FNT のフェイスである。
  値は FreeType と同じ文字列とする。
- `Font` に、`sfnt_lang_tag(language_id: u16) -> Result<&[u8], LangTagError>` を足す。
  `LangTagError` は、`NotFormat1`（FreeType の `Invalid_Table`）と `OutOfRange`（`Invalid_Argument`）の 2 つの値を持つ。
  長さ 0 の扱いは FreeType と同じとする。

### C ABI

[ADR 0015](0015-c-abi.md) の形で、上の関数ごとに C の関数を足す。
`sofel.h` の各関数の注釈に、Rust と FreeType の対応を書く。

### 照合

`ft-dump` に、次の出力を足す。

- `--bdf-props`：BDF と PCF のフェイスの、すべての属性の名前、型、値と、文字集合の組。
- `--track-kerning FONT AFM`：degree が −3 から 3、大きさが 1 から 100 ポイントの整数の格子での `FT_Get_Track_Kerning` の値。
  一致しないときは `none` を書く。
- `font_format` の行と、言語の ID が 0x8000 から 0x8000 + 言語タグの数 + 1 までの `sfnt_langtag` の行。

適合テストは、旧形式の照合（[ADR 0090](0090-legacy-format-conformance-fonts.md)）のフォントと、HarfBuzz のテストのフォントで、sofel の結果を `ft-dump` の出力と比べる。
`TrackKern` を持つ AFM と、形式 1 の `name` の表は照合用のフォントに無いので、テストで組んだ AFM と sfnt を `ft-dump` にもかけて比べる。

### 文書

[docs/specifications/fonts.md](../specifications/fonts.md) とこのリポジトリの README に、足した関数を書く。

## 実装しないこと

- `FT_*` の名前と型を持つ関数（[ADR 0104](0104-upstream-api-features-without-counterpart.md)）。
- PFM のトラックカーニング。
  FreeType も PFM からは読まない。
- BDF の属性の書きかえ。
- `FT_Get_Font_Format` の `HVF`。
  sofel は Apple の HVF を扱わない（[ADR 0001](0001-project-goal-and-scope.md)）。

## 不変条件

- `I1`：BDF と PCF のどのフェイスとどの属性の名前でも、`bdf_property` の結果は `FT_Get_BDF_Property` の型と値に等しい。
- `I2`：BDF と PCF のどのフェイスでも、`bdf_charset_id` と charmap の種類は、FreeType の結果に等しい。
- `I3`：どの AFM、degree、大きさでも、`track_kerning` の結果は `FT_Get_Track_Kerning` の結果に等しい。
  一致する行が無いときは `None` である。
- `I4`：どのフェイスでも、`font_format` は `FT_Get_Font_Format` と同じ文字列を返す。
- `I5`：どの sfnt のフェイスと言語の ID でも、`sfnt_lang_tag` の結果は、`FT_Get_Sfnt_LangTag` の結果（誤りか、バイト列）に等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| BDF の `FONT_ASCENT` | INTEGER | I1 |
| BDF の `RESOLUTION_X` | CARDINAL | I1 |
| PCF の `RESOLUTION_X` | INTEGER | I1 |
| BDF の表に無い名前の属性 | ATOM | I1 |
| `"` で囲んだ ATOM | 引用符を外した値 | I1 |
| 値の空の ATOM の BDF | `Atom(None)` | I1 |
| BDF で同じ名前が 2 回 | 後の値 | I1 |
| PCF で同じ名前が 2 回 | 先の値 | I1 |
| PCF の属性が 257 件 | 先頭の 256 件だけを引ける | I1 |
| 無い属性の名前 | `None` | I1 |
| `ISO10646` と `1` | Unicode の charmap | I2 |
| `ISO8859` と `2` | 符号化の無い charmap | I2 |
| `CHARSET_ENCODING` の無い BDF | `None`、Adobe Standard の charmap | I2 |
| `CHARSET_ENCODING` の無い PCF | `None`、符号化の無い charmap | I2 |
| 大きさが最小の大きさより小さい | 最小の値 | I3 |
| 大きさが最小に等しい | 最小の値 | I3 |
| 大きさが最小と最大の間 | 補間した値 | I3 |
| 大きさが最大に等しい | 最大の値 | I3 |
| 最小と最大の大きさが等しく、大きさもそれに等しい | FreeType と同じ値 | I3 |
| `StartTrackKern -1` を持つ AFM の付加 | 付加の誤り | I3 |
| 同じ degree の行が 2 つ | 後の行の値 | I3 |
| 一致する degree が無い | `None` | I3 |
| `OTTO` の sfnt | `CFF` | I4 |
| 版が 0x00010000 の sfnt | `TrueType` | I4 |
| Windows FNT | `Windows FNT` | I4 |
| 言語の ID が 0x8000 | 誤り | I5 |
| 言語の ID が 0x8000 + 言語タグの数 | 誤り | I5 |
| 文字列が表の外の言語タグ | 長さ 0 | I5 |
| 文字列が記録の領域を指す言語タグ | 長さ 0 | I5 |
| `name` の形式 0 | 誤り | I5 |

## 受けいれ条件

- `A1`：I1 から I5 のテストが通る。
- `A2`：旧形式の照合と HarfBuzz のテストのフォントで、`ft-dump` との比較が期待失敗なしに通る。
- `A3`：C ABI の関数が、Rust の関数と同じ結果を返す（C のテスト）。

## テスト設計

- I1、I2、I4、I5 は、`crates/sofel-conformance` に照合のテストを足し、`ft-dump` の新しい出力と比べる。
- I3 は、境界の表の行を持つ AFM をテストで組み、`ft-dump --track-kerning` と比べる。
- I5 は、形式 1 の `name` の表を持つ sfnt をテストで組み、`ft-dump` にもかけて比べる。
- BDF の属性の型の境界は、`sofel-bitmapfont` の統合テストで、組んだ BDF を `ft-dump --bdf-props` にもかけて比べる。
- テストの名前は `adr0193_i<番号>_…` とする。
- I1 と I3 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- BDF と PCF の属性をすべて残すので、フェイスを開くときの確保が増える。
  属性の数はふつう数十で、グリフのデータに比べて小さい。
- PCF の CARDINAL を INTEGER として返すのは FreeType の癖である。
  sofel は FreeType と同じ結果を返すことを優先し、この癖も合わせる。
- トラックカーニングの照合は、組んだ AFM に頼る。
  実在のフォントでの一致は、照合用のフォントに `TrackKern` を持つものが無いため、確かめられない。

## 参考文献

- [ADR 0001](0001-project-goal-and-scope.md)：目標と範囲。
- [ADR 0015](0015-c-abi.md)：C ABI。
- [ADR 0016](0016-font-and-vertical-metrics.md)：フォントと縦のメトリクス。
- [ADR 0090](0090-legacy-format-conformance-fonts.md)：旧形式の照合用のフォント。
- [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)：グリフのメトリクスと charmap。
- [ADR 0104](0104-upstream-api-features-without-counterpart.md)：対応の無い API。
- FreeType 2.15.0：`src/bdf/`、`src/pcf/`、`src/psaux/afmparse.c`、`src/type1/t1afm.c`、`src/base/ftobjs.c`、`src/base/ftsnames.c`、`include/freetype/internal/services/svfntfmt.h`。
- Adobe：Glyph Bitmap Distribution Format (BDF) Specification 2.2、Adobe Font Metrics File Format Specification 4.1。
