# ADR 0180: TrueType の命令の実行に、FreeType と同じ LOOPCALL と負のジャンプの上限を置く

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「プログラム」は、TrueType の命令の列で、フォントプログラム（fpgm）、準備プログラム（prep）、グリフの命令の三つを指す。
  複合グリフでは、成分と複合のグリフの命令を、それぞれ別のプログラムと数える。
- 「一回の実行」は、一つのプログラムを始めから終わりまで実行することを指す。
  sofel では `tt_hint.rs` の `execute` の一回の呼び出し、FreeType では `TT_Run_Context` の一回の呼び出しである。
- 「負のジャンプ」は、JMPR、JROT、JROF のうち、飛ぶ量が負のものを実行することを指す。
- 「LOOPCALL の累計」は、一回の実行の中の LOOPCALL の回数の引数のうち、正のものの和を指す。
- 「上限 M」は、FreeType が一回の実行ごとに決める、LOOPCALL の累計と負のジャンプの回数の上限を指す（式は調査した事項に書く）。

2026-12-08 の 2 回目のセキュリティの監査（[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md) の指摘 2）は、TrueType の命令の上限が命令の数 1,000,000 だけであることを見つけた。
点の数に比例する命令（IUP など）を小さいループで回すと、1 KB 弱のフォントの一つのグリフのネイティブのヒントで、約 1 分の CPU を使う。
FreeType は、LOOPCALL の累計と負のジャンプの回数にも上限を置き、同じフォントを 0.01 秒ほどで読む。

この ADR は、FreeType と同じ上限 M を sofel に置くことを決める。
加えて、グリフの命令の実行がこれらの上限で止まったときの振る舞いを、FreeType の既定（pedantic でないヒント）に合わせる。

## 調査した事項

調べたのは main の `589b9ed6` と、`testdata.lock` で固定した FreeType 37515cf5（2.15.0）である。

### sofel の今の作り

- 命令の数の予算は、`crates/sofel-outline/src/tt_hint.rs:1026` の `execute` が `&mut 1_000_000` として作る。
  名前の付いた定数は無い。
- 予算は `execute` の一回の呼び出しごとに作る。
  fpgm（`:766`）、prep（`:774`）、グリフの命令（`:854`）は、それぞれ別の予算を持つ。
  複合グリフの命令も、`hint_composite` から `execute_glyph` を通るので、別の予算になる（`:608-630`）。
- 予算は、一つの命令ごとに 1 減る（`:1044`）。
  FLIPPT（`:1547`）、FLIPRGON と FLIPRGOFF（`:1562-1564`）、CALL と LOOPCALL の一回の呼び出し（`:1706`）、IDEF の呼び出し（`:1872`）も減らす。
  IUP は点の数に比例する処理をするが、予算は 1 しか減らさない。
- 予算を使い切ると、`Error::ExecutionLimit` を返す（`:149`）。
- 呼び出しの深さの上限は 32 で、超えると `Error::StackOverflow` を返す（`:1701`、`:1869`）。
- スタックの大きさは `maxStackElements + max(maxStackElements / 2, 128)` で、FreeType と同じ式である（`:753-754`）。
- LOOPCALL の累計と、負のジャンプの回数には、上限が無い（`:1689-1716`、`:1839-1860`）。
- グリフの命令のどの誤りも、`hint_outline` が `OutlineError::InvalidOutline` に変える（`:657-659`）。
  呼び出し側はそれをそのまま返すので、グリフの読み込みが失敗する（`crates/sofel-outline/src/lib.rs:1503-1513`、`:1646-1653`）。
- fpgm と prep の誤りも `InvalidOutline` になり（`tt_hint.rs:605`）、そのサイズのグリフの読み込みはすべて失敗する（`lib.rs:992-996`）。
- TrueType の命令を実行するのは `tt_hint.rs` だけである。
  C の ABI の `sofel_outline_load_with_hint`（`crates/sofel-capi/src/lib.rs:3011`）も、同じ解釈器を通る。

### FreeType 37515cf5

- 命令の数の上限は 1,000,000 である（`include/freetype/config/ftoption.h:820-821`）。
  `TT_RunIns` の局所変数で数え、超えると `Execution_Too_Long` を返す（`src/truetype/ttinterp.c:6860`、`:6867`）。
  FreeType は、オペコード一つを 1 と数え、FLIPPT や CALL などで余分に数えない（`ttinterp.c:6860`、`:6867`）。
- 上限 M は、`TT_Run_Context` が一回の実行ごとに計算し、LOOPCALL の累計と負のジャンプの回数を 0 に戻す（`ttinterp.c:7562-7580`）。
  - グリフの命令（点の数 n が 0 でない）では、`max(50, 10 * n) + max(50, cvtSize / 10)` である（`:7563-7567`）。
    n には、4 つの幻の点が入る（`src/truetype/ttgload.c:769`）。
  - fpgm と prep（n が 0）では、`300 + 22 * cvtSize` である（`:7569`）。
  - どちらも、`100 * グリフの数` で頭打ちにする（`:7573-7575`）。
  - 負のジャンプの上限は、LOOPCALL と同じ値である（`:7580`）。
- 負のジャンプは `Ins_JMPR` で数え、回数を 1 足した値が M を超えると `Execution_Too_Long` を返す（`:3264-3269`）。
  JROT と JROF も `Ins_JMPR` を呼ぶ（`:3284`、`:3299`）。
- LOOPCALL は、回数の引数を累計に足してから M と比べ、超えると `Execution_Too_Long` を返す（`:3588-3590`）。
  上限は、一回の LOOPCALL ではなく累計にかかる。
- 呼び出しの深さの上限は 32 である（`:374`、`:3494`、`:3569`）。
- `TT_Hint_Glyph` は、グリフの命令の誤りを、pedantic のときだけ返す（`ttgload.c:847-849`）。
  pedantic でないときは誤りを捨て、その時点までに命令が動かした点で、ドロップアウトの方式の記録と幻の点の扱いを続ける（`:851-860`）。
  `FT_Load_Glyph` は誤りを返さない。
- fpgm の誤りは `size->bytecode_ready` に、prep の誤りは `size->cvt_ready` に残り（`src/truetype/ttobjs.c:983`、`:1064`）、そのサイズのヒント付きの読み込みはすべてその誤りを返す（`ttgload.c:2232-2233`、`:2278-2283`）。

### 確かめ

2026-12-08 に、グリフ数 2 のフォントで、次の二つの形のグリフを作り、FreeType（`FT_LOAD_NO_AUTOHINT | FT_LOAD_NO_BITMAP`、v40）と sofel（`load_with_hint` の v40）で、ppem 16 で読んだ。
入力と計測の道具はリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の入力をテストの中で作る。

- jmpr：一つの輪郭が N 点の単純グリフに、`PUSHB 0; MDAP[0]; IUP[x]; PUSHW −4; JMPR` を付けた。
- loopcall：fpgm に `FDEF 0 { IUP[x] }` を置き、グリフの命令を `PUSHB 0; MDAP[0]` の後に `PUSHW 32767; PUSHB 0; LOOPCALL` を 31 回並べたものにした。

| 入力 | FreeType（pedantic でない） | FreeType（pedantic） | sofel（user の時間） |
| --- | --- | --- | --- |
| jmpr、N=1000 | 誤り無し、0.23 ms | `Execution_Too_Long` | `InvalidOutline`、1.44 秒 |
| jmpr、N=10000 | 誤り無し、1.98 ms | `Execution_Too_Long` | `InvalidOutline`、16.09 秒 |
| jmpr、N=60000 | 誤り無し、10.7 ms | `Execution_Too_Long` | `InvalidOutline`、98.97 秒 |
| loopcall、N=1000 | 誤り無し、0.029 ms | `Execution_Too_Long` | `InvalidOutline`、1.90 秒 |
| loopcall、N=10000 | 誤り無し、0.117 ms | `Execution_Too_Long` | `InvalidOutline`、18.57 秒 |
| loopcall、N=60000 | 誤り無し、0.63 ms | `Execution_Too_Long` | `InvalidOutline`、176.81 秒 |

FreeType のトレース（`FT2_DEBUG="ttinterp:5"`）が出した M は、グリフ数 2 で 200、3 で 300、100 で 10000（fpgm と prep は 300）、65535 で 10090 だった。
いずれも上の式と一致する。
FreeType の時間は、M に比例して伸びた（jmpr、N=1000 で、グリフ数 2 は 0.21 ms、100 は 7.3〜10.0 ms）。
sofel の時間は、グリフ数に依らなかった。

FreeType がこの入力で返す点が、ヒント無しの点と違うかは確かめていない（未確認）。

### ADR と仕様書

- [ADR 0064](0064-freetype-hinting-and-render-modes.md) の I1 は、輪郭の点、タグ、輪郭の終端、送りが FreeType と一致することを求める（`:29`）。
  上の確かめの入力では、FreeType が輪郭を返し、sofel が誤りを返すので、I1 から外れている。
- `tt_hint.rs` のテスト `adr0064_i1_relative_jumps_count_from_opcode_and_obey_execution_limit`（`:2777-2803`）は、予算を使い切ると `ExecutionLimit` になることを確かめる。
- [ADR 0086](0086-hinting-module-properties.md) は、TrueType では `interpreter-version` だけを扱い、pedantic の設定を持たない（`:33`、`:44`）。
- 命令の数 1,000,000、呼び出しの深さ 32、LOOPCALL と負のジャンプの上限を決めた ADR は見つからなかった。
  1,000,000 を入れたコミット `cd1b4001` にも、ADR の参照は無い。
- 仕様書 `docs/specifications/rendering.md` は、未対応の命令は `InvalidOutline` を返すと書く（`:18`）。
  命令の上限は書いていない。

## 実装すること

- `tt_hint.rs` の一回の実行ごとに、LOOPCALL の累計と負のジャンプの回数を 0 から数え、上限 M を FreeType と同じ式で計算する。
  - グリフの命令の M は、幻の点を含む点の数 n、cvt の項目の数、`maxp` のグリフの数から計算する。
  - fpgm と prep の M は、cvt の項目の数とグリフの数から計算する。
  - LOOPCALL は、回数の引数を累計に足してから M と比べ、超えたら止める。
  - 負のジャンプは、回数を 1 足した値が M を超えたら止める。
  - 上限で止まったことは、新しい誤り `Error::LoopLimit` で表す。
- 命令の数の上限 1,000,000、呼び出しの深さ 32、スタックの大きさを、名前の付いた定数にし、この ADR に FreeType と同じ値として記録する（値は変えない）。
- 命令の数の数え方を FreeType と同じく、実行したオペコード一つを 1 とする。
  今の FLIPPT、FLIPRGON、FLIPRGOFF、CALL と LOOPCALL の呼び出し、IDEF の呼び出しで余分に減らすこと（`tt_hint.rs:1547`、`:1562-1564`、`:1706`、`:1872`）をやめる。
- グリフの命令の実行が、命令の数の上限か上限 M で止まったときは、FreeType の pedantic でないヒントと同じく、その時点の点で `hint_outline` の残りの処理を続け、グリフの読み込みを成功させる。
  ほかの誤り（未対応の命令、スタックの不足など）の扱いは、今のまま `InvalidOutline` とする。
- fpgm と prep の実行が上限で止まったときは、今のほかの誤りと同じく `InvalidOutline` とし、そのサイズのヒント付きの読み込みを失敗させる。
  FreeType も、そのサイズのヒント付きの読み込みを失敗させる。
- 仕様書 `docs/specifications/rendering.md` の `:18` の項目に、三つの上限と、上限で止まったときの振る舞いを書く。

## 実装しないこと

- pedantic のヒントの設定を足すこと。
  sofel には pedantic の区別が無く（[ADR 0086](0086-hinting-module-properties.md)）、この ADR は FreeType の既定に合わせるだけである。
- 上限のほかの、グリフの命令の誤りを FreeType と同じく捨てること。
  未対応の命令などの誤りで FreeType と振る舞いが違うことは、この ADR では変えず、必要なら別の ADR で決める。
- IUP などの点の数に比例する命令で、命令の数の予算を多く減らすこと。
  FreeType も 1 しか数えず、上限 M が回数を抑える。

## 不変条件

- I1: 一回の実行の LOOPCALL の累計が M を超える LOOPCALL で、実行は止まる。
  M 以下なら、上限 M では止まらない。
- I2: 一回の実行の負のジャンプの回数が M を超える負のジャンプで、実行は止まる。
  M 以下なら、上限 M では止まらない。
- I3: M は、FreeType 37515cf5 の `TT_Run_Context` が同じプログラム、点の数、cvt の項目の数、グリフの数で計算する値と等しい。
- I4: グリフの命令が命令の数の上限か上限 M で止まったとき、グリフの読み込みは成功し、輪郭の点、タグ、輪郭の終端、送りは、pedantic でない FreeType と一致する。
- I5: fpgm か prep が上限で止まったとき、そのサイズのヒント付きの読み込みは `InvalidOutline` を返す。
- I6: 上限に届かないプログラムを持つフォントの輪郭は、この ADR の前と同じである。

境界の入力は次のとおりである。
グリフの点は 11 以上（幻の点を含めて n ≥ 15）、cvt の項目は 0 とする。
このとき、M はグリフ数 2 で 200 である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| グリフ数 2、グリフの命令で LOOPCALL の累計が 200 | 上限 M で止まらない | I1, I3 |
| グリフ数 2、グリフの命令で LOOPCALL の累計が 201 | 止まり、読み込みは成功し、点は FreeType と一致 | I1, I4 |
| グリフ数 2、グリフの命令で負のジャンプが 200 回 | 上限 M で止まらない | I2, I3 |
| グリフ数 2、グリフの命令で負のジャンプが 201 回 | 止まり、読み込みは成功し、点は FreeType と一致 | I2, I4 |
| グリフ数 100、点 1000（M = 10000 で頭打ち） | M は 10000 | I3 |
| グリフ数 65535、点 1000、cvt 0（M = 10040 + 50） | M は 10090 | I3 |
| fpgm で負のジャンプが 301 回、cvt 0、グリフ数 100 | そのサイズの読み込みは `InvalidOutline` | I2, I5 |
| 命令の数が 1,000,001 に届くグリフの命令 | 止まり、読み込みは成功し、点は FreeType と一致 | I4 |
| 確かめの表の 6 つの入力 | 読み込みは成功し、点は FreeType と一致し、0.1 秒以内 | I1, I2, I4 |
| `testdata.lock` の TrueType のフォントのすべて | 今と同じ輪郭 | I6 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-outline -p sofel-conformance` で通る。
- A2: [ADR 0064](0064-freetype-hinting-and-render-modes.md) と [ADR 0086](0086-hinting-module-properties.md) の FreeType との突き合わせの適合テストが、今と同じく通る。
- A3: 確かめの表の jmpr と loopcall の N=60000 のフォントを、sofel が release のビルドの v40 で、それぞれ 0.1 秒以内に読む。
  手で確かめ、コマンドと時間を実装のプルリクエストに書く。

## テスト設計

- 入力のフォントは、テストの中で、グリフ数、点の数、cvt の項目の数、fpgm とグリフの命令を変えて組み立てる。
- `adr0180_i1_i2_loop_and_jump_limits`（sofel-outline）：境界の表の、累計と回数が M ちょうどの入力と、M を 1 超える入力で、上限で止まるかを確かめる。
  止まったかは、`Error::LoopLimit` を返す内部の関数を `#[cfg(test)]` で呼んで確かめる。
- `adr0180_i3_limit_matches_freetype_formula`（sofel-outline）：グリフの数、点の数、cvt の項目の数を変えて M を計算し、調査した事項の式と、FreeType のトレースで確かめた 4 つの値（200、300、10000、10090）と等しいことを確かめる。
- `adr0180_i4_stopped_glyph_programs_match_freetype`（sofel-conformance）：グリフの命令が上限で止まる入力を、FreeType（`tools/ft-dump`、pedantic でない）と sofel で読み、点、タグ、輪郭の終端、送りが一致することを確かめる。
- `adr0180_i5_stopped_font_programs_fail_the_size`（sofel-outline）：fpgm が上限で止まる入力で、ヒント付きの読み込みが `InvalidOutline` を返すことを確かめる。
- 今の `adr0064_i1_relative_jumps_count_from_opcode_and_obey_execution_limit`（`tt_hint.rs:2777-2803`）は、`Interpreter::new` にグリフ数 0 を渡す解釈器のテストである。
  グリフ数 0 では M が 0 になり、最初の負のジャンプで `LoopLimit` になるので、そのテストの `Interpreter` には M を与えるか、グリフ数を渡す。
  名前は変えない。
- I6 は、A2 の適合テストで確かめる。
- A3 は手で確かめる。

## トレードオフ

- 上限で止まったグリフの命令では、命令が動かしきらなかった点のまま輪郭を返す。
  今の sofel は誤りを返すので、呼び出し側には、壊れた形のグリフが描かれることになる。
  FreeType の既定も同じ輪郭を返すので、[ADR 0064](0064-freetype-hinting-and-render-modes.md) の I1 に合う。
- 上限 M はグリフの数で頭打ちになるので、グリフの少ないフォントでは、正しいフォントのループも止まることがある。
  FreeType も同じところで止まる。
- 上限のほかの誤りでは、FreeType は輪郭を返し、sofel は誤りを返すという違いが残る。
- 命令の数の数え方を FreeType に合わせるので、FLIPRGON などの点の範囲に比例する命令は、命令の数の上限の中で今より多く実行できる。
  その回数は上限 M のループで抑えられ、FreeType と同じ範囲に収まる。

## 参考文献

- [docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- FreeType 37515cf5: `src/truetype/ttinterp.c`（`TT_Run_Context`、`Ins_JMPR`、`Ins_LOOPCALL`）、`src/truetype/ttgload.c`（`TT_Hint_Glyph`）、`src/truetype/ttobjs.c`、`include/freetype/config/ftoption.h`
- Apple, TrueType Reference Manual, Instructing Fonts（LOOPCALL、JMPR、JROT、JROF）
- [ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0086](0086-hinting-module-properties.md)
