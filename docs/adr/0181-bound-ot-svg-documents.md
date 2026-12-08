# ADR 0181: OT-SVG の文書の大きさを、HarfBuzz と同じく 16 MiB に限る

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「文書」は、SVG 表の一つの文書の記録が指すバイト列を指す。
  先頭が `1F 8B` なら gzip の文書、そうでなければ平文の文書である。
- 「文書の大きさ」は、平文の文書ならそのバイト数、gzip の文書なら展開した後のバイト数を指す。
- 「ISIZE」は、gzip の文書の末尾の 4 バイトを指す。
  RFC 1952 では、最後のメンバーの展開した後の大きさを 2^32 で割った余りを表す。
  `sofel_inflate::gzip` はメンバーを続けて読み、出力をつなげる（`crates/sofel-inflate/src/wrappers.rs:90-106`）ので、メンバーが二つ以上ある文書では、ISIZE は文書の大きさより小さいことがある。

2026-12-08 の 2 回目のセキュリティの監査（[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md) の指摘 3）は、ライブラリが OT-SVG の gzip の文書を固定の 2 GiB まで展開することを見つけた。
1.5 MB のフォントのカラーグリフを一つ描くだけで、確保のピークが 3 GiB になる。
呼び出し側は、この上限を変えられない。

この ADR は、文書の大きさの上限を HarfBuzz と同じ 16 MiB にし、gzip の文書は ISIZE で先に断ることを決める。

## 調査した事項

調べたのは main の `589b9ed6` である。

### sofel の今の作り

- 本体で `sofel_svg::document` を呼ぶのは、`crates/sofel-color/src/paint.rs:197` の `paint_any` の 1 か所だけである。
  上限には `i32::MAX as usize`（2^31−1 バイト）を渡す。
  ほかの呼び出しは、適合テストの入力（`crates/sofel-conformance/src/svg_input.rs:101`）と CLI のテスト（`crates/sofel-cli/tests/svg_color_raster.rs:35`、`:314`）だけで、どちらも 4096 を渡す。
- `paint_any` に入る公開の関数は、`sofel_color::paint`、`paint_recording`、`paint_recording_at`、`paint_recording_at_with_slant` である（`crates/sofel-color/src/lib.rs:125`、`:137`、`:148`、`:168`）。
  どれも上限を受け取らない。
  `PaintOptions` が持つのは、パレット、前景の色、ppem だけである（`crates/sofel-color/src/palette.rs:30-37`）。
- glyph-render の `render_color_with`（`crates/sofel-glyph-render/src/lib.rs:515-518`）、CLI（`crates/sofel-cli/src/paint.rs:491`）、C の ABI（`crates/sofel-capi/src/color.rs:335`、`vector.rs:108`、`:142`、`:234`、`lib.rs:4509`）は、どれもこの経路を通る。
- C の ABI の `sofel_svg_document`（`crates/sofel-capi/src/color.rs:610-637`）は文書を展開せず、フォントの中のバイト列をそのまま返す（`crates/sofel-color/src/lib.rs:203-212`）。
- `sofel_svg::document`（`crates/sofel-svg/src/lib.rs:25-31`）は、先頭が `1F 8B` なら `sofel_inflate::gzip(data, limit)` で展開し、そうでなければバイト列を借りて返す。
  平文の文書の大きさは見ない。
- `sofel_inflate::gzip` の上限は、展開した後のバイト数に効く（`crates/sofel-inflate/src/lib.rs:18`）。
  一つのバイトや一致の列を書く前に上限を見る（`crates/sofel-inflate/src/blocks.rs:146-149`、`:179`、`:230`）。
  超えると `Error::Limit` を返す（`lib.rs:19`、`:26`）。
- 出力は `Vec::new()` から始めて、`push` と `extend` で伸ばす（`crates/sofel-inflate/src/wrappers.rs:91`、`blocks.rs:149`、`:195`、`:202`、`:233`）。
  ISIZE は展開を終えてから確かめ、先に断ることには使わない（`wrappers.rs:102-105`）。
- `paint_any` は、展開の誤りを `Err(_) => false` で捨て、CBDT と sbix を試す（`paint.rs:200`）。
- PNG の画像の画素の数は、COLRv1 の描画の中で `budget.min(4096 * 4096)` に限る（`crates/sofel-glyph-render/src/colr_raster.rs:379-394`）。
  この値も関数の中の固定値で、呼び出し側からは渡せない。

### HarfBuzz 3df40d9b

`testdata.lock` で固定した版（15.1.0）を読んだ。

- `HB_SVG_MAX_DOCUMENT_SIZE` は 16 MiB（`16 << 20`）である（`src/hb-limits.hh:170-171`）。
- `hb_ot_svg_reference_normalized_blob`（`src/OT/Color/svg/svg.hh:47-90`）は、gzip の文書の ISIZE が 16 MiB を超えると断り（`:59-64`）、16 MiB を上限に展開し（`:66-67`）、展開した後か平文の文書の長さが 16 MiB を超えても断る（`:78`）。
- `hb_blob_decompress_gzip`（`src/hb-zlib.cc:13-89`）は、最初に `min(max(ISIZE, 4096), 上限)` を確保し（`:38-40`）、足りなければ上限を頭打ちに倍にする（`:52-64`）。
- このコミットでは、`hb_ot_svg_reference_normalized_blob` を呼ぶ所が無い。
  hb-raster と hb-vector は、この版より前の `5e6ae10f6`（2026-04-11）で SVG 表のグリフを描かなくなった。
  `SVG::paint_glyph`（`svg.hh:233-253`）は、文書を展開せずに渡す。

### FreeType 37515cf5

`testdata.lock` で固定した版を読んだ。

- `tt_face_load_svg_doc`（`src/sfnt/ttsvg.c:286`）は、フックに渡す前に gzip の文書を展開する（`:327-377`）。
- 上限は `MAX_SVG_SIZE`（`1 << 26`、64 MiB）で、コメントは "heuristic size limit" と書く（`:49-50`）。
  ISIZE が上限以上なら `Array_Too_Large` を返す（`:352-356`）。
  ISIZE の大きさで先に確保し（`:359`）、展開がその大きさを超えると `Invalid_Table` を返す（`src/gzip/ftgzip.c:732-762`、`ttsvg.c:367-371`）。

### OpenType の仕様

- OpenType 1.9.1 の SVG 表の節（https://learn.microsoft.com/en-us/typography/opentype/spec/svg 、「Document encoding and format」）は、文書を平文か gzip とし、対応する実装に両方を読むことを求める。
- 文書の大きさや、実装の資源の上限についての記述は無い。

### 確かめ

2026-12-08 に、ゼロを gzip で圧縮して SVG 表のグリフ 1 の文書にしたフォントを作り、今の sofel の `render_color_with` と `paint_recording` で読んだ。
ピークは、確保を数えるアロケータで測った値である。
ハーネスと入力はリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の入力をテストの中で作る。

| 文書の大きさ | 圧縮した後 | `render_color_with` | `paint_recording` |
| --- | --- | --- | --- |
| 16,777,216 | 16,328 B | 42 ms、ピーク 24 MiB | 41 ms、ピーク 24 MiB |
| 16,777,217 | 16,328 B | 45 ms、ピーク 48 MiB | 42 ms、ピーク 48 MiB |
| 67,108,864 | 65,250 B | 172 ms、ピーク 96 MiB | 163 ms、ピーク 96 MiB |
| 1,572,864,000 | 1,528,778 B | 4,251 ms、ピーク 3 GiB | 6,661 ms、ピーク 3 GiB |

上限に 16,777,216 を渡して `sofel_svg::document` を直接呼ぶと、展開した後が 16,777,216 バイトの文書は通り、16,777,217 バイトの文書は `Error::Limit` を返した。

### ADR と仕様書

- [ADR 0066](0066-color-glyph-pixels.md) は、OT-SVG の gzip を展開すると決める（`:24`）。
  大きさの上限は決めていない。
- [ADR 0074](0074-svg-feature-conformance.md) も、gzip を展開した後の内容を扱うと書くだけで、上限は決めていない（`:28`）。
- `i32::MAX as usize` を入れたコミット `8995d91a` に対応する ADR は見つからなかった。
- 仕様書 `docs/specifications/rendering.md` は、gzip の SVG を展開して渡すと書く（`:60`）が、上限は書いていない。

## 実装すること

- `sofel-color` に、文書の大きさの上限 `MAX_SVG_DOCUMENT_BYTES` = 16 MiB（16,777,216 バイト）を置く。
- `paint_any` は、文書の大きさがこの上限を超える文書を描かない。
  - gzip の文書は、展開を始める前に ISIZE を読み、ISIZE が上限を超えていれば展開しない。
  - gzip の文書は、上限を `sofel_svg::document` に渡して展開する。
    ISIZE が偽りの文書と、メンバーが二つ以上あって展開した後が上限を超える文書は、`Error::Limit` で止まる。
  - 平文の文書は、長さが上限を超えていれば描かない。
  - 描かない文書は、今の展開の誤りと同じく扱い、CBDT と sbix を試す。
- gzip の文書の出力の領域は、`min(ISIZE, 上限)` を先に確保してから展開する。
  ISIZE が正しい文書では、展開の途中の再確保が無くなる。
- 仕様書 `docs/specifications/rendering.md` の `:60` の項目に、上限と、超えた文書を描かないことを書く。

## 実装しないこと

- 上限を呼び出し側から渡せるようにすること。
  ほかのカラーの描画の予算（`colr_raster.rs:379-394`）も固定の値であり、この ADR はそれに合わせる。
  上限を変えたい呼び出し側が出たときに、別の ADR で決める。
- FreeType の 64 MiB に合わせること。
  sofel の OT-SVG の選び方と塗りは HarfBuzz に合わせており（`docs/specifications/rendering.md`）、HarfBuzz の上限のほうが小さい。
- C の ABI の `sofel_svg_document` を変えること。
  この関数は展開せず、フォントの中のバイト列を返すだけである。
- SVG の参照の展開の予算と深さ（`crates/sofel-svg/src/tree.rs:155`、`:285`、`:383`）を ADR に書き直すこと。

## 不変条件

- I1: `paint_any` は、文書の大きさが 16,777,216 バイト以下の文書を、この ADR の前と同じく描く。
- I2: `sofel_color::paint` は、文書の大きさが 16,777,216 バイトを超える文書を描かず、CBDT と sbix を試す。
- I3: ISIZE が 16,777,216 を超える gzip の文書について、`paint_any` は展開のために確保しない。
- I4: どの文書についても、展開のために同時に確保している大きさは 48 MiB を超えない。

境界の入力は次のとおりである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 平文の文書、16,777,216 バイト | 描く | I1 |
| 平文の文書、16,777,217 バイト | 描かない | I2 |
| gzip の文書、展開した後 16,777,216 バイト、ISIZE は正しい | 描く | I1, I4 |
| gzip の文書、展開した後 16,777,217 バイト、ISIZE は正しい | 描かず、展開の確保は 0 | I2, I3 |
| gzip の文書、展開した後 1,572,864,000 バイト、ISIZE は正しい | 描かず、展開の確保は 0 | I2, I3 |
| gzip の文書、展開した後 1,572,864,000 バイト、ISIZE を 100 に書き換えた | 描かず、同時の確保は 48 MiB 以下 | I2, I4 |
| SVG と CBDT の両方を持つグリフで、SVG の文書が上限を超える | CBDT を描く | I2 |
| 今の OT-SVG の適合テストの入力すべて | 今と同じ画素 | I1 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-color -p sofel-glyph-render` で通る。
- A2: [ADR 0066](0066-color-glyph-pixels.md) と [ADR 0074](0074-svg-feature-conformance.md) の OT-SVG の適合テストが、今と同じく通る。
- A3: 調査した事項の確かめの表の最後の行と同じ形のフォントを、release のビルドの `render_color_with` が 0.1 秒以内に、フォントのバイト列を除いた呼び出しの中の確保のピーク 1 MiB 以下で読む。
  手で確かめ、コマンドと時間とピークを実装のプルリクエストに書く。

## テスト設計

- 入力のフォントは、テストの中でゼロや正しい SVG を gzip で圧縮して作る。
  gzip の圧縮には、テストだけで使う作り方（stored ブロックで組むなど）を使い、依存を足さない。
- `adr0181_i1_i2_document_size_limit`（sofel-color）：平文と gzip の文書で、16,777,216 バイトなら描き、16,777,217 バイトなら描かないことを確かめる。
- `adr0181_i2_falls_back_to_bitmaps`（sofel-color）：SVG と CBDT の両方を持つグリフで、上限を超える SVG のときに、`sofel_color::paint` が CBDT を描くことを確かめる。
  `render_color_with` は、`paint` が SVG を描かなかったときに画像を消して COLRv0 に進む（`crates/sofel-glyph-render/src/lib.rs:515-527`）ので、このテストは `paint` で確かめる。
- `adr0181_i3_i4_allocation_bound`（sofel-color）：確保を数えるアロケータで、ISIZE が上限を超える文書では展開の確保が 0 であることと、ISIZE を偽った文書でも同時の確保が 48 MiB 以下であることを確かめる。
  確保を数えるアロケータは、そのテストのバイナリだけに置く。
- I1 の今の画素との一致は、A2 の適合テストで確かめる。
- A3 は手で確かめる。

## トレードオフ

- 文書の大きさが 16 MiB を超える正しいフォントは、SVG のグリフを描けなくなる。
  HarfBuzz が上限を置いた後に、16 MiB を超える文書を持つフォントの報告は見つけていない（未確認）。
- 上限を固定にするので、より大きな文書を描きたい呼び出し側は、今は手段が無い。
- ISIZE で先に確保するので、ISIZE を偽って大きく見せた文書は、上限の 16 MiB まで確保させられる。

## 参考文献

- [docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- HarfBuzz 3df40d9b: `src/hb-limits.hh`、`src/OT/Color/svg/svg.hh`、`src/hb-zlib.cc`
- FreeType 37515cf5: `src/sfnt/ttsvg.c`、`src/gzip/ftgzip.c`
- Microsoft, OpenType specification 1.9.1, SVG table: https://learn.microsoft.com/en-us/typography/opentype/spec/svg
- RFC 1952, GZIP file format specification version 4.3
- [ADR 0066](0066-color-glyph-pixels.md)、[ADR 0074](0074-svg-feature-conformance.md)
