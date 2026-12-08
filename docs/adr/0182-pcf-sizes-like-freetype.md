# ADR 0182: PCF のストライクの大きさを、FreeType と同じく 64 ビットで計算し、範囲の外の値を切り詰める

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「性質」は、PCF の性質の表（properties）の名前と値の組を指す。
  値は符号付きの 32 ビットである。
- 「ストライクの大きさ」は、PCF の固定サイズの 26.6 の値で、点の大きさ（size）、縦の ppem（y_ppem）、横の ppem（x_ppem）の三つを指す。
  sofel では `PcfFont::ppem_26_6` が横と縦の ppem を返す。
- 「MulDiv(a, b, c)」は、FreeType の `FT_MulDiv` と同じく、64 ビットで `(a * b + c / 2) / c` を計算することを指す。

2026-12-08 の 2 回目のセキュリティの監査（[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md) の指摘 4）は、PCF のストライクの大きさの計算に検査の無い加算があり、`overflow-checks` を有効にしたビルドで panic することを見つけた。
release のビルドでは加算が折り返し、フォントを誤りにする。
FreeType は同じフォントを誤りにせずに読む。

この ADR は、ストライクの大きさを FreeType の `pcf_load_font` と同じ式で計算し、範囲の外の性質の値を FreeType と同じく切り詰めることを決める。
加えて、PCF のモジュール全体に置いた `clippy::arithmetic_side_effects` の許可をやめる。

## 調査した事項

調べたのは main の `589b9ed6` と、`testdata.lock` で固定した FreeType 37515cf5 である。

### sofel の今の作り

- `crates/sofel-bitmapfont/src/noalloc/pcf.rs` は、モジュールの頭で `clippy::arithmetic_side_effects` と `clippy::indexing_slicing` を許す（`:3`）。
  ワークスペースは `arithmetic_side_effects` を `deny` にしている（`Cargo.toml:20`）。
  `crates/sofel-bitmapfont/src/pcf.rs` もモジュールの頭で同じ二つを許す（`:4`）。
- ストライクの大きさは `noalloc/pcf.rs:334-362` で計算する。
  - PIXEL_SIZE は絶対値を 32767 で頭打ちにする（`:334-337`）。
  - POINT_SIZE、RESOLUTION_Y、RESOLUTION_X は絶対値を取るだけで、上限を置かない（`:338-340`）。
  - 点の大きさは、32 ビットで `POINT_SIZE * 64 * 7200` を `checked_mul` で求め、`(v + 36135) / 72270` で丸める（`:343-347`）。
  - 縦の ppem は、`size * RESOLUTION_Y` を `checked_mul` で求め、`(v + 36) / 72` で丸める（`:351-354`）。
    この `+ 36` は検査されない。
  - 横の ppem は、`y * RESOLUTION_X` を `checked_mul` で求め、`(v + res_y / 2) / res_y` で丸める（`:357-360`）。
    この加算も検査されない。
  - 掛け算があふれると `PcfError` を返す。
- 同じモジュールのほかの検査の無い算術（`:71`、`:72`、`:174`、`:182`、`:186`、`:189`、`:242`、`:244`、`:246`、`:257`、`:262`、`:264`、`:265`、`:267`、`:274`、`:275`、`:313`、`:314`、`:323`、`:330`、`:331`、`:332`）は、ディレクトリの件数（`:61`）、性質の件数（`:167`）、メトリクスの件数（`:216`）、文字の範囲（`:310`）などの先の検査で値の範囲が限られている。

### FreeType 37515cf5

`src/pcf/pcfread.c` の `pcf_load_font` は、ストライクの大きさを次のとおり計算する。
どの値も誤りにせず、範囲の外の値は切り詰める。

- POINT_SIZE の絶対値が 0x504C2 を超えれば、点の大きさを 0x7FFF にする（`:1606-1608`）。
  そうでなければ `MulDiv(|POINT_SIZE|, 64 * 7200, 72270)` とする（`:1613`）。
- PIXEL_SIZE の絶対値が 0x7FFF を超えれば、縦の ppem を `0x7FFF << 6` にする。
  そうでなければ `|(FT_Short)PIXEL_SIZE| << 6` とする（`:1618-1633`）。
- RESOLUTION_X と RESOLUTION_Y は、絶対値が 0x7FFF を超えれば 0x7FFF にする。
  そうでなければ `|(FT_Short)値|` とする（`:1635-1667`）。
- 縦の ppem が 0 なら、点の大きさにする。
  RESOLUTION_Y が 0 でなければ、`MulDiv(縦の ppem, RESOLUTION_Y, 72)` にする（`:1669-1674`）。
- RESOLUTION_X と RESOLUTION_Y がどちらも 0 でなければ、横の ppem を `MulDiv(縦の ppem, RESOLUTION_X, RESOLUTION_Y)` にする。
  そうでなければ縦の ppem と同じにする（`:1675-1680`）。
- `FT_MulDiv` は、64 ビットの符号なしの整数で `(a * b + c / 2) / c` を計算する（`src/base/ftcalc.c:161-180`）。

### 確かめ

2026-12-08 に、`crates/sofel-bitmapfont/tests/data/mono.pcf`（POINT_SIZE 80、RESOLUTION_X と RESOLUTION_Y は 72、PIXEL_SIZE は無い）の性質を書き換えたフォントを作った。
FreeType は `tools/ft-dump --sbit` の `strike` の行（大きさ、横の ppem、縦の ppem）で、sofel は `PcfFont::parse` と `ppem_26_6` で読んだ。
入力はリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の入力をテストの中で作る。

| 書き換え | FreeType | sofel（release） | sofel（`overflow-checks` 有り） |
| --- | --- | --- | --- |
| 元のまま | 510、510、510 | (510, 510) | 同じ |
| POINT_SIZE 40、RESOLUTION_Y 16843009 | 255、255、116050 | `PcfError` | `noalloc/pcf.rs:353` で panic |
| POINT_SIZE 40、RESOLUTION_Y 16843008 | 255、255、116050 | `PcfError` | `:359` で panic |
| POINT_SIZE 40、RESOLUTION_X 16843009 | 255、116050、255 | `PcfError` | `:359` で panic |
| POINT_SIZE 40、RESOLUTION_Y 32767 | 255、255、116050 | (255, 116050) | 同じ |
| POINT_SIZE 40、RESOLUTION_Y 32768 | 255、255、116050 | (255, 116053) | 同じ |
| POINT_SIZE 9320 | 59425、59425、59425 | (59425, 59425) | 同じ |
| POINT_SIZE 9321 | 59432、59432、59432 | `PcfError` | 同じ |
| POINT_SIZE 330434（0x504C2 を超える） | 32767、32767、32767 | `PcfError` | 同じ |
| POINT_SIZE −40、RESOLUTION_Y −72 | 255、255、255 | (255, 255) | 同じ |

sofel は、5 つの入力でフォントを誤りにし、1 つの入力で FreeType と違う値を返す。

### ADR と仕様書

- [ADR 0065](0065-legacy-faces-and-webfonts.md) の I1 は、同じストライクで得る値が FreeType と一致することを求める（`:29`）。
  I2 は、宣言長の算術があふれる入力を成功として返さないことを求める（`:30`）。
  ストライクの大きさは宣言長ではない。
- [ADR 0100](0100-common-face-api.md) の I4 は、共通フェイスの「換算のオーバーフロー」を失敗にする（`:152`）。
  これは、要求の ppem と UPM からの換算についての決まりである。
- PCF のストライクの大きさの式を決めた ADR は見つからなかった（`rg -n 'POINT_SIZE|RESOLUTION_Y|PIXEL_SIZE|72270' docs/adr` は 0 件）。
- 仕様書 `docs/specifications/fonts.md` の「PCF フェイス」の節（`:168-172`）は、ストライクの大きさの計算を書いていない。

## 実装すること

- `noalloc/pcf.rs` のストライクの大きさの計算を、FreeType の `pcf_load_font` と同じ式にする。
  - 性質の値の絶対値の取り方と切り詰めを、調査した事項の FreeType の節のとおりにする。
  - MulDiv は 64 ビットの符号なしの整数で計算する。
    切り詰めた後の値では、MulDiv の中の掛け算と加算は 64 ビットを超えない。
  - 横と縦の ppem が `u32` に収まらないときは、`u32::MAX` にする。
    `PcfFont::ppem_26_6` は今と同じく `(u32, u32)` を返す。
  - ストライクの大きさの計算は、どの性質の値でも panic しない。
  - 計算した横か縦の ppem が 0 のときは、今のまま `PcfError` を返す（`noalloc/pcf.rs:364-366`）。
    ほかの値では誤りを返さない。
- `noalloc/pcf.rs` と `pcf.rs` のモジュールの頭の `clippy::arithmetic_side_effects` の許可を消す。
  残る算術は、`checked_*` に直すか、関数か式の単位で許可し、値の範囲を限っている先の検査をコメントに書く。
  `clippy::indexing_slicing` の許可は、この ADR では変えない。
- 仕様書 `docs/specifications/fonts.md` の「PCF フェイス」の節に、ストライクの大きさの式と切り詰めを書く。

## 実装しないこと

- ほかのビットマップのフォント（BDF、FNT、FON、PFR のビットマップ）の算術を見直すこと。
  `rg -n 'allow\(clippy::arithmetic_side_effects' crates` で、モジュール全体の許可を持つビットマップのフォントは PCF の二つだけだった。
  PFR は関数の単位の許可（`crates/sofel-pfr/src/lib.rs:146`、`:152`、`:158`、`:313`、`:484`、`:492`）で、この ADR の外とする。
- 共通フェイスの要求の ppem の換算の決まり（[ADR 0100](0100-common-face-api.md) の I4）を変えること。
- FreeType のトレースの出力（切り詰めたときの警告）に当たるものを出すこと。

## 不変条件

- I1: どの PCF の性質の値でも、ストライクの大きさの計算は panic せず、計算した横か縦の ppem が 0 のときだけ誤りを返す。
- I2: FreeType の横と縦の ppem がどちらも `u32` に収まるとき、`PcfFont::ppem_26_6` は FreeType の `strike` の横と縦の ppem と等しい。
- I3: FreeType の横か縦の ppem が `u32` に収まらないとき、`PcfFont::ppem_26_6` のその値は `u32::MAX` である。
- I4: 性質の値が FreeType の切り詰めの境界の中にある PCF のフォントの `ppem_26_6` は、この ADR の前に誤りでなかったものについて、前と同じである。

境界の入力は次のとおりである。
期待の三つの数は、FreeType の大きさ、横の ppem、縦の ppem である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `mono.pcf` のまま | 510、510、510 | I2, I4 |
| POINT_SIZE 40、RESOLUTION_Y 16843009 | 255、255、116050 | I1, I2 |
| POINT_SIZE 40、RESOLUTION_X 16843009 | 255、116050、255 | I1, I2 |
| POINT_SIZE 40、RESOLUTION_Y 32767 | 255、255、116050 | I2, I4 |
| POINT_SIZE 40、RESOLUTION_Y 32768 | 255、255、116050 | I2 |
| POINT_SIZE 9320 | 59425、59425、59425 | I2, I4 |
| POINT_SIZE 9321 | 59432、59432、59432 | I1, I2 |
| POINT_SIZE 330434 | 32767、32767、32767 | I1, I2 |
| POINT_SIZE −40、RESOLUTION_Y −72 | 255、255、255 | I2, I4 |
| PIXEL_SIZE 32767、RESOLUTION_Y 1、RESOLUTION_X 32767 | 横は `u32::MAX`、縦は 2097088 | I1, I2, I3 |
| 性質の値が `i32::MIN` と `i32::MAX` の組み合わせ | panic せず、FreeType と同じか `u32::MAX` | I1, I2, I3 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-bitmapfont -p sofel-conformance` で通る。
  I1 のテストは、`overflow-checks` を有効にしたテストのビルド（`cargo test` の既定）で通る。
- A2: `cargo clippy -p sofel-bitmapfont --all-targets -- -D warnings` が、モジュールの頭の `arithmetic_side_effects` の許可なしで通る。
- A3: [ADR 0065](0065-legacy-faces-and-webfonts.md) の PCF の FreeType との突き合わせの適合テストが、今と同じく通る。

## テスト設計

- 入力のフォントは、テストの中で `mono.pcf` の性質の値を書き換えて作る。
- `adr0182_i1_size_properties_never_panic`（sofel-bitmapfont）：性質の値に `0`、`1`、`−1`、`0x7FFF`、`0x8000`、`0x504C2`、`0x504C3`、`i32::MAX`、`i32::MIN` を組み合わせ、panic せず、計算した ppem が 0 になる組み合わせだけで `PcfError` を返すことを確かめる。
- `adr0182_i2_i3_sizes_match_freetype`（sofel-conformance）：境界の表の入力を FreeType（`tools/ft-dump --sbit`）と sofel で読み、横と縦の ppem が等しいか、FreeType の値が `u32` を超えるときに `u32::MAX` であることを確かめる。
- I4 の今の値との一致は、`adr0182_i2_i3_sizes_match_freetype` の境界の中の行と、A3 の適合テストで確かめる。

## トレードオフ

- 今は誤りにしていた、性質の値の大きなフォントを読むようになる。
  FreeType も読むので、[ADR 0065](0065-legacy-faces-and-webfonts.md) の I1 に合う。
- 点の大きさは、FreeType と同じく、|POINT_SIZE| が 0x504C2 のとき 2,097,083 で、0x504C3 のとき 32767 に飛ぶ。
  FreeType の切り詰めの式（注釈の `0x7FFF * 72270/7200`）が 26.6 の 64 倍を含まないためで、sofel もこの飛びをそのまま写す。
- `u32::MAX` への切り詰めは、FreeType の値と違う値を返す。
  この値は `u16` の要求の ppem に丸めて一致することが無いので、ストライクの選び方は FreeType と同じになる。
- モジュール全体の許可をやめるので、PCF の読み込みの算術を変えるたびに、値の範囲を書くか `checked_*` を使う手間が増える。

## 参考文献

- [docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- FreeType 37515cf5: `src/pcf/pcfread.c`（`pcf_load_font`）、`src/base/ftcalc.c`（`FT_MulDiv`）
- X Logical Font Description Conventions（POINT_SIZE、PIXEL_SIZE、RESOLUTION_X、RESOLUTION_Y）
- [ADR 0065](0065-legacy-faces-and-webfonts.md)、[ADR 0100](0100-common-face-api.md)
