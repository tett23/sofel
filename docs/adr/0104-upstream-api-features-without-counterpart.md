# ADR 0104: HarfBuzz と FreeType の API のうち、sofel に対応の無いものの扱い

Status: superseded [{"part":"形式14の扱い（I1、I2、I5）、分解を止めた後の誤り","by":["docs/adr/0108-implementation-readings-of-0102-0104-0107.md"]}]

## 文脈

2026-12-02 に、sofel の C ABI（`crates/sofel-capi/include/sofel.h`）と、HarfBuzz と FreeType の公開の API の、インターフェースの設計を比べた。
比べたのは、HarfBuzz の `4cbeba18e`（15.1.0 から17コミット後）と FreeType の `c4a3c188e`（2.15.0 から20コミット後）の木である。引いた宣言と処理は、15.1.0 と 2.15.0 のタグの木でも確かめなおす（テスト設計）。
多くの違いは、[ADR 0015](0015-c-abi.md) の決めた形（不変のフォント、値として渡す位置と大きさ、呼び出し側が持つ作業領域、誤りの番号）から来ている。
そのうえで、HarfBuzz や FreeType から移る利用者が、sofel に同じ形の無いものが6つ見つかった。
そのうち `hb_paint_funcs` は、sofel の命令の配列から呼び出し側で作れる。残りの5つは、sofel の関数の組み合わせでも置きかえられない。

- `FT_Set_Charmap`：文字からグリフを引く charmap を選ぶ。
- 途中で止められる輪郭の分解（`FT_Outline_Decompose` のコールバックが0以外を返すと止まる）。
- `FT_Property_Set`：モジュールの設定。
- `hb_paint_funcs`：カラーグリフの描画の命令をコールバックで受けとる。
- `hb_font_funcs`：フォントの値を引く関数を差しかえる。
- `FT_Memory`：確保の関数を差しかえる。

この ADR は、それぞれを sofel に足すか、足さないかを決める。

## 調査した事項

- `sofel.h` に、charmap を選ぶ関数は無い（`grep -n 'set_charmap\|select_charmap' crates/sofel-capi/include/sofel.h` は0件）。`sofel_font_nominal_glyph`（`sofel.h:650`）は、HarfBuzz が選ぶ cmap のサブテーブルで文字を引く（`sofel.h:642-643`）。FreeType で `FT_Set_Charmap` の後に `FT_Get_Char_Index` を呼んだ結果に当たる関数は無い。
- [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) は、FreeType が持つ charmap の一覧を、FreeType と同じ順に返す `sofel_font_ft_charmaps` を足すと決めた（採択済み、未実装）。
- `sofel_outline_decompose`（`sofel.h:1854-1859`）は、5つのペンの関数を受けとる。ペンの関数の型はどれも `void` を返す（`sofel.h:1500-1540`）ので、呼び出し側は分解を途中で止められない。FreeType の `FT_Outline_Decompose` は、コールバックが0以外を返すと分解をやめ、その値を返す（FreeType の `include/freetype/ftimage.h` の各コールバックの説明（`ftimage.h:520`、`:549`、`:583`、`:619` の「Error code. 0 means success.」）と、`src/base/ftoutln.c:137-139` の、コールバックが0以外を返すと `Exit` に抜ける処理）。
- FreeType の `FT_Set_Charmap` は、形式14の charmap を選べない（`src/base/ftobjs.c:3807-3814`）。`tools/ft-dump/ft-dump.c:1348` も、形式14の charmap では文字をたどらない。
- FreeType の `FT_Get_Next_Char` は、cmap がグリフの数以上のグリフを返した文字を飛ばす（`src/base/ftobjs.c:4024-4029`）。`FT_Get_Char_Index` も、グリフの数以上のグリフを0とする（`:3976-3977`）。`FT_Get_First_Char` は、文字0が0以外のグリフに引けるときだけ（0、そのグリフ）を返し、それ以外は `FT_Get_Next_Char(face, 0)` を返す（`:3988-4005`）。
- `sofel.h:12-14` は、誤りうる関数の戻り値を `SOFEL_OK` か負の `SOFEL_ERROR_*` と決め、出力の引数は成功のときだけ書く。`sofel_outline_decompose` も誤りの番号を返す（`crates/sofel-capi/src/lib.rs:3063`）。
- FreeType の `FT_Property_Set` に当たる設定のうち、ヒンタの設定は [ADR 0086](0086-hinting-module-properties.md)（採択済み、未実装）が扱う。[ADR 0086](0086-hinting-module-properties.md) は、設定をライブラリの状態ではなく、ロードの指定として受けとると決めている（`docs/adr/0086-hinting-module-properties.md:55`）。
- カラーグリフの描画は、`sofel_paint_commands_t`（`sofel.h:2674-2678`）の命令の配列で返す（`sofel.h:2697`）。命令の配列を読めば、`hb_paint_funcs` の各コールバックを呼ぶ形は、呼び出し側で作れる。
- sofel のフォントは、渡したバイト列だけから値を引く不変の値である（[ADR 0015](0015-c-abi.md)、[ADR 0010](0010-font-foundation.md)）。`sofel.h` に、値を引く関数を差しかえる型は無い。関数ポインタの型は、ペンの5つ、`sofel_diagnostic_func_t`、`sofel_detail_func_t`、`sofel_sweep_tile_func_t` だけである（`sofel.h:1500-1540`、`:2235`、`:2324`、`:2989`）。
- ライブラリのクレートは `#![no_std]` で、確保が要るクレートは `alloc` を使う（[ADR 0004](0004-wasm-and-no-std.md) の `docs/adr/0004-wasm-and-no-std.md:12`、`:16`）。Rust の確保は、バイナリに1つの大域のアロケータを通る。`sofel.h` に、確保の関数を渡す口は無い。
- [ADR 0015](0015-c-abi.md) は、`hb_*` と `FT_*` と互換の層を、別の ADR で判断すると決めている（`docs/adr/0015-c-abi.md:88`、`:97`）。
- 比べた結果は `target/handoff/interface-diff-2026-12-02.md` にまとめた（リポジトリの外の作業の記録）。

## 実装すること

### 足すもの

- **charmap を指定して文字を引く**：`FT_Set_Charmap` の後の `FT_Get_Char_Index`、`FT_Get_First_Char`、`FT_Get_Next_Char` に当たる関数を足す。charmap は、状態として選ばず、[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) の `sofel_font_ft_charmaps` の一覧の番号で、呼び出しのたびに渡す。
  - `int32_t sofel_font_ft_charmap_glyph(const sofel_font_t *font, size_t charmap, uint32_t code, uint32_t *glyph)`：その charmap で文字をグリフに引く。`FT_Get_Char_Index` と同じく、グリフの数以上のグリフは0とみなす。0に引ける文字は `SOFEL_ERROR_NOT_FOUND`。
  - `int32_t sofel_font_ft_charmap_next(const sofel_font_t *font, size_t charmap, uint32_t code, uint32_t *next_code, uint32_t *glyph)`：`code` より大きい文字のうち、0以外のグリフに引ける最初のものを返す。グリフの数以上のグリフに引く文字は、`FT_Get_Next_Char` と同じく飛ばす。無ければ `SOFEL_ERROR_NOT_FOUND`。
  - FreeType の `FT_Get_First_Char` から始まる列は、文字0を `sofel_font_ft_charmap_glyph` で引き、続けて `sofel_font_ft_charmap_next` を `code` = 0 から呼んで作る。
  - 番号が一覧の数以上なら `SOFEL_ERROR_INVALID_ARGUMENT`。番号が形式14の charmap を指すときも、FreeType がその charmap を選べないので、`SOFEL_ERROR_INVALID_ARGUMENT` とする。
  - 出力の引数は、成功のときだけ書く。
  - FreeType が作る charmap（グリフ名からの（3、1）、CFF の Encoding からの platform 7）でも、FreeType と同じ結果を返す。
- **途中で止められる輪郭の分解**：`sofel_outline_decompose_until` を足す。
  - ペンの関数は、`int32_t` を返す5つの型 `sofel_move_to_until_func_t`、`sofel_line_to_until_func_t`、`sofel_quad_to_until_func_t`、`sofel_cubic_to_until_func_t`、`sofel_close_until_func_t` とする。引数は、いまのペンの関数と同じである。
  - 関数は、出力の引数 `int32_t *pen_result` を持つ。ペンの関数が0以外を返すと、分解をやめ、その値を `*pen_result` に書き、`SOFEL_OK` を返す。最後まで分解したら、`*pen_result` に0を書き、`SOFEL_OK` を返す。止めたかどうかは `*pen_result` で分かる。戻り値の決まり（`SOFEL_OK` か負の `SOFEL_ERROR_*`、`sofel.h:12-14`）は変えない。
  - 戻り値の負の値は、これまでどおり sofel の誤りの番号だけとする。ペンの関数の返す値と sofel の誤りの番号は、戻り値と出力の引数に分かれるので、混ざらない。
  - いまの `sofel_outline_decompose` は変えない。

### 足さないもの

- **`FT_Property_Set`**：ライブラリの状態としての設定は持たない。ヒンタの設定は、[ADR 0086](0086-hinting-module-properties.md) のとおり、ロードの指定として渡す。ヒンタ以外の FreeType の設定（`FT_Property_Set` の他のモジュールの property）は、必要になったら、同じく呼び出しの引数として足す ADR を書く。
- **`hb_paint_funcs`**：コールバックの形は足さない（命令の配列で置きかえられる）。命令の配列（`sofel_paint_commands_t`）を読む形だけとする。命令の配列は値なので、呼び出し側が保存、比較、並べかえをでき、コールバックの形はその上に呼び出し側で作れる。`docs/api.md` に、命令の配列から `hb_paint_funcs` の形を作る手順を書く。
- **`hb_font_funcs`**：フォントの値を引く関数の差しかえは足さない。sofel のフォントは、バイト列だけから値を引く不変の値であり、外の関数を差しこむと、不変の値として共有できること（[ADR 0015](0015-c-abi.md) の `docs/adr/0015-c-abi.md:25`、`:48`）と、同じ入力に同じ結果を返すこと（`:21`）を、sofel が保証できなくなる。合成の太字と斜体、サブフォントのように HarfBuzz が font_funcs で行うことのうち、sofel が持つものは、それぞれの関数で渡す（[ADR 0063](0063-font-functions-and-synthesis.md)）。
- **`FT_Memory`**：確保の関数の差しかえは足さない。Rust の確保は大域のアロケータを通るので、C ABI から呼び出しごとに確保の関数を渡すことはできない。Rust から使う利用者は、`#[global_allocator]` で確保を差しかえられる。確保しないことが要る処理は、呼び出し側が作業領域を持つ形（[ADR 0015](0015-c-abi.md)）で使う。

### 文書

- `docs/api.md` に、HarfBuzz と FreeType から移る利用者のための節を足し、この ADR の6つの扱いと、インターフェースの違いを書く。
- `docs/specifications.md` の C ABI の節に、足す関数を書く。

## 実装しないこと

- `hb_*` と `FT_*` と互換の層（[ADR 0015](0015-c-abi.md) の後回しにしたもの）。
- charmap の選択を、フォントの状態として持つこと。
- `sofel_outline_decompose` の型を変えること。

## 不変条件

- I1: [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) の `sofel_font_ft_charmaps` の、形式14でない各番号の charmap と各文字について、`sofel_font_ft_charmap_glyph` の結果は、FreeType 2.15.0 でその charmap を `FT_Set_Charmap` で選んだ後の `FT_Get_Char_Index` の結果と等しい（FreeType が0を返す文字では `SOFEL_ERROR_NOT_FOUND`）。
- I2: 形式14でない各 charmap で、FreeType 2.15.0 の `FT_Get_First_Char` と `FT_Get_Next_Char` の（文字、グリフ）の列は、「文字0が `sofel_font_ft_charmap_glyph` で引けるなら（0、そのグリフ）」に、`sofel_font_ft_charmap_next` を0から `SOFEL_ERROR_NOT_FOUND` までたどった列を続けたものと等しい。
- I3: `sofel_outline_decompose_until` のペンの関数が0を返し続けるとき、呼ばれる命令の列は、同じ引数の `sofel_outline_decompose` の列と等しく、戻り値は `SOFEL_OK`、`*pen_result` は0である。
- I4: `sofel_outline_decompose_until` で、k 番目の命令のペンの関数が0以外の値 v を返すと、k+1 番目以降の命令は呼ばれず、戻り値は `SOFEL_OK`、`*pen_result` は v である。
- I5: 一覧の数以上の番号と、形式14の charmap の番号では、`sofel_font_ft_charmap_glyph` と `sofel_font_ft_charmap_next` は `SOFEL_ERROR_INVALID_ARGUMENT` を返し、出力の引数を書かない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| charmap の番号が一覧の数と等しい | `SOFEL_ERROR_INVALID_ARGUMENT` | I5 |
| 形式14の charmap の番号 | `SOFEL_ERROR_INVALID_ARGUMENT` | I5 |
| グリフの数以上のグリフに引く文字を持つ cmap | glyph は `NOT_FOUND`、next はその文字を飛ばす | I1, I2 |
| FreeType が作った（3、1）と platform 7 の charmap | FreeType と同じグリフ | I1, I2 |
| 文字の無い charmap（形式14を除く） | `next` は最初から `SOFEL_ERROR_NOT_FOUND` | I2 |
| 文字 0xFFFFFFFF の次 | `SOFEL_ERROR_NOT_FOUND` | I2 |
| 輪郭の無いグリフ | ペンは呼ばれず、0 | I3 |
| 最初の `move_to` で1を返す | ほかのペンは呼ばれず、`SOFEL_OK` と `*pen_result` = 1 | I4 |
| 最後の `close` で −5 を返す | `SOFEL_OK` と `*pen_result` = −5 | I4 |

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0104_i<n>_...` の形とする。

- I1、I2：`tools/ft-dump` の既定の出力の `cmap` と `map` の行（`ft-dump.c:1338-1360` の `dump_charmaps`）と、sofel の結果を、照合のフォントの全部で比べる。`map` の行は引ける文字だけを出すので、I1 の引けない文字は、`tools/ft-dump` に足す `--char-index FILE`（各 charmap で、`map` に出ない文字の見本と、その `FT_Get_Char_Index` の結果を出す）で確かめる。
- 照合の基準の FreeType と HarfBuzz の宣言と処理を、2.15.0 と 15.1.0 のタグの木でも確かめる。
- I5：C ABI のテストで、一覧の数と等しい番号と、形式14の番号を渡す。
- I3：照合のフォントの全グリフで、2つの分解の命令の列を比べる。
- I4：C ABI のテストで、止める位置を最初、途中、最後に変えて確かめる。

## トレードオフ

- charmap を番号で毎回渡すので、FreeType の `FT_Set_Charmap` を使うコードは、選んだ番号を呼び出し側で持つ形に変わる。代わりに、フォントは不変のまま、スレッドの間で共有できる。
- ペンの関数の型が2組になる。代わりに、いまの利用者の型を変えずに、止められる分解を使える。
- `hb_font_funcs` と `FT_Memory` を足さないので、それに頼る利用者は sofel に移れない。代わりに、sofel は同じ入力に同じ結果を返すことと、`no_std` の作りを保てる。

## 参考文献

- [ADR 0004](0004-wasm-and-no-std.md)、[ADR 0010](0010-font-foundation.md)、[ADR 0015](0015-c-abi.md)、[ADR 0063](0063-font-functions-and-synthesis.md)、[ADR 0086](0086-hinting-module-properties.md)、[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)
- FreeType 2.15.0 `include/freetype/freetype.h`（`FT_Set_Charmap`、`FT_Get_Char_Index`、`FT_Get_First_Char`、`FT_Get_Next_Char`）、`include/freetype/ftoutln.h`（`FT_Outline_Decompose`）、`include/freetype/ftmodapi.h`（`FT_Property_Set`）、`include/freetype/ftsystem.h`（`FT_Memory`）
- HarfBuzz 15.1.0 `src/hb-font.h`（`hb_font_funcs_t`）、`src/hb-paint.h`（`hb_paint_funcs_t`）
