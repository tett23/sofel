# ADR 0251: sofel-raster の 4x4 overlap 掃引と sofel-png のビット出力と Adler32 を高速化する

Status: accepted-pending

## 文脈

ラスタライズおよび PNG 出力のホットパスにおいて、実メモリアロケーションの回数以上に CPU 計算やオーバーサンプリング、およびビット操作が大きな遅延差を生んでいる箇所が 2 点存在する（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度9）。

第一に、`sofel-raster` で自己交差保護有効（`overlap = true`、FreeType の `FT_OUTLINE_OVERLAP` 相当）を指定した `raster/robotoflex/full_96px`（`947` グリフ）は `444.20 µs/glyph`（合計 `420.65 ms`）を要し、同じ輪郭を `overlap = false` で描画した `no_overlap_96px`（`22.97 µs/glyph`、合計 `21.75 ms`）と比べて `19.3` 倍遅い。
CPU サンプル（`raster__robotoflex__full_96px.txt`、`3,218` サンプル）では、その `55.7%`（`1,791` サンプル）が `Rasterizer::render_box`、残る `43.5%`（`1,400` サンプル）が `Band::<TrackedBandHits>::line` に集中している。
原因は、`overlap = true` 時に座標を縦横 `4` 倍（面積 `16` 倍）へ拡大して全サブピクセル行と全サブピクセル列でバンド分割と線分走査とセル累積を行い、大きな 96 ppem 輪郭でバンド容量あふれに伴う再帰的半減とエッジ全走査が多発するためである。

第二に、`sofel-png` の `encode_png`（[encode.rs](../../crates/sofel-png/src/encode.rs#L4-L197)）は `ktav/png_encode/rgba_256x256` で `10.33 ms`、および `19` 確保（`17` 回 `realloc`、累計 `1.33 MB`）、`gray_256x256` で `4.62 ms`、および `17` 確保（`15` 回 `realloc`）を費やし、CPU の `97.18%` が `ZlibEncoder` の 1 ビットずつ書き出す `Bits::write` と、1 バイトごとに `% 65521` を実行する `Adler-32` 計算（`push_byte`）に集中している。

本 ADR は、FreeType とビット完全一致の原則（[ADR 0014](0014-raster-sweep-touched-cells.md)、[ADR 0136](0136-index-touched-raster-band-cells.md)）を一切崩さずに `overlap = true` のバンド走査と `4x4` 畳み込みを効率化し、あわせて `sofel-png` のエンコード側ビット書込み、Adler-32や初期容量予約を高速化することを決める。

## 調査した事項

対象とした両クレートの現実装は次のとおりである。

- `crates/sofel-raster/src/lib.rs`:
  - `overlap = true` の設定（`L742`、`L785-L797`、`L952-L1106`）では、輪郭全体の座標を `4` 倍し、`4 * width` × `4 * rows` の 16 倍の仮想格子で `render_box` と `Band::line` を回している。
  - `BandCells` のセル上限を超えると `render_box` が高さ `band_y` を半分に割り、同じ全エッジ列をバンド分割回数だけ最初から走査とクリップし直すため、座標が `4` 倍になる 96 ppem の `overlap = true` ではバンド再分割とエッジ再走査の回数が跳ね上がる（`render_box` が 55.7% を占める理由）。
  - `sweep_bands`（`L827`）が通常モードでも `let mut row_cov: Vec<u8> = Vec::new();` を持ち、さらに `overlap = true` のスキャン終了後や行単位出力で `4x4` サブピクセルの集約コストがかかる。
  - `add_samples`（`L1074-L1106`、[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md)）は 1 行分のカバレッジ加算に最適化されている一方、4 サブ行と 4 サブ列の加算では 1 サブ行ずつ別々に `pixels` または作業行へ書き戻しているためメモリアクセス幅が広がっている。
- `crates/sofel-png/src/encode.rs`:
  - `Bits`（`L4-L64`）が `bytes: Vec<u8>` を事前予約せず `push` するため、`256x256` 画像 1 枚あたり `15〜17` 回の倍増 `realloc` が発生する。
  - `Bits::write` がループで 1 ビットずつ `u8` アキュムレータへ詰めている。
  - `ZlibEncoder::push_byte`（`L65-L149`）が入力 1 バイトごとに `s1 = (s1 + b) % 65521` と `s2 = (s2 + s1) % 65521` の除算を実行している（`97.18%` CPU の大部分）。
- 両クレートとも `#![no_std]` と `#![forbid(unsafe_code)]` を維持する（[ADR 0168](0168-autovectorize-pixel-loops.md)）。

## 実装すること

### 1. `sofel-raster` の `overlap = true`（`4x4` 掃引）高速化

FreeType `FT_OUTLINE_OVERLAP` のビット位置（`4` 倍格子、偶数/非零カバレッジ計算と 16 サブピクセルの `(sum + 8) >> 4` あるいは既定丸め一致）を 100% 維持したまま、次の改善を施す。

- **バンド粗分割の削減（バンド高とエッジ分配の最適化）**: `render_box` において `overlap = true` 時に固定セル数 `band_cells` で細分化された多数バンドごとに全アウトラインセグメントを再クリップと再走査する負荷を減らすため、輪郭の高さが複数バンドにわたる場合の初期バンド見積りと水平セグメントとバンド範囲外エッジの早期スキップ（あるいは `Band` あたりの y 範囲分配バケッティング／2 次元粗格子インデックスの再利用）を導入し、範囲外バンドによる `Band::line` 呼び出しを省く。
- **4 サブ行の直接集約と `TrackedBandHits` 最適化**: `reference = false` の通常描画パスで、使われない `row_cov: Vec<u8>` を取り除き、`sweep_bands` で `4` 本の隣接サブ行（1 出力画素行に対応）のセル走査結果を 1 本の再利用スクラッチ行バッファ（または `4` サブピクセル加算用の `[i32; ...]` / 出力行直接加算）へ畳み込むことで、`4 * width` 幅の長いカバレッジ帯域を何度も読み書きするのを防ぐ。
- **`Band::line`（[L450-L546](../../crates/sofel-raster/src/lib.rs#L450-L546)）の軸平行と短スパン高速経路**: 完全水平線分のスキップ、1 サブスキャンライン内に収まる線分や完全垂直線分の高速処理、および `overlap = true` 時の座標シフトに乗じたビット演算の単純化により `Band::line` の分岐と乗除算を減らす。

### 2. `sofel-png` の `Bits` 事前予約、64 ビットバッファ化、とチャンク化 Adler-32

`crates/sofel-png/src/encode.rs` に次の高速化を行う。

- **`Bits` の `u64` アキュムレータ化と容量予約**: `Bits` のビット詰め込みバッファを `u8` ではなく `u64`（`buf: u64`, `bits: u8`）へ拡張し、32 ビット以上溜まった時点で `to_le_bytes` の一括書き出しまたはスライス書き込みを行うことで 1 ビットごとのループを除去する。
  あわせて `encode_png` 開始時に出力想定長（非圧縮ヘッダ＋行フィルタバイト＋DEFLATE ブロック最悪長、IDAT チャンク群および PNG ヘッダ／CRC／IEND 長の上界）を見積もって `Vec::with_capacity` を 1 回だけ呼び、途中の `15〜17` 回の `realloc` を 0 回にする。
- **チャンク化 Adler-32（`NMAX = 5552`）**: `ZlibEncoder` の Adler-32 更新において 1 バイトごとに `% 65521` を計算するのをやめ、Adler-32 のオーバーフローしない最大ブロック長 `5552` バイト単位で `u32` 加算だけを回してチャンク末尾で 1 度だけ `% 65521` を取る標準の遅延モジュロ法へ変更する。
  安全コード（`#![forbid(unsafe_code)]`）のスライスチャンクループで [ADR 0168](0168-autovectorize-pixel-loops.md) と同様に自動ベクトル化可能な形とし、フィルタバイト出力もバイト単位ではなく行切片の連結（無圧縮または固定ブロックの境界長直接計算とブロックヘッダ付きチャンクコピー）で行う。

## 実装しないこと

- `sofel-raster` で `overlap = true` 時の `4x4` サブピクセル出力を近似や別サンプリングへ変えて FreeType とのビット一致（`ADR 0014`）を崩す変更。
- `sofel-png` へ高度な動的ハフマン圧縮や複雑な zlib 探索を持ち込んで速度以外の圧縮率改善だけを追う変更（既存の保存や高速エンコードの枠組み内で最適化し、必要なら圧縮率方針は別 ADR とする）。
- 両クレートの `#![no_std]` および `#![forbid(unsafe_code)]` の変更。

## 不変条件

- I1: `sofel-raster` の `overlap = true` および `overlap = false`、かつ `FillRule::NonZero` および `FillRule::EvenOdd` の全組み合わせにおいて、生成される `Bitmap` の位置（`left` と `top`）、寸法（`width` と `rows`）、および全ピクセル値が変更前と参照実装（`set_reference_sweep(true)` および FreeType）にビット単位で一致する。
- I2: 輪郭が空、1 ピクセル未満の微細輪郭、65 px / 64 px / 63 px や `4000` 幅などワード境界またぐ長大スパン、垂直線分、水平線分、負座標、バンド分割を何度も誘発する極小容量（`with_band_cells(64)`）のすべてで I1 と同じ出力が得られ、ヒープ確保が追加されない（0 確保維持）。
- I3: `sofel-png::encode_png`（グレー、RGBA、各種寸法、幅 1 から `1024x64` や非整列サイズ、`NMAX = 5552` 境界前後およびちょうど倍数のサイズ）で生成された PNG が既存の PNG デコーダ（`sofel-png` 自身および標準 zlib/CRC 検証）で元の入力画素列へ完全復元でき、チェックサム（Adler-32 と CRC32）が正しい。
- I4: `encode_png` の `Bits::bytes` 出力バッファで途中の再確保（`realloc`）が発生しない（最大でも初回確保 1 回または定数回に収まる）。
- I5: 両クレートとも `#![no_std]` と `#![forbid(unsafe_code)]` を保ち、C ABI および公開 Rust API の互換性を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `with_band_cells(64)` かつ `overlap = true` で大輪郭（96 px）を描画 | 多段バンド分割下でも参照スキャンおよび FreeType とビット一致し、ヒープ確保は 0 回 | I1, I2 |
| 水平、垂直、斜め、自己交差、微細スパイクを持つ輪郭（NonZero / EvenOdd、`overlap = true/false`） | 4 サブ行畳み込みと線分高速経路を含め 1 バイトの差もなく一致する | I1, I2 |
| `len = 0, 1, 5551, 5552, 5553, 11104` のデータに対するチャンク化 Adler-32 と `u64` ビット書き出し | 1 バイト毎 `% 65521` 版および元のビットライターと 1 ビットも違わず一致する | I3 |
| `gray_256x256`、`rgba_256x256`（`262 KB`）、`gray_1024x64` の `encode_png` | デコード結果が入力と一致し、`realloc` 回数が従来の `15〜17` 回から `0` 回になる | I3, I4 |
| `raster/robotoflex/full_96px`（`overlap = true`） | `no_overlap_96px` との 19.3 倍ギャップが大幅に縮み、出力画素一致を保つ | I1 |

## 受けいれ条件

- A1: `cargo test -p sofel-raster -p sofel-png -p sofel-conformance` が全件通過すること（`raster`、`sweep`、`encode`、`pixels` を含む）。
- A2: 計数アロケータを用いたテストで、`sofel-png::encode_png` 実行時の出力バッファ `realloc` 回数 0 回（初回確保 1 回以下）、および `sofel-raster` の `overlap = true` 連続ラスタライズ時の確保 0 回を確認すること。
- A3: `scripts/bench-compare.sh` の `raster 96px` / `raster 24px`（および `ktav/png_encode` 相当ケース）で、`overlap = true` の実行時間と PNG エンコード時間が大幅に短縮し、`no_overlap` に退行がないこと。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0251_i1_i2_overlap_matches_reference_at_band_splits`: `with_band_cells(64)` と `8192` の双方で、自己交差、急峻斜線、微細スパイク、大矩形（幅 1, 63, 64, 65, 800）を `overlap = true/false` と 両塗り規則でラスタライズし、`set_reference_sweep(true)` と全一致し確保 0 回であることを検証する（`crates/sofel-raster/tests/sweep.rs` と `raster.rs`）。
- `adr0251_i3_adler32_chunked_and_u64_bits_roundtrip`: `NMAX = 5552` 前後（`0..=5555`, `11104`, `65536`）と非整列ビット列（1〜31 ビット連続書込み）で、チャンク化 Adler-32 と `u64` ビット書き出しが元の逐次計算と同一バイト列を出すことを検証する（`crates/sofel-png/src/encode.rs` 内ユニットテスト）。
- `adr0251_i4_encode_png_single_alloc_no_realloc`: 計数アロケータ上で `gray_256x256`、`rgba_256x256`、`gray_1024x64` を `encode_png` し、`realloc` が 0 回で PNG デコードが元の画素へ完全復元されることを検証する（`crates/sofel-png/tests/encode.rs`）。

## トレードオフ

`overlap = true` の 4 サブ行直接集約では、`4 * width` 要素の作業バッファ（または `Rasterizer` 内の再利用スライス）を一時利用する。
ただし 1 文字あたり数 KB 程度の固定的な再利用領域を `Rasterizer` 自身のメモリ内（既存の `bands` / `cells` 確保枠内）で賄えるため、4x4 の全サブピクセル行を毎回バンド横断で読み書きする現在より帯域消費がはるかに小さい。
また `render_box` での事前バケット化はわずかな計算コストを増やすが、大フォントでの 4 倍拡大に伴うバンド再分割回数が多いほど全エッジの再走査を大幅に削減できる。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-raster/src/lib.rs](../../crates/sofel-raster/src/lib.rs)
- [crates/sofel-png/src/encode.rs](../../crates/sofel-png/src/encode.rs)
- [ADR 0014: 触れたセルだけの走査でラスタライズする](0014-raster-sweep-touched-cells.md)
- [ADR 0128: スパン中の全画素カバレッジをまとめて加算する](0128-accumulate-whole-raster-pixels-in-spans.md)
- [ADR 0136: 触れたバンドセルをインデックス化する](0136-index-touched-raster-band-cells.md)
- [ADR 0168: ピクセルループの自動ベクトル化](0168-autovectorize-pixel-loops.md)
