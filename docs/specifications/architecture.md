# 構成と共通の契約

[仕様の目次](../specifications.md)

## 構成

Cargoのワークスペースで、依存は次のとおりとする（[ADR 0003](../adr/0003-crate-layers.md)、`sofel-unicode` は [ADR 0019](../adr/0019-unicode-character-data.md)、`sofel-shape`、`sofel-color`、`sofel-subset` の `sofel-geom` への依存は [ADR 0093](../adr/0093-geom-dependencies-of-shape-color-subset.md)、`sofel-glyph-render` は [ADR 0087](../adr/0087-glyph-render-crate.md) と [ADR 0095](../adr/0095-glyph-render-math-and-colrv1.md) と [ADR 0158](../adr/0158-expose-bitmap-strike-and-text-image-apis.md)、`sofel-container` の依存、`sofel-capi` の `sofel-container` への依存、`sofel-glyph-render` の `sofel-bitmap` への依存は [ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)、`sofel-validate` とその依存は [ADR 0157](../adr/0157-expose-font-validation-and-damage-summary.md)、`sofel-simd` とその依存は [ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md) と [ADR 0405](../adr/0405-decode-glyf-and-gvar-in-batches.md)）。矢印の先が依存先である。
`sofel-simd` に依存してよいのは `sofel-inflate`、`sofel-png`、`sofel-raster`、`sofel-bitmap`、`sofel-glyph-render`、`sofel-read`、`sofel-font` で、図には実際の依存だけを描く。
`sofel-cli` は上の層のすべてに依存してよいので、矢印を省く。`sofel-capi`（C ABI、[ADR 0015](../adr/0015-c-abi.md)）はライブラリのクレートに一つずつ依存し、`sofel-cli` にはテストでだけ依存する（[ADR 0087](../adr/0087-glyph-render-crate.md)）。矢印は省く。

```mermaid
flowchart BT
  subgraph base["フォントに依存しないクレート"]
    geom[sofel-geom]
    simd[sofel-simd]
    unicode[sofel-unicode]
    inflate[sofel-inflate]
    lzw[sofel-lzw]
    bzip2[sofel-bzip2]
    brotli[sofel-brotli]
    png[sofel-png]
    svg[sofel-svg]
    raster[sofel-raster]
    gpu[sofel-gpu]
    vector[sofel-vector]
  end
  subgraph formats["フォントの形式を読むクレート"]
    read["sofel-read（sfnt、TTC、dfont）"]
    type1["sofel-type1（Type1、MM、CID、Type42、AFM、PFM）"]
    pfr["sofel-pfr（PFR）"]
    bitmapfont["sofel-bitmapfont（BDF、PCF、FNT、NE・PE32 FON）"]
  end
  subgraph fonts["フォントを扱うクレート"]
    woff[sofel-woff]
    container[sofel-container]
    font[sofel-font]
    validate[sofel-validate]
    shape[sofel-shape]
    outline[sofel-outline]
    bitmap[sofel-bitmap]
    color[sofel-color]
    write[sofel-write]
    subset[sofel-subset]
  end
  subgraph render["グリフを描くクレート"]
    glyphrender[sofel-glyph-render]
  end
  subgraph tools["道具とC ABI"]
    cli["sofel-cli（道具のバイナリ群）"]
    capi["sofel-capi（C ABI）"]
  end
  inflate --> simd
  png --> inflate
  svg --> inflate
  svg --> geom
  raster --> geom
  raster --> simd
  gpu --> geom
  vector --> geom
  woff --> inflate
  woff --> brotli
  woff --> read
  woff --> write
  container --> inflate
  container --> lzw
  container --> bzip2
  container --> woff
  font --> read
  font --> simd
  font --> type1
  font --> pfr
  font --> bitmapfont
  font --> geom
  read --> simd
  validate --> container
  validate --> font
  shape --> font
  shape --> unicode
  shape --> geom
  outline --> font
  outline --> geom
  bitmap --> font
  bitmap --> png
  color --> outline
  color --> bitmap
  color --> svg
  color --> geom
  write --> read
  subset --> font
  subset --> write
  subset --> geom
  subset --> unicode
  glyphrender --> font
  glyphrender --> bitmap
  glyphrender --> outline
  glyphrender --> raster
  glyphrender --> color
  glyphrender --> svg
  glyphrender --> type1
  glyphrender --> geom
  glyphrender --> png
  glyphrender --> shape
```

各クレートの責務は次のとおりである。

| 層 | クレート | 責務 |
|---|---|---|
| フォントに依存しない | `sofel-geom` | FreeTypeと同じ固定小数点の演算、HarfBuzzと同じ丸め（`sofel_geom::float`）、輪郭を受け渡す `Pen` と塗りを受け渡す `Painter` |
| | `sofel-simd` | 明示的な SIMD の命令（`core::arch`）を使う関数（CRC-32、Adler-32、`glyf` 座標・`gvar` 差分・境界計算、差分配列の走査など）と、同じ結果を返すスカラーの実装。命令はコンパイル時の `target_arch` と `target_feature` で選び、実行時には調べない（[ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md)、[ADR 0402](../adr/0402-sweep-small-glyphs-in-one-delta-array.md)、[ADR 0405](../adr/0405-decode-glyf-and-gvar-in-batches.md)） |
| | `sofel-unicode` | シェーピングに使うUnicodeの文字の性質 |
| | `sofel-inflate` | 出力の上限つきの DEFLATE、zlib、gzip の展開 |
| | `sofel-lzw` | 出力の上限つきの UNIX compress（LZW、`.Z`）の展開 |
| | `sofel-bzip2` | 出力の上限つきの bzip2 の展開 |
| | `sofel-brotli` | 出力の上限つきの Brotli の展開 |
| | `sofel-png` | PNGの復号（アルファ乗算済みのBGRA）と、8ビットグレースケールおよびRGBAの静的PNGの符号化（[ADR 0159](../adr/0159-add-grayscale-and-rgba-png-encoder.md)） |
| | `sofel-svg` | OpenType の SVG の文書を解析し、輪郭と塗りの命令にする。静的な塗りの範囲の一般の SVG のファイルを `f64` で読む（[root ADR 0200](../adr/0200-read-static-svg-files-in-f64.md)） |
| | `sofel-raster` | 輪郭の画素化（アンチエイリアス、モノクロ、LCD、SDF）と塗りの合成 |
| | `sofel-gpu` | GPU 向けの輪郭と塗りのレコードと、シェーダーのソース |
| | `sofel-vector` | 輪郭と塗りの命令を SVG と PDF に書き出す |
| フォントの形式を読む | `sofel-read` | sfnt の表（TTC、OTC、dfont を含む）の読み取りと検証。コピーも確保もしない |
| | `sofel-type1` | Type1（PFA、PFB）、Multiple Masters、CID キーの Type1、Type42、AFM、PFM の読み取りと検証。解析は復号の結果やPFBの区画をつないだ結果などを確保する（[ADR 0094](../adr/0094-allocation-in-type1-and-bitmapfont.md)）。検証器は確保しない（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](../adr/0098-allocation-free-validator-modules.md)） |
| | `sofel-pfr` | PFR のフェイス、文字の目録、グリフとビットマップのプログラムの読み取りと、破損の位置の報告 |
| | `sofel-bitmapfont` | BDF、PCF、FNT、FON の読み取りと検証。解析は画素に直したビットマップとグリフの一覧を確保する（[ADR 0094](../adr/0094-allocation-in-type1-and-bitmapfont.md)）。検証器は確保しない（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](../adr/0098-allocation-free-validator-modules.md)） |
| フォントを扱う | `sofel-woff` | WOFF と WOFF2 の展開と、単一フェイスの sfnt の WOFF と WOFF2 への書き出し |
| | `sofel-container` | 外側の包み（gzip、LZW、bzip2 を1段と、その中か単独の WOFF、WOFF2 を1段）を、呼び出し側の出力の上限つきで展開する（[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)） |
| | `sofel-font` | 展開済みのバイト列の形式を判別し、文字からグリフへの対応、メトリクス、軸の正規化を形式によらない形で返す。展開済みの全形式の検証とレイアウト損傷まとめは `validate` モジュールに置く |
| | `sofel-validate` | 外側の包みの展開と展開済みバイト列の検証をつなぎ、生バイト列の検証結果とレイアウト損傷まとめを返す（[ADR 0157](../adr/0157-expose-font-validation-and-damage-summary.md)） |
| | `sofel-shape` | HarfBuzz と同じシェーピング（OT、AAT、GSUB と GPOS を持たないフォント） |
| | `sofel-outline` | FreeType と同じグリフの輪郭（glyf、CFF、CFF2、VARC、Type1 と CID の charstring、PFR）とヒンティング |
| | `sofel-bitmap` | 埋め込みビットマップのグリフ（EBDT、CBDT、sbix、PFR のストライクなど） |
| | `sofel-color` | カラーグリフ（COLR、CPAL、カラーのビットマップ、SVG）を塗りの命令として `Painter` に渡す |
| | `sofel-write` | sfnt の組み立てと、HarfBuzz と同じオブジェクトの直列化と再配置 |
| | `sofel-subset` | HarfBuzz とバイト単位で同じサブセット化と、可変フォントの軸の固定 |
| グリフを描く | `sofel-glyph-render` | 単一グリフや一行の文字列を、FreeType と同じ灰色のビットマップか、カラーグリフ（COLRv0、COLRv1、SVG、埋め込みビットマップ、絵文字シーケンスを含む `SrcOver` 合成画像）の画像に描く。道具と C ABI が共有する（[ADR 0087](../adr/0087-glyph-render-crate.md)、[ADR 0095](../adr/0095-glyph-render-math-and-colrv1.md)、[ADR 0158](../adr/0158-expose-bitmap-strike-and-text-image-apis.md)） |
| 道具と C ABI | `sofel-cli` | 小さな道具のバイナリ群（`sofel-validate`、`sofel-render`、`sofel-shape`、`sofel-subset`、`sofel-woff` など）。フォント検証には `sofel-validate`、包みの展開には `sofel-container` を呼ぶ |
| | `sofel-capi` | C ABI（[ADR 0015](../adr/0015-c-abi.md)）。`sofel-cli` にはテストでだけ依存し、wasm へのビルドに `sofel-cli` を含めない（[ADR 0087](../adr/0087-glyph-render-crate.md)） |
| テスト | `sofel-conformance` | FreeType と HarfBuzz との突き合わせのテスト（ライブラリの依存には入れない） |

- `sofel-color` と `sofel-subset` の `sofel-geom` への依存は、HarfBuzzの丸め（`sofel_geom::float`）を共有するためである（[ADR 0026](../adr/0026-harfbuzz-rounding.md)）。`sofel-shape` の `sofel-geom` への依存は、シェーピングの結果を輪郭として返すときの輪郭の命令とHarfBuzzの丸めのためである。表は依存を許すだけで、求めない。`sofel-color` は今は `sofel-geom` を使わない（[ADR 0093](../adr/0093-geom-dependencies-of-shape-color-subset.md)）。
- `sofel-subset` の `sofel-unicode` への依存は、鏡像の文字（bidiの閉包）のためである（[ADR 0022](../adr/0022-subsetting.md)）。
- `sofel-woff` は WOFF と WOFF2 の展開に加えて書き出し（[ADR 0070](../adr/0070-webfont-encoding.md)）を持ち、sfnt の目録を読むために `sofel-read`、チェックサムと sfnt の組み立てのために `sofel-write` に依存する（[ADR 0081](../adr/0081-crate-layout-corrections.md)）。
- 包みの展開は `sofel-container` が受け持ち、`sofel-font` は展開のクレート（`sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff`、`sofel-brotli`）に、推移的な依存を含めて依存しない。`sofel-font` は展開済みのバイト列を受けとり、`scripts/tests/test-adr0107-i1-font-tree.sh` は `cargo tree -p sofel-font -e normal` に展開のクレートが出ないことを確かめる。`sofel-capi` は C の展開の関数のために `sofel-container` に依存し、`sofel-glyph-render` は固定ストライクの画像のために `sofel-bitmap` に依存する（[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)）。
- `sofel-inflate` はハフマン木（最大 288 要素のリテラルと長さ、最大 32 要素の距離、19 要素の符号長）と符号長表をスタック上の固定配列および定数の固定ハフマン表として持ち、ブロック処理中にヒープを確保しない（[root ADR 0246](../adr/0246-stack-allocate-inflate-trees-and-png-passes.md)）。
  `deflate_into`、`zlib_into`、`zlib_into_with_hint`、`gzip_into` は呼び出し側が渡す `Vec<u8>` を再利用し、`zlib_into_with_hint` の期待長と `gzip_into` の ISIZE による容量予約は `limit` と圧縮ペイロード長に基づく DEFLATE 最大展開倍率（1032 倍）の両方でクランプする。
- LZW と bzip2 の展開は `sofel-lzw` と `sofel-bzip2` に、PFR の読み取りと検証は `sofel-pfr` に置く。PFR の輪郭は `sofel-outline`、埋め込みビットマップは `sofel-bitmap` が扱う。バイナリは `sofel-cli` だけが持ち、`sofel-woff` コマンドもそこに置く（[ADR 0081](../adr/0081-crate-layout-corrections.md)）。
- `scripts/check-deps.sh` は、`scripts/deps.txt` に無い依存、`!bin` の無いクレートのバイナリ、`!no_std` のクレートの `#![no_std]` の欠落を誤りにする（[ADR 0081](../adr/0081-crate-layout-corrections.md)）。`!dev <クレート> <依存先>` の行は、その依存を開発用の依存（`[dev-dependencies]`）としてだけ許し、通常の依存とビルド用の依存には `<クレート> <依存先>` の行が要る（[ADR 0087](../adr/0087-glyph-render-crate.md)）。`scripts/tests/test-adr0093-i1-deps-table.sh` は、`scripts/deps.txt` が許す依存の組が、ADRの表から書いた一覧と等しいことを確かめる。依存を変えるADRを実装するときは、この一覧も直す（[ADR 0093](../adr/0093-geom-dependencies-of-shape-color-subset.md)）。
- フォントの形式を読むクレートのうち、`sofel-read` と `sofel-pfr` はコピーも確保もしない。`scripts/deps.txt` はこの2つに `!no_alloc` をつけ、`scripts/check-deps.sh` は、`!no_alloc` のクレートの `src/` に `extern crate alloc` か `alloc::` があれば誤りにする。`sofel-type1` と `sofel-bitmapfont` は `alloc` で確保する。[ADR 0094](../adr/0094-allocation-in-type1-and-bitmapfont.md) は、確保してよい場合を、`eexec` とCharStringの復号の結果、PFBの区画をつないだ結果、AFMとPFMの解析の結果、画素に直したビットマップ、グリフの一覧など、元のバイト列のままでは読めないものを作るときに限る。確保する公開の関数は、rustdocに何を確保するかを書く（[ADR 0094](../adr/0094-allocation-in-type1-and-bitmapfont.md)）。
- [ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md) は、この確保してよい場合に、名前や番号で引くための解析した構造の一覧を加える。CharStringsとSubrsの表、PFBの区画の一覧、Multiple Mastersの軸と重み、CIDのFont DICTの一覧、Type42のCharStringsの表がこれに当たる。一方、大きさの上限が仕様で決まる Type 1 の charstring の演算子のスタック（`hsbw` と `sbw` を読む `parse_metrics`）は確保せず、24個の固定の配列とする。25個目のオペランドは誤りである（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0098](../adr/0098-allocation-free-validator-modules.md)）。
- `sofel-type1` と `sofel-bitmapfont` は、各形式の検証器を `src/noalloc/` に置く。検証器は確保をせず、見つけた誤りを `noalloc::Problem`（バイトの位置と理由。FON では面の番号も）として呼び出し側の関数に1つずつ渡す。検証器は次のとおりである（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)）。

  | クレート | 形式 | 検証器 |
  | --- | --- | --- |
  | `sofel-type1` | PFA、PFB | `noalloc::type1::validate_pfa`、`validate_pfb`（`source` から再公開） |
  | | CID キーの Type1 | `noalloc::cid::validate`（`cid::validate`） |
  | | Type42 | `noalloc::type42::validate`（`type42::validate`） |
  | | AFM、PFM | `noalloc::afm::validate`、`noalloc::pfm::validate`（`afm::validate`、`pfm::validate`） |
  | `sofel-bitmapfont` | BDF、PCF | `noalloc::bdf::validate`、`noalloc::pcf::validate`（`BdfFont::validate`、`PcfFont::validate`） |
  | | FNT、FON | `noalloc::winfnt::validate`（`WinFont::validate`）。FON の各面を確かめ、誤りのある面ごとに1件を渡す。FON のリソースの表が読めないときは、面の番号の無い1件だけを渡す |

- 検証器と解析の関数は、`src/noalloc/` の同じ読みとりの処理を通る。解析の関数は、その処理が渡す値を集めて確保した構造を作る。そのため、検証器が誤りを報告しない入力は、対応する解析の関数（PFA と PFB では `Type1Source` の解析と `Type1Face::new`）も受け付ける。ただし、検証器は、`eexec` の部分を、復号した結果を確保せず、暗号文を1バイトずつ復号しながら読む。また、検証器は、Type42 の `/sfnts` をつながずに2度読み、2度目に表の目録を確かめる。解析の関数は、これまでどおり暗号文や `/sfnts` をつないで確保する（[ADR 0096](../adr/0096-type1-bitmapfont-validators-and-allocation.md)）。
- `src/noalloc/` のコードは、確保する名前（`alloc::`、`Vec`、`Box`、`String`、`Rc`、`Arc`、`vec!`、`format!`、`.to_vec(`、`.to_string(`、`.to_owned(`、`.collect`、`extern crate`）を書かない。また、`use` と経路は、`core::`、`crate::noalloc::`、`self::`、`super::`（ディレクトリの `mod.rs` からは使わない）、プリミティブの型、ディレクトリの中のモジュール、確かめた `use` が持ちこむ名前、lint の道具（`clippy`、`rustdoc`）、`!no_alloc` のクレートだけで始める。`self::super::` も、`super::` と同じく、ディレクトリの `mod.rs` からは使わない。どのファイルでも、`super::super::` と `self::super::super::` は使わない。`scripts/deps.txt` の `!no_alloc_dir <クレート> <ディレクトリ>` の行が対象を決め、`scripts/check-deps.sh` は、ディレクトリが無いとき、またはこの決まりに反するときに誤りにする。検査は、`//` で始まる行と、行の中の空白と `//` より後を読まず、ブロック注釈（`/* */`）の中は読む。そのため、ブロック注釈の中に確保する名前を書くと誤りになる（[ADR 0098](../adr/0098-allocation-free-validator-modules.md)、[ADR 0112](../adr/0112-noalloc-path-rule-readings.md)）。

- 輪郭と塗りは、`sofel-geom` の `Pen` と `Painter` で受け渡す。`sofel-raster`、`sofel-gpu`、`sofel-vector` はフォントの型を知らない。
- 形式のビューと検証器は、形式を読むクレートだけに置く。検証器は確保をせず、誤りを呼び出し側の関数に渡す。charstringの解釈とヒンティングは `sofel-outline` が行い、Type1とCFFで共有する。ただし、FreeTypeのType 2 charstringの解読器（演算子から装置の空間の線と曲線まで）は、全グリフを走らせる `CFF ` と `CFF2` の検証器が使うため `sofel-read` に置き、点への変換と仕上げを `sofel-outline` が行う（[ADR 0021](../adr/0021-cff-outlines.md)）。
- `sofel-font` が形式を判別し、形式によらない形でフォントを表す。展開済みの全形式の検証とレイアウト損傷まとめは `sofel_font::validate` が受け持ち、圧縮で包んだフォントの展開は `sofel-font` に渡すまえに呼び出し側が行う（`sofel-validate` と `sofel-cli` は自動で展開する。[ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md)、[ADR 0157](../adr/0157-expose-font-validation-and-damage-summary.md)）。
- ライブラリの値は不変で、内部可変性を使わない。キャッシュ（シェーピングの計画など）は、呼び出し側が持つ値とする。
- 公開の値はすべて `Send` と `Sync` を満たす。ライブラリの中でスレッドを作らない。
- ライブラリのクレートは外部のクレートに依存せず、原則として `#![forbid(unsafe_code)]` を使う。`sofel-capi` はCから渡されたポインタを参照に変換するときに `unsafe` を使う（[ADR 0015](../adr/0015-c-abi.md)）。`sofel-outline` はTrueTypeのサイズ準備を所有し、アトミックに公開する `tt_prepared` モジュールに限って `unsafe` を使う（[ADR 0144](../adr/0144-cache-native-truetype-size-preparation.md)）。`sofel-simd` は `core::arch` の命令を呼ぶときに `unsafe` を使い、`unsafe fn` を公開せず、slice を受けとって結果を返す安全な関数だけを公開する。各関数はスカラーの実装を持ち、すべての入力で同じ結果を返す。ほかのクレートは、SIMD の命令を `sofel-simd` の関数を通して使う（[ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md)）。`scripts/check-deps.sh` は、例外のないクレートが `unsafe` を禁止し、対象のライブラリが `#![no_std]` を宣言していることを確認する（[ADR 0003](../adr/0003-crate-layers.md)）。統合テストは、確保を数えるアロケータに限って `unsafe` を使える（[ADR 0185](../adr/0185-unsafe-counting-allocators-in-tests.md)、[適合テストと性能計測](verification.md)）。
- ライブラリは `&[u8]` を受け取るだけで、ファイルを読まない。
- 検査には、必要に応じて形式手法（Kani、Verus、Creusotなど）を使ってよい。道具はライブラリの依存に入れない。

## 固定小数点と `Pen`（`sofel-geom`）

- `F26Dot6`、`Fixed`（16.16）、`F2Dot14` と、FreeTypeと同じ結果を返す `mul_fix`、`div_fix`、`mul_div`、`mul_div_no_round`、`vector_length`（CORDIC）、`transform` を持つ（[ADR 0009](../adr/0009-geom-fixed-point-and-pen.md)）。
- 輪郭は `Pen`（`move_to`、`line_to`、`quad_to`、`cubic_to`、`close`）で受け渡す。命令の並びは `FT_Outline_Decompose` と同じ約束に従う。`Point` の単位（26.6かフォントの単位）は作る側が決める。
- `sofel_geom::float` は、HarfBuzzの値を写すための浮動小数点の補助を持つ（[ADR 0026](../adr/0026-harfbuzz-rounding.md)）。Cの `floor`、`floorf`、`ceilf`、`truncf`、HarfBuzzの `roundf`（`hb-algs.hh` の `_hb_roundf` のマクロ。`hb_roundf(f64) -> f64` と `hb_roundf32(f32) -> f64`）、`hb_clamp_to<int> (double)`（`hb_clamp_to_i32`）と、整数と `float` の変換。HarfBuzzの `roundf` はCの `roundf` ではなく、値を倍精度に広げてから0.5を足し、床関数をとる。半分の値は負でも正の無限大の側へ丸まる（−2.5は−2）。sofelがHarfBuzzの値を写す箇所の `roundf` は、すべてこの意味とし、`sofel-font`、`sofel-outline`、`sofel-color`、`sofel-subset` はここを使う。HarfBuzzの式の型の混ざり方はC++の通常の算術変換に従って写し（整数と `float` の割り算は `float` で行う）、四則演算と床関数のほかは使わない。FMAは使わない。
- `sofel_geom::float` は、`no_std` で使えない `f32` の関数の代わりに、`sqrtf` と `atan2f` も持つ（[ADR 0095](../adr/0095-glyph-render-math-and-colrv1.md)）。`sqrtf` は整数だけで正しく丸めた平方根（IEEE 754 の `squareRoot`）を求め、どのプラットフォームの `sqrtf` とも同じ値を返す。テストで、すべての `f32`（2^32個）を `f32::sqrt` と比べる。`atan2f` は musl 1.2.6 の `atan2f` と `atanf` の移植で、`f32` の四則演算だけで計算する。プラットフォームの `atan2f` と同じ値は求めない。テストで、決まった種の乱数100万組で `f64` の `atan2` を丸めた値との差が2ulp以下であることと、特別な値（±0、±無限大、NaN、軸の上の値）と決まった種の乱数100万組の結果のハッシュが x86-64、aarch64、wasm32 で同じことを確かめる。

## wasm

- ライブラリのクレートは `#![no_std]`（必要なら `alloc`）とする（[ADR 0004](../adr/0004-wasm-and-no-std.md)）。
- CIで、`wasm32-unknown-unknown` へのビルドと、`wasm32-wasip1` での単体テスト（wasmtime）を行う。ツールチェーンは `rust-toolchain.toml` でstableの版を固定する（[ADR 0007](../adr/0007-sfnt-read-foundation.md)）。
- wasm の simd128 は、`-C target-feature=+simd128` を付けたときだけ使う。CI の `wasm-simd128` のジョブは、これを付けて `sofel-simd` とそれに依存してよいクレートを `wasm32-unknown-unknown` にビルドし、`wasm32-wasip1` でテストする。付けない `wasm` のジョブも残し、両方でスカラーの実装と命令の実装の結果が等しいことを確かめる。配布する wasm のビルドには、まだ simd128 を付けない（[ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md)）。
- JavaScriptからの呼び出しの層は持たない。
- `sofel-capi` は `wasm32-wasip1` の静的ライブラリとしてwasi-sdkのCのプログラムとリンクでき、`wasm32-unknown-unknown` にはビルドだけを確かめる（[ADR 0015](../adr/0015-c-abi.md)）。

## ライセンス

テストのために一から作った最小の入力と、それを固定版の HarfBuzz または FreeType に渡した参照出力は同梱する。フォント形式のファイルは `crates/*/tests/data/` または `crates/*/tests/support/` に置き、同じディレクトリの `README.md` にファイルごとの作り方を記録する。`sh scripts/check-fixtures.sh` と CI が置き場所と見出しを検査する（[ADR 0088](../adr/0088-synthetic-test-fixtures.md)）。

- sofelはMITとする。FreeTypeのコードを流用する場合はFTLを選び、文書でFreeType Projectを明示する（[ADR 0002](../adr/0002-license-and-reuse.md)）。`sofel-gpu` のシェーダーは HarfBuzz を経由して Slug を流用しているので、README に Slug と作者 Eric Lengyel のクレジットを載せ、`THIRD_PARTY_NOTICES.md` に著作権表示を載せる。
- 流用元の著作権表示とライセンスは `THIRD_PARTY_NOTICES.md` に載せ、流用したファイルの先頭に流用元を書く。`crates/` の下に置いたライセンスの文書（`LICENSE`、`COPYING`、`NOTICE` で始まるファイル）の全文が載っていることを、CI の `sh scripts/check-notices.sh` が確かめる（[ADR 0262](../adr/0262-complete-the-licenses-in-release-archives.md)）。
- 配布するアーカイブは、`LICENSE`、`THIRD_PARTY_NOTICES.md`、Rust の標準ライブラリの著作権表示 `THIRD_PARTY_LICENSES/rust/COPYRIGHT-library.html` を含む。`scripts/release-package.sh` は、標準ライブラリの文書がツールチェーンに無ければ、アーカイブを作らずに止まる（[ADR 0262](../adr/0262-complete-the-licenses-in-release-archives.md)）。
- 配布する CLI、動的ライブラリ、静的ライブラリは、ルートの `Cargo.toml` の `[profile.dist]`（`release` を継ぎ、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"`）でビルドする。`[profile.release]` は変更しない（[ADR 0409](../adr/0409-build-release-binaries-with-fat-lto.md)）。
- Brotli の辞書のデータを含む `sofel-brotli` は、BSD-3-Clause にも従う（`MIT AND BSD-3-Clause`）。
- UCDから生成した表を含む `sofel-unicode` と `sofel-shape` は、Unicode License v3にも従う（`MIT AND Unicode-3.0`）。
