# ADR 0197: トラックカーニングをトレイトで引き、32 ビットを超える値を飽和させ、Windows FNT の charmap を返す

Status: accepted-pending

## 文脈

[ADR 0193](0193-freetype-face-property-queries.md) は、BDF と PCF の属性、文字集合、トラックカーニング、フォントの形式名、言語タグを引く API を決めた。
その実装（PR #518）で、トラックカーニングについて [ADR 0193](0193-freetype-face-property-queries.md) の本文と違う形をとった点が 2 つあった。

- [ADR 0193](0193-freetype-face-property-queries.md) は `Type1Face` に `track_kerning` を足すと決めた（`0193:108-109`）。
  実装は、`sofel_font` にトレイト `TrackKerning` を置き、`Type1Face` に実装した。
- [ADR 0193](0193-freetype-face-property-queries.md) の I3 は、結果が `FT_Get_Track_Kerning` の結果に等しいことを求める（`0193:154`）。
  実装は、FreeType の結果が 32 ビットに収まらないときに飽和させ、その場合は I3 が成り立たない。

また、PR #518 は、Windows FNT のフェイスの `ft_charmaps` を空にした。
[ADR 0193](0193-freetype-face-property-queries.md) は、BDF と PCF の charmap だけを決めていた（`0193:105`）。

メンテナーは、2026-12-09 に、PR #518 をマージし、これらを後の ADR で直すと決めた。
この ADR は、[ADR 0193](0193-freetype-face-property-queries.md) のこれらの部分を置きかえ、Windows FNT の charmap を決める。

この ADR で「Windows FNT のフェイス」は、FNT のファイルのフェイスと、FON のファイルの中のフェイスの両方を指す。

## 調査した事項

調べたのは、sofel の main の `d9143ce9` と、`target/testdata/freetype` の `37515cf5`（2.15.0）である。

### トレイトにした理由

- `Type1Face` は `sofel-type1` の型である（`crates/sofel-type1/src/face.rs:29`）。
  `sofel-font` はそれを再び公開しているだけである（`crates/sofel-font/src/lib.rs:49`）。
- [ADR 0003](0003-crate-layers.md) は、`sofel-type1` の依存を「なし」と定める（`0003:47`）。
  `sofel-type1` の `Cargo.toml` にも `[dependencies]` が無い。
  そのため、`sofel-type1` の中では、[ADR 0193](0193-freetype-face-property-queries.md) が使うと決めた `sofel_geom::Fixed`（`0193:109`）を使えない。
- Rust では、ほかのクレートの型に固有のメソッドを足せない。
  そのため、`sofel-font` の中で `Type1Face` に `track_kerning` を足すには、トレイトを使うことになる。
- 実装は、`sofel_font::TrackKerning` トレイト（`crates/sofel-font/src/face.rs:401-411`）に `fn track_kerning(&self, point_size: Fixed, degree: i32) -> Option<Fixed>` を置き、`Type1Face` に実装した（`:413-437`）。
  トレイトは `sofel_font` から公開している（`crates/sofel-font/src/lib.rs:60`）。

### FreeType の結果が 32 ビットを超えるとき

- `T1_Get_Track_Kerning` は、大きさが最小の大きさより小さければ最小の値を、最大の大きさより大きければ最大の値を返す。
  その間は、`FT_MulDiv( ptsize - min_ptsize, max_kern - min_kern, max_ptsize - min_ptsize ) + min_kern` を返す（`src/type1/t1afm.c:389-398`）。
- `FT_MulDiv` は、3 つの引数の符号を外して 64 ビットの符号なし整数で `(a * b + c / 2) / c` を計算し、符号を付けて `FT_Long` に戻す（`src/base/ftcalc.c:161-180`）。
  割る数が 0 のときは、`0x7FFFFFFF` に符号を付けて返す。
  符号は 3 つの引数の符号の積で、`b`（max_kern − min_kern）が 0 のときは正になる（`ftcalc.c:59-67`）。
- AFM の値は `PS_Conv_ToFixed` で読み（`src/psaux/afmparse.c:426-428`）、あふれたときは `0x7FFFFFFF` に抑える（`src/psaux/psconv.c:356-357`）。
- 補間の枝では、`0 <= a <= c` なので、`c` が 0 でなければ結果は min_kern と max_kern の間にあり、32 ビットに収まる。
  そのため、32 ビットを超えうるのは、最小の大きさと最大の大きさが等しく、大きさもそれに等しい行だけで、結果は `±0x7FFFFFFF + min_kern` である。
  - max_kern が min_kern 以上のときは `0x7FFFFFFF + min_kern` で、min_kern が正なら 32 ビットを超える。
  - max_kern が min_kern より小さいときは `−0x7FFFFFFF + min_kern` で、min_kern が −2 以下なら 32 ビットを超える。
- `FT_Fixed` は `signed long` である。
  照合に使う `ft-dump` を動かす Linux と macOS（LP64）では 64 ビットで、32 ビットを超える値をそのまま返す。
  Windows（LLP64）では `long` が 32 ビットなので、同じ入力の結果は環境によって違いうる（推測。Windows では動かしていない）。
- `sofel_geom::Fixed` は 32 ビットの 16.16 である（`crates/sofel-geom/src/fixed.rs:23`）。
- 実装は、64 ビットで計算した値が `i32` に収まらないとき、`i32::MIN` か `i32::MAX` に飽和させる（`crates/sofel-font/src/face.rs:432-436`）。
  照合のテスト `adr0193_i3_track_kerning_matches_freetype` は、`ft-dump` のすべての値を `i32` の範囲に切り詰めてから比べる（`crates/sofel-conformance/tests/adr0193_face_properties.rs:285-291`、`:300`）。
  飽和を起こす AFM の行（`TrackKern 2 20 1 20 3`、`:248`）は、ほかの行と同じテストの中にある。
- 仕様書（`docs/specifications/fonts.md:247-251`）と `sofel.h`（`crates/sofel-capi/include/sofel.h:4766-4773`）は、すでにトレイトと飽和を書いている。

### Windows FNT の charmap

- FreeType の Windows FNT のドライバは、フェイスごとに、条件なしに charmap を 1 つ作る（`src/winfonts/winfnt.c:878-900`）。
  ヘッダーの文字集合が `FT_WinFNT_ID_MAC`（77、`include/freetype/ftwinfnt.h:156`）なら platform 1、それ以外なら platform 0 とし、encoding はどちらも 0 である。
  platform 1 のときの encoding の代入は、コメントで外されている（`winfnt.c:892`）。
- この charmap は、文字の番号から `first_char` を引いた値が `last_char - first_char + 1` より小さいとき、その値に 1 を足したグリフ番号を返す（`winfnt.c:648-680`）。
- sofel の `BitmapFace::ft_charmaps` は、Windows FNT のフェイスに空の一覧を返す（`crates/sofel-font/src/bitmap_face.rs:160-176`）。
  仕様書は「FNT と FON のフェイスは空の列を返す」（`docs/specifications/fonts.md:246`）、`sofel.h` は「None for FNT and FON」（`sofel.h:4756`）と書く。
  `FtCharmapSource::Bitmap` の注釈も、BDF と PCF のフェイスだけを挙げる（`crates/sofel-font/src/ft_slot.rs:258-259`）。
- 照合用のフォントの Windows FNT は、FON のファイルである（`crates/sofel-conformance/tests/adr0193_face_properties.rs:381` の `spleen-8x16.fon`）。

## 実装すること

### トラックカーニング

- `track_kerning` は、`sofel_font` のトレイト `TrackKerning` のメソッドとし、`Type1Face` に実装する。
  名前、引数、戻り値は、[ADR 0193](0193-freetype-face-property-queries.md) のとおりとする。
  これは `0193:108` の「`Type1Face` に `track_kerning(...)` を足す」を置きかえる。
- FreeType の計算を 64 ビットで行い、その値が `i32` に収まらないときは、`i32::MIN` か `i32::MAX` に飽和させる。
  PR #518 の実装と、仕様書と `sofel.h` の記述はこのとおりなので、変えない。

### Windows FNT の charmap

- `BitmapFace::ft_charmaps` は、Windows FNT のフェイスに、FreeType と同じ規則で決めた charmap を 1 つ返す。
  platform と encoding の ID は、ヘッダーの文字集合が 77 なら (1, 0)、ほかは (0, 0) とし、`format` は −1、`FtCharmapSource` は `Bitmap` とする。
  これは `0193:105` の「BDF と PCF のフェイスでは」を「BDF、PCF、Windows FNT のフェイスでは」に広げる。
- 仕様書の `BitmapFace::ft_charmaps` の項（`fonts.md:246`）、`sofel.h` の注釈（`:4756`）、`bitmap_face.rs` と `ft_slot.rs` の注釈を、Windows FNT の charmap に合わせて直す。
- Windows FNT の charmap で文字を引く関数は、この ADR では足さない。

### ADR のステータス

この ADR を採択するプルリクエストで、[ADR 0193](0193-freetype-face-property-queries.md) の Status を `superseded` にし、次の変更を記録する。

- `{"part":"実装すること > Rust の API","by":["docs/adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md"],"kind":"supplement","note":"track_kerning を TrackKerning トレイトのメソッドにし、ft_charmaps の対象に Windows FNT を足す"}`
- `{"part":"不変条件 > I3","by":["docs/adr/0197-track-kerning-trait-saturation-and-fnt-charmap.md"]}`

## 実装しないこと

- `sofel-type1` を `sofel-geom` に依存させること。
  [ADR 0003](0003-crate-layers.md) のクレートの層を変えることになる。
- `track_kerning` の戻り値を 64 ビットにすること。
  `Fixed` の型をほかの API とそろえることを優先する。
- Windows での FreeType の結果（32 ビットの `long`）に合わせること。
- Windows FNT の charmap で文字を引く関数（`ft_charmap_glyph` に当たるもの）。

## 不変条件

- `I1`：どの AFM、degree、大きさでも、`TrackKerning::track_kerning` の結果は、LP64 の `FT_Get_Track_Kerning` の結果を `i32` の範囲に飽和させた値に等しい。
  一致する行が無いときは `None` である。
  これは [ADR 0193](0193-freetype-face-property-queries.md) I3 と、その境界の表の「最小と最大の大きさが等しく、大きさもそれに等しい」の行（`0193:179`）の期待を置きかえる。
- `I2`：どの Windows FNT のフェイスでも、`ft_charmaps` は 1 つの charmap を返し、その platform と encoding の ID は FreeType の charmap と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 最小と最大の大きさが等しく、大きさもそれに等しく、min_kern が正で、max_kern が min_kern 以上の行 | `i32::MAX` | I1 |
| 最小と最大の大きさが等しく、大きさもそれに等しく、min_kern が −2 以下で、max_kern が min_kern より小さい行 | `i32::MIN` | I1 |
| 最小と最大の大きさが等しく、大きさもそれに等しく、min_kern が 0 の行 | `0x7FFFFFFF`（飽和なし） | I1 |
| 補間の範囲の中の大きさ | FreeType の値そのもの | I1 |
| degree の一致する行が無い AFM | `None` | I1 |
| 文字集合が 0 の Windows FNT | (0, 0) の charmap が 1 つ | I2 |
| 文字集合が 77 の Windows FNT | (1, 0) の charmap が 1 つ | I2 |
| 文字集合が 128 の Windows FNT | (0, 0) の charmap が 1 つ | I2 |

## 受けいれ条件

- `A1`：I1 と I2 のテストが通る。
- `A2`：照合用のフォントの Windows FNT（FON の中のフェイス）のどのフェイスでも、`ft_charmaps` が `ft-dump` の charmap の一覧と等しい。

## テスト設計

- I1 は、`sofel-conformance` のテストで確かめる。
  飽和を起こす AFM の行を、`adr0193_i3_track_kerning_matches_freetype` から新しいテスト `adr0197_i1_…` に移し、そのテストで飽和の行を `ft-dump` と比べる。
  `adr0193_i3_…` は、切り詰めの無い行だけで比べる。
- I2 は、`sofel-conformance` の統合テストで、文字集合を変えた Windows FNT を組み、`ft-dump` にもかけて比べる。
  テストの名前は `adr0197_i2_…` とする。
  テストを先に書き、今の空の一覧で失敗することを確かめてから実装する。
- A2 は、`sofel-conformance` で、照合用のフォントの FON を `ft-dump` の charmap の一覧と比べる。

## トレードオフ

- トレイトにすると、呼ぶ側は `use sofel_font::TrackKerning` を書く必要がある。
  `sofel-type1` の依存を「なし」のままにすることを優先する。
- 飽和させると、最小と最大の大きさが等しい退化した AFM の行で、値が FreeType と違う。
  `Fixed` の型をほかの API とそろえることを優先する。

## 参考文献

- [ADR 0003](0003-crate-layers.md)：クレートの層と依存の向き。
- [ADR 0193](0193-freetype-face-property-queries.md)：BDF と PCF の属性、トラックカーニングなどを引く API。
- FreeType 2.15.0 の `src/type1/t1afm.c`、`src/base/ftcalc.c`、`src/psaux/afmparse.c`、`src/psaux/psconv.c`、`src/winfonts/winfnt.c`、`include/freetype/ftwinfnt.h`。
- PR #518（https://github.com/tett23/sofel/pull/518）：[ADR 0193](0193-freetype-face-property-queries.md) の実装。
