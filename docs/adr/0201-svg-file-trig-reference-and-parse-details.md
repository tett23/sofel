# ADR 0201: SVG のファイルの読み取りの三角関数の基準と、読み方の細部

Status: superseded [{"part":"比べる入力","by":[],"kind":"note","note":"表の角は 22 個ではなく 20 個である。列挙した値を数えると 20 個で、実装と照合の表も 20 行である"}]

## 文脈

[ADR 0200](0200-read-static-svg-files-in-f64.md) は、一般の SVG のファイルを `f64` で読む `sofel_svg::file` と、`sofel-geom` の `f64` の三角関数（`sin_cos_f64` と `tan_f64`）を決めた。
その I9 は、三角関数が x86-64、aarch64、wasm32 で同じビットを返し、`std` の関数との差が 1 ulp 以下であることを求める。

しかし、この I9 は macOS の aarch64 では成り立たない。
macOS の `std` の `tan` は、プラットフォームの `libm` を呼び、その結果が正しい値から 2 ulp 以上離れる入力がある（「調査した事項」）。
musl から移した `tan_f64` の方が正しい値に近いのに、`std` との差の上限を超える。
[ADR 0200](0200-read-static-svg-files-in-f64.md) のテスト設計のとおり I9 のテストを CI の macOS（`macos-latest` は aarch64）の工程に足せば、CI でも落ちる。

また、[ADR 0200](0200-read-static-svg-files-in-f64.md) の実装を始めたところ、[ADR 0200](0200-read-static-svg-files-in-f64.md) が決めていない点が 7 つ見つかった。
誤りの順の例外、`use` の展開の予算、図形の要素の子、読まない部分木の中の ID、`style` の注釈の属性の名前、百分率の計算の式、循環の参照の誤りの位置である。
この ADR は、I9 の基準を直し、この 7 つを決める。

## 調査した事項

- macOS（aarch64）の `libm` の `tan` を、Python の `math.tan` で呼んで確かめた。
  `math.tan` は、プラットフォームの `tan` を呼ぶ。
  正しい値は、入力の `f64` を `decimal.Decimal` で正確な十進に直し、`bc -l` の `scale=60` の `s(x)/c(x)` で求めた。
  musl の値は、musl 1.2.6（コミット `bd54dc3e`）の `tan.c`、`__tan.c`、`__rem_pio2.c`、`__rem_pio2_large.c`、`scalbn.c` を `cc -O0 -ffp-contract=off -fno-builtin` でビルドし、呼んで求めた。

  | 入力のビット | 正しい値 | macOS の `tan` | musl の `tan` |
  | --- | --- | --- | --- |
  | `0x411bdc8e2fd3bec0`（456483.546706181） | 0.858419271061576399… | `0x3feb782bb0eee673`（0.858419271061576671…） | `0x3feb782bb0eee670`（0.858419271061576338…） |
  | `0xc124fb5e626b032e`（-687535.19222269） | -0.992387159044606002… | `0xbfefc1a2b7222454`（-0.992387159044606281…） | `0xbfefc1a2b7222451`（-0.992387159044605948…） |

  1 ulp は、0.5 以上 1 未満の値で 2^-53（約 1.11e-16）である。
  macOS の `tan` は、正しい値から一つ目で約 2.4 ulp、二つ目で約 2.5 ulp 離れる。
  musl の `tan` は、どちらも正しい値から 0.6 ulp 以内にある。
- musl の `__rem_pio2.c` は、入力の上位 32 ビットが `0x413921fb` より小さいときに中くらいの値の経路を使い、それ以上で `__rem_pio2_large` を呼ぶ（`__rem_pio2.c:119`）。
  `f64` の π/2 に 2^20 を掛けた値のビットは `0x413921fb54442d18` である。
- musl の `__rem_pio2_large.c` は、`scalbn` と `floor` を呼ぶ（`tools/hb-varc-reference/musl/__rem_pio2_large.c:310` の `floor` など）。
  `floor` の結果は丸めの誤りを持たないので、どの実装でも同じ値になる。
- `sofel-geom` の `f32` の三角関数（`crates/sofel-geom/src/trigf.rs`）は、musl 1.2.6 の同じコミットから移したもので、非有限の入力に `f32::NAN` を返す（`trigf.rs:285`）。
  musl の C は `x - x` を返し、その NaN のビットは musl の C の中でも決まらない。
- `tools/hb-varc-reference/musl/` は、musl の `f32` の三角関数の C のソースを置き、`tools/hb-varc-reference/build.sh` の `musl` の場合に `-ffp-contract=off -Dhidden=` でビルドしている。
  C の musl をリポジトリに置いてビルドする前例である。
- CI の `Hash the trigonometry natively` の工程（`.github/workflows/ci.yml:372`）は、`conformance` ジョブの Linux と macOS の `rest` で、`f32` の三角関数のビットのハッシュを定数と比べる。
  wasm32 では、`wasm` ジョブの `cargo test --target wasm32-wasip1 -p sofel-geom …`（`ci.yml:442`）が同じテストを動かす。
- `xml.rs` の `Document::parse` は、字句の誤りのほかに、ルートの要素が二つあること（`xml.rs:89`）、ルートが `svg` でないこと（`xml.rs:137`）、`accessible` の要素の中で同じ ID が二つあること（`xml.rs:119-121`）も、文書全体の誤りとして返す。
- [ADR 0200](0200-read-static-svg-files-in-f64.md) の実装のブランチ（`impl/adr-0200`）では、`sin_cos_f64` と `tan_f64` を移した。
  その実装と musl の C の出力の一致は、実装者の報告だけで、この ADR の書き手は確かめていない（未確認）。

## 実装すること

### 三角関数の基準

- `sin_cos_f64` と `tan_f64` の値の基準を、`std` から musl 1.2.6（コミット `bd54dc3e`）の C の `sin`、`cos`、`tan` に変える。
  有限の入力では、musl の C を `-ffp-contract=off` でビルドした関数と、ビットまで同じ値を返す。
  非有限の入力では、`trigf.rs` と同じく、`f64::NAN`（ビット `0x7ff8000000000000`）を返す。
- `std` の関数との差は、テストで比べない。
- musl から移すファイルは、[ADR 0200](0200-read-static-svg-files-in-f64.md) の 8 つ（`sin.c`、`cos.c`、`tan.c`、`__sin.c`、`__cos.c`、`__tan.c`、`__rem_pio2.c`、`__rem_pio2_large.c`）に `scalbn.c` を足した 9 つとする。
  `__rem_pio2_large.c` が `scalbn` を呼ぶためである。
  `floor` は丸めの誤りを持たないので移さず、Rust では `sofel_geom::float::floor` を使う。
  `THIRD_PARTY_NOTICES.md` の musl の節に `scalbn.c` も足す。
- musl の C の関数を、`tools/musl-trig64/` に置く。
  - `tools/musl-trig64/musl/` に、上の 9 つのファイルと、ビルドに要る `libm.h` と `endian.h` の置き換えを置く。
    `libm.h` の置き換えは、`tools/hb-varc-reference/musl/libm.h` と同じく、要る宣言だけを持つ。
  - `tools/musl-trig64/hash.c` は、下の「比べる入力」の入力について、musl の C の `sin`、`cos`、`tan` の結果のビットのハッシュを、16 進の一行で標準出力に書く。
    結果が NaN なら、ハッシュに入れる前に `0x7ff8000000000000` に置き換える。
    引数 `--table` を与えたときは、表の角の入力と結果のビットを、一行に一つの入力で書く。
  - `tools/musl-trig64/build.sh` は、`${CC:-cc} -std=c11 -O2 -ffp-contract=off -Dhidden= -fno-builtin` でビルドし、`-lm` でつなぐ。
    `sin`、`cos`、`tan`、`scalbn` は、プラットフォームの `libm` と衝突しないように、`-D` で `musl_sin` などに付け替える。
    `floor` は、プラットフォームの `libm` のものを使う。

### 比べる入力

比べる入力は、Rust と C で同じビットになるように、整数の演算と、丸めの決まった基本の演算だけで作る。
入力は次の 3 つの組をこの順に並べたもので、ハッシュにもこの順に混ぜる。

1. 表の角：次の順の 22 個とする。
   +0.0、-0.0、`f64` の π/2、その符号を変えた値、`f64` の π、その符号を変えた値、`f64` の π/2 × 2^20 とその前と後にそれぞれ 2 つの `f64`（5 個）、ビット `0x413921faffffffff` と `0x413921fafffffffe`、`1e300`、`f64::MAX`、`f64::MIN_POSITIVE`、最小の非正規化数、+∞、-∞、NaN（`0x7ff8000000000000`）。
   ビット `0x413921faffffffff` と `0x413921fafffffffe` は、中くらいの値の経路の上端の 2 つの値である。
2. 一様な 100,000 点：乱数 `r` から `u = (r >> 11) as f64 × 2^-53` を作り、`x = -1e6 + u × 2e6` とする。
3. 大きな値の 100,000 点：乱数 `r` と `s` をこの順に引く。
   `r` の下位 52 ビットを仮数に、`0x412 + s % 0x3d2` を指数に、`r` の最上位のビットを符号にした `f64` とする。
   指数は `0x412`（2^19、約 5.2e5）から `0x7e3`（2^996、約 6.7e299）までにわたり、値は ±[2^19, 2^997) を覆う。

乱数は、種 `0x5f3a_0201_0000_0001` の一つの splitmix64 の列から、組 2 の 100,000 個、組 3 の 200,000 個の順に引く。
ハッシュは、入力ごとに `sin`、`cos`、`tan` の順に、結果のビットを 64 ビットの FNV-1a で混ぜる。
ビットは、下位のバイトから混ぜる。

### 読み方の細部

[ADR 0200](0200-read-static-svg-files-in-f64.md) の「読む範囲と、誤りを受け持つ側」と「塗り」に、次の決まりを足す。
この節の「読まない部分木」は、[ADR 0200](0200-read-static-svg-files-in-f64.md) の I6 の読まない要素（ほかの名前空間の要素、`title`、`desc`、`metadata`、`display` が `none` の要素）とその中身である。

1. 字句の段の誤りを先に返す。
   字句の段の誤りは、次のものに限る。
   UTF-8 でない入力、空の入力、閉じていないタグと対にならない閉じタグ、DOCTYPE などの宣言、ルートの要素が二つあること、要素の入れ子が 64 段を超えること、要素が 65,536 個を超えること。
   字句の段の誤りは、要素ごとの誤りより先に返し、二つ以上あれば文書の前から読んで最初に見つけたものを返す。
   ほかの誤りは要素ごとの誤りとし、[ADR 0200](0200-read-static-svg-files-in-f64.md) のとおり `offset` の小さい方を返す。
   ルートが `svg` でないこと、同じ ID が二つあること、属性の字句の誤り、宣言の無い接頭辞も、要素ごとの誤りである。
   新しい経路は、`Document::parse` が同じ ID とルートの名前で返す誤りを使わず、要素の列から自分でこの二つを確かめる。
2. 予算と比べる数に、`use` の展開で数える要素の数を足す。
   予算と比べる数は、区間の数、`stop` の数、数える要素の数の和とする。
   数える要素は、読まない部分木の外の `use` 1 つにつき、その `use` 自身と、参照の先の部分木の中の `g`、`use`、図形の要素を 1 つずつとする。
   参照の先の部分木の中の `use` は、さらにその参照の先も同じく数える。
   `use` の外の要素は数えない。
   予算の値（文書のバイト数の 8 倍か 65,536 の大きい方）は変えない。
   `use` の外で予算を超えたときは、超えた区間を持つ図形の要素か、超えた `stop` の写しを持つ図形の要素を示す。
3. 読まない部分木の外では、図形の要素、`use`、`stop` の子の SVG の名前空間の要素を `UnsupportedElement` にする。
   `title`、`desc`、`metadata` は、[ADR 0200](0200-read-static-svg-files-in-f64.md) のとおり読まずに飛ばす。
   ほかの名前空間の子は、[ADR 0200](0200-read-static-svg-files-in-f64.md) のとおり読まない。
4. 読まない部分木の中の ID は、`use` からも `url(#id)` からも参照できない（`MissingReference`）。
   [ADR 0200](0200-read-static-svg-files-in-f64.md) は `display` が `none` の部分木の中の ID だけをそうしていたが、ほかの名前空間の部分木と、`title`、`desc`、`metadata` の部分木にも広げる。
   同じ ID が二つあれば `Malformed` にすることは、[ADR 0200](0200-read-static-svg-files-in-f64.md) のとおり変えない。
5. `style` の属性の中の CSS の注釈（`/*` から `*/` まで）は、`InvalidValue` にし、`attribute` を `"style"` にする。
   `!important` は、[ADR 0200](0200-read-static-svg-files-in-f64.md) のとおり `InvalidValue` にし、`attribute` をその宣言の名前にする。
6. `userSpaceOnUse` の勾配の座標の百分率 `p%` は、基準の長さ `ref` に対して、`f64` で `(p / 100) × ref` の順に求める。
   `ref` は、`x1`、`x2`、`cx`、`fx` では `viewBox` の幅 `w`、`y1`、`y2`、`cy`、`fy` では高さ `h`、`r` では `sqrt((w × w + h × h) / 2)` である。
   `sqrt` は、IEEE 754 の正しく丸めた平方根（Rust の `f64::sqrt`）を使う。
7. `CircularReference` は、`use` の参照の木を展開する前に見つける。
   読まない部分木の外のすべての `use` から参照をたどり、描く木から届かない `use`（`defs` の中で参照されないものを含む）も出発点にする。
   誤りは、循環に含まれる `use` のうち `offset` が最も小さいものを示す。
   [ADR 0200](0200-read-static-svg-files-in-f64.md) の「展開を止めた `use`」は、`TooComplex` にだけ当てはめる。

### ADR のステータス

この ADR を採択するプルリクエストで、この ADR を `accepted-pending` にし、[ADR 0200](0200-read-static-svg-files-in-f64.md) のステータスを `superseded-pending` にして、次の変更の配列を書く。

```json
[
  {"part":"不変条件（I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},
  {"part":"テスト設計（I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},
  {"part":"受けいれ条件（A3 の I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},
  {"part":"`f64` の三角関数","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"scalbn.c も移し、非有限の入力に f64::NAN を返す"},
  {"part":"読む範囲と、誤りを受け持つ側","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"字句の段の誤りの順、展開の予算、図形の子、読まない部分木の ID、style の注釈、循環の参照の位置を決める"},
  {"part":"実装すること（塗り）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"userSpaceOnUse の百分率の計算の順を決める"}
]
```

[ADR 0200](0200-read-static-svg-files-in-f64.md) の実装を終えたプルリクエストで、[ADR 0200](0200-read-static-svg-files-in-f64.md) を同じ変更の配列の `superseded` に、この ADR を `accepted` にする。

## 実装しないこと

- `std` や、正しく丸めた値との精度の比べ。
  musl の精度をそのまま受け入れる。
- macOS の `libm` の `tan` の誤りの報告。
  sofel はプラットフォームの `libm` を使わないので、sofel の結果に関わらない。
- [ADR 0200](0200-read-static-svg-files-in-f64.md) の、この ADR が触れないほかの決まりの変更。
- `f32` の三角関数（`trigf.rs`）の変更。

## 不変条件

[ADR 0200](0200-read-static-svg-files-in-f64.md) の I9 を、この ADR の I1 と I2 で置き換える。
[ADR 0200](0200-read-static-svg-files-in-f64.md) の I1 から I8 と I10 は変えない。

- `I1`：比べる入力の有限のものについて、`sin_cos_f64` と `tan_f64` は、musl の C の `sin`、`cos`、`tan` とビットまで同じ値を返し、非有限のものについて `f64::NAN` のビットを返す。
- `I2`：比べる入力の結果のハッシュは、x86-64、aarch64、wasm32 で同じ値であり、`tools/musl-trig64/hash.c` が書く値と等しい。
- `I3`：字句の段の誤りと要素ごとの誤りが両方ある文書では、`offset` によらず字句の段の誤りを返す。
- `I4`：数える要素の数を足した数が予算を超える文書は、区間を持たなくても `TooComplex` になり、予算以下なら `TooComplex` にならない。
- `I5`：読まない部分木の外で、図形の要素、`use`、`stop` の子の SVG の要素（`title`、`desc`、`metadata` を除く）は、その子の名前を持つ `UnsupportedElement` になる。
- `I6`：読まない部分木の外の参照が、読まない部分木の中の ID を指すときは、`MissingReference` になる。
- `I7`：`style` の中の CSS の注釈は `attribute` が `"style"` の、`!important` は `attribute` がその宣言の名前の `InvalidValue` になる。
- `I8`：`userSpaceOnUse` の百分率の座標は、`(p / 100) × ref` の `f64` の計算とビットまで等しい。
- `I9`：読まない部分木の外の `use` の参照が循環するときは、循環の中で `offset` が最も小さい `use` を示す `CircularReference` になる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| +0.0、-0.0 | musl と同じビット（`sin` と `tan` は符号を保つ） | I1 |
| ±π/2、±π | musl と同じビット | I1 |
| `f64` の π/2 × 2^20 と、その前と後にそれぞれ 2 つの値 | musl と同じビット（`__rem_pio2_large` を通る） | I1 |
| `0x413921faffffffff`、`0x413921fafffffffe` | musl と同じビット（中くらいの値の経路を通る） | I1 |
| `1e300`、`f64::MAX` | musl と同じビット | I1 |
| `f64::MIN_POSITIVE`、最小の非正規化数 | musl と同じビット | I1 |
| ±∞、NaN | `f64::NAN` のビット | I1 |
| 一様な 100,000 点と大きな値の 100,000 点 | 3 つのターゲットと musl の C で同じハッシュ | I1, I2 |
| `0x411bdc8e2fd3bec0` の `tan` | `0x3feb782bb0eee670` | I1 |
| 先に属性の値の誤りを持つ `rect`、後ろに閉じていないタグ | 閉じていないタグの `Malformed` | I3 |
| `<rect id="a" fill="bad"/>` の後ろに `<g id="a"/>` | `rect` の `InvalidValue`（同じ ID は要素ごとの誤り） | I3 |
| 字句の段の誤りが無く、属性の誤りが二つ | `offset` の小さい方 | I3 |
| 区間を持たない `g` を `use` で入れ子に広げ、数える要素の数の和が予算より 1 多い文書 | `TooComplex` | I4 |
| 同じ形で、数える要素の数の和が予算と等しい文書 | `Ok` | I4 |
| `<path d="M0 0"><rect/></path>` | `UnsupportedElement`、要素は `rect` | I5 |
| `<use href="#a"><circle/></use>` | `UnsupportedElement`、要素は `circle` | I5 |
| `<stop><g/></stop>` | `UnsupportedElement`、要素は `g` | I5 |
| `<path d="M0 0"><title>t</title></path>` | `Ok` | I5 |
| `<path display="none" d="M0 0"><rect/></path>` | `Ok`、図形にも誤りにもならない | I5 |
| `sodipodi:namedview` の中の `id="g1"` を `use` で指す | `MissingReference` | I6 |
| `<title>` の中の `id="g1"` を `url(#g1)` で指す | `MissingReference` | I6 |
| `display="none"` の `g` の中の `use` が、`title` の中の ID を指す | `Ok` | I6 |
| `style="fill: red /* c */"` | `InvalidValue`、属性は `style` | I7 |
| `style="fill: red !important"` | `InvalidValue`、属性は `fill` | I7 |
| `userSpaceOnUse` の `r="50%"`、幅 30、高さ 40 | `(50.0 / 100.0) × sqrt((900.0 + 1600.0) / 2.0)` とビットまで等しい | I8 |
| `userSpaceOnUse` の `x1="33%"`、幅 7 | `(33.0 / 100.0) × 7.0` とビットまで等しい | I8 |
| 自分を指す `use` | その `use` を示す `CircularReference` | I9 |
| 後ろの `use` と前の `use` が互いを指す | 前の `use` を示す `CircularReference` | I9 |
| 循環の外の `use` から循環に入る | 循環の中の最も前の `use` を示す | I9 |
| `defs` の中で参照されない二つの `use` が互いを指す | 前の `use` を示す `CircularReference` | I9 |
| `display="none"` の `g` の中で二つの `use` が互いを指す | `Ok` | I9 |

## 受けいれ条件

- `A1`：I1 から I9 のテストが通る。
- `A2`：`sh tools/musl-trig64/build.sh` でビルドした `hash` の出力が、`crates/sofel-geom/tests/trig_f64.rs` のハッシュの定数と等しいことを、CI の Linux の x86-64 のジョブで確かめる。
- `A3`：[ADR 0200](0200-read-static-svg-files-in-f64.md) の A1、A2、A4 と、I9 を除く A3 が、この ADR の変更の後も満たされる。

## テスト設計

- テストを先に書き、今のコードで落ちることを確かめる。
- I1 と I2 は、`crates/sofel-geom/tests/trig_f64.rs` に書く。
  [ADR 0200](0200-read-static-svg-files-in-f64.md) の実装のブランチにある `adr0200_i9_…` のテストは、`std` と比べるものを消し、名前を `adr0201_i1_…` と `adr0201_i2_…` に付け直す。
  表の角の期待のビットは、`tools/musl-trig64/` の `hash --table` の出力から定数として書く。
  ハッシュは、`adr0201_i2_f64_trigonometry_matches_musl_hash` で定数と比べる。
  CI の `Hash the trigonometry natively` の工程の `run` に、`cargo test --release -p sofel-geom --test trig_f64 adr0201_i2` を足す。
  wasm32 では、`wasm` ジョブの `cargo test --target wasm32-wasip1 -p sofel-geom` が同じテストを動かす。
- A2 は、`scripts/tests/test-adr0201-a2-musl-trig64-hash.sh` に書く。
  `tools/musl-trig64/build.sh` でビルドし、出力のハッシュが Rust のテストの定数と等しいことを確かめる。
  CI の Linux の x86-64 のジョブで動かす。
- I3 から I9 は、`crates/sofel-svg/tests/file.rs` に、境界の表の行ごとのテストを `adr0201_i3_…` から `adr0201_i9_…` の名前で書く。
  [ADR 0200](0200-read-static-svg-files-in-f64.md) の境界の表の行のうち、期待をこの ADR の決まりで決めるもの（`use` の循環の行など）は、二つの ADR にまたがる名前（`adr0200_i5_adr0201_i9_…` など）にする。

## トレードオフ

- `std` と比べないので、musl の C から移したときの誤りが musl の C にもあれば、テストでは見つからない。
  musl は広く使われた実装で、この ADR の調べた入力では macOS の `libm` より正しい値に近かった。
- musl の C のソースを `tools/` に置くので、ビルドの道具が増える。
  `tools/hb-varc-reference/` と同じ形で、sofel の crate の依存にはならない。
- 字句の段の誤りを先に返すので、文書の中の位置の順と、返す誤りの順がずれることがある。
  文書全体を字句解析できないと、要素ごとの検査を始められないためである。
- `use` で数える要素を予算に足すので、区間の少ない深い `use` の木も `TooComplex` になる。
  区間だけを数えると、空の `g` を広げる文書の展開がいつまでも続くためである。
- 描く木から届かない `use` の循環も誤りにするので、描く結果に関わらない誤りで読めない文書がある。
  循環の検査を、展開の順によらず一通りにするためである。

## 参考文献

- [ADR 0200](0200-read-static-svg-files-in-f64.md)：静的な SVG のファイルを `f64` で読む。
- [ADR 0023](0023-color-glyphs.md)：ターゲットによらない三角関数。
- musl 1.2.6, commit bd54dc3e8049b9c7db092905e743cdebbb8864f3, `src/math/`. https://musl.libc.org/
- IEEE 754-2019, IEEE Standard for Floating-Point Arithmetic.
- SVG 1.1 (Second Edition), W3C Recommendation, 16 August 2011. https://www.w3.org/TR/SVG11/
