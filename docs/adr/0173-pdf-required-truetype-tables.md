# ADR 0173: 部分集合の出力に、PDF が求める TrueType のテーブルを長さ0で足すフラグを設ける

Status: superseded [{"part":"不変条件 I4","by":["docs/adr/0174-correct-adr0172-i2-and-adr0173-i4.md"],"kind":"replace"}]

## 文脈

Golem は、`sofel_subset` で作った部分集合を、PDF の `FontFile2` として埋め込む。
PDF/X-4（ISO 15930-7:2010）の 6.1.1 は、規格に書かれていないことを PDF Reference 1.6 に従わせる。
PDF Reference 1.6 の 5.8 節は、埋め込む TrueType のフォントに、`head`、`hhea`、`loca`、`maxp`、`cvt `、`prep`、`glyf`、`hmtx`、`fpgm` の九つのテーブルを常に要るとする。
しかし、ヒントを持たないフォント（Source Serif Variable など）は、元から `cvt `、`prep`、`fpgm` を持たない。
そのため、今の部分集合をそのまま埋め込むと、この字義に反する。

この ADR は、部分集合のフラグを一つ足し、フラグを立てたときだけ、glyf のアウトラインを持つ出力に、無い `cvt `、`prep`、`fpgm` を長さ0のテーブルとして足すことを決める。
フラグを立てないときの出力は、今とバイト単位で同じにする。

以下、`cvt `、`prep`、`fpgm` の三つを「ヒントの三表」と呼ぶ。
長さが0のテーブルの記録を持つことを「長さ0のテーブル」と呼ぶ。

## 調査した事項

調べたのは main の `5dc16f95`（2026-12-08）である。

### sofel の今の作り

- 部分集合のフラグは `sofel_subset::Flags`（`crates/sofel-subset/src/input.rs:13-52`）で、0x1 から 0x8000 までの16ビットを使う。
  16ビットのすべてが、HarfBuzz の `hb_subset_flags_t` と同じ値である（`target/testdata/harfbuzz/src/hb-subset.h:105-123`。0x8000 は `HB_SUBSET_FLAGS_CFF_IDENTITY_CHARSET`）。
  `Flags::ALL` は `0xFFFF` である（`input.rs:51`）。
- C の `sofel_subset_input_set_flags` は、`Flags::ALL` の外のビットを `ERROR_INVALID_ARGUMENT` で拒む（`crates/sofel-capi/src/subset.rs:408`）。
  公開のヘッダーは、フラグを `SOFEL_SUBSET_FLAGS_*` の `#define` で並べる（`crates/sofel-capi/include/sofel.h:4158-4174`）。
- 部分集合の出力は、`Plan::execute`（`crates/sofel-subset/src/tables/mod.rs:91`）が各テーブルを作った後、`sofel_write::build_sfnt` で組む。
- `build_sfnt`（`crates/sofel-write/src/sfnt.rs:17-32`）は HarfBuzz の face builder と同じ形で組む。
  - 版は、`CFF ` か `CFF2` があれば `OTTO`、無ければ `0x00010000` とする。
    そのため、部分集合の出力の版が `'true'` になることは無い。
  - テーブルの記録はタグの昇順に並べ、`numTables`、`searchRange`、`entrySelector`、`rangeShift` を数から求める。
  - テーブルの中身は短い順（同じ長さはタグの順）に置き、各々を0で4の倍数に詰める。
  - 記録のチェックサムは詰めた後の中身から求め、`head` の `checkSumAdjustment` を `0xB1B0AFBA` から全体の和を引いた値にする。
  - そのため、長さ0のテーブルは中身の先頭に来て、オフセットはテーブルの目録の終わり（12 + 16 × テーブルの数）になる。
    チェックサムは0である。
- sofel の検証器 `sofel_read::validate::sfnt` と、fuzz の部分集合の対象 `check_subset`（`fuzz/src/lib.rs:1497-1531`）は、部分集合の出力を検証する。
  `check_subset` は入力の先頭6バイトを、フラグ（下位15ビット）、軸の固定（0x8000）、グリフの範囲、文字の数に使う。
- `Input::to_args`（`crates/sofel-subset/src/args.rs:65`）は、HarfBuzz の hb-subset のオプションの名前の表（`FLAG_OPTIONS`）にあるフラグだけを書く。
  HarfBuzz の名前の表に無い `CFF_IDENTITY_CHARSET` は書かない（`args.rs:12-14`）。
- 仕様書は、フラグを HarfBuzz と同じビットと書いている（`docs/specifications/interfaces.md:63`、`docs/specifications/subsetting.md:32`）。
  コードの説明も同じである（`crates/sofel-capi/include/sofel.h:4153-4157`、`crates/sofel-subset/src/input.rs:11`）。
- コマンドの `sofel-subset` は、フラグごとのオプションを `crates/sofel-cli/src/subset.rs:372-389` に並べる。
  そのテスト（`crates/sofel-cli/tests/subset_args.rs:370`）は、全オプションを付けたときのフラグが `Flags::ALL` に等しいことを確かめる。
- CI の fuzz のジョブ（`.github/workflows/ci.yml:527`）の対象に、`subset` は無い。
  そのため、`check_subset` は今の CI では動いていない。

### 長さ0のテーブルを足したフォントの確かめ

2026-12-08 に、次の手順でテストのフォントを作り、確かめた。

- 作り方：作業用の Rust のプログラム（リポジトリの外。`sofel-subset` と `sofel-write` を path で使う）で、各フォントを `RETAIN_GIDS` とグリフ0から19の集合で部分集合にした。
  その出力のテーブルに、無いヒントの三表を長さ0で足し、`build_sfnt` で組み直した。
- 作ったフォントは次のとおりである。
  ヒントの三表の有無は、`cvt `、`prep`、`fpgm` の順の1と0で示す。

| 名前 | 元のフォント | 元の有無 | 足したもの |
| --- | --- | --- | --- |
| serif | `harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf` | 000 | 三つとも |
| serif-pinned | 同じフォントで、すべての軸を既定の値に固定 | 000 | 三つとも |
| roboto | `harfbuzz/perf/fonts/Roboto-Regular.ttf` | 000 | 三つとも |
| amiri | `harfbuzz/perf/fonts/Amiri-Regular.ttf` | 110 | `fpgm` |
| twemoji | `harfbuzz/test/api/fonts/TwemojiMozilla.subset.default.32.ttf` | 100 | `prep`、`fpgm` |
| caveat | `extra-fonts/fonts/caveat.ttf`（`testdata.lock` に無い） | 010 | `cvt `、`fpgm` |
| allthree | `harfbuzz/test/subset/data/fonts/NotoNastaliqUrdu-Bold.ttf` | 111 | なし |

- serif の出力のテーブルの目録は、`numTables` が23、`searchRange` が256、`entrySelector` が4、`rangeShift` が112だった。
  足した三つの記録は、どれもチェックサムが0、オフセットが380、長さが0だった。
  380 は目録の終わりで、同じオフセットに長さ32の `maxp` が始まる。
- allthree は、組み直す前と後でバイト列が同じだった（`cmp`）。
- FreeType 2.15.0（`testdata.lock` の `37515cf5`）で、リポジトリの `tools/ft-dump` を使い、足す前（base）と後（zero）の出力を比べた。
  動かしたのは、`ft-dump FILE`、`ft-dump --raster 16 FILE`、`ft-dump --outline 16 FILE`、`ft-dump --native-hint 12 14 normal FILE`、`ft-dump --auto-hint 12 14 normal FILE`、`ft-dump --advances FILE` である。
  - `--raster`、`--outline`、`--native-hint`、`--auto-hint`、`--advances` の五つの呼び出しは、十四のフォント（七つのフォントの base と zero）のすべてで終了コードが0だった。
  - 五つの呼び出しの出力は、base と zero でバイト単位で同じだった。
  - `ft-dump FILE` の出力の違いは、`head checksum_adjustment` の行だけだった（allthree は違いが無かった）。
    この呼び出しの終了コードは記録していない。
- sofel の検証器 `sofel_read::validate::sfnt` は、十四のフォントのどれにも診断を出さなかった。

### FreeType、OTS、fontTools の扱い

- FreeType は、長さ0のテーブルを、無いテーブルと同じに扱う（`target/testdata/freetype/src/sfnt/ttload.c:79-91`。コメントは「For compatibility with Windows」）。
  オフセットがファイルの大きさを超える記録は、無視する（`ttload.c:216-220`、`:439-440`）。
- FreeType は、既定の読み込みで、TrueType のフォントが `fpgm` を持たず（長さ0を含む）、`prep` が7バイト以下のとき、自動ヒンタを使う（`target/testdata/freetype/src/base/ftobjs.c:1010-1019`）。
  そのため、ヒントの三表を長さ0で足しても、FreeType の既定の読み込みが選ぶヒンタは変わらない。
  中身のある `fpgm` を足すと、自動ヒンタを使わなくなり、描画が変わる。
- OTS（`khaledhosny/ots` の `v9.3.0-19-gc5d249c`、ソースを読んだだけで動かしていない）は、長さ0のテーブルを持つフォントを、フォント全体ごと拒む（`src/ots.cc:648-652`）。
  ```
  // disallow all tables with a zero length
  if (tables[i].length < 1) {
    // Note: malayalam.ttf has zero length CVT table...
    return OTS_FAILURE_MSG_TAG("zero-length table", tables[i].tag);
  ```
  同じ箇所は、オフセットが4の倍数で、目録より後ろにあり、ファイルの中にあることも求める（`:640-646`）。
- fontTools と OTS の実行ファイルは、この機械に無く、動かしていない（未確認）。

### OpenType の仕様

[OpenType 1.9.1 の「OpenType font file」](https://learn.microsoft.com/en-us/typography/opentype/spec/otff)の「Table directory」と「Calculating checksums」は、次のことを定める。

- テーブルの記録のオフセットは、ファイルの先頭からの位置である。
- テーブルは4バイトの境界から始まり、テーブルの間の隙間は0で埋める。
- 記録の長さは、詰める前の中身の長さである。
- 記録は、タグの昇順に並べる。
- チェックサムは、0で4の倍数に詰めた中身の uint32 の和である。
  `checkSumAdjustment` は、0にして全体の和を求め、`0xB1B0AFBA` から引いた値である。
- 長さ0のテーブルについては、何も書いていない。
- テーブルを重ねないことは、「一般に」と添えた勧めである。

## 実装すること

- `sofel_subset::Flags` に `PDF_REQUIRED_TABLES` を足す。
  値は `0x8000_0000` とする。
  HarfBuzz は0x1から順にビットを使ってきた（`hb-subset.h:105-123`）。
  そのため、HarfBuzz が後で足すフラグは下のビットから使われる見込みが高く、最上位のビットは重なりにくいと見る（推測）。
- `Flags::ALL` を、HarfBuzz の16ビットと `PDF_REQUIRED_TABLES` の和（`0x8000_FFFF`）にする。
- 公開のヘッダーに `#define SOFEL_SUBSET_FLAGS_PDF_REQUIRED_TABLES 0x80000000u` を足し、説明に、HarfBuzz に無い sofel のフラグであることと、下の振る舞いを書く。
- `Plan::execute` は、フラグが立っていて、作ったテーブルにタグ `glyf` のテーブルがあり、`CFF ` と `CFF2` が無いとき、ヒントの三表のうち無いものを、長さ0のテーブルとして `build_sfnt` に渡す。
  - 作ったテーブルにあるヒントの三表は、今のとおり出力し、中身を変えない。
  - `NO_HINTING` や `DropTables` の集合でヒントの三表を落としたときも、フラグが立っていれば長さ0で足す。
    PDF Reference 1.6 の字義を満たすことを、フラグの目的とするためである。
  - `head`、`hhea`、`loca`、`maxp`、`glyf`、`hmtx` が無いときは、今の扱いを変えず、新しく作らない。
  - 作ったテーブルに `glyf` が無いとき（`DropTables` で `glyf` を落としたときを含む）は、テーブルを足さない。
- 長さ0のテーブルのオフセットは、`build_sfnt` が置く位置、つまりテーブルの目録の終わりとする。
  理由は次のとおりである。
  - 4の倍数で、ファイルの長さより小さい（目録の後ろには、少なくとも `head` などの中身がある）ので、OpenType の仕様のオフセットと境界の決まりを満たす。
  - FreeType は、ファイルの中を指す長さ0のテーブルを、無いテーブルと同じに扱う。
  - 中身を持たないので、次のテーブルとオフセットが同じでも、バイトの範囲は重ならない。
  - `build_sfnt` を変えずに済み、フラグを立てない出力に影響しない。
- `build_sfnt` を使うので、記録のタグの昇順、`numTables` と探索の三つの値、チェックサム、4バイトの詰め、`checkSumAdjustment` は、今の組み方のまま正しく書かれる。
  同じ入力からは同じバイト列が出る。
- fuzz の `check_subset` で、入力の5バイト目の最上位のビットを `PDF_REQUIRED_TABLES` に使い、グリフの数は残りの7ビットとする。
- `Input::to_args` は、`CFF_IDENTITY_CHARSET` と同じく、このフラグを書かない。
  `crates/sofel-subset/src/args.rs:14-16` の説明に、このフラグも書かないことを足す。
- コマンドの `sofel-subset` に `--pdf-required-tables` を足す（`crates/sofel-cli/src/subset.rs`）。
  `subset_args.rs` の、全オプションのフラグが `Flags::ALL` に等しいことのテストは、このオプションを足して通す。
  README のコマンドの説明に、このオプションを書く。
- CI の fuzz のジョブの対象に `subset` を足す。
- 仕様書 `docs/specifications/subsetting.md` に、このフラグの振る舞いを書く。
  `docs/specifications/interfaces.md:63` と `docs/specifications/subsetting.md:32` の「HarfBuzzと同じビット」を、`PDF_REQUIRED_TABLES` を除くと直す。
  `sofel.h:4153-4157` と `input.rs:11` の説明も同じく直す。

## 実装しないこと

- ヒントの三表に、長さ0でない中身を入れること。
  OTS は通るようになるが、`fpgm` に中身があると FreeType の既定の読み込みが自動ヒンタを使わなくなり、描画が変わる。
- `head`、`hhea`、`loca`、`maxp`、`glyf`、`hmtx` を新しく作ること。
- `CFF ` か `CFF2` を持つ出力（版が `OTTO`）に、テーブルを足すこと。
- `glyf` を持たない出力に、テーブルを足すこと。
- HarfBuzz の hb-subset との一致の検査を変えること。
- PDF の `FontFile2` の `Length1` などの PDF の値を扱うこと（Golem の PDF の書き出しが受け持つ）。
- `sofel_subset::args` の hb-subset の引数の名前に、このフラグを足すこと。

## 不変条件

以下、ある入力の「元の出力」は、その入力から `PDF_REQUIRED_TABLES` のビットだけを落とした入力の出力を指す。

- I1: フラグを立てない出力は、どの入力でも、この ADR の前の出力とバイト単位で同じである。
- I2: フラグを立て、元の出力が `glyf` を持ち、`CFF ` と `CFF2` を持たないとき、出力はヒントの三表を必ず持つ。
  元の出力が `head`、`hhea`、`loca`、`maxp`、`glyf`、`hmtx` を持っていれば、出力は九つのテーブルをすべて持つ。
- I3: フラグを立てた出力の記録はタグの昇順に並び、すべての記録のチェックサムと `head` の `checkSumAdjustment` が OpenType の仕様の求め方の値に等しく、すべてのテーブルのオフセットが4の倍数でファイルの長さより小さく、オフセットと長さの和がファイルの長さ以下である。
- I4: フラグを立てた出力の、元の出力にあったテーブルの中身は、元の出力の同じテーブルの中身に等しい。
  足したテーブルの長さは0である。
- I5: フラグを立てた出力と元の出力で、sofel で読んだ全グリフの輪郭と送り幅が等しい。
  輪郭は、ヒント無し、ネイティブの v40、自動ヒンタの三つで、ppem は12から14、ヒントの目標は normal、ヒントの性質は既定の値で読む。
- I6: 元の出力が `CFF ` か `CFF2` を持つとき、出力は元の出力と同じバイト列である。
- I7: 同じフォントと入力からは、何度作っても同じバイト列が出る。
- I8: 元の出力がヒントの三表をすべて持つとき、出力は元の出力と同じバイト列である。
- I9: 元の出力が `glyf` を持たないとき、出力は元の出力と同じバイト列である。

境界の表のフォントは、どれも `target/testdata/harfbuzz/` の下にある（`testdata.lock` の `harfbuzz`）。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| ヒントの三表がどれも無いフォント（`test/subset/data/fonts/SourceSerifVariable-Roman.ttf`） | 三つとも長さ0で足す | I2, I3, I4, I5, I7 |
| 同じく三表の無い静的なフォント（`perf/fonts/Roboto-Regular.ttf`） | 三つとも長さ0で足す | I2, I3, I4, I5 |
| 三つとも有るフォント（`test/subset/data/fonts/NotoNastaliqUrdu-Bold.ttf`） | 元の出力と同じバイト列 | I2, I8 |
| `fpgm` だけ無いフォント（`perf/fonts/Amiri-Regular.ttf`） | `fpgm` だけ足す | I2, I3, I4, I5 |
| `cvt ` だけ有るフォント（`test/api/fonts/TwemojiMozilla.subset.default.32.ttf`） | `prep` と `fpgm` を足す | I2, I3, I4, I5 |
| CFF のフォント（`test/subset/data/fonts/SourceSansPro-Regular.otf`） | 元の出力と同じバイト列 | I6 |
| CFF2 のフォント（`test/subset/data/fonts/AdobeVFPrototype.otf`） | 元の出力と同じバイト列 | I6 |
| SourceSerifVariable-Roman で、すべての軸を既定の値に固定 | 三つとも長さ0で足す | I2, I3, I4, I5 |
| SourceSerifVariable-Roman に `RETAIN_GIDS` を付けたもの | 三つとも長さ0で足し、グリフの数は元の出力と同じ | I2, I3, I4, I5 |
| Amiri-Regular に `NO_HINTING` を付けたもの | 落とした三つを長さ0で足す | I2, I3, I4 |
| Amiri-Regular で、`DropTables` に `glyf` を入れたもの | 元の出力と同じバイト列 | I9 |
| フラグを立てない、上のどのフォント | この ADR の前と同じバイト列 | I1 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-conformance` で通る。
- A2: hb-subset との一致の適合テストが、今と同じく通る。
- A3: `scripts/check-capi.sh` が通り、C の `sofel_subset_input_set_flags` が `SOFEL_SUBSET_FLAGS_PDF_REQUIRED_TABLES` を受けいれる。
- A4: 境界の表の glyf の五つのフォント（SourceSerifVariable-Roman とその軸の固定、Roboto-Regular、NotoNastaliqUrdu-Bold、Amiri-Regular、TwemojiMozilla.subset.default.32）について、フラグを立てた出力と立てない出力を `ft-dump` の `--raster 16`、`--outline 16`、`--native-hint 12 14 normal`、`--auto-hint 12 14 normal`、`--advances` で比べ、出力がバイト単位で同じである。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
- A5: fuzz の `subset` の対象が、フラグを立てた経路を含めて、CI の fuzz のジョブで通る。

## テスト設計

- `crates/sofel-conformance/tests/` に、境界の表のフォントで次を確かめるテストを足す。
  フォントは `target/testdata/harfbuzz/` の、上の表のパスのものを使う。
  - `adr0173_i1_unflagged_output_matches_harfbuzz`：境界の表のフォントと組み合わせで、フラグを立てない出力を `hb-dump --subset` の出力とバイト単位で比べる。
    今ある hb-subset との一致の適合テスト（A2）も、フラグを立てない出力の変化を拾う。
  - `adr0173_i2_i3_i4_glyf_output_has_nine_tables`：九つのテーブルの有無、記録の順、チェックサム、`checkSumAdjustment`、オフセットの境界とファイルの中にあること、元のテーブルの中身。
    チェックサムは、テストの中で OpenType の仕様の手順を独自に書いて求め、`build_sfnt` を使わずに比べる。
  - `adr0173_i5_outlines_and_advances_unchanged`：`sofel_outline` でヒント無し、ネイティブの v40、自動ヒンタの各グリフの輪郭と送り幅を、I5 の条件で元の出力と比べる。
  - `adr0173_i6_cff_output_unchanged`：CFF と CFF2 のフォントで、元の出力と同じバイト列であること。
  - `adr0173_i7_output_is_deterministic`：同じ入力で二度作り、同じバイト列であること。
  - `adr0173_i8_complete_hint_tables_unchanged`：NotoNastaliqUrdu-Bold で、元の出力と同じバイト列であること。
  - `adr0173_i9_output_without_glyf_unchanged`：`glyf` を落とした出力で、元の出力と同じバイト列であること。
  - 軸の固定、`RETAIN_GIDS`、`NO_HINTING` との組み合わせは、境界の表のとおり上のテストの入力に含める。
- C の受けいれは、`crates/sofel-capi/tests/c/test.c` に、`sofel_subset_input_set_flags` が `SOFEL_SUBSET_FLAGS_PDF_REQUIRED_TABLES` を受けいれ、`Flags::ALL` の外のビットを今のとおり拒むことの確かめを足し、`scripts/check-capi.sh` で動かす。
- A4 は、手で確かめる。
  手順は、上の「長さ0のテーブルを足したフォントの確かめ」と同じで、テストのフォントは実装の `sofel-subset` のコマンドに `--pdf-required-tables` を付けて作る。
- A5 は、`fuzz/src/lib.rs` の `check_subset` を変え、CI の fuzz のジョブの対象に `subset` を足して確かめる。

## トレードオフ

- OTS は、長さ0のテーブルを持つフォントを拒む。
  フラグを立てた出力を、ブラウザなど OTS に通す使い道に渡すと、フォントが読まれない。
  フラグは既定で無効で、PDF に埋め込む呼び出し側だけが立てる。
  ブラウザで動く PDF のビューアが、埋め込みのフォントを OTS に通すかは未確認である。
- 長さ0のテーブルのオフセットが、次のテーブルのオフセットと同じになる。
  中身の範囲は重ならないが、オフセットだけを見て重なりを調べる検査は、重なりと見る恐れがある。
- PDF Reference 1.6 の 5.8 節が、九つのほかに `cmap` などを求めるかは確かめていない（未確認）。
  この ADR は、九つのテーブルだけを扱う。
- `Flags::ALL` が16ビットより広くなる。
  `Flags::ALL` を HarfBuzz のフラグの全体として使う呼び出し側は、HarfBuzz に無いビットを含むことに気をつける。

## 参考文献

- Adobe, PDF Reference, sixth edition, version 1.6, 5.8 Embedded Font Programs
- ISO 15930-7:2010 (PDF/X-4), 6.1.1
- [OpenType 1.9.1, OpenType font file](https://learn.microsoft.com/en-us/typography/opentype/spec/otff)
- FreeType 2.15.0 `src/sfnt/ttload.c`（`tt_face_lookup_table`、`check_table_dir`）、`src/base/ftobjs.c`（`FT_Load_Glyph`）（`37515cf5`）
- OTS `src/ots.cc`（`v9.3.0-19-gc5d249c`）
- HarfBuzz `src/hb-subset.h`、`src/hb-face-builder.cc`（`testdata.lock` の版）
- [ADR 0022](0022-subsetting.md)
