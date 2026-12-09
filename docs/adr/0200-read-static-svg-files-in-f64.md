# ADR 0200: sofel-svg に、一般の SVG のファイルを f64 で読む公開の API を足す

Status: superseded-pending [{"part":"不変条件（I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},{"part":"テスト設計（I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},{"part":"受けいれ条件（A3 の I9）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"replace"},{"part":"`f64` の三角関数","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"scalbn.c も移し、非有限の入力に f64::NAN を返す"},{"part":"読む範囲と、誤りを受け持つ側","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"字句の段の誤りの順、展開の予算、図形の子、読まない部分木の ID、style の注釈、循環の参照の位置を決める"},{"part":"実装すること（塗り）","by":["docs/adr/0201-svg-file-trig-reference-and-parse-details.md"],"kind":"supplement","note":"userSpaceOnUse の百分率の計算の順を決める"}]

## 文脈

sofel-svg は、OpenType の `SVG ` 表の文書から、一つのグリフの図形と塗りを読む crate である（[ADR 0003](0003-crate-layers.md)、[ADR 0066](0066-color-glyph-pixels.md)）。
今の公開の関数は、`id="glyph<番号>"` の要素を選び、座標を `f32` で持ち、外へは 26.6 の画素に丸めた点を渡す。

ktav（フォントを作るツール）は、[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) で、SVG のファイルで描いた字形からフォントを作る。
[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) は、字形の SVG を sofel-svg で読む前提であり、次のことを sofel-svg に求める。

- `glyph<番号>` の要素を求めずに、ルートの `svg` から文書を読む。
- 図形ごとに、変換を適用した後の区間を、文書の座標の `f64` で、丸めずに返す。
- 図形ごとに、塗り（単色、`currentColor`、線形の勾配、円形の勾配）と `fill-opacity` を返す。
- 範囲の外の要素や属性の値を、その名前とともに誤りとして返す。

この ADR は、その公開の API と、読む SVG の範囲と、誤りを sofel と ktav のどちらが受け持つかを決める。
今の `parse_glyph` と `parse_shapes` の振る舞いは変えない。

## 調査した事項

調べたのは、origin/main の 271b88e3 の `crates/sofel-svg` である。
[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) は、ktav の main（`206b2a6`）で採択され、実装を待っている（`Status: accepted-pending`）。

### 今の公開の関数と、グリフの要素の選び方

- `parse_glyph(data, glyph, upem, foreground)`（`crates/sofel-svg/src/tree.rs:20-27`）と `parse_shapes(data, glyph)`（`crates/sofel-svg/src/lib.rs:273-275`）は、どちらも `tree::parse`（`tree.rs:366`）を呼ぶ。
- `tree::parse` は `glyph<番号>` の ID の要素を探し、無ければ空の結果を返す（`tree.rs:373-375`）。
  そのため、`glyph<番号>` の要素を持たない一般の SVG のファイルは、今の公開の関数では空になる。
- `parse_shapes` は、ルートの `viewBox` を見ない（`tree.rs:417` で `upem` が `None` のときは単位行列）。
- 文書の解析（`crates/sofel-svg/src/xml.rs:40-141`）は、要素の名前と属性を、名前空間を解かずに文字列のまま持つ（`xml.rs:94-95`）。
  ルートの要素が `svg` でなければ誤りにし（`xml.rs:137-139`）、`<!` で始まる宣言（DOCTYPE など）も誤りにする（`xml.rs:58-61`）。
  入れ子は 64 段まで、要素は 65,536 個までである（`xml.rs:89-92`）。
  同じ ID が二つあれば誤りにする（`xml.rs:118-122`）。
- 属性の値の解析（`lib.rs:161-207`）は、`=` の無い属性を誤りにせず飛ばし（`lib.rs:185-187`）、引用符の無い値があれば、それより後の属性を読まない（`lib.rs:192-194`）。
  文字の参照（`&amp;` など）は解かない。

### 図形と変換

- 図形の要素は `rect`、`circle`、`path` だけを読み、ほかの名前は `None` になる（`lib.rs:277-293`）。
  `rect` は `x`、`y`、`width`、`height` だけを読み、`rx` と `ry` を読まない（`lib.rs:280-285`）。
  幅か高さが 0 以下の `rect` と、`r` が 0 以下の `circle` も `None` になる（`lib.rs:280`、`:286`）。
- `path` の `d` を読めないと `Path::parse` が `None` を返し（`crates/sofel-svg/src/path.rs:175-330`）、その図形は誤りにならずに落ちる（`lib.rs:291`、`tree.rs:347`）。
- 区間の型 `Segment`（`path.rs:9-16`）と、`Path` の区間の欄 `segments`（`path.rs:21`）は非公開である。
  点の型は `(f32, f32)` である（`path.rs:7`）。
- 外から区間を得る `Shape::draw`（`lib.rs:338`）は、点を変換し（`lib.rs:296-298` の `map`、`f32`）、26.6 の画素に丸めて（`lib.rs:341-351`）ペンに送る。
- 変換は `[f32; 6]` で持つ（`lib.rs:111`、`crates/sofel-svg/src/transform.rs:47-58`）。
  `transform` の値を読めないときは、誤りにせず単位行列にする（`transform.rs:110-122`）。
- 数の字句の読み取り `take_number`（`transform.rs:15-45`）は、数の範囲の文字列を切り出し、`str::parse::<f32>` で値にする（`transform.rs:36-39`）。

### `path` の弧

- `Path::parse` は弧の命令 `A` と `a` を、引数 7 個の命令として読む（`path.rs:205`、`path.rs:214-221` は大小と向きの旗を 1 文字ずつ読む）。
- 弧は `push_arc`（`path.rs:90-169`）が三次の曲線に直す。
  手順は、SVG 1.1 の実装の注記 F.6 のとおり、端点の形から中心の形に直し、半径が足りなければ一様に大きくし（`path.rs:117-127`）、始まりの角から 90 度以下ずつ区切って、区切りごとに一つの三次の曲線にする（`path.rs:141-167`）。
  区切りの制御点の係数は `(4/3)·sin θ / (1 + cos θ + √(2(1 + cos θ)))`（θ は区切りの角）で、`4/3·tan(θ/4)` と等しい（`path.rs:152-153`）。
  最後の区切りの終点は、計算した点でなく、`d` に書かれた終点をそのまま使う（`path.rs:156`）。
  半径の一方が 0 なら直線にし（`path.rs:107-112`）、始点と終点が同じなら何も足さない（`path.rs:102-104`）。
- 計算は `f64` で行い、点を `f32` に直して持つ（`path.rs:131-137`）。
  回転の正弦と余弦は `f32` の `sofel_geom::sin_cos` で求める（`path.rs:113-114`）。

### 塗り

- `fill` は、`fill-rule` を読まない。
  `even_odd` は `clip-rule` だけから決まる（`tree.rs:106-108`）。
  `stroke` を読む箇所も無い（`rg -n 'fill-rule|stroke' crates/sofel-svg/src` は一件も一致しない）。
- 色の名前は 10 個だけを読み、ほかは `#rrggbb` の形だけを読む（`lib.rs:216-238`）。
  `#rgb` と `rgb()` は読まない。
  読めない色の図形は、誤りにならずに落ちる（`tree.rs:197-200`）。
- 勾配の座標の百分率は、`gradientUnits` によらず 100 で割る（`lib.rs:150-159`、`:240-266`）。
  `spreadMethod` と、勾配の `href` は読まない（`lib.rs:240-266`）。
- `display="none"` の要素は、中身を含めて描かない（`tree.rs:231-233`）。
- `use` の参照の輪は、誤りにせず、輪の先を描かない（`tree.rs:320`）。
  参照の先が無い `use` も、誤りにせず何も描かない（`tree.rs:312-319`）。
- 参照を広げる量の予算は、文書のバイト数の 8 倍か 65,536 の大きい方である（`tree.rs:383`）。

### 数の関数と依存

- `sofel-svg` の依存は `sofel-inflate` と `sofel-geom` だけである（`crates/sofel-svg/Cargo.toml`、[scripts/deps.txt](../../scripts/deps.txt) の 15-16 行目）。
  `#![no_std]` と `#![forbid(unsafe_code)]` を宣言している（`lib.rs:2-3`）。
- `sofel-geom` の三角関数は `f32` の `sin_cos`、`sin`、`cos`、`tan` だけで（`crates/sofel-geom/src/trigf.rs:191`、`:246`、`:251`、`:256`）、`f64` の三角関数は無い。
  `trigf.rs` は musl 1.2.6 の `sincosf.c` などを移したもので（`trigf.rs:1-17`）、どのターゲットでも同じビットを返す（[ADR 0023](0023-color-glyphs.md)）。
  大きな引数の剰余は、musl の `__rem_pio2_large` を呼ばず、`ipio2` の表のビットから 128 ビットの整数で求める（`trigf.rs:13-17`）。
- musl の `f64` の剰余 `__rem_pio2`（`src/math/__rem_pio2.c`）は、|x| がおよそ 2^20·π/2 より小さければ自分で求め（119 行目）、それより大きければ `__rem_pio2_large` を呼ぶ（181 行目）。
- 今の `tree::parse` の `Style` の初期値は、`fill` が `black`、不透明度が 1 である（`tree.rs:418-425`）。
- `Document::parse` は、`glyph<番号>` の ID の要素の下の ID を、その要素の範囲に閉じて登録し、範囲が違えば同じ ID を許す（`xml.rs:113-123`）。
  `lookup` は、範囲に閉じた ID を、範囲を渡さないと引かない（`xml.rs:143-148`）。

### ktav の求める範囲

[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) の「SVG の読み方」「`fill` の値」「色の勾配」の節は、受ける要素、受ける共通の属性、読まない要素と属性、`fill` の値、勾配の扱いを表で決めている。
要点は次のとおりである。

- 受ける要素：ルートの `svg`（`viewBox` は必須）、`g`、`defs`、`use`（`href`、`xlink:href`、`x`、`y`）、`path`、`rect`（`x`、`y`、`width`、`height`、`rx`、`ry`）、`circle`、`ellipse`、`polygon`、`polyline`（閉じて塗る）、`linearGradient`、`radialGradient`、`stop`。
- 共通の属性：`transform`、`fill`、`fill-opacity`、`fill-rule`（`nonzero` だけ）、`stroke`（`none` だけ）、`opacity`（`1` だけ）、`display`（`inline` と `none`）、`style` の宣言。
  継承は SVG 1.1 の規則に従う。
  ルートの `svg` には `transform` を書けない。
- 読まないもの：`id`、`class`、`version`、`xml:space`、`xmlns` 系、`data-` 系、ルートの `x`、`y`、`width`、`height`、`preserveAspectRatio`、`stroke` が `none` か書かれていないときの `stroke-` 系、SVG と XLink のほかの名前空間の要素と属性、`title`、`desc`、`metadata`。
- `fill` の値：`none`、`#rgb`、`#rrggbb`、`rgb()` の整数か百分率、SVG 1.1 の色の名前、`currentColor`、`url(#id)`。
- 勾配の `href` と `xlink:href`、円形の勾配の `fr` は誤りにする。
- `stop` の `offset` は、SVG 1.1 のとおり 0 から 1 に収め、前の `stop` より小さければ前と同じにする。
- `fill="none"` の図形と退化した図形は ktav が落とす。

ktav の main は、9 個の sofel の crate を、`tag = "v1.0.0-rc4"` の git の依存として使う（ktav の `Cargo.toml:12-20`）。
`sofel-svg` には依存していない。

### SVG 1.1 の規則

次は、SVG 1.1（Second Edition）の本文で確かめた。

- 色の名前は 147 個である（`types.html#ColorKeywords`）。
  `<color>` は `#rgb`、`#rrggbb`、整数の `rgb()`、百分率の `rgb()`、色の名前のどれかである（`types.html#DataTypeColor`）。
- 線形の勾配の既定は `x1` 0%、`y1` 0%、`x2` 100%、`y2` 0% で、円形の勾配の既定は `cx`、`cy`、`r` が 50%、`fx` と `fy` は `cx` と `cy` である（`pservers.html#LinearGradientElement`、`#RadialGradientElement`）。
  `spreadMethod` の既定は `pad`、`gradientUnits` の既定は `objectBoundingBox` である。
- `userSpaceOnUse` の百分率は今のビューポートに対する割合で、`objectBoundingBox` の数と百分率は外接の箱に対する割合である（同じ節と `coords.html#ObjectBoundingBox`）。
- 焦点が円の外にあれば、中心から焦点への線分と円の交点に焦点を動かす（`pservers.html#RadialGradientElement`）。
- `rect` の `rx` と `ry` は、一方だけなら他方を同じ値にし、幅と高さの半分に収める。
  負の値は誤りで、幅か高さが 0 なら描かない（`shapes.html#RectElementRXAttribute`、`#RectElementWidthAttribute`）。
- `circle` の `r` と `ellipse` の `rx`、`ry` は、負なら誤りで、0 なら描かない（`shapes.html#CircleElementRAttribute`、`#EllipseElementRXAttribute`）。
- `polyline` と `polygon` の座標の数が奇数なのは誤りである（`shapes.html#PolylineElementPointsAttribute`）。
- `viewBox` の幅か高さが負なのは誤りで、0 なら描かない（`coords.html#ViewBoxAttribute`）。
- `display` は継承しない（`painting.html#DisplayProperty`）。
  勾配の要素は、それ自身か祖先が `display="none"` でも参照できる（`pservers.html#LinearGradientElement`）。
- `fill-opacity` の 0 から 1 の外の値は、範囲に収める（`painting.html#FillOpacityProperty`）。

## 実装すること

### 公開の API

`sofel-svg` に公開のモジュール `file` を足し、次の関数と型を置く。
名前は `sofel_svg::file::*` とし、今の `Shape`、`Scene`、`Gradient`、`Stop` とは別の型にする。

```rust
pub fn parse(data: &[u8]) -> Result<Document, Error>;

pub struct Document {
    pub view_box: ViewBox,
    pub shapes: Vec<Shape>,
}

pub struct ViewBox { pub min_x: f64, pub min_y: f64, pub width: f64, pub height: f64 }

pub struct Point { pub x: f64, pub y: f64 }

pub enum Segment {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

pub enum ElementKind { Path, Rect, Circle, Ellipse, Polygon, Polyline }

pub struct Bounds { pub min: Point, pub max: Point }

pub struct Shape {
    pub element: ElementKind,
    pub segments: Vec<Segment>,
    pub transform: [f64; 6],
    pub bounds: Option<Bounds>,
    pub fill: Paint,
    pub fill_opacity: f64,
    pub fill_rule: FillRule,
}

pub enum FillRule { NonZero, EvenOdd }

pub enum Paint {
    None,
    Solid([u8; 3]),
    CurrentColor,
    Linear(LinearGradient),
    Radial(RadialGradient),
}

pub enum Units { ObjectBoundingBox, UserSpaceOnUse }
pub enum Spread { Pad, Reflect, Repeat }

pub struct LinearGradient {
    pub x1: f64, pub y1: f64, pub x2: f64, pub y2: f64,
    pub units: Units,
    pub transform: [f64; 6],
    pub spread: Spread,
    pub stops: Vec<GradientStop>,
}

pub struct RadialGradient {
    pub cx: f64, pub cy: f64, pub r: f64, pub fx: f64, pub fy: f64,
    pub units: Units,
    pub transform: [f64; 6],
    pub spread: Spread,
    pub stops: Vec<GradientStop>,
}

pub enum StopColor { Rgb([u8; 3]), CurrentColor }

pub struct GradientStop { pub offset: f64, pub color: StopColor, pub opacity: f64 }

pub struct Error {
    pub kind: ErrorKind,
    pub element: String,
    pub attribute: Option<String>,
    pub offset: usize,
}

pub enum ErrorKind {
    Malformed,
    UnsupportedElement,
    UnsupportedAttribute,
    InvalidValue,
    MissingAttribute,
    MissingReference,
    CircularReference,
    TooComplex,
}
```

- 型は、`Clone`、`Debug`、`PartialEq` を導く。
  `ErrorKind`、`ElementKind`、`FillRule`、`Units`、`Spread` は、加えて `Copy` と `Eq` を導く。
- 行列 `[a, b, c, d, e, f]` は SVG の行列の順で、点 `(x, y)` を `(a·x + c·y + e, b·x + d·y + f)` に写す。
- 入力は展開した後の文書のバイト列である。
  gzip で圧縮された文書は、呼び出し側が先に `sofel_svg::document` で展開する。

### 返す値

- `view_box` は、ルートの `viewBox` の 4 つの数である。
  座標の換算はせず、図形の点は `viewBox` の座標（ルートの `svg` の利用者の座標）のまま返す。
- `shapes` は、描く順（文書の木の順で、`use` の参照の先をその位置に展開した順）に並べる。
  `defs` の子と勾配の要素は、それ自身では並べない。
- `Shape::segments` は、図形の幾何を、図形の `transform` と祖先の `transform` と `use` の `x`、`y` を合わせた行列 `transform` で写した点で返す。
  点は `f64` のまま返し、丸めない。
- `Shape::transform` は、図形の要素に書かれた座標（`d`、`x`、`cx`、`points` など）から `viewBox` の座標への行列で、図形自身の `transform` を含む。
- `Shape::bounds` は、変換を適用する前の図形の幾何（要素に書かれた座標）の外接の箱で、曲線は端点のほかに極値も含める。
  `objectBoundingBox` の勾配は、この箱に対して決まる。
  点を一つも持たない図形（空の `d`）では `None` である。
- `fill`、`fill_opacity`、`fill_rule` は、継承を解いた値である。
  図形にもどの祖先にも書かれていなければ、SVG 1.1 の初期値（`Paint::Solid([0, 0, 0])`、`1`、`FillRule::NonZero`）にする。
- 図形の属性を省いたときは、次のとおりにする。
  - `path` の `d`、`polygon` と `polyline` の `points` は必須で、無ければ `MissingAttribute` にする。
    空の `d`（空白だけのものを含む）は `Ok` で、区間を持たない図形にする。
    空の `points` は `InvalidValue` にする。
  - `rect` の `x`、`y`、`width`、`height`、`circle` の `cx`、`cy`、`r`、`ellipse` の `cx`、`cy`、`rx`、`ry` は、省けば 0 にする。
    そのため、`width` を省いた `rect` は退化した図形になる。
- 各要素の形の区間は次のとおりである。
  - `path`：`d` のとおり。
    閉じていない部分の経路は閉じずに返す（塗るときは SVG 1.1 のとおり閉じたものとして塗る）。
    `Z` の後に `M` の無い描く命令が来れば、その命令は直前の部分の経路の始点から始める。
  - `rect`：実効の `rx` と `ry` を SVG 1.1 の規則で求める。
    一方だけ書かれていれば他方を同じ値にし、`rx` は幅の半分、`ry` は高さの半分に収める。
    実効の `rx` と `ry` のどちらかが 0 なら `M(x, y) L(x+w, y) L(x+w, y+h) L(x, y+h) Z` にする。
    そうでなければ `M(x+rx, y)` から時計回り（y 軸が下向きの座標で）に、辺の直線と角の 90 度の弧を交互に並べ、角の弧は次の弧の手順で一つの三次の曲線にする。
  - `circle` と `ellipse`：`M(cx+rx, cy)` から、`(cx, cy+ry)`、`(cx−rx, cy)`、`(cx, cy−ry)`、`(cx+rx, cy)` への 4 つの 90 度の弧を、それぞれ一つの三次の曲線にし、`Z` で閉じる。
  - `polygon`：`M p0 L p1 … L pn Z`。
  - `polyline`：`M p0 L p1 … L pn`（`Z` を付けない）。
- 弧は、今の `push_arc`（`path.rs:90-169`）と同じ手順で三次の曲線にする。
  中心の形への直し方と半径の補正は SVG 1.1 の実装の注記 F.6.5 と F.6.6 に従い、始まりの角から 90 度以下ずつ区切り、区切りごとに係数 `4/3·tan(θ/4)` の一つの三次の曲線にする。
  最後の区切りの終点は、書かれた終点をそのまま使う。
  `f32` に直す手順を除き、すべて `f64` で計算する。
  回転の正弦と余弦は、後の「`f64` の三角関数」の関数で求める。

### 塗り

- `fill` が `none` の図形も、`Paint::None` で返す。
  幾何の誤りも、ほかの図形と同じく確かめる。
- `#rgb` は各桁を 2 回並べた `#rrggbb` と同じ色である。
- `rgb()` の整数は 0 以上 255 以下、百分率は 0% 以上 100% 以下だけを受ける。
  百分率 `p` は、`p × 255 / 100` を `f64` で求め、0.5 を 0 から遠い方へ丸めた値にする。
- 色の名前は、SVG 1.1 の 147 個の色の名前を受ける。
- `url(#id)` は、同じ文書の `linearGradient` か `radialGradient` を指す。
  勾配の値は、図形ごとに写しを返す。
- 勾配の座標の属性は、省けば SVG 1.1 の既定の値にし、百分率は次のとおりに解く。
  - `objectBoundingBox`：`p%` を `p / 100` にする。
  - `userSpaceOnUse`：`x1`、`x2`、`cx`、`fx` は `viewBox` の幅に対する割合、`y1`、`y2`、`cy`、`fy` は高さに対する割合、`r` は `√((w² + h²) / 2)` に対する割合にする。
  - 焦点が円の外にあるときの焦点の移し方は、適用せずに書かれた値のまま返す。
    描く側が SVG 1.1 の規則を適用する。
- `stop` の `offset` は、数か百分率で、0 から 1 に収め、前の `stop` より小さければ前と同じにした値を返す。
  `stop-color` は `none` と `url()` のほかの `fill` の色の値を、`stop-opacity` は 0 以上 1 以下の数を受ける。
  `stop` を持たない勾配も、`stops` が空のまま返す。
- `gradientTransform` は `f64` の行列で返す。
- `fill-opacity` と `stop-opacity` が 0 から 1 の外にあれば、範囲に収めずに `InvalidValue` にする。

### 読む範囲と、誤りを受け持つ側

範囲の外を誤りにするのは、sofel が受け持つ。
ただし、sofel の型で正確に表せる値は sofel が返し、フォントに書けるかの判断は ktav が受け持つ。
この ADR の範囲では、その値は `fill-rule="evenodd"` だけで、sofel は `FillRule::EvenOdd` を返し、ktav が誤りにする。
退化した図形、符号つき面積、勾配の写像が特異かどうか、フォントの単位に直した値の範囲も、ktav が受け持つ。

受ける要素、属性、値は、`fill-rule` の `evenodd` を除き、[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) の表と同じである。
表に無い `inherit` の値と、長さの百分率は受けない。
表の書いていないことは、次のとおりに読む。

- ルートの要素は、SVG の名前空間（`http://www.w3.org/2000/svg`）の `svg` でなければならない。
  ルートに既定の名前空間の宣言が無いときは、接頭辞の無い要素を SVG の名前空間の要素として読む。
- 名前空間の接頭辞は、`xmlns:` の宣言で解く。
  SVG と XLink（`http://www.w3.org/1999/xlink`）と XML のほかの名前空間の要素は、中身を含めて読まない。
  ほかの名前空間の属性も読まない。
  宣言の無い接頭辞は `Malformed` にする。
- `title`、`desc`、`metadata` は、中身を含めて読まない。
- `display` が `none` の要素は、中身を含めて読まず、後の XML の字句と ID の誤りのほかは確かめない。
  その部分木の中の ID は、`use` からも `url(#id)` からも参照できない（`MissingReference`）。
- 読む長さと座標の属性（図形と `use` の座標と大きさ、`viewBox`）は、単位の無い数だけを受ける。
  百分率と、`px` などの単位の付いた値は `InvalidValue` にする。
  勾配の座標の属性と `offset` は、数と百分率を受ける。
  読まない属性（ルートの `x`、`y`、`width`、`height` など）の値は確かめない。
- `style` の属性は、`;` で区切った `名前: 値` の宣言の列として読む。
  同じ名前の属性より宣言を優先し、同じ名前の宣言が二つあれば後の方を使う。
  `!important` と CSS の注釈は `InvalidValue` にする。
- `use` の参照の先は、同じ文書の `g`、`use` と図形の要素だけである。
  参照の先の内容は、`use` の要素から属性を受け継ぎ（SVG 1.1 の写しの規則）、`use` の `transform` の後に `translate(x, y)` を合わせた行列の下に置く。
- 読む属性の値に `&` があれば `InvalidValue` にする（文字の参照は解かない）。
- 属性の字句（引用符の無い値、`=` の無い属性、同じ名前の属性が二つ）は、読む属性か読まない属性かによらず `Malformed` にする。
  XML の字句と名前空間の誤り（`Malformed`）は、読まない部分木（ほかの名前空間の要素、`title`、`desc`、`metadata`、`display` が `none` の要素）の中でも誤りにする。
  文書全体を一度に字句解析するためである。
- ID は、`glyph<番号>` の規則を使わず、文書全体の一つの表で引く。
  同じ ID が二つあれば、読まない部分木の中のものも含めて `Malformed` にする。

誤りの種類は次のとおりである。
`element` は要素の名前（名前空間の接頭辞を含めて書かれたまま）、`attribute` は属性か宣言の名前、`offset` は要素の `<` の文書の中のバイトの位置である。
要素に結び付かない誤り（UTF-8 でない入力、空の入力、閉じていないタグ）では、`element` は空の文字列で、`offset` は誤りを見つけたバイトの位置である。
`CircularReference` と `TooComplex` では、展開を止めた `use` の要素を示す。

| `ErrorKind` | 起きるとき |
| --- | --- |
| `Malformed` | UTF-8 でない。XML の字句の誤り。ルートが `svg` でない。DOCTYPE などの宣言がある。宣言の無い接頭辞。同じ ID が二つある |
| `UnsupportedElement` | 受ける要素でも読まない要素でもない要素（`style`、入れ子の `svg`、`a`、`text`、`image`、`clipPath`、`mask`、`pattern`、`filter`、`line`、`symbol`、`switch`、`foreignObject` など）。勾配の外の `stop`。勾配の中の `stop` のほかの SVG の要素 |
| `UnsupportedAttribute` | その要素で受ける属性でも読まない属性でもない属性か `style` の宣言（`color`、ルートの `transform`、勾配の `href`、`xlink:href`、`fr`、`use` の `width` と `height` など） |
| `InvalidValue` | 受ける属性の値が、受ける値の外にある（`fill-rule` のほかの未知の値、`none` でない `stroke`、`1` でない `opacity`、`inline` と `none` のほかの `display`、範囲の外の不透明度、負の幅と半径、奇数個の座標、読めない `d` と `transform`、`viewBox` の幅か高さが 0 以下など） |
| `MissingAttribute` | ルートに `viewBox` が無い。`use` に参照が無い。`path` に `d` が無い。`polygon` か `polyline` に `points` が無い |
| `MissingReference` | `use` か `url(#id)` の先が無いか、`display` が `none` の部分木の中にあるか、指せない種類の要素である。同じ文書の外を指す |
| `CircularReference` | `use` の参照をたどると、同じ要素に戻る |
| `TooComplex` | 参照を広げた後の区間と `stop` の数の和が、予算（文書のバイト数の 8 倍か 65,536 の大きい方）を超える。`use` の展開が 64 段を超える。要素の入れ子が 64 段を超えるか、要素が 65,536 個を超える（`xml.rs:89-92` の上限） |

一つの文書に誤りが二つ以上あるときは、`offset` が最も小さい誤りを返す。
`offset` が同じなら、要素の誤りより属性の誤りを、属性の誤りの中では先に書かれた属性の誤りを返す。

### 今の関数との共有

- `parse_glyph` と `parse_shapes` の振る舞いは変えない。
- 共有するのは、タグの切り出し（`xml.rs` の `Document::parse`）と、数の字句の範囲の切り出し（`take_number` の前半）である。
  `Document::parse` には、要素のバイトの位置と、属性の字句の誤りの有無を記録する欄を足し、今の呼び出し側はそれを見ない。
  新しい経路は、`Document::parse` の ID の表（`glyph_scope` と `accessible` で決まるもの）と `lookup` を使わず、要素の列から自分の ID の表を作る。
  今の呼び出し側の ID の表と、`Document::parse` が返す誤りは変えない。
  `take_number` は、字句の範囲を返す関数と、それを `f32` に直す関数に分け、新しい経路は同じ範囲を `f64` に直す。
- 弧の手順、色の解析、変換の解析は、新しい経路のために `f64` で書く。
  今の `f32` の経路のコードは変えない。

### `f64` の三角関数

- `sofel-geom` に、`f64` の `sin_cos_f64` と `tan_f64` を足す。
  musl 1.2.6（`trigf.rs` と同じコミット）の `sin.c`、`cos.c`、`tan.c`、`__sin.c`、`__cos.c`、`__tan.c`、`__rem_pio2.c` を移し、`trigf.rs` と同じく融合積和とプラットフォームの `libm` を使わない。
  `__rem_pio2` が `__rem_pio2_large` を呼ぶ |x| ≥ 約 2^20·π/2 の剰余は、`__rem_pio2_large.c` を移して求める。
  `trigf.rs` の 128 ビットの整数の計算は `f64` の結果に要る桁が足りないかを確かめていないので、使わない。
  `THIRD_PARTY_NOTICES.md` の musl の節に、移したファイルを足す。
- 変換の `rotate` は、今と同じく、0、90、180、270 度（と負の同じ角）では正確な値を使い、ほかの角で `sin_cos_f64` を使う。
  `skewX` と `skewY` は `tan_f64` を使う。

### 文書

- [docs/specifications/rendering.md](../specifications/rendering.md) に、`sofel_svg::file` の読む範囲と返す値と誤りを書く。
- [docs/specifications/architecture.md](../specifications/architecture.md) の `sofel-svg` の行（114 行目）と、`crates/sofel-svg/Cargo.toml` の説明に、一般の SVG のファイルを読むことを足す。
- [docs/readme.ja.md](../readme.ja.md) の crate の表の `sofel-svg` の行（98 行目）にも、同じことを足す。

### ADR のステータス

この ADR を採択するプルリクエストで、[ADR 0003](0003-crate-layers.md) の Status の変更の配列に、次の要素を足す。

- `{"part":"ワークスペースとクレート（sofel-svg の行）","by":["docs/adr/0200-read-static-svg-files-in-f64.md"],"kind":"supplement","note":"OpenType の SVG 表の文書に加えて、静的な塗りの範囲の一般の SVG のファイルを f64 で読む"}`

### ktav が使うタグ

- この ADR の実装は、`v1.0.0-rc4` の次のタグ（`v1.0.0-rc5`）に入れる。
  公開の API を足すだけで、今の API は変えないので、版の番号の上げ方は今のプレリリースの続きとする。
- タグを打つときは、`release` の決まりに従い、リリースノートの「追加」にこの ADR と実装のプルリクエストを書く。
- ktav は、[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) の実装のプルリクエストで、すべての sofel の crate の `tag` を `v1.0.0-rc5` に上げ、同じ `tag` で `sofel-svg` を依存に足す。
  sofel の crate は、どれも同じ `tag` にそろえる。

## 実装しないこと

- 線（`stroke`）を輪郭に直すこと、`clipPath`、`mask`、`pattern`、`filter`、`text`、`image`。
  [ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) の範囲の外である。
- 勾配の `href` による属性と `stop` の受け継ぎ。
  [ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) が誤りにするので、この ADR では読まない。
- `opacity` の 1 のほかの値。
  重なった図形のまとまりの不透明度は、図形ごとの値で表せない。
- CSS の `style` の要素と `class` の選択子。
- 文字の参照の展開と、DOCTYPE の処理。
- `px` などの単位と、ルートの `width`、`height`、`preserveAspectRatio` による座標の換算。
- `sofel_svg::file` の C の ABI。
- 今の `f32` の経路を `f64` に移すこと。
  OpenType の SVG 表の描画の結果が変わる。

## 不変条件

- `I1`：変換の無い `path` の絶対座標の点は、`d` に書かれた数の文字列を `str::parse::<f64>` した値とビットまで等しい。
- `I2`：`Shape::segments` の各点は、図形の幾何の点を `Shape::transform` で写した点と、`f64` の同じ式の計算でビットまで等しい。
- `I3`：弧から作った三次の曲線は、どれも 90 度以下の区切りで、最後の曲線の終点は書かれた終点とビットまで等しい。
- `I4`：`shapes` は描く順に並び、`use` の参照の先は `use` の位置に、`use` の `x`、`y` と `transform` を合わせて現れる。
- `I5`：受ける範囲の外の要素、属性、値は、その要素の名前（属性の誤りでは属性の名前も）とともに `Err` になり、`Ok` の結果から黙って落ちる図形は無い。
- `I6`：読まない要素と属性（名前空間の外、`title`、`desc`、`metadata`、`display` が `none` の部分木を含む）は、結果を変えず、XML の字句と名前空間と ID の重なりの誤り（`Malformed`）のほかの誤りを起こさない。
- `I7`：勾配の座標は、省いた属性に SVG 1.1 の既定の値を補い、百分率を `gradientUnits` に応じて解いた値であり、`offset` は 0 以上 1 以下で減らない。
- `I8`：`parse_glyph` と `parse_shapes` は、この ADR の前（`v1.0.0-rc4`）と同じ入力で同じ値を返す。
- `I9`：`sin_cos_f64` と `tan_f64` は、x86-64、aarch64、wasm32 で同じビットを返し、`std` の関数との差は 1 ulp 以下である。
- `I10`：どの入力でも `parse` は止まり、パニックしない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空のバイト列 | `Malformed` | I5, I10 |
| 図形の無い `<svg viewBox="0 0 10 10"/>` | `Ok`、`shapes` は空 | I5 |
| `viewBox` の無いルート | `MissingAttribute`、属性は `viewBox` | I5 |
| `viewBox="0 0 0 10"` と `viewBox="0 0 10 -1"` | `InvalidValue`、属性は `viewBox` | I5 |
| ルートが `g` | `Malformed` | I5 |
| `M0.1 0.2` と `M16777217 0`（`f32` で表せない数） | 点が `0.1`、`0.2`、`16777217.0` の `f64` と等しい | I1 |
| `transform="translate(0.1 0)"` の `M0.2 0` | 点の x が `0.2 + 0.1`（`f64` の計算）と等しい | I2 |
| `A` の弧で 270 度 | 三次の曲線 3 個、最後の終点が書かれた点 | I3 |
| `use` の先がさらに `use` を持つ（入れ子） | 両方の `x`、`y` が合わさった位置に現れる | I4 |
| `use` が自分の祖先を指す、二つの `use` が互いを指す | `CircularReference` | I5 |
| 65 段の `use` の連なり | `TooComplex` | I5, I10 |
| 予算を超える `use` の広がり | `TooComplex` | I5, I10 |
| `use` の先が無い ID | `MissingReference`、属性は `href` | I5 |
| `<text>` と `<clipPath>` | `UnsupportedElement`、要素の名前を持つ | I5 |
| `opacity="0.5"`、`stroke="red"`、`display="block"` | `InvalidValue`、属性の名前を持つ | I5 |
| `fill-opacity="1.5"` | `InvalidValue` | I5 |
| `linearGradient` の `href`、`radialGradient` の `fr` | `UnsupportedAttribute` | I5 |
| `fill-rule="evenodd"` | `Ok`、`FillRule::EvenOdd` | I5 |
| `fill="none"` の `rect` | `Ok`、`Paint::None` の図形 | I5 |
| `fill` をどこにも書かない `rect` | `Ok`、`Paint::Solid([0, 0, 0])`、`fill_opacity` 1、`NonZero` | I5 |
| `rx="5"` だけの `rect`（幅 4、高さ 20） | 実効の `rx` 2、`ry` 5 の角の弧 | I2 |
| `rx="5" ry="0"` の `rect` | 四角の 5 区間 | I2 |
| `d` の無い `path`、`points` の無い `polygon` | `MissingAttribute` | I5 |
| `d=""` の `path` | `Ok`、区間は空、`bounds` は `None` | I5 |
| `width` を省いた `rect` | `Ok`、退化した区間 | I5 |
| `x="50%"` の `rect`、`width="10px"` の `rect` | `InvalidValue` | I5 |
| `fill="inherit"` | `InvalidValue` | I5 |
| ルートの `width="210mm"` | `Ok`、結果を変えない | I6 |
| `display="none"` の中の引用符の無い属性 | `Malformed` | I6 |
| `id="glyph1"` の `g` の中の要素を `use` で指す | `Ok`、参照の先を描く | I4 |
| 前の `use` が後ろの誤りを含む要素を指す | 後ろの要素の `offset` の誤り | I5 |
| `display="none"` の `g` の中の `<text>` | `Ok`、図形にも誤りにもならない | I6 |
| `inkscape:label` の属性と `sodipodi:namedview` の要素 | 結果を変えない | I6 |
| `<title>` の中の任意の要素 | 結果を変えない | I6 |
| 属性を省いた `linearGradient` | `x1` 0、`y1` 0、`x2` 1、`y2` 0、`Pad`、`ObjectBoundingBox` | I7 |
| `userSpaceOnUse` の `r="50%"`、`viewBox` の幅 30 と高さ 40 | `r` は `0.5 × √((900 + 1600) / 2)` | I7 |
| `offset` が 0.5、0.2、1.5 の順 | 0.5、0.5、1 | I7 |
| `stop` の無い勾配 | `Ok`、`stops` は空 | I7 |
| 幅 0 の `rect`、`r="0"` の `circle` | `Ok`、退化した区間を返す（落とすのは ktav） | I5 |
| 幅が負の `rect`、座標が奇数個の `polygon` | `InvalidValue` | I5 |
| 今の `sofel-svg` のテストと照合の入力 | 前と同じ結果 | I8 |
| 0、±π/2、±π、2^20·π/2 付近の角、`1e300` などの大きな有限の値、非有限の値 | 3 つのターゲットで同じビット、`std` と 1 ulp 以下 | I9 |
| 任意のバイト列（ファジング） | 止まり、パニックしない | I10 |

## 受けいれ条件

- `A1`：[ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) の「SVG の読み方」「`fill` の値」「色の勾配」の表の受ける要素、属性、値をすべて含む SVG のファイルを、`parse` が `Ok` で読み、表の各行の値を返す。
- `A2`：同じ表の、誤りにする行と表に無い要素ごとに、`parse` が要素か属性の名前を持つ `Err` を返す。
- `A3`：I1 から I10 のテストが通り、`cargo test -p sofel-svg` と、今の SVG の照合（`scripts/test-svg-conformance.sh`）が、前と同じく通る。
- `A4`：`sofel-svg` の依存が変わらず（`scripts/deps.txt`）、`#![no_std]` と `#![forbid(unsafe_code)]` を保つ。

## テスト設計

- テストを先に書き、`sofel_svg::file` の無い今のコードでビルドが失敗することを確かめる。
- I1 から I7 は、`crates/sofel-svg/tests/file.rs` に、境界の表の行ごとのテストを書く。
  名前は `adr0200_i1_…` から `adr0200_i7_…` とする。
  ビットまで等しいことは、`f64::to_bits` で比べる。
- I8 は、実装の前に、`v1.0.0-rc4` のコードで、`crates/sofel-svg/tests` の入力と `crates/sofel-conformance/src/svg_input.rs` の入力に対する `parse_glyph` と `parse_shapes` の結果を `{:?}` で書き出し、`crates/sofel-svg/tests/data/adr0200-i8-rc4.txt` に置く。
  テスト `adr0200_i8_glyph_paths_match_rc4` は、実装の後の結果がこのファイルと同じであることを確かめる。
  今の `f32` の経路のテスト（`shapes.rs`、`path_transforms.rs`、`glyph_tree.rs`、`paint_commands.rs`）も、変えずに通す。
- I9 は、`crates/sofel-geom/tests` に、表の角と、`-1e6` から `1e6` の一様な 100,000 点と、`1e6` から `1e300` の指数の一様な 100,000 点について `std` の `sin`、`cos`、`tan` との差を ulp で測るテスト `adr0200_i9_…` を書く。
  ターゲットの間で同じビットであることは、同じ入力の結果のハッシュを、CI の x86-64、aarch64、wasm32 のジョブで比べる（ネイティブのハッシュの工程に足す）。
- I10 は、`fuzz/src/lib.rs` の `check_svg`（2011 行目）で、`sofel_svg::file::parse` も呼ぶ。
- A1 と A2 は、`crates/sofel-svg/tests/data/adr0200-ktav-accepted.svg` と、誤りの行ごとの小さな文書で確かめる。
  テストの名前は `adr0200_a1_…` と `adr0200_a2_…` とする。
- A4 は、`scripts/tests/test-adr0093-i1-deps-table.sh` と、`no_std` の検査（`scripts/deps.txt` の `!no_std` の行）で確かめる。

## トレードオフ

- 誤りの範囲を [ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) と同じに狭くしたので、ほかの道具が書き出す SVG（DOCTYPE、`style` の要素、`px` の付いた長さ、`enable-background` の宣言などを持つもの）は、書き直さないと読めない（推測。道具ごとの出力は確かめていない）。
  黙って落とすより、書き手に知らせることを優先する。
- `display` が `none` の部分木を確かめず、その中の勾配も参照できないのは、SVG 1.1（勾配は参照できる）と違う。
  隠した層に範囲の外の要素があっても読めることを優先する。
- `fill-opacity` と `stop-opacity` の範囲の外の値は、SVG 1.1 では範囲に収めるが、この API では誤りにする。
  一方、`offset` は [ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md) のとおり範囲に収める。
- 単色は不透明度を持たない `[u8; 3]` で返し、不透明度は `fill_opacity` で返す。
  SVG 1.1 の色は不透明度を持たないので、同じ値を二か所に持たない。
- 勾配を図形ごとに写して返すので、同じ勾配を使う図形が多いと、`stop` の数だけ大きくなる。
  予算は `stop` の数も数える。
- `f64` の三角関数を musl から移すので、`sofel-geom` のコードが増える。
  `std` の無い環境で、ターゲットによらず同じビットを返すためである。

## 参考文献

- SVG 1.1 (Second Edition), W3C Recommendation, 16 August 2011. https://www.w3.org/TR/SVG11/
  （`types.html`、`pservers.html`、`shapes.html`、`coords.html`、`painting.html`、`struct.html`、`implnote.html` の F.6）
- [ktav ADR 0045](https://github.com/tett23/ktav/blob/206b2a6360c670ffcf899d25be5c0e4927b4d121/docs/adr/0045-build-fonts-from-svg.md)「SVG の字形からフォントを作る」（ktav のリポジトリの `docs/adr/0045-build-fonts-from-svg.md`、ktav の main の `206b2a6` で採択）。
- [ADR 0003](0003-crate-layers.md)：crate の層。
- [ADR 0023](0023-color-glyphs.md)：ターゲットによらない三角関数。
- [ADR 0066](0066-color-glyph-pixels.md)：OpenType の SVG のグリフの描画。
- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)：信用しない入力の経路のファジング。
- musl 1.2.6（コミット `bd54dc3e8049b9c7db092905e743cdebbb8864f3`）の `src/math/`。
