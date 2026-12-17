# ADR 0246: sofel-inflate のハフマン木と sofel-png のパス記述子をスタック固定配列化する

Status: accepted-pending

## 文脈

[ADR 0241](0241-skip-zero-fill-and-clip-mask-in-color-bitmaps.md) により、非インターレース PNG 展開時の出力バッファ全体のゼロ埋めと `Clip::Rect` のマスク確保は解消された。
しかし、CBDT/CBLC や sbix などの PNG カラービットマップを含むフォント、および圧縮 SVG（SVGZ）を展開する経路では、ストリーム展開とパス分割そのものの小さなヒープ確保が大量に残っている（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度4）。

具体的には、`color/cbdt_noto_full/stage_png_decode_reused`（`Scratch` 再利用時の 512 枚の PNG 展開）で依然として `14,997` 回のヒープ確保（`2,007,266 B`）が発生し、`ktav/inflate/svgz_noto_picosvg` でも 1 本の SVGZ 展開に `27` 回の確保と成長（`67,203 B`）が起きている。
その主な内訳は、`sofel_inflate::blocks::Tree::new`（[blocks.rs](../../crates/sofel-inflate/src/blocks.rs#L38-L64)）が DEFLATE の動的ブロックや固定ブロックごとに `sorted: Vec<u16>` と `symbols: Vec<u16>` を確保し、`dynamic()` や `decode()` も符号長配列 `lengths: Vec<u8>` を確保している点、さらに `sofel_png::Header::passes`（[pixels.rs](../../crates/sofel-png/src/pixels.rs#L49-L84)）が非インターレース画像であっても `Vec<Pass>` を確保している点にある。

DEFLATE 仕様（RFC 1951）は各ハフマン符号の最大シンボル数と最大ビット長を静的に定めており、PNG の Adam7 インターレースも最大 7 パスと決まっているため、いずれもヒープの `Vec` を使わずにスタック上の固定配列へ収められる。
本 ADR は、これらの作業配列を固定長スタック表現へ置き換え、`Scratch` 再利用時の PNG 展開および zlib 展開の定常確保回数をゼロへ近づけることを決める。

## 調査した事項

対象クレートのコードとサイズ上限は次のとおりである。

- `crates/sofel-inflate/src/blocks.rs`:
  - `Tree::new`（`L38-L64`）が毎ブロック `sorted: Vec<u16>` と `symbols: Vec<u16>` をヒープに確保する。
  - `dynamic()` と `decode()` が符号長表 `lengths: Vec<u8>`（固定符号テーブルの `288` 要素および `32` 要素を含む）をブロックごとに確保する。
  - RFC 1951 のハフマン木の大きさは最大でリテラルと長さの木 `288` 要素、距離木 `32` 要素（動的ヘッダ `lengths` 配列合計でも最大 `286 + 32 = 318` 要素、符号長木は `19` 要素）、最大符号長 `15` ビットである。
- `crates/sofel-inflate/src/wrappers.rs`: `gzip` と `zlib` の展開時に出力 `Vec<u8>` の容量予約ヒントを十分に活用していない（SVGZ は gzip 末尾 ISIZE が参考になり、PNG の `Scratch` 経路は既知の出力長を持つ）。
- `crates/sofel-png/src/pixels.rs`: `Header::passes`（`L49-L84`）が Adam7 無効時（`1` パス）も有効時（最大 `7` パス）も毎回 `Vec<Pass>` を返している。
- `crates/sofel-png/src/lib.rs`: `Scratch` を使った展開では出力画像を呼び出し側が再利用するが、IDAT の結合とフィルタ解除作業列と DEFLATE 展開の境界での一時確保が残る。
- 両クレートとも `#![no_std]` と `#![forbid(unsafe_code)]` を宣言している。

## 実装すること

### 1. `sofel-inflate` のハフマン木と符号長表の固定配列化

`crates/sofel-inflate/src/blocks.rs` の `Tree` 構造体を、ヒープの `Vec<u16>` ではなく固定容量インライン配列（`const CAP: usize` のジェネリクスまたは最大の `288` 要素および `counts: [u16; 16]` 等）で表現する。
`Tree::new` に相当する構築はスタック上の固定作業配列 `offsets` / `sorted` のみを使い、`alloc::vec::Vec` を一切確保しない。

動的ブロック読み込み（`dynamic`）と固定ブロック初期化（`decode` の固定ハフマン表）で使っていた `lengths: Vec<u8>` を `[u8; 320]`（リテラル/長さ最大 `288` + 距離最大 `32`）のスタック配列へ変更し、固定ブロックについては定数配列または事前計算済み定数テーブル（静的スライス）を参照して毎回の初期化ループ自体も省く。
あわせて、`wrappers.rs` で呼び出し側が期待最大サイズまたはヘッダ由来サイズ（PNG の場合は IDAT 展開後の `(row_bytes + 1) * height`、gzip の場合は `ISIZE.min(limit)` 等）を渡せる展開入り口（または既存 `decode_into` / `Scratch` への容量予約ヒント）を整備し、SVGZ や大画像展開でのベクタ倍増再確保（realloc）を抑える。

### 2. `sofel-png::Header::passes` の固定長化

`crates/sofel-png/src/pixels.rs` の `Header::passes` が `Vec<Pass>` をヒープに確保するのをやめ、固定長配列を包む小さなコピー可能型（例: `[Pass; 7]` と有効長 `u8` を持つイテレータ型 `Passes`）またはスライス配列返却へ変更する。
非インターレース（Adam7 オフ）の場合は要素数 `1`、Adam7 オンの場合は最大 `7` 要素をすべてスタック上に置き、`passes` 呼び出しのヒープ確保を完全に 0 にする。

### 3. `sofel-png::Scratch` での出力行バッファ予約整合

`crates/sofel-png` の `decode_into` 等で `Scratch` を使う経路において、IDAT 展開用の作業バッファ（圧縮後の伸長先）をあらかじめヘッダから求めたフィルタ付き生バイト長で `reserve` し、`sofel-inflate` 側の再確保を減らす。

## 実装しないこと

- PNG のエンコード側（`sofel-png/src/encode.rs` の `ZlibEncoder` や Adler-32、ビットバッファ）の高速化（[ADR 0251](0251-optimize-raster-overlap-sweep-and-png-encode.md) で扱う）。
- `sofel-color` や `colr_raster` 側の作業領域再利用（[ADR 0245](0245-reuse-recording-and-paint-mask-in-colr-raster.md) で扱う）。
- `sofel-inflate` と `sofel-png` の `#![no_std]` および `#![forbid(unsafe_code)]` の緩和。

## 不変条件

- I1: DEFLATE（非圧縮、固定ハフマン、動的ハフマン、複数ブロック連結）および zlib / gzip のすべての有効入力や不正入力（符号長超過、不完全木、範囲外距離、チェックサム誤り、出力上限超過）で、展開バイト列と `Error` 判定が変更前と一致する。
- I2: PNG デコーダの全入力（非インターレース、Adam7 インターレース、極小幅 1x1 から各パスが一部空になる `2x2`/`3x3` 等、各種カラータイプ、パレット、透過チャンク）で、出力ピクセルとエラー結果が変更前と一致する。
- I3: スタック配列化されたハフマン木構築（リテラル `286`/`288` 要素、距離 `30`/`32` 要素、最大符号長 `15` ビット、破損符号長 `>15` や過剰葉ノード）において、配列境界外アクセスおよびパニックが発生しない。
- I4: 十分容量のある出力バッファおよび `sofel_png::Scratch` を渡した状態で、非インターレース PNG および Adam7 PNG を連続デコードする際、`Tree::new`、`lengths`、`Header::passes` に起因するヒープ確保が発生しない（定常確保 0 回）。
- I5: 構造体サイズの増加によって組み込み用途等の通常スタック枠を圧迫しないよう、`Tree` と作業配列は必要な関数スコープ寿命内に留める。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| DEFLATE 固定ブロックと動的ブロックの混在ストリーム（`288` リテラルおよび `32` 距離境界含む） | 出力バイト列が一致し、ブロック処理中のヒープ確保が 0 になる | I1, I3, I4 |
| 不正なハフマン木（空の木、オーバーサブスクライブ、末尾超過 `HLIT`/`HDIST`） | パニックせず従来と同じエラー（`Error::Invalid`）を返す | I1, I3 |
| 1x1、3x3、8x8 の Adam7 インターレース PNG と非インターレース PNG | 空パススキップを含めピクセル結果が一致し、`passes` 確保が 0 になる | I2, I4 |
| gzip 末尾 ISIZE 偽装（`limit` を超える値、または極小値と異なる実展開長）を持つデータ | 偽装値に引きずられて過大確保せず、`limit` チェックも維持する | I1 |
| CBDT 512 PNG 連続展開（事前確保済み `Scratch` 使用） | `stage_png_decode_reused` の `14,997` 回確保がほぼ 0 回まで削減される | I2, I4 |

## 受けいれ条件

- A1: `cargo test -p sofel-inflate -p sofel-png -p sofel-conformance` が全件通過すること（Wuffs コーパス、`cbdt`、`sbix` テストを含む）。
- A2: 計数アロケータを用いたテストで、`Scratch` と出力先 `Image` をウォームアップした後の PNG デコードおよび事前確保済みスライスへの DEFLATE 展開において、ヒープ確保回数が 0 であることを検証すること。
- A3: `scripts/bench-compare.sh` の `pixel loops` グループ（`PNG decode`、`PNG decode strikes`、`inflate`）と `cbdt`/`sbix` の実行時間が短縮し退行がないこと。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0246_i1_i3_stack_inflate_matches_rfc1951_boundaries`: 最大長 `286`/`32` の動的ブロック、固定ブロック、オーバーサブスクライブおよび切り詰められた不正ハフマン木を与え、変更前および参照データと結果一致することを検証する（`crates/sofel-inflate/tests/decode.rs`）。
- `adr0246_i4_inflate_into_and_png_decode_allocate_zero_when_warm`: 計数アロケータを使い、`Scratch` 事前確保済みの `sofel_png`（非インターレースおよび Adam7）と事前確保バッファへの `sofel_inflate::into` で 2 回目以降のヒープ確保回数が 0 であることを検証する（`crates/sofel-png/tests/into.rs` および `crates/sofel-inflate/tests/into.rs`）。
- `adr0246_i2_passes_covers_all_adam7_sizes`: 幅 1〜16、高さ 1〜16 の Adam7 PNG で `Header::passes` が返す各パスの次元とスキップと展開画素が一致することを検証する（`crates/sofel-png/tests/pixels.rs`）。

## トレードオフ

`Tree` のテーブルを `[u16; 288]` 等の固定配列にすると、実際のブロックシンボル数が 20 個程度の小さなブロックでもスタック上に約 `1 KB〜1.5 KB` の作業領域を使うことになる。
ただし本対象環境は通常の実行スタックで十分許容できる大きさであり、毎回 `sorted` と `symbols` と `lengths` を 5 回以上 `alloc` / `realloc` / `dealloc` していた 512 枚で 15,000 回の確保コストに比べれば圧倒的に軽く、キャッシュ局所性も高まる。
また `gzip` の `ISIZE` を信頼しすぎると細工された入力で不要な大メモリを予約する危険があるため、予約容量は常に `limit` と入力長に基づく保守的上限でクランプする設計とする。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-inflate/src/blocks.rs](../../crates/sofel-inflate/src/blocks.rs)
- [crates/sofel-inflate/src/wrappers.rs](../../crates/sofel-inflate/src/wrappers.rs)
- [crates/sofel-png/src/pixels.rs](../../crates/sofel-png/src/pixels.rs)
- [ADR 0241: 非インターレース PNG と矩形クリップでのゼロ埋めとマスク配列の生成を省く](0241-skip-zero-fill-and-clip-mask-in-color-bitmaps.md)
