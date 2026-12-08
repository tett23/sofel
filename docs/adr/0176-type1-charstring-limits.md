# ADR 0176: Type 1 と CID の charstring の実行に、FreeType と同じ上限を置く

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「字句」は、charstring の数と演算子の一つずつを指す。
  `escape`（12）とそれに続く1バイトは、一つの字句である。
- 「輪郭の演算子」は、cf2 が Type 1 の一周目で飛ばす字句で、数でも、`hstem`、`vstem`、`hsbw`、`callsubr`、`return`、`escape`、`endchar` のどれでもない演算子を指す。
- 「一回の読み込み」は、公開の関数 `draw_type1`、`draw_type1_native`、`draw_type1_native_with_properties`、`draw_cid`、`draw_cid_native`、`draw_cid_native_with_properties` の一回の呼び出しを指す。
  その中で行う暗化の描画（`type1_darkening::draw`）も、同じ一回の読み込みに含む。
- 「入れ子の段の数」は、主の charstring から `callsubr` で続けて入ったサブルーチンの数を指す（主の charstring は0段）。
  sofel の今の変数 `depth` は、主の charstring を0とし、`seac` で1を足すので、入れ子の段の数とは数え方が違う。

2026-12-08 のセキュリティの監査（[docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md) の指摘 2）は、Type 1 の charstring の実行に命令の数の上限が無いことを見つけた。
サブルーチンが自分より深いサブルーチンを二度ずつ呼ぶ Type 1 のフォントでは、実行の時間が入れ子の段の数について指数的に伸びる。
3 KB に満たないフォントの一つのグリフで、実行が実質的に終わらなくなる。

この ADR は、Type 1 と CID の charstring の解釈器に、FreeType の既定の解釈器と同じ二つの上限（字句の数と入れ子の段の数）を置くことを決める。
加えて、サブルーチンを呼ぶたびに復号し直す作り方をやめ、一回の読み込みで各サブルーチンを高々一度だけ復号する。

## 調査した事項

調べたのは、ブランチ `codex/research-font-attacks`（`8341aa08`）のコードである。
このブランチのクレートは、main の `e078adc8` とテストのファイルだけが違う。

### sofel の今の作り

- Type 1 の解釈器 `decode_program` の上限は、`depth` が32以上で `OutlineError::InvalidCharString` を返すことだけである（`crates/sofel-outline/src/type1.rs:229-239`）。
  `callsubr` は再帰して解釈する（`:356-364`）。
  `seac` は `depth` を一つ足して、基と付けのグリフを再帰して解釈する（`:552-557`）。
- CID の解釈器も、`depth` が32以上で誤りにする上限だけを持ち（`crates/sofel-outline/src/type1_cid.rs:232-243`）、`callsubr` で再帰する（`:355-369`）。
- `callsubr` のたびに、`subroutine_program` がサブルーチンを復号し、新しい領域に写す（`type1.rs:360-361`、`crates/sofel-type1/src/charstrings.rs:105-106`、`crates/sofel-type1/src/cipher.rs:34-39`）。
  CID も同じである（`crates/sofel-type1/src/cid.rs:168`）。
- ネイティブのヒンタは、`type1.rs:124` の走査と `:222` の描画で charstring を二度解釈する。
  暗化の描画は、`:51`（`darkening_hints`）と `:96`（`draw_type1_raw`）で二度解釈する。
  ヒント無しの `draw_type1` は、`:83` で一度だけ解釈する。
- 呼び出し側は、ヒント無しの描画（`crates/sofel-glyph-render/src/face.rs:221`、`:231`、`lib.rs:51`、`:162`）、C の ABI のネイティブのヒンタ（`crates/sofel-capi/src/face.rs:487`、`:495`）、CLI（`crates/sofel-cli/src/hint.rs:284`、`:297`、`:340`、`:350`）、自動ヒンタ（`crates/sofel-outline/src/autofit/legacy.rs:128`、`:136`）などである（`crates/sofel-glyph-render/src/lib.rs:168` も `draw_cid` を呼ぶ）。
- CFF の解釈器は、字句の数を 20,000,000 に限り（`crates/sofel-read/src/cff/charstring.rs:1219`）、超えると `CharStringErrorKind::InstructionLimit` を返す（`:191-192`、`:1568-1572`）。
  入れ子は16に限る（`:280`）。
  上限の数え方は、字句ごとに先に1を引き、0になったら誤りにする形で（`:1568-1572`）、20,000,000個目の字句で誤りになる。
- `OutlineError` には、上限を超えたことを表す変種が無い。
  charstring を解釈できないことは `InvalidCharString` で表す（`crates/sofel-outline/src/lib.rs:189-213`）。

### FreeType 37515cf5

- FreeType は、既定で Adobe のエンジン（cf2）で Type 1 と CID を解釈する（`include/freetype/config/ftoption.h:902` で `T1_CONFIG_OPTION_OLD_ENGINE` が無効、`src/type1/t1gload.c:93-118`、`src/cid/cidgload.c:298-319`）。
- cf2 は、字句の数の上限 `instructionLimit = 20000000` を持つ（`src/psaux/psintrp.c:529-530`）。
  字句を読むたびに先に1を引き、0になると `Invalid_Glyph_Format` を返す（`:712-717`）。
  そのため、20,000,000個目の字句で誤りになる。
- cf2 は Type 1 と CID を、一回の `cf2_interpT2CharString` の呼び出しの中で二周する。
  一周目は輪郭の演算子を数える前に飛ばし（`:669-687`）、`endchar` で頭に戻して二周目に入る（`:2462-2487`）。
  二周は一つの `instructionLimit` を共有する。
  一周目に数えるのは輪郭の演算子のほかの字句で、二周目はすべての字句を数える。
- この上限は `cf2_interpT2CharString` の呼び出しごとの変数なので、`seac` の部品（`:1458`、`:1491`）や、描画のやり直し（`src/psaux/psfont.c:519-545`）では、それぞれ 20,000,000 から数え直す。
  サブルーチンのスタック（`subrStack`、`:532`）も呼び出しごとの変数なので、`seac` の部品は入れ子の段の数を0から数える。
- `seac` は `escape` なので、一周目でも実行される。
  cf2 は一周目のうちに二つの部品を描き、`goto exit` で抜ける（`:1309-1507`）ので、`seac` のグリフ自身には二周目が無い。
- cf2 は、バッファの終わりで `return` か `endchar` を補い、それも一つの字句と数える（`:648-655`）。
  `put` と `get` の記憶域は二周で共有され（`:526`、`:2199-2227`）、`random` は呼ぶたびに状態が進む（`:2249-2263`）ので、これらを使う charstring では二周の字句の列が分かれうる。
  sofel は今、これらの charstring を誤りにする（`type1.rs:573`、`:582`）。
- CID の暗化の描画は、Type 2 に変えた charstring を CFF の解釈器（上限は別の 20,000,000）で読む（`crates/sofel-outline/src/type1_darkening.rs:304-325`、`:356`）。
- Type 1 の `pop`（12 17）は、直前の `callothersubr` の結果が無いと `Invalid_Glyph_Format` を返す（`:2166-2190`）。
  `drop`（12 18）は、Type 1 でもスタックの一番上を捨てるだけである（`:2193-2197`）。
- cf2 は、`callsubr` のときに今の段の数が `T1_MAX_SUBRS_CALLS` = 16 以上なら `Invalid_Glyph_Format` を返す（`psintrp.c:996-997`、`ftoption.h:863`）。
  主の charstring が0段なので、16段までのサブルーチンを描き、17段目に入る `callsubr` で誤りになる。

### 確かめ

2026-12-08 に、主の charstring が Subrs の0番を呼び、i 番が i+1 番を k 回呼び、L 番が戻るだけの PFA を作り、sofel と FreeType（リポジトリの `tools/ft-dump --outline 16`）で読んだ。
元にしたフォントは `crates/sofel-shape/tests/support/type1_triangle.pfa` で、sofel は `draw_type1`（ヒント無し）と `draw_type1_native`（ネイティブのヒンタ）で読んだ。
時間は三回の中央の値である。
入れ子の段の数は L+1 である。
PFA と計測のハーネスはリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の PFA をテストの中で作る。

| 入力 | sofel | FreeType |
| --- | --- | --- |
| k=1、L=15 | 描く | 描く |
| k=1、L=16 | 描く | `Invalid_Glyph_Format`（error 3） |
| k=1、L=30 | 描く | error 3 |
| k=1、L=31 | `InvalidCharString` | error 3 |
| k=2、L=22 | ヒント無し 0.28 秒、ネイティブ 0.59 秒で描く | error 3（0.01 秒以内） |
| k=16、L=6 | ヒント無し 0.71 秒、ネイティブ 1.50 秒で描く | error 3（0.12 秒。字句の上限） |
| k=20、L=6 | ヒント無し 2.97 秒、ネイティブ 6.49 秒で描く | error 3（0.14 秒） |
| lenIV 4 で、60000 バイトのサブルーチンを何度も呼ぶ 124 KB のフォント（約21万字句） | ヒント無し 6.79 秒、ネイティブ 14.87 秒 | 描く（0.00 秒） |

このうち、入れ子の段の数が17から31のフォント（L=16 から L=30）を sofel が描くことは、FreeType との一致を求める [ADR 0065](0065-legacy-faces-and-webfonts.md) の I1 から外れている。
最後の行は、字句の数の上限だけでは、サブルーチンを呼ぶたびの復号の費用を抑えられないことを示す。

### ADR

- [ADR 0065](0065-legacy-faces-and-webfonts.md) の I1 は、Type 1、CID、PFR の輪郭が FreeType と一致することを求める（`:29`）。
- [ADR 0064](0064-freetype-hinting-and-render-modes.md) の I1 と [ADR 0086](0086-hinting-module-properties.md) の I2 は、Type 1 と CID のネイティブのヒンタの輪郭の点が FreeType と一致することを求める。
- Type 1 と CID の入れ子の段の数や字句の数の上限を決めた ADR は無い（`rg` で該当なし）。
- CFF の入れ子16は [ADR 0021](0021-cff-outlines.md) が決めている（`:27`）。
  CFF の 20,000,000 を決めた ADR は無い。

## 実装すること

- Type 1 と CID の解釈器に、cf2 と同じ数え方の字句の数の上限を置く。
  - 一回の読み込みの「字句の重みの和」を、cf2 の二周で数える数と等しくする。
    輪郭の演算子のほかの字句は2、輪郭の演算子は1と数える。
    ただし、`seac` を実行した charstring では、`seac` までの字句を、輪郭の演算子のほかは1、輪郭の演算子は0と数える（cf2 に二周目が無いため）。
    この数え方は、sofel が描く charstring（バッファの終わりで終わらず、`put`、`get`、`ifelse`、`random` を持たないもの）について cf2 と等しい。
    sofel が charstring を何度解釈するか（ヒント無しの一度、ネイティブのヒンタの二度）に依らず、主の charstring の一回の解釈についてこの重みで数える。
  - 字句の重みの和が 20,000,000 以上になったら、`OutlineError::InvalidCharString` を返す。
  - `seac` の部品は、cf2 と同じく、それぞれ別に0から数える。
- 入れ子の段の数の上限を、cf2 と同じく16にする。
  段の数が16のときの `callsubr` で `InvalidCharString` を返す（今の `depth >= 32` を、主の charstring を0段とした段の数で16に置き換える）。
  `seac` の部品は、cf2 と同じく、段の数を0から数える。
- 一回の読み込みで、各サブルーチンを高々一度だけ復号する。
- CID の暗化の描画の Type 2 の段は、CFF の解釈器の上限で抑え、この ADR では変えない。
  復号したサブルーチンは、その読み込みの間だけ持つ。
- 仕様書 `docs/specifications/fonts.md` の「Type1 フェイス」の節（`:214`）に、Type 1 と CID の二つの上限と、超えたときの誤りを書く。
- CFF の上限 20,000,000 の値と数え方（20,000,000個目の字句で誤り）を、この ADR で Type 1、CID と同じものとして記録する（CFF の作りは変えない）。

## 実装しないこと

- `OutlineError` に新しい変種を足すこと。
  FreeType は上限を超えたことを `Invalid_Glyph_Format` で返し、sofel は charstring を解釈できないことを `InvalidCharString` で表してきたので、それに合わせる。
- フェイスをまたいで、復号したサブルーチンを持ち続けること。
  フェイスの値を変える作りになり、確保の量を呼び出しの外に持ち越す。
- PFR の上限を変えること。
  PFR は合成の成分の数を累計64に限っており（`crates/sofel-outline/src/pfr.rs:79-95`）、ほかに解釈器を持たない。
- 古い FreeType の解釈器（`t1decode.c`）の振る舞いに合わせること。

## 不変条件

- I1: Type 1 と CID の一回の読み込みは、字句の重みの和が 20,000,000 以上になるとき、かつそのときだけ、字句の数の上限で `InvalidCharString` を返す。
- I2: Type 1 と CID の一回の読み込みは、入れ子の段の数が16までの charstring を描き、17段目に入る `callsubr` で `InvalidCharString` を返す。
- I3: 一回の読み込みで、各サブルーチンの復号は高々一度である。
- I4: 上限に届かない Type 1 と CID のフォントの輪郭は、この ADR の前と同じである。
- I5: どの Type 1 と CID の charstring でも、sofel が字句の数か入れ子の段の数の上限で `InvalidCharString` を返すことと、cf2 がそれらの上限で `Invalid_Glyph_Format` を返すことは同値である。

境界の入力は次のとおりである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 入れ子の段の数16（k=1、L=15） | 描く | I2, I4, I5 |
| 入れ子の段の数17（k=1、L=16） | `InvalidCharString` | I2, I5 |
| 字句の重みの和が 19,999,999 の charstring | 描く | I1, I5 |
| 字句の重みの和が 20,000,000 の charstring | `InvalidCharString` | I1, I5 |
| 輪郭の演算子のほかの字句の重みの和は 20,000,000 未満で、輪郭の演算子を足すと 20,000,000 になる charstring | `InvalidCharString` | I1, I5 |
| `seac` の前の重み（一周目の数え方）が 19,999,999 のグリフ | 描く | I1, I5 |
| `seac` の前の重み（一周目の数え方）が 20,000,000 のグリフ | `InvalidCharString` | I1, I5 |
| 部品の重みの和がどちらも 19,999,999 の `seac` | 描く | I1, I5 |
| 16段のサブルーチンを使う部品を持つ `seac` | 描く | I2, I5 |
| 同じサブルーチンを10万回呼ぶ charstring | 復号は一度 | I3 |
| `testdata.lock` の Type 1 と CID のフォントのすべて | 今と同じ輪郭 | I4 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-outline -p sofel-conformance` で通る。
- A2: [ADR 0064](0064-freetype-hinting-and-render-modes.md) と [ADR 0065](0065-legacy-faces-and-webfonts.md) の FreeType との突き合わせの適合テストが、今と同じく通る。
- A3: 上の境界の表のうち、描くか誤りかを期待する行（入れ子の段の数の2行から、16段のサブルーチンを使う部品を持つ `seac` の行まで）の Type 1 の入力を、FreeType（`tools/ft-dump`）と sofel で読み、描くか誤りかが一致することを、適合テスト `adr0176_a3_limits_match_freetype` で確かめる。
- A4: 上の確かめの表の最後の行のフォント（lenIV 4、124 KB）を、sofel が release のビルドで、ヒント無しとネイティブのどちらも 0.1 秒以内に読む。
  手で確かめ、コマンドと時間を実装のプルリクエストに書く。

## テスト設計

- Type 1 のテストのフォントは、テストの中で `type1_triangle.pfa` から作る（Subrs の数と中身を変えた PFA）。
- CID のテストのフォントは、`crates/sofel-cli/tests/cid_cmd.rs` などの既存の CID のテストが入力を組み立てる方法を使って作る。
  CID では I1 と I2 を確かめ、I3 は Type 1 で確かめる。
- 数を捨てる字句には `drop`（12 18）を使う。
  `pop`（12 17）は、cf2 が `callothersubr` の結果の無いときに誤りにするので使わない。
- `adr0176_i1_instruction_limit`（sofel-outline）：字句の重みの和が 19,999,999 と 20,000,000 の charstring で、描くことと誤りを確かめる。輪郭の演算子の多い場合、`seac` の前の重みの場合、`seac` の二つの部品の場合も含める。
- `adr0176_i2_subroutine_depth`（sofel-outline）：段の数16と17で、描くことと誤りを確かめる。`seac` の部品の場合も含める。
- `adr0176_i3_subroutine_decoded_once`（sofel-outline）：同じサブルーチンを何度も呼ぶ charstring で、復号の回数を数え、一度であることを確かめる。
  数え上げは、復号したサブルーチンを持つ sofel-outline の側に `#[cfg(test)]` で置く。
- `adr0176_i4_i5_outlines_match_freetype`（sofel-conformance）：A2 の適合テストのフォントで、輪郭が今と同じで FreeType と一致することを確かめる。
- I5 の上限の境界は、A3 の `adr0176_a3_limits_match_freetype`（sofel-conformance）で確かめる。
- A4 は、手で確かめる。
  調査した事項の確かめの表の最後の行と同じ形のフォントを作り、`cargo run --release` で `draw_type1` と `draw_type1_native` の時間を測り、コマンドと時間を実装のプルリクエストに書く。

## トレードオフ

- 入れ子の上限を下げるので、今は描ける段の数17から31のフォントが誤りになる。
  FreeType も誤りにするので、FreeType との一致の決まり（[ADR 0065](0065-legacy-faces-and-webfonts.md) の I1）には合う。
- 読み込みの間、復号したサブルーチンを持つので、その分の確保が増える。
  一回の読み込みの確保は、フォントのサブルーチンの大きさの和を超えない。
- 字句の数の上限は、`seac` の部品ごとに数え直すので、一回の読み込みの最大の時間は、`seac` の部品の数に比例する。
- sofel のネイティブのヒンタは charstring を二度解釈するので、上限に届く charstring の解釈の時間は、重みの和の最大でおよそ二倍になる。

## 参考文献

- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- FreeType 37515cf5: `src/psaux/psintrp.c`（`cf2_interpT2CharString`）、`include/freetype/config/ftoption.h`、`src/type1/t1gload.c`、`src/cid/cidgload.c`
- Adobe, Type 1 Font Format（Adobe Type 1 Font Format, version 1.1）
- [ADR 0021](0021-cff-outlines.md)、[ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0065](0065-legacy-faces-and-webfonts.md)、[ADR 0086](0086-hinting-module-properties.md)
