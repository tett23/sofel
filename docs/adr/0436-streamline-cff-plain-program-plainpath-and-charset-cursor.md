# ADR 0436: CFF 短縮解釈器の復号整理、PlainPath の簡素化、および charset カーソルの導入

Status: accepted-pending

## 文脈

Wave 4 の `fat` LTO ペア計測記録（[`2026-12-31-hb-ft-2x-wave1-to-wave4.md`](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)）において、CFF 輪郭 6 項目と CID 参照 1 項目が目標の `0.50x` を上回って残っている。
具体的には、HarfBuzz 比で `SourceHanSans-Regular_subset` の `outline 48px` が `0.659x` と `outline unscaled` が `0.611x`、`SourceSansPro-Regular` がそれぞれ `0.610x` と `0.574x`、そして `NotoSerifMyanmar-Regular` が `0.583x` と `0.534x` である。
さらに、FreeType 比で `SourceHanSans-Regular_subset` の `cid` が `0.532x` にとどまっている。

これらの残余コストは、[ADR 0406](0406-short-interpreter-for-plain-cff-charstrings.md) で導入した短縮解釈器 `plain::Program::run`、輪郭記録器 `PlainPath`、および [ADR 0025](0025-cff-charset-index.md) で導入した `CharsetIndex::sid` に集中している。
本 ADR は、既存の出力値、エラー判定、および `unsafe` 禁止と `#![no_std]` の制約を維持したまま、これら 3 箇所の過剰な分岐、二重検査、および反復二分探索を削減する方針を決める。

## 調査した事項

`origin/main`（`a1667ea0`）のコードと計測用プロファイルを確認し、次の三つの事実を確かめた。

1. `crates/sofel-outline/src/cff.rs`（824 行目）で `plain_outline` が呼ぶ `program.run` は、`SourceHanSans-Regular_subset` の `outline 48px` における `plain_outline` の大半の標本を占める。
   `crates/sofel-read/src/cff/plain.rs`（336〜670 行目）の `Program::run` は `#[inline]` により `plain_outline` へ展開されており、実行時の `self.cff2` 分岐を残したまま 1 バイト被演算子の復号で毎回外側のループ先頭（`data.split_first()` の終端処理と `op >= 32 || op == 28` 判定）へ戻っている。
   さらに、`V::RUNS` が真の型（`i64` と `f64`）では、後続バイトが演算子であっても `rest.first_chunk::<8>()` と `stack[len..].first_chunk_mut::<9>()` で 8 バイト変換と 9 スロット書き込みを投機的に実行している。
   加えて、呼び出しスタック要素 `Code` が 24 バイト（`(&[u8], bool)`）であり、`lines` と `relative_curve` がインライン化されない箇所でレジスタ退避が発生している。
2. `crates/sofel-outline/src/cff.rs`（638〜789 行目）の `PlainPath` と `Tape` では、輪郭の開始時に `PlainPath::begin` が `points.push` を呼び、直後に `line_to` や `curve_to` が再び `points.push` を呼ぶため、境界検査と容量確認が二重に走っている。
   また、`Tape::grow(&mut self)` が `&mut self` を取るため `self.len` が別名化され、`PlainPath::close` が `move_to` に展開されず、さらに `curve_to` が `x1`、`y1`、`x2`、および `y2` に対して `device(v)` の右 6 ビットシフトと `point()` の右 10 ビットシフトを分けて実行している。
3. `crates/sofel-read/src/cff/charset.rs`（301〜324 行目）の `CharsetIndex::sid` は、昇順スキャンでもグリフごとに `self.starts.partition_point(|&s| s <= glyph)` を実行して `O(N log R)` となっている。
   範囲先頭 SID の読み出しには Format 1 で `b.as_chunks::<3>()`、Format 2 で `b.as_chunks::<4>()` が使われており、単発参照と連続参照の両面で境界検査と除算の扱いを検証する余地がある。

## 実装すること

### 1. `Program::run` のモード特殊化、内側被演算子ループ、および `RUNS` ゲート

`Program::run` の本体を定数ジェネリクス `const CFF2: bool` を持つ `#[inline(never)]` の `Program::run_mode` へ分離する。
これにより、呼び出し側の `plain_outline` に `CFF1` と `CFF2` の両方のループとスタック領域が二重に展開されるのを防ぎ、`CFF1` 側では `self.blend` への動的ディスパッチ、CFF2 の `vsindex` と `blend` 分岐、および `implicit_end` 判定をコンパイル時に除去する。

被演算子（`op >= 32 || op == 28`）を検出した後は、外側の終端およびサブルーチン復帰処理へ戻らず、後続バイトが被演算子である限り内側のループで連続復号し、演算子バイトに到達したらそのまま `match op` へ抜ける。
`V::RUNS` が真の型に対する 8 バイト一括変換は、次のバイトも 1 バイト整数（`32..=246`）である場合に限って実行し、1 バイト単発被演算子に対する 9 スロットの投機書き込みを省く。
さらに、呼び出しスタックを `[&[u8]; CALLS]` と `returns_mask: u16` の組にしてスタック初期化を縮小し、`lines` と `relative_curve` を `#[inline(always)]` にする。

### 2. `PlainPath` と `Tape` の簡素化

`Tape::push` は `#[inline(always)]` の高速経路で `items.get_mut(len..)` と `first_chunk_mut::<N>()` だけを行い、容量不足時のみ `#[cold] #[inline(never)]` の `Tape::push_slow` を呼ぶ形に改める。
これにより、高速経路で `self.len` が `&mut self` 経由で別名化されるのを防ぐ。

`PlainPath` には輪郭開始点 `start_point: Point` を保持し、`PlainPath::line_to` と `PlainPath::curve_to` は `self.first == self.points.len` のときに `[self.start_point, ...]` を 1 回の `points.push` へまとめる。
`PlainPath::move_to` と `PlainPath::close` は `#[inline(always)]` として輪郭有無を先に判定し、`curve_to` の 2 つの制御点では `(i64::from(v) + 32 + i64::from(v >> 31)) >> 16` による 1 段階シフト `device_point` を使って `device(v) >> 10` と全ビット一致の結果を得る。

### 3. `CharsetIndex` の定数削減と昇順カーソルおよびヒントの追加

`CharsetIndex::sid` は既存の `Copy`、`Send`、および `Sync` 制約と `O(log R)` の時間計算量を保ったまま、範囲先頭 SID の読み出しを `range_first` と `sid_in_range` に切り出して共有し、`range_first` ではループ外への巻き上げが効く `as_chunks::<3>()` と `as_chunks::<4>()` を意図的に維持する。
加えて、昇順および局所的な問い合わせを `O(1)` で処理するための二つの安全な手段を `sofel-read` に追加する。

- `CharsetIndex::sid_with_hint(&self, glyph: u32, hint: &mut usize) -> Option<u16>`: 呼び出し側が持つ範囲番号のヒント `k = *hint` が範囲内かつ `glyph >= starts[k]` のときは、範囲 `k`、`k + 1`、`k + 2` までを順に確認し、まだ後続にある場合だけ `starts[k + 2..]` を二分探索する（`glyph < starts[k]` のときは `starts[..k]`、`hint` が範囲外のときは全体を二分探索し、一致範囲で `hint` を更新する）。
- `CharsetCursor<'a>` と `CharsetIndex::cursor(&self) -> CharsetCursor<'a>`: 現在範囲の `[start, end)` と `first` SID をキャッシュし、範囲内では 1 回の範囲判定と加算だけで `Option<u16>` を返し、範囲外では次範囲または二分探索で更新する。
- `sofel-font` の `Cff` には `Cff::cid_with_cursor` と `Cff::cid_with_hint` を追加し、`crates/sofel-capi/unmapped.txt` に C API 非公開の理由を記録する。

## 実装しないこと

- `#![forbid(unsafe_code)]` や `#![no_std]` と `sofel-read` の `alloc` および `std` 禁止（テスト本体は除くクレート内部規定）を緩めること。
- `CharsetIndex` に内部可変性（`Cell` や `AtomicUsize` など）を導入すること、および `Charset::index_into` が書き込む `starts` 配列の意味を変えること。
- `PlainBounds`（`hb_cff.rs`）や非 `plain` 経路（`charstring.rs` や `DirectCffPenSink`）の挙動を変えること。
- PR #661、PR #662、および [ADR 0437](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) 相当の別作業領域に触れること。

## 型とデータ構造

追加する公開型と公開メソッドの定義は次のとおりである。

```rust
// crates/sofel-read/src/cff/charset.rs

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CharsetCursor<'a> {
    index: CharsetIndex<'a>,
    range: usize,
    start: u32,
    end: u32,
    first: u16,
}

impl<'a> CharsetIndex<'a> {
    pub fn cursor(&self) -> CharsetCursor<'a>;
    pub fn sid_with_hint(&self, glyph: u32, hint: &mut usize) -> Option<u16>;
}

impl<'a> CharsetCursor<'a> {
    pub fn index(&self) -> CharsetIndex<'a>;
    pub fn sid(&mut self, glyph: u32) -> Option<u16>;
}
```

```rust
// crates/sofel-font/src/cff.rs

impl<'a> Cff<'a> {
    pub fn cid_with_cursor(
        &self,
        cursor: &mut CharsetCursor<'_>,
        glyph: GlyphId,
    ) -> Result<u32, CidError>;
    pub fn cid_with_hint(
        &self,
        index: &CharsetIndex<'_>,
        hint: &mut usize,
        glyph: GlyphId,
    ) -> Result<u32, CidError>;
}
```

## 不変条件

- I1: `Program::run`（`CFF1` と `CFF2` のモード特殊化、`RUNS` ゲート、および `returns_mask` を含む）は、1、2、3、および 5 バイトの整数、1 から 48 個以上の被演算子列、スタックの上下限、サブルーチン入れ子、および `rmoveto`、`rlineto`、`hlineto`、`vlineto`、`rrcurveto`、`endchar` に対して変更前と同じパスと `Finished` を返し、不正または超過の入力では `None` を返す。
- I2: `PlainPath` と `Tape` を使う `Outlines::draw` と `Outlines::load` は、`device_point` による 1 段階シフトと開始点の同時書き込みを含め、空輪郭および 1 直線で始点に戻る輪郭の除去、`Step::Close` と `Step::CloseWithLine` の区別、および点と輪郭の上限判定について `draw_bare_cff` と `load_bare_cff` と全ビット一致する。
- I3: `CharsetIndex::sid`、`CharsetIndex::sid_with_hint`、および `CharsetCursor::sid`（`Cff::cid_with_cursor` と `Cff::cid_with_hint` を含む）は、既定の 3 つの charset、Format 0、Format 1、Format 2、0 と範囲外グリフ、昇順と降順と飛び越しの探索、および `0xFFFF` での範囲切りつめの全入力において `Charset::sid` と同じ `Option<u16>` を返し、末尾が切り詰められた Format 0、1、2 表では構築側の `Charset::new` が `ReadError::Truncated` を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 1、2、3、5 バイト整数、境界数（1、2、8、9、48、49、50 個）の被演算子列、`max_stack`（CFF1 の 48 個、CFF2 は 512 個と `top.maxstack` の小さい方）超過、空スタック演算子、深さ 16 の入れ子と `return` 混在 | 有効入力で変更前と同じ `Sink` 列と `Finished` を返し、超過や不足で `None` を返す | I1 |
| 整数座標と 5 バイト小数座標の線分および曲線、始点一致の閉じた 1 本線、および点上限付近の経路 | `Outlines::draw` と `Outlines::load` が `draw_bare_cff` と `load_bare_cff` に一致する | I1, I2 |
| 既定 charset、Format 0、1、2、`0xFFFF` 切りつめ、`num_glyphs` 0 と 1、昇順と降順と乱順、範囲外、および末尾切り詰め表 | `sid_with_hint` と `CharsetCursor::sid` が全入力で `Charset::sid` と同じ `Option<u16>` を返し、末尾切り詰め表は `Charset::new` が `ReadError::Truncated` を返す | I3 |

## 受けいれ条件

- A1: 「テスト設計」の試験、対象クレート（`sofel-read`、`sofel-font`、`sofel-outline`）の全試験、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-outline --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（0 件）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 4 検査がすべて通る。
- A2: 本リポジトリの `bench/src/main.rs` と `docs/specifications/verification.md` は変更せず、作業用ペア計測の枠組みと `fat` LTO（`codegen-units=1`、`panic=abort`）で組んだ `sofel-bench --once --testdata target/testdata` が終了コード 0 で通る。
  さらに、`outline 48px|outline unscaled|cid` のペア計測で、対象の CFF 輪郭 6 項目（`SourceHanSans-Regular_subset`、`SourceSansPro-Regular`、および `NotoSerifMyanmar-Regular` の `outline 48px` と `outline unscaled`）の命令数とサイクル数が Wave 4 基準より改善し、単発の試行計測で `Cff::cid_with_cursor`（`CharsetCursor`）を使う昇順 `cid` 参照の命令数とサイクル数も `Cff::cid_with` の Wave 4 基準より改善する。

## テスト設計

- I1: [`crates/sofel-read/tests/cff.rs`](../../crates/sofel-read/tests/cff.rs) に `adr0436_i1_plain_program_operands_subrs_and_stack_limits` を追加し、1、2、3、5 バイト整数、境界数（1、2、8、9、48、49、50 個）の被演算子列（`i32`、`i64`、`f64`）、`max_stack` 48 個のスタック上下限、サブルーチン入れ子（`return` と暗黙復帰の混在）、CFF1 と CFF2、`rmoveto`、`rlineto`、`hlineto`、`vlineto`、`rrcurveto`、および `endchar` を確かめる。
- I1, I2: [`crates/sofel-outline/tests/cff.rs`](../../crates/sofel-outline/tests/cff.rs) に `adr0436_i1_i2_plain_path_and_program_matches_bare_cff` を追加し、5 バイト小数を含む線分と曲線、1 本線の零距離輪郭除去、`Close` と `CloseWithLine`、および 48 個超の被演算子列において、`Outlines::draw` が `draw_bare_cff` に、`Outlines::load` が `load_bare_cff` に、そして `HbExtents::glyph_extents` が `sofel_outline::cff1_extents` に一致することを確かめる。
- I3: [`crates/sofel-read/tests/cff_charset_index.rs`](../../crates/sofel-read/tests/cff_charset_index.rs) に `adr0436_i3_charset_cursor_and_hint_parity_and_truncated` を追加し、既定 charset、Format 0、1、2、`0xFFFF` 切りつめ、0 と 1 グリフ、昇順、降順、飛び越し、範囲外、および末尾切り詰め表に対する `Charset::new` の `ReadError::Truncated` を確かめる。
- I3: [`crates/sofel-font/tests/cff.rs`](../../crates/sofel-font/tests/cff.rs) に `adr0436_i3_cff_cid_with_cursor_and_hint_matches_cid` を追加し、`Cff::cid_with_cursor` と `Cff::cid_with_hint` が `Cff::cid` および `Cff::cid_with` と一致し、非 CID フォントで `NotCidKeyed` を返すことを確かめる。

## トレードオフ

- `Program::run_mode` を `#[inline(never)]` にして `CFF1` と `CFF2` を分けると、実行ファイル内にそれぞれの特殊化コードが 2 つ生成される。
  しかし、1 つの関数 `plain_outline` に両方を展開して 2 倍のスタック領域とレジスタ圧力を生む場合より命令キャッシュとレジスタ割り当てが大幅に改善する。
- `CharsetCursor` と `sid_with_hint` に対応する `sofel_font::Cff::cid_with_cursor` と `sofel_font::Cff::cid_with_hint` を追加するため、`crates/sofel-capi/unmapped.txt` への 2 行追記が必要になる。
  一方で、`CharsetIndex` の `Copy`、`Send`、および `Sync` 制約を壊さずに昇順スキャンを `O(1)` 化できる。

## 参考文献

- [ADR 0025: CFFのcharsetの索引（`Cff::cid` などの速さ）](0025-cff-charset-index.md)
- [ADR 0406: 整った CFF の命令列を短い解釈器で先に読み、外れたら今の解釈器に任せる](0406-short-interpreter-for-plain-cff-charstrings.md)
- [2026-12-31 HB/FT 2x 計測記録（Wave 1 から Wave 4）](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)
