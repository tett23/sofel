# ADR 0194: リソース形式の POST から Type 1 のフェイスを開き、sofel info で dfont を受け付ける

Status: accepted-pending

## 文脈

[ADR 0058](0058-dfont-face-selection.md) は、dfont と、データフォークにリソース形式の内容を持つスーツケースから、`sfnt` のリソースをフェイスとして開くと決めた。
同じ ADR は、最初の `sfnt` 型レコードの参照リストだけを使い、フェイスの数をその参照の数とする（`0058:31-33`、`:47`）。
この ADR でも、型レコードと参照リストの語を、[ADR 0058](0058-dfont-face-selection.md) と同じ意味で使う。
そのため、Type 1 のフォントを `POST` のリソースとして持つリソース形式（LWFN）は、フェイスの数が 0 になる。
FreeType は、同じバイト列から Type 1 のフェイスを開く。

また、`sofel info` と、その元の `FontInspection::new` は dfont を受け付けない（`crates/sofel-font/src/inspect.rs:73`）。
[ADR 0134](0134-inspect-font-licenses-and-layout-features.md) が入力を TTF、OTF、TTC、OTC と定めた（`0134:27`）が、dfont を外す理由は書いていない。
`sofel render` と `sofel paint` は `Font::new` でフォントを開く（`crates/sofel-cli/src/render.rs:414`、`paint.rs:468`）ので、[ADR 0058](0058-dfont-face-selection.md) により dfont を開ける。
HarfBuzz も、リソース形式の `sfnt` のリソースをフェイスとして開く（`src/hb-open-file.hh:318-353`）。

## 調査した事項

調べたのは、sofel の main の `aea364a6`、`target/testdata/harfbuzz` の `3df40d9b`（15.1.0）、`target/testdata/freetype` の `37515cf5`（2.15.0）である。
FreeType と HarfBuzz の振る舞いはソースを読んで調べ、`POST` を持つフォントで FreeType を動かしてはいない。
`hb-info` と sofel の CLI を dfont で動かしてもいない。

- sofel のリソース形式の読み取りは、`sfnt` 型レコードだけを見る（`crates/sofel-read/src/sfnt.rs:270-280`）。
  リソースの本体は、宣言したデータ領域から借りる（`sfnt.rs:298`）。
- `sofel-read` は、コピーも確保もしない読み取りの crate である（[docs/specifications/architecture.md](../specifications/architecture.md) の crate の表、`crates/sofel-read/src/lib.rs:1`）。
  PFB の区画をつないだ結果などの確保は、`sofel-type1` に置く（[ADR 0094](0094-allocation-in-type1-and-bitmapfont.md)）。
- `sofel-font` の `OpenedFace` は `Sfnt` と `Type1` などの値を持ち（`crates/sofel-font/src/face_data.rs:189-196`）、`Face` も `Type1` の値を持つ（`crates/sofel-font/src/face.rs:138`）。
- FreeType は、ほかの形式で開けなかったとき、リソース形式として開くことを試す（`src/base/ftobjs.c:2716-2723`、`:2498-2521`）。
  その中の `IsMacResource`（`:2285-2340`）は、まず `POST` 型のリソースを探し、あれば Type 1 として開く。
  開けたときだけ、フェイスの数を 1 とする（`:2303-2318`）。
  `POST` が無いときだけ `sfnt` 型のリソースを読む（`:2322-2338`）。
- `POST` のリソースは、リソースの ID を符号つき 16 ビットの値として、昇順に並べてから使う（`:2303`、`src/base/ftrfork.c:171-174`、`:281-288`、`include/freetype/internal/ftrfork.h:45`）。
  並べかえは安定でない `ft_qsort` なので、同じ ID が複数あるときの順序は決まらない。
  `sfnt` のリソースは並べかえない。
- 各リソースの本体は、データ領域ではなく、ファイル全体のストリームから読む（`ftobjs.c:2098-2099`、`:2161`、`ftrfork.c:304`）。
- `Mac_Read_POST_Resource`（`ftobjs.c:1989-2208`）は、`POST` のリソースを PFB の区切りの形につなぎ、Type 1 のドライバで開く。
  - フェイスの番号は 0 か −1 だけを受け付ける（`:2005-2008`）。
  - つなぐ前に、種類 1 の区切りの頭（0x80、1、4 バイトの長さ）を書き、その区切りを開いた状態から始める（`:2060-2071`）。
  - 各リソースは、4 バイトの長さ、2 バイトの印、本体の順に並ぶ。
    長さは印の 2 バイトを含み、2 以下なら本体を 0 バイトとする。
  - 印の上位のバイトが 0 のリソースは、注釈として読み飛ばす。
  - 印の上位のバイトが開いている区切りの種類と同じなら、その区切りに本体をつなぐ。
    違えば、PFB の区切りの頭（0x80 と種類と 4 バイトの長さ）を書いて、新しい区切りを始める。
  - 印の上位のバイトが 5 のリソースで、つなぐのを終える。
  - 最後に、PFB の終わりの印（0x80 0x03）を書く。
  - 各リソースの長さが 0x00FFFFFF を超えるとき、または長さに 6 を足した合計が 0x00FFFFFF を超えるときは、開けない（`:2029-2037`、`src/base/ftbase.h:38`）。
    長さが 0x7FFFFFFF を超えるとき（`:2083`）と、区切りが確保した領域を越えるとき（`:2121-2176`）も、開けない。
- FreeType は、`sfnt` のリソースのフェイスの番号を、リソースの数で割った余りにする（`:2327`）。
  sofel は、範囲の外の番号を `IndexOutOfRange` とする（[ADR 0058](0058-dfont-face-selection.md) I2）。
- FreeType も、`NFNT` と `FONT` のビットマップのリソースは読まない（`ftobjs.c:1699` の注釈）。
- `inspect.rs:73` は、`FontFile::Dfont` のとき `FileError::Unsupported` を返す。
  [docs/specifications/interfaces.md](../specifications/interfaces.md) の `sofel info` の項（`interfaces.md:29`）も、入力を展開した TTF、OTF、TTC、OTC としている。
- [docs/specifications/fonts.md](../specifications/fonts.md) には、リソース形式の項が無い。
  README は、対応する形式に dfont を挙げている（`README.md:12`）。

## 実装すること

### POST のリソース

- `sofel-read` に、`POST` 型レコードの参照リストを、確保せずに列挙する関数を足す。
  各参照は、リソースの ID と本体の範囲を持つ。
- `sofel-type1` に、列挙した参照を FreeType と同じ規則でつなぎ、PFB の区切りの形のバイト列を作る関数を足す。
  - 参照は、ID を符号つき 16 ビットの値として昇順に並べる。
  - 種類 1 の区切りを開いた状態から始め、上の規則でつなぐ。
  - 長さの上限を超える入力と、区切りが確保した領域を越える入力は、読み取りの誤りとする。
  - 本体がデータ領域を越えるリソースは、FreeType は開くが、[ADR 0058](0058-dfont-face-selection.md) I3 に従い読み取りの誤りとする。
- `sofel-font` の `FaceData` は、`POST` 型レコードを持つリソース形式を、つないだバイト列から Type 1 のフェイスとして開く。
  このフェイスは `OpenedFace::Type1` と `Face::Type1` になり、[ADR 0193](0193-freetype-face-property-queries.md) の `font_format` は `Type 1` を返す。
  フェイスの数は 1 とし、0 でない番号は `IndexOutOfRange` とする。
- `POST` 型レコードを持つリソース形式では、`sfnt` 型レコードを使わない。
  sfnt の API（`FontFile` のフェイスの列挙と `Font::new`）から見たフェイスの数は 0 とし、`Font::new` はどの番号でも `FontError::IndexOutOfRange` を返す。

### sofel info

- `FontInspection::new` と `sofel info` で、`POST` 型レコードを持たないリソース形式（dfont）の `sfnt` のフェイスを受け付ける。
  フェイスの番号は、[ADR 0058](0058-dfont-face-selection.md) と同じ規則とする。
- `POST` 型レコードを持つリソース形式は、`sfnt` 型レコードがあっても `FileError::Unsupported` とする。
  `FontInspection` は sfnt の表を読む作りで、Type 1 のフェイスを扱わない。

### ADRのステータス

この ADR を採択するプルリクエストで、次を行う。

- [ADR 0058](0058-dfont-face-selection.md) の Status を `superseded [{"part":"不変条件","by":["docs/adr/0194-resource-map-post-type1-and-info-dfont.md"]}]` にする。
  この ADR は、`POST` 型レコードを持つリソース形式について、[ADR 0058](0058-dfont-face-selection.md) の I1 と I2 を置きかえる。
  `POST` 型レコードを持たないリソース形式では、[ADR 0058](0058-dfont-face-selection.md) の I1 から I3 は変わらない。
- [ADR 0134](0134-inspect-font-licenses-and-layout-features.md) の Status に `{"part":"実装すること（共有する Rust API とフォント情報の表示の入力）","by":["docs/adr/0194-resource-map-post-type1-and-info-dfont.md"]}` を記録する。

### 文書

- [docs/specifications/fonts.md](../specifications/fonts.md) の「フォント（`sofel-font`）」の節に、リソース形式の項を足す。
- [docs/specifications/interfaces.md](../specifications/interfaces.md) の `sofel info` の入力（`interfaces.md:29`）と、README の対応する形式を書きかえる。

## 実装しないこと

- [ADR 0058](0058-dfont-face-selection.md) が外したもの（パスからリソースフォークを探すこと、AppleDouble と MacBinary の展開、`FOND` からの合成）。
- `NFNT` と `FONT` のビットマップのリソース。
  FreeType も読まない。
- `sfnt` のリソースのフェイスの番号を、リソースの数で割った余りにすること。
  [ADR 0058](0058-dfont-face-selection.md) I2 の決定を保つ。
- 先頭の 4 バイトが `00 00 01 00` でないリソース形式を受け付けること。
  [ADR 0058](0058-dfont-face-selection.md) の識別の規則を保つ。
- データ領域を越える本体を、ファイルの残りから読むこと。
- `sofel info` で、`POST` の Type 1 のフェイスの情報を書くこと。

## 不変条件

- `I1`：`POST` 型レコードを持ち、読み取りの誤りにならないリソース形式を `FaceData` で開くと、フェイスの数は 1 で、番号 0 のフェイスの輪郭とメトリクスは、FreeType が同じバイト列から開いたフェイスに等しい。
- `I2`：本体がすべてデータ領域に収まり、ID が互いに違う `POST` のリソースをつないだバイト列は、FreeType の `Mac_Read_POST_Resource` がつなぐバイト列に等しい。
- `I3`：`POST` 型レコードを持たないリソース形式の振る舞いは、[ADR 0058](0058-dfont-face-selection.md) の I1 から I3 のまま変わらない。
- `I4`：`sofel info` が dfont の番号 i のフェイスについて書く内容は、その `sfnt` のリソースの本体を単独の sfnt として渡したときの内容に等しい。
- `I5`：`POST` 型レコードを持つリソース形式を `FontInspection::new` に渡すと `FileError::Unsupported` になり、`Font::new` に渡すと、どの番号でも `FontError::IndexOutOfRange` になる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `POST` のリソースが ID の逆順に 3 件 | ID の昇順につなぐ | I2 |
| ID が −1 と 1 | −1 を先につなぐ | I2 |
| 印の上位が 0 のリソースを含む | そのリソースを飛ばす | I2 |
| 印の上位が 1、1、2、5 | 区切りが 2 つと終わりの印 | I2 |
| 最初のリソースの印の上位が 2 | 長さ 0 の種類 1 の区切りの後に種類 2 の区切り | I2 |
| 長さが 2 のリソース | 本体 0 バイト | I2 |
| 長さが 0 のリソース | 本体 0 バイト | I2 |
| 長さが 0x00FFFFFF + 1 のリソース | 読み取りの誤り | I2 |
| `POST` の本体がデータ領域を 1 バイト越える | 読み取りの誤り | I2 |
| `POST` と `sfnt` の両方を `FaceData` で開く | Type 1 のフェイス 1 つ | I1 |
| `POST` のフェイスに番号 1 | `IndexOutOfRange` | I1 |
| `POST` と `sfnt` の両方を `Font::new` に番号 0 で渡す | `IndexOutOfRange` | I5 |
| `sfnt` だけのリソース形式 | 今と同じ | I3 |
| HarfBuzz の `DFONT.dfont` を `sofel info` に渡す | 単独の sfnt と同じ内容 | I4 |
| `POST` だけのリソース形式を `sofel info` に渡す | `Unsupported` | I5 |
| `POST` と `sfnt` の両方を `sofel info` に渡す | `Unsupported` | I5 |

## 受けいれ条件

- `A1`：I1 から I5 のテストが通る。
- `A2`：Type 1 の照合用のフォント（[ADR 0090](0090-legacy-format-conformance-fonts.md) の cmr10 の PFB）から作った `POST` のリソース形式を、`ft-dump` と sofel の両方で開き、輪郭とメトリクスの照合が期待失敗なしに通る。
- `A3`：dfont の既存のテストと、`sofel info` の既存のテストが通る。

## テスト設計

- I2 は、`sofel-type1` の統合テストで、境界の表のリソース形式を組み、つないだバイト列を、FreeType の規則で組んだ期待のバイト列と比べる。
- I1 と A2 は、cmr10 の PFB の区切りを `POST` のリソースに分けたリソース形式をテストで作り、`ft-dump` と sofel の結果を比べる。
- I3 は、[ADR 0058](0058-dfont-face-selection.md) の既存のテストで確かめる。
- I4 と I5 は、`sofel-font` と `crates/sofel-cli` の統合テストで、HarfBuzz の `DFONT.dfont` と、組んだリソース形式を使って確かめる。
- テストの名前は `adr0194_i<番号>_…` とする。
- I1 と I4 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- `POST` のフェイスは、つないだバイト列を新しく確保する。
  sfnt のフェイスは入力を借りるだけなので、確保の性質が違う。
  FreeType も同じくつないだ領域を確保する。
- `POST` を `sfnt` より優先するので、両方を持つファイルでは `sfnt` のフェイスが見えなくなる。
  FreeType と同じ結果を返すことを優先する。
- データ領域を越える本体を誤りにするので、FreeType が開く壊れたファイルの一部を、sofel は開かない。
  [ADR 0058](0058-dfont-face-selection.md) の境界の規則を保つことを優先する。
- `sofel info` は、`POST` の Type 1 のフェイスを扱わない。
  Type 1 の情報を書くには、別の ADR が要る。

## 参考文献

- [ADR 0058](0058-dfont-face-selection.md)：dfont のフェイスの選択。
- [ADR 0090](0090-legacy-format-conformance-fonts.md)：旧形式の照合用のフォント。
- [ADR 0094](0094-allocation-in-type1-and-bitmapfont.md)：Type 1 とビットマップフォントの確保。
- [ADR 0134](0134-inspect-font-licenses-and-layout-features.md)：フォントの情報の検査。
- [ADR 0193](0193-freetype-face-property-queries.md)：フォントの形式名。
- FreeType 2.15.0：`src/base/ftobjs.c`、`src/base/ftrfork.c`、`src/base/ftbase.h`。
- HarfBuzz 15.1.0：`src/hb-open-file.hh`。
- Apple：Inside Macintosh: More Macintosh Toolbox（Resource Manager）、Technical Note T1.1（POST リソース）。
