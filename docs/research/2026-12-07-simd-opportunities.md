# SIMD と自動ベクトル化による高速化余地の調査

sofel の全クレートを対象に、SIMD と LLVM の自動ベクトル化で高速化できる箇所、既に対応済みの箇所、不向きまたは別軸の最適化が先決の箇所を切り分けた。
結論として、最も即効性があるのは `unsafe` の解禁ではなく、ピクセル処理と PNG 展開のループから整数除算、ループ内 `match`、毎回要素を検証する境界チェックを外して LLVM の自動ベクトル化を通す変更である。
一方で、2026-12-06 の多様文字種計測で支配的だった `Colr::v1_fits`、`tt_policy::tricky`、`tt_hint`、および `autofit` の再構築は SIMD の対象ではなく、キャッシュ化と作業領域の再利用が優先される。

## 調査の方法と環境

調査対象は `main`（`9bd61ee0`）の全 28 ワークスペースクレートである。
ソースコードの静的読解に加え、候補クレートについて `rustc 1.100.0`（`0ef1bc386`、`2026-11-09`）で `aarch64-apple-darwin` 向けと `wasm32-unknown-unknown`（`-C target-feature=+simd128`）向けの release ビルドを実行し、`--emit=llvm-ir,asm` と `-C remark=loop-vectorize` で実際のベクタ化有無を確認した。
数値計算の置き換え案（`mul_div255`、`sofel-png` の乗算済み変換、`Gray2` と `Gray4` の階調展開）については、Python で入力 0〜255 の全 65,536 通りを総当たり検査して元の整数式との完全一致と `u16` 桁あふれ無しの両方を確かめた。

実行速度の前後計測そのものは本調査では行っていない。
各候補の実際の短縮率は、後のベンチマークまたは個別 ADR での実測を要する。

## ビルドと互換性の制約

sofel のクレート構成とツールチェーン設定は、SIMD の採り方に明確な制約を課している。
まず、[Cargo.toml](../../Cargo.toml#L10-L26) は `edition = "2024"`、`rust-version = "1.99"`、`unsafe_code = "forbid"` を指定し、さらに `indexing_slicing`、`arithmetic_side_effects`、`unwrap_used`、`expect_used`、`panic`、各種数値キャスト lint を `deny` にしている。
例外的に `unsafe` が許可されているのは C ABI を担う `sofel-capi` だけである。

次に、ライブラリクレートは [ADR 0004](../adr/0004-wasm-and-no-std.md#L16-L22) により `#![no_std]` が必須であり、`std::arch::is_*_feature_detected!` による実行時 CPU 機能判定は使えない。
また、nightly 専用の `core::simd` も [ADR 0003](../adr/0003-crate-layers.md#L86) の stable 方針と相容れない。
加えて、[.github/workflows/ci.yml](../../.github/workflows/ci.yml#L434-L438) と [ci.yml](../../.github/workflows/ci.yml#L593-L594) の `wasm32-unknown-unknown` ビルドおよび `wasm32-wasip1` 実行は既定ターゲットであり、`-C target-feature=+simd128` を有効化しない限り wasm32 では `simd128` 命令は生成されない。

もし `unsafe` を伴う `core::arch`（NEON、SSE2、AVX2、Wasm SIMD128 等）を将来導入する場合は、三つの手順を踏む必要がある。
第一に、[ADR 0003](../adr/0003-crate-layers.md#L84) と [ADR 0004](../adr/0004-wasm-and-no-std.md#L22) に従い、スカラー実装を残したうえで計測結果付きの ADR で範囲を限定して許可する。
第二に、[scripts/check-deps.sh](../../scripts/check-deps.sh#L75-L115) が `!unsafe` の付かないクレートに `#![forbid(unsafe_code)]` を強制しているため、対象クレートへ `!unsafe` を付与するか安全なラッパ範囲を再設計する。
第三に、FreeType 一致（[ADR 0012](../adr/0012-antialiased-rasterizer.md#L78)）および HarfBuzz との IEEE 754 `f32` 非 FMA 一致（[ADR 0026](../adr/0026-harfbuzz-rounding.md#L37-L40)、[ADR 0029](../adr/0029-variation-deltas.md#L47)）を破る FMA 融合や浮動小数点加算順の変更は選べない。

## 既に自動ベクトル化されている箇所

生成した LLVM IR を検査したところ、`unsafe` 無しのまま既に自動ベクトル化が成立しているループが複数見つかった。
以下は同じ形のループを新規作成または改修する際の基準にもなる。

| クレート | 箇所 | 観測した生成 IR の特徴 | 成立している理由 |
| --- | --- | --- | --- |
| `sofel-write` | [sfnt.rs](../../crates/sofel-write/src/sfnt.rs#L153-L162) (`checksum`) | `aarch64` と `wasm32` で `<4 x i32>` | `as_chunks::<4>()` と `wrapping_add` だけの純粋縮約である |
| `sofel-read` | [validate.rs](../../crates/sofel-read/src/validate.rs#L23-L27) (`checksum`) | `aarch64` で `<4 x i32>` | 同上で、末尾余り処理をループ外へ分離済みである |
| `sofel-subset` | [bits.rs](../../crates/sofel-subset/src/bits.rs#L205-L219) (`BitSet`) | `aarch64` で `<2 x i64>` の `@llvm.ctpop.v2i64` 4 重展開、`wasm32` で `<2 x i64>` | 連続 `Vec<u64>` 上でビット演算と `count_ones()` 合計を行う |
| `sofel-glyph-render` | [colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L109-L115) (`fill_solid`) | `aarch64` で `<16 x i16>` と `llvm.uadd.sat`、`wasm32` で `<4 x i16>` | `as_chunks_mut::<4>()` 上で固定の `SrcOver` だけを呼び出す |

## 自動ベクトル化を阻害されており優先度が高い候補

多くのピクセル処理ループは、処理自体はデータ並列であるにもかかわらず、`indexing_slicing` と `arithmetic_side_effects` を避けるための記述が LLVM の自動ベクトル化を壊している。
次の表に、IR とアセンブリから退化を確認できた上位候補をまとめる。

| 順位 | クレートと箇所 | 現行の IR とアセンブリの観測値 | 主な阻害要因 | 改善の方向性 |
| --- | --- | --- | --- | --- |
| 1 | `sofel-png` [lib.rs](../../crates/sofel-png/src/lib.rs#L35-L71) (`decode`) | `decode` は `aarch64` で `<16 x i32>`、`wasm32` で `<8 x i32>` かつ `extract_lane=24`、`store8=28` | `u32` 拡幅と無変更 `a` の書き戻し省略によるストア結合崩壊 | `u16` 近似式と `as_chunks_mut::<16>` の 4 画素一括書き出し |
| 2 | `sofel-png` [pixels.rs](../../crates/sofel-png/src/pixels.rs#L157-L173) (`Pass::draw`) | 両ターゲットで IR ベクタ型 0（完全スカラ） | 画素ごとの `match filter` と `.get()` 境界チェック | 行頭での `filter` 外出しと事前スライス検証 |
| 3 | `sofel-raster` [blend.rs](../../crates/sofel-raster/src/blend.rs#L34-L36)、[L124-L133](../../crates/sofel-raster/src/blend.rs#L124-L133) | `aarch64` `udiv=20`、`wasm32` `udiv=16` かつ `div_u=72`、`extract_lane=80` | ループ内 `/ 255` 除算と `u32` 拡幅 | `(t + 1 + (t >> 8)) >> 8` による除算全廃と 4 画素展開 |
| 4 | `sofel-glyph-render` [colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L88-L107)、[L238-L250](../../crates/sofel-glyph-render/src/colr_raster.rs#L238-L250) | `intersect_rect` が `aarch64` でベクタ型 0、`wasm32` で `<16 x float>` 誤展開（`extract_lane=132`、`div_u=18`） | `i % width` と `i / width`、画素内 `match *mode` | 行列二重ループ化、整列矩形の `fill(0)`、Porter-Duff 外出し |
| 5 | `sofel-bitmap` [convert.rs](../../crates/sofel-bitmap/src/convert.rs#L117-L156)、[embolden.rs](../../crates/sofel-bitmap/src/embolden.rs#L235-L282) | `convert_bitmap` が `aarch64` でベクタ型 0、`wasm32` で `extract_lane=128` | 列ごとの `match pixel_mode` と `.get()?.ok_or()?` | 行長事前検証による境界チェック除去と `pixel_mode` 外出し |
| 6 | `sofel-raster` [harmony.rs](../../crates/sofel-raster/src/harmony.rs#L232-L254)、[paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs#L148-L195) | `render_filtered_lcd` は `<2 x i32>` どまり、`PaintMask::intersect` はベクタ型 0 | `/ width`、`% width`、`cover += change` 依存とエイリアス | 行スライス化、および矩形マスクバイパス後のブロック Prefix Sum |

### `sofel-png` の乗算済みアルファ変換

[lib.rs](../../crates/sofel-png/src/lib.rs#L35-L42) の `decode` は、`saturating_mul` と `saturating_add` を使ううえで値を `u32` に拡幅している。
このため、同じ構造を持つ `decode_for_paint`（[L48-L58](../../crates/sofel-png/src/lib.rs#L48-L58)）では `aarch64` で `<16 x i16>`、`wasm32 +simd128` で `<8 x i16>` が現れるのに対し、`decode` の IR は `<16 x i32>`（`aarch64`）および `<8 x i32>`（`wasm32`）にとどまり、1 回のベクタ演算で処理できる要素数が半減している。
さらに、[decode_with](../../crates/sofel-png/src/lib.rs#L60-L65) が `*pixel = [..., a]` として第 4 バイトに元の `a` を書き戻しているため、LLVM が無変更ストアの削除を行って 32 bit 単位のストア結合を崩し、`wasm32` アセンブリで `extract_lane=24` と `store8=28` を発生させている。

`decode` の計算 `(c * a + 128 + ((c * a + 128) >> 8)) >> 8` は、中間値 `(c * a + 128) + ((c * a + 128) >> 8)` の最大値が `65407` であり `u16::MAX` に収まる。
したがって、すべてを `u16` で計算したうえで `as_chunks_mut::<16>()`（4 画素単位）へまとめ、別バッファ出力または 4 要素同時のインターリーブ書き込みへ切り替えれば `u16x8` の 16 バイト一括ストアへ回復できる。
2026-12-06 の調査で明らかになった `cbdt`（`223.628 µs/ch` 対 FreeType `83.636 µs/ch`）と `sbix`（`91.529 µs/ch` 対 FreeType `31.981 µs/ch`）の差の縮小に直接寄与する候補である。

### `sofel-png` の行フィルタ復元

[pixels.rs](../../crates/sofel-png/src/pixels.rs#L157-L173) の `Pass::draw` は、行内の各バイト `i` について `match filter` と `current.get(i)`、`previous.get(i)`、`current.get_mut(i).ok_or(Error::Invalid)?` を繰り返している。
これにより、`aarch64` と `wasm32 +simd128` の両方で IR にベクタ型が一切生成されず、完全なスカラ実行になっている。

PNG のフィルタ種別（0 から 4）は行頭で決まるため、まず `match filter` と行長の境界確認をバイト位置ループの外へ出すだけで、`None`（`filter=0`）は `copy_from_slice`、`Up`（`filter=2`）は `previous` と `filtered` の `u8x16` `wrapping_add` になる。
`Sub`（`1`）と `Avg`（`3`）は `stride`（多くは RGBA の 4 バイト）前の結果に依存するため全幅 16 バイト並列にはならないが、`stride=4` に特化した 4 チャネル単位の加算へ整理できる。

### `sofel-raster` の整数除算を含むブレンディング

[blend.rs](../../crates/sofel-raster/src/blend.rs#L34-L36) の `mul_div255` は `a.saturating_mul(b) / 255` を用いており、[L124-L133](../../crates/sofel-raster/src/blend.rs#L124-L133) の `blend_layer` が画素ごとにこれを 7 回（`fa`、`fb`、`fg`、`fr` と `dst` の 3 色とアルファ）呼び出している。
AArch64 NEON にも Wasm SIMD128 にも整数のベクタ除算命令が無いため、`wasm32 +simd128` の `blend_layer` アセンブリではベクタからレーンを取り出してスカラ除算する命令が並び、`div_u=72`、`extract_lane=80` まで膨らんでいる。

`a` と `b` が `0..=255` の整数であれば、積 `t = a * b` に対し `((t + 1 + (t >> 8)) >> 8)` は全 65,536 通りで `a * b / 255` と完全に一致し、途中の最大値も `65280` として `u16` に収まることを Python で確認した。
なお [blend_sampled](../../crates/sofel-raster/src/blend.rs#L140) では既に境界確認と桁あふれに関する `allow` 注釈を付けているため、`blend_layer` でも同じ方針で `u16` シフト除算と `as_chunks_mut::<4>` の 4 画素まとめての計算へ移せば除算を全廃できる。

### `sofel-glyph-render` の合成と矩形クリップ

COLRv1 描画の `PopGroup`（[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L238-L250)）は画素ごとに [composite_pixel](../../crates/sofel-raster/src/composite.rs#L14-L41) を呼んでおり、その中で毎画素 `match mode` と `sqrtf` の可能性（分離不可なブレンドモード用の分岐）を抱えている。
`SrcOver` などの Porter-Duff 13 種だけなら整数シフト演算だけで済むため、ループ外で `CompositeMode` を分岐して Porter-Duff 用のスライス関数を分ければ、`fill_solid` と同じく `u8x16` から `u16x8` の自動ベクトル化が効く。

また、矩形クリップの `intersect_rect`（[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L88-L107)）は 1 次元添字 `i` から `i % width` と `i / width` を毎画素求めている。
これが原因で `aarch64` では完全にスカラ化し（IR ベクタ型 0、`udiv=2`）、`wasm32 +simd128` では `<16 x float>` へ誤ってベクトル化された結果 `extract_lane=132` と `div_u=18` が生成されている。
行 `y` と列 `x` の二重ループへ書き換え、軸整列時（`aligned == true`）に範囲外の行を `slice::fill(0)` で潰せば除算も座標変換も不要になる。

### `sofel-bitmap` の変換と太字化

[convert.rs](../../crates/sofel-bitmap/src/convert.rs#L117-L156) の `convert_bitmap` は、内側の列ループのたびに `match source.pixel_mode` と `.get()?.ok_or()?` を実行している。
`aarch64` の IR ではベクタ型が 0、`wasm32 +simd128` では `extract_lane=128` へ退化している。
行幅の妥当性を列ループの外で確認し、`PixelMode` ごとに内側ループを分ければ、`Gray` / `Lcd` / `LcdV` は `copy_from_slice`、`Gray2` と `Gray4` は定数乗算（`* 85` と `* 17` はそれぞれ `(v * 255) / 3` と `(v * 255) / 15` に完全一致）を使った `u8x16` 展開に整理できる。

同様に [embolden.rs](../../crates/sofel-bitmap/src/embolden.rs#L269-L281) の垂直方向の太字化パスも、`bytes.get(at + col)` と `bytes.get_mut(above + col)` を 1 バイトずつ検証しているため `aarch64` IR はベクタ型 0 に終わっている。
上下の行を `split_at_mut` で重ならない二つのスライス（可変と不変）として取り出せば、列方向は `u8x16` のビット OR（または飽和加算）になる。

### `sofel-raster` の LCD フィルタと `PaintMask` 走査

Harmony LCD フィルタの `render_filtered_lcd`（[harmony.rs](../../crates/sofel-raster/src/harmony.rs#L232-L254)）は、各非ゼロ画素について `i / nonzero_width` と `i % nonzero_width` に加え、5 タップ分の `checked_add_signed` と `get_mut` を回しているため、`aarch64` でも `wasm32` でも実用的な画素単位ベクトル化になっていない。
フィルタ方向 `LcdMode` をループ外へ出し、行スライス単位で `wrapping_add` を畳み込めば、除算と境界チェックを取り除ける。

[paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs#L185-L195) の `PaintMask::intersect` は、現在 `aarch64` と `wasm32` の両方で IR ベクタ型 0 の完全スカラである。
原因は行内の累積依存 `cover += change` と、エッジ加算部での `line.first_mut()`（[L150](../../crates/sofel-raster/src/paint_mask.rs#L150)）と `line.get_mut(i)`（[L155](../../crates/sofel-raster/src/paint_mask.rs#L155)）のエイリアス判定にある。
`cells`（`change` と `area`）を 2 本の配列へ SoA 分離し、8 画素単位などの固定幅で局所 Prefix Sum を組めばベクトル化可能だが、2026-12-06 調査が示した 151.72 MB（カラー中心条件では 571.83 MB）の確保削減には、まず矩形マスクのバイパスと配列再利用が先行する。

## 明示的 SIMD 命令または大幅なデータ構造変更が要る候補

以下の箇所は、ソースを書き換えても `forbid(unsafe_code)` 下の自動ベクトル化では限界があり、`core::arch` による明示的命令（個別 ADR が必要）またはデータ構造変更を伴う。

- **CRC-32 と Adler-32**：[wrappers.rs](../../crates/sofel-inflate/src/wrappers.rs#L4-L20) の `crc32` は 1 バイトごとに 8 回シフトと条件 XOR を回すため両ターゲットとも IR ベクタ型 0 である。`adler32`（`wrappers.rs` および [compress.rs](../../crates/sofel-woff/src/compress.rs#L93-L97)）も毎バイト `% 65521` を計算するため自動ベクトル化されない。`unsafe` なしの safe Rust でも、Adler-32 は 5,552 バイトまでのチャンク遅延剰余化で剰余演算をほぼ消せるが、CRC-32 を桁違いに速くするにはスライシング 16 テーブル化または `ADR 0003` に基づく PCLMULQDQ / PMULL の導入が要る。
- **LZ77 一致コピー**：[blocks.rs](../../crates/sofel-inflate/src/blocks.rs#L182-L187) と [block.rs](../../crates/sofel-brotli/src/block.rs#L196-L198) は毎バイト `out.get()` と `out.push()` を回しており自動ベクトル化されない。非重複区間（`distance >= length`）を `slice::extend_from_within` へ分岐させるだけで LLVM の SIMD `memcpy` に載せられる。
- **輪郭点群の座標変換**：`sofel-outline`、`sofel-geom`、`sofel-font` の点変換は、`Point { x, y }` や `OutlinePoint { x, y, kind }` の AoS 配置であるため、座標を連続配列（`xs` と `ys`）へ SoA 分離しないと SIMD に乗らない。加えて `mul_fix` は `i64` 中間拡幅を使うため 128 bit 幅でも 2 レーンにとどまり、1 グリフ数十点での立ち上げ損益は未確認である。
- **`sofel-shape` の `Digest` と `sofel-gpu` の `Band::new`**：`Digest`（[digest.rs](../../crates/sofel-shape/src/digest.rs#L14-L78)）は `[u64; 3]`（192 bit）から `[u64; 4]`（256 bit）へ広げると比較と統合が 2 倍幅に揃う。`Band::new`（[lib.rs](../../crates/sofel-gpu/src/lib.rs#L226-L250)）は多曲線グリフで水平および垂直の帯判定を行うが、出力レコードの順序と値の一致制約（[ADR 0068](../adr/0068-vector-and-gpu-output.md#L32)）を満たす範囲でバッチ化する設計が必要になる。

## SIMD 化に不向きまたは別軸の改善が先決の箇所

次の処理群はデータ構造、依存関係、およびプロファイル比率のいずれかの理由から、SIMD 化よりもアルゴリズム変更やキャッシュ化を選ぶべき箇所である。

- **2026-12-06 調査の最上位ボトルネック群**：`Colr::v1_fits` の毎グリフ検証走査、`tt_policy::tricky` の `name` テーブル線形走査、`tt_hint::hint_outline` / `execute_frame` の確保と TrueType VM（[tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs#L561-L990) は逐次スタック VM と 12 フィールド近い構造体の更新が中心）、`autofit` の `unicode_subtable` 再構築と連結リスト走査、多数フォント初回時の `Cff::new` と `Layout::new` は、キャッシュ化とスクラッチ再利用が本体であり SIMD では縮まない。
- **ビット完全性と演算順の制約がある変分計算**：`ItemVariationStore` の `item_delta`（[var.rs](../../crates/sofel-font/src/var.rs#L2484-L2516)）は `HbF32` の左結合な加算順および `Ft` の累積丸めと完全一致させる必要があり、水平ベクタ縮約を行えない。さらに有効領域が極端に疎であるため、現行の `scalar == 0` スキップの拡張が効く。
- **逐次圧縮、探索、状態遷移、疎ラスタ**：`sofel-inflate`、`sofel-brotli`、`sofel-bzip2`、`sofel-lzw` のビット読み取り、ハフマン復号、BWT 復元、および MTF、`Coverage`/`ClassDef` の二分探索、`aat::StateTable`、SDF 波面 DP、`gvar` の IUP 補間は前後の要素に強く依存するため SIMD 不向きである。ラスタライザの `sweep_row` も疎セル走査であるため、既採択かつ未実装の [ADR 0128](../adr/0128-accumulate-whole-raster-pixels-in-spans.md)（スパン一括加算）と [ADR 0136](../adr/0136-index-touched-raster-band-cells.md)（接触セル索引化）で対処するほうが筋が良い。
- **配列ループが存在しないクレート**：`sofel-vector`、`sofel-svg`（単一画素サンプル API）、`sofel-color`（コマンド記録まで）、`sofel-container` には SIMD 対象となる重い数値配列ループが無い。

## 次の実験順

`unsafe_code = "forbid"` の制約を保ったままベンチマークで差を確認しやすい順に、次の順で試作と計測を行うのがよい。

1. `sofel-png` の `decode` / `decode_for_paint` の `u16` 化と `Pass::draw` のフィルタ分岐外出し（`sbix` と `cbdt` の単体ベンチと多様文字種ベンチで比較する）。
2. `sofel-raster` の `blend.rs` のシフト除算化と、`colr_raster.rs` の `intersect_rect` 二重ループ化および `PopGroup` の Porter-Duff 分離（`COLRv0` と `colrv1` のベンチで比較する）。
3. `sofel-bitmap` の `convert_bitmap` / `embolden_bitmap` の行頭検証外出し（ビットマップ変換単体と `SBit` 経路で比較する）。
4. `sofel-inflate` のチャンク遅延剰余 `adler32` と `extend_from_within` 分岐（大きい圧縮表を持つフォントや多数 `PNG` 展開で比較する）。
5. 以上の非 `unsafe` 改善後になお差が残る場合のみ、`crc32` や固定長ブロック Prefix Sum などについて、計測値を添えて `ADR 0003` に沿った限定的 `unsafe` の採否を判断する。
