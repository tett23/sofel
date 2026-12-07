# ADR 0159: `sofel-png` に 8 ビットグレースケールと RGBA の PNG エンコーダーを追加する

Status: accepted-pending

## 文脈

外部ツール（ktav など）は `sofel` で描画したグレースケール画像または RGBA 画像をファイルやバイト列の PNG として書き出す必要がある。
現在の `sofel-png` は PNG のデコーダー（`decode`、`decode_for_paint`、`decode_rgba`）だけを公開しており、エンコーダーを持たないため、利用側ごとに外部の圧縮ライブラリ（`flate2` など）と PNG チャンクおよび CRC 実装を自前で持つ状態になっている。

## 調査した事項

- `crates/sofel-png/src/lib.rs` は `#![no_std]` かつ `alloc` あり、`#![forbid(unsafe_code)]` で書かれており、依存先は `sofel-inflate` のみである（[lib.rs](../../crates/sofel-png/src/lib.rs#L1-L40)、[scripts/deps.txt](../../scripts/deps.txt#L16)）。
- `sofel-png` はチャンク構造とヘッダー検査（`IHDR`、`IDAT`、`IEND`）を既に実装しており、チャンクごとの CRC-32 計算には `sofel_inflate::crc32` を使用している（[lib.rs](../../crates/sofel-png/src/lib.rs#L108)）。
- 同リポジトリの `crates/sofel-woff/src/compress.rs` には、外部依存なし、`#![no_std]`、および `#![forbid(unsafe_code)]` で RFC 1950/1951（固定ハフマン符号と距離 1 の繰り返し＋Adler-32）の zlib ストリームを書く約 100 行の既存実装がある（[compress.rs](../../crates/sofel-woff/src/compress.rs#L1-L99)）。`sofel-woff` も `sofel-inflate` に既に依存している（[scripts/deps.txt](../../scripts/deps.txt#L28)）。

## 実装すること

### 配置の決定（sofel に持たせる）

8 ビットグレースケールおよび 8 ビット RGBA の最小 PNG エンコーダーを **`sofel-png` に持たせる** ことを決定する。
理由は、次の三点である。

1. `sofel-png` が既に `sofel_inflate::crc32` と PNG 仕様（`IHDR`、`IDAT`、`IEND`、フィルタ 0）のテストとデコーダーを持っており、読み書きを同じクレート内で往復テスト（encode 結果を `decode_rgba` で検証）できる。
2. `sofel-woff` の `compress::zlib` と同等の固定ハフマン zlib エンコード処理を `sofel-inflate`（または `sofel-png` 内部）に置くことで、**外部クレート依存ゼロおよび `scripts/deps.txt` の依存グラフ変更ゼロ**のまま `#![no_std]` と `wasm32` でも PNG を書き出せる。
3. 利用側（ktav など）が `flate2` 依存やチャンク組み立ての重複コードを持たずに済む。

### 公開する関数の署名と形式仕様

`crates/sofel-png/src/lib.rs` に次の二つの関数を追加する。

```rust
/// Encodes 8-bit grayscale samples (`1` byte per pixel, `0` = black, `255` = white)
/// into a static PNG (`color type 0`, `bit depth 8`, filter `0`).
///
/// # Errors
/// Returns [`Error::Invalid`] if `width == 0`, `height == 0`, `pixels.len()` mismatches
/// `width * height`, or dimensions fail PNG header limits (`> i32::MAX`).
pub fn encode_gray(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>>;

/// Encodes straight 8-bit RGBA samples (`4` bytes per pixel, `[r, g, b, a]`, no padding)
/// into a static PNG (`color type 6`, `bit depth 8`, filter `0`).
///
/// # Errors
/// Returns [`Error::Invalid`] if `width == 0`, `height == 0`, `pixels.len()` mismatches
/// `width * height * 4`, or dimensions fail PNG header limits (`> i32::MAX`).
pub fn encode_rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>>;
```

1. PNG シグネチャ（`\x89PNG\r\n\x1a\n`）に続き、`IHDR`（13 バイト：`width`、`height`、bit depth `8`、color type `0` または `6`、compression `0`、filter `0`、interlace `0`）、`IDAT`（各走査線の先頭にフィルタバイト `0` を置いた無圧縮フィルタ済み走査線列を zlib 圧縮したデータ）、`IEND`（0 バイト）の順に出力する。
2. `encode_gray` は受け取った画素バイト列を反転せずそのまま PNG サンプル値として書き出す（PGM 互換の `0 = 黒/インク, 255 = 白/地` にしたい呼び出し側は反転済みの配列、または被覆率を `255 - coverage` で変換して渡す）。
3. 圧縮には RFC 1950 準拠の zlib 形式（固定ハフマン＋Adler-32、`sofel-woff` の `compress::zlib` 相当、または非圧縮や固定ハフマンブロック）を用い、`IDAT` のペイロードが PNG チャンク長上限 `i32::MAX` を超えないように必要時は複数 `IDAT` チャンクに分割するか `Error::Limit` を返す。
4. `decode_rgba` 等がそのまま読めることを確認できるよう、すべての `encode_*` は有効な CRC-32 を付与する。

## 実装しないこと

動的ハフマン符号化や最適フィルタ（`Sub`/`Up`/`Avg`/`Paeth`）探索による高圧縮率最適化。
パレット PNG（color type 3）、16 ビット深度、インターレース書き出し、背景色やガンマなど補助チャンクの書き込み。
`sofel-cli` の既存 PGM と PAM 出力を PNG に差し替えること（`sofel-cli` の出力互換を保つ）。

## 不変条件

- I1: 有効な `encode_gray(w, h, pixels)` の出力を `decode_rgba(png, w * h)` で復号すると、幅 `w`、高さ `h`、および各画素 `[v, v, v, 255]` が入力 `pixels` の各バイト `v` と完全に一致する。
- I2: 有効な `encode_rgba(w, h, pixels)` の出力を `decode_rgba(png, w * h)` で復号すると、幅 `w`、高さ `h`、および全 RGBA バイト列が `pixels` と 1 バイトも違わず往復一致する（`a = 0` の透明領域を含む）。
- I3: 幅や高さが `0`、画素配列長が `w * h * channels` と不一致、または `w > i32::MAX` もしくはサイズ計算が桁あふれする場合はパニックせず `Err(Error::Invalid)` または `Err(Error::Limit)` を返す。
- I4: 生成される PNG は `IHDR`、1 つ以上の `IDAT`、`IEND` の順で並び、すべて正しい CRC-32 を持ち、`#![no_std]` と `#![forbid(unsafe_code)]` 下で `wasm32` でも同一バイト列を生成する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `1 × 1` のグレースケール（`[0]` と `[255]`）および `1 × 1` の RGBA（`[12, 34, 56, 0]` と `[255, 128, 0, 255]`） | `decode_rgba` で復号すると元と同じ画素値が返る | I1, I2 |
| 幅と高さが異なる画像（例：`7 × 3`）と連続同色ランを含む画像 | 走査線境界、フィルタ 0 バイト、および RLE 圧縮が正しく復号され一致する | I1, I2, I4 |
| `width = 0`、`height = 0`、短すぎる／長すぎる `pixels`、`width = u32::MAX` | パニックせず `Err` を返す | I3 |

## 受けいれ条件

- A1: `encode_gray` と `encode_rgba` が `1 × 1`、矩形、および境界値（`a = 0` や同色連続データ）を含めて `sofel_png::decode_rgba` と完全往復一致する。
- A2: `scripts/check-deps.sh` が依存グラフ違反なしで通り、既存の PNG テストおよび外部ツール（標準 PNG パーサや `python3` / テストコーパス）での読み込み検証が通る。
- A3: `#![no_std]`、`#![forbid(unsafe_code)]`、`wasm32-unknown-unknown` ビルド、`wasm32-wasip1` 単体テストが通り、ネイティブと `wasm32` で生成 PNG バイト列が一致する。

## テスト設計

- I1、I2：`adr0159_i1_i2_encode_roundtrips_through_decode_rgba` で、`1 × 1`、`1 × 2`、`7 × 5`、同色連続、ランダムパターン、`a = 0..=255` を含む画像を `encode_gray` と `encode_rgba` でエンコードし、`decode_rgba` での完全一致を確かめる。
- I3：`adr0159_i3_encode_rejects_invalid_dimensions_and_lengths` で、ゼロ寸法、配列長過不足、上限超過でパニックせず `Err` を返すことを確かめる。
- I4：`adr0159_i4_png_chunks_and_crc_match_spec` で、シグネチャとチャンク種別の並びおよび各チャンク CRC を直接検証し、`wasm32-wasip1` でも同じテストを通す。

## トレードオフ

固定ハフマン＋距離 1 RLE の圧縮を用いるため、最適フィルタ探索と動的ハフマンを使う場合よりファイルサイズはやや大きくなるが、コード量が小さく依存ゼロで高速かつ決定的（プラットフォーム間で同一バイト列）に動作する。
`sofel-png` がエンコードを持つことで、呼び出し側（`ktav` 等）の外部依存（`flate2` 等）と PNG 実装の重複を避けられる。

## 参考文献

- [クレートの層と依存の向き](0003-crate-layers.md)
- [カラーグリフの画素一致](0066-color-glyph-pixels.md)
- [PNG デコーダー実装](../../crates/sofel-png/src/lib.rs)
- [WOFF の固定ハフマン zlib 圧縮](../../crates/sofel-woff/src/compress.rs)
- [PNG Specification (Third Edition)](https://www.w3.org/TR/png-3/)
