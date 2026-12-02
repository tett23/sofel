# ADR 0107: 包みの展開を `sofel-font` の外のクレートに置く（[ADR 0100](0100-common-face-api.md)の修正）

Status: superseded [{"part":"上限の掛け方（I5）と包みの無い入力","by":["docs/adr/0108-implementation-readings-of-0102-0104-0107.md"]}]

## 文脈

[ADR 0100](0100-common-face-api.md) は、旧形式を含む共通のフェイスを開く入口が、外側の gzip、LZW、bzip2、WOFF、WOFF2 も展開すると決めた（`docs/adr/0100-common-face-api.md:34-35`）。
一方、[ADR 0003](0003-crate-layers.md) は、包みの展開を `sofel-font` に渡すまえに呼び出し側が行い、`sofel-font` は展開済みのバイト列だけを受けとると決めている（`docs/adr/0003-crate-layers.md:70`）。
2つの ADR は両立しない。

[ADR 0100](0100-common-face-api.md) の実装（PR #392、2026-12-02）は、[ADR 0100](0100-common-face-api.md) に従い、`sofel-font` から展開のクレートへの依存を足した。
その依存は、どの ADR の依存の表にも無く、[ADR 0093](0093-geom-dependencies-of-shape-color-subset.md) I1 の検査が失敗するので、実装は止まった。

メンテナーは、展開を `sofel-font` の外に置く案を選んだ（2026-12-02）。
層の分け方（[ADR 0003](0003-crate-layers.md)）を保ち、sfnt だけを使う利用者が展開のクレートを取りこまずに済むためである。
この ADR は、[ADR 0100](0100-common-face-api.md) の展開の決まりを、それに合わせて直す。

## 調査した事項

- PR #392 のブランチ（`codex/adr0065-common-face`）の `crates/sofel-font/src/face_data.rs:66-89` の `FaceData::new` は、先頭のバイト列で gzip、LZW、bzip2 を判別して展開し、続けて WOFF と WOFF2 を展開する。そのために `scripts/deps.txt` に、`sofel-font` から `sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff` への依存の4本と、`sofel-glyph-render` から `sofel-bitmap` への依存の1本を足している（実装のエージェントの報告と `git diff origin/main -- scripts/deps.txt`）。
- 同じ処理は、main の `crates/sofel-cli/src/font_input.rs:18-42` の `unpack` にもある。`sofel-cli` は、どのクレートにも依存してよい（`scripts/deps.txt:64` の `sofel-cli *`）。
- main の `scripts/deps.txt` で、`sofel-capi` は展開のクレートに依存していない（`grep '^sofel-capi \(sofel-woff\|sofel-inflate\|sofel-lzw\|sofel-bzip2\|sofel-brotli\)'` は0件）。
- `sofel-woff` は `sofel-read`、`sofel-write`、`sofel-inflate`、`sofel-brotli` に依存する（`scripts/deps.txt:25-28`）。`sofel-woff` と `sofel-inflate` は `#![no_std]` である（`deps.txt:107`、`:120`）。
- `sofel-glyph-render` の依存の一覧（`deps.txt:56-63`、[ADR 0095](0095-glyph-render-math-and-colrv1.md)）に `sofel-bitmap` は無い。[ADR 0100](0100-common-face-api.md) の `:41` は、画像の共通操作を `sofel-glyph-render` に置くと決めており、固定ストライクの画像を読むには `sofel-bitmap` が要る。

## 実装すること

### 展開のクレート

- 新しいクレート `sofel-container` を足す。`#![no_std]` で `alloc` を使い、`unsafe` を使わない。
- `sofel-container` は、先頭のバイト列で外側の包み（gzip、LZW、bzip2、WOFF、WOFF2）を判別して展開し、展開したバイト列を返す関数を持つ。包みが無ければ、入力をそのまま返す。誤りは、バイトの位置と理由を持つ。
  - 判別と展開の順は、いまの `sofel-cli` の `unpack`（`crates/sofel-cli/src/font_input.rs:18-52`）と同じとする。外側の gzip、LZW、bzip2 を1段展開し、その結果が WOFF か WOFF2 なら、もう1段展開する。
  - 誤りの位置と理由も `unpack` と同じとする。`unpack` は gzip の誤りの位置を0とし（`font_input.rs:30-37`）、圧縮の中の WOFF の誤りは位置を0、理由を決まった文とする（`:45-50`）。
  - 出力の上限は、呼び出し側が渡す。`sofel-cli` は、いまと同じ `MAX_FONT_BYTES`（`font_input.rs:6`）を渡す。
- `sofel-container` の依存は、`sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff` とする。
- `sofel-cli` の `unpack` は、`sofel-container` の関数に置きかえる。

### 共通のフェイス（[ADR 0100](0100-common-face-api.md) の修正）

- [ADR 0100](0100-common-face-api.md) の `:34-35` の「外側の gzip、LZW、bzip2、WOFF、WOFF2 も、この入口で既存のデコーダを使って扱う」を、「入口は展開済みのバイト列を受けとる。外側の包みは、呼び出し側が `sofel-container` で展開する」と読みかえる。
- `sofel-font` の `FaceData` は、展開をしない。展開済みのバイト列と、Type1 の復号の結果を持つ。
- C ABI に、展開の関数 `sofel_container_unwrap(const uint8_t *data, size_t len, size_t limit, sofel_bytes_t *out)` を足す。結果は `sofel_bytes_t` で返し、`sofel_bytes_destroy` で解放する。包みが無ければ、入力の写しを返す。
- `sofel_face_create` と `sofel_face_count` は、展開済みのバイト列を受けとる。包まれたバイト列を渡すと、形式の判別で誤りを返す。
- [ADR 0100](0100-common-face-api.md) の `:73` の「C のフェイスハンドルは、入力バイト列、展開結果、必要な形式別フェイスを所有する」は、「入力バイト列（展開済み）、Type1 の復号の結果、必要な形式別フェイスを所有する」と読みかえる。

### 依存の表（[ADR 0003](0003-crate-layers.md) の修正）

[ADR 0003](0003-crate-layers.md) の依存の表に、次を足す。

| クレート | 依存 | 根拠 |
| --- | --- | --- |
| `sofel-container` | `sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff` | この ADR |
| `sofel-capi` | `sofel-container` | この ADR（C ABI の展開の関数） |
| `sofel-glyph-render` | `sofel-bitmap` | [ADR 0100](0100-common-face-api.md) の `:41`（固定ストライクの画像） |

- `scripts/deps.txt` に、上の依存と、`!no_std sofel-container` を足す。
- `scripts/tests/test-adr0093-i1-deps-table.sh` の期待の一覧に、上の依存を足す。
- `sofel-font` から展開のクレートへの依存は足さない。[ADR 0003](0003-crate-layers.md) の `:70` は変えない。

### 文書

- `docs/specifications.md` のクレートの一覧と依存の図、`README.md` のクレートの一覧、`docs/api.md` の共通のフェイスと C ABI の節に、`sofel-container` と展開の手順を書く。

### ADRのステータス

この ADR の実装のプルリクエストで、ステータスの行を次のとおり改める。

- [ADR 0100](0100-common-face-api.md)：`superseded [{"part":"共通操作と層（外側の包みの展開）、所有権（展開結果）","by":["docs/adr/0107-container-unwrapping-outside-sofel-font.md"]}]`。この ADR の実装は、PR #392（[ADR 0100](0100-common-face-api.md) の実装）に含めて1つのプルリクエストにするので、[ADR 0100](0100-common-face-api.md) の残りも同時に終わり、`superseded` とする。
- [ADR 0065](0065-legacy-faces-and-webfonts.md)：同じプルリクエストで、`superseded-pending` を同じ配列の `superseded` にする（[ADR 0065](0065-legacy-faces-and-webfonts.md) に残る修正は [ADR 0100](0100-common-face-api.md) だけである）。
- [ADR 0003](0003-crate-layers.md)：いまの変更の配列に、`{"part":"ワークスペースとクレート（sofel-container、sofel-capi、sofel-glyph-render の依存）","by":["docs/adr/0107-container-unwrapping-outside-sofel-font.md"]}` を足す。

## 実装しないこと

- `sofel-font` が包みを展開すること。
- 展開と、フェイスを開くことを1つにまとめた C ABI の関数。必要になったら別の ADR で決める。
- 3段以上の展開（WOFF の中の gzip、gzip の中の gzip など）。いまの `sofel-cli` の `unpack` と同じく、外側の圧縮を1段と、その結果の WOFF または WOFF2 を1段だけ展開する。

## 不変条件

- I1: `sofel-font` の通常の依存（推移的なものを含む）に、`sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff`、`sofel-brotli` が無い（`cargo tree -p sofel-font -e normal` に出ない）。
- I2: 包みの無いバイト列を `sofel-container` で展開した結果は、入力と等しい。
- I3: gzip、LZW、bzip2、WOFF、WOFF2 で包んだフォントを `sofel-container` で展開し、`sofel_face_create` で開いたフェイスの共通の問い合わせの結果は、包む前のフォントを開いた結果と等しい。
- I4: 上限を `MAX_FONT_BYTES` にした `sofel-container` の展開の結果は、いまの `sofel-cli` の `unpack` の結果と、すべての入力で等しい（誤りの位置と理由を含む）。
- I5: 出力が上限 n をちょうど満たす入力は展開でき、n を1バイト超える入力は上限の誤りになる。
- I6: gzip、LZW、bzip2、WOFF、WOFF2 で包んだバイト列を `sofel_face_create` と `sofel_face_count` に渡すと、誤りを返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の入力 | 入力と等しい（空） | I2, I4 |
| `\x1f` の1バイト（gzip と LZW の頭の途中） | 入力と等しい | I2, I4 |
| 包みの無い sfnt | 入力と等しい | I2 |
| gzip の中の WOFF2 | 2段を展開した sfnt | I3, I4 |
| LZW で包んだ sfnt | 展開した sfnt | I3, I4 |
| 小さい上限 n で、出力がちょうど n、n+1 の gzip | n は成功、n+1 は上限の誤り | I5 |
| 途中で切れた bzip2 | 誤り（`unpack` と同じ位置と理由） | I4 |
| WOFF を `sofel_face_create` に直接渡す | 形式の判別の誤り | I6 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0107_i<n>_...` の形とする。

- I1：`scripts/tests/` に、`cargo tree -p sofel-font -e normal` の出力に展開のクレートが無いことを確かめるテストを置く（名前に `ADR 0107 I1` を含む）。`deps.txt` の検査は直接の依存だけを見るので、推移的な依存はこのテストで見る。
- I5、I6：`sofel-container` と C ABI のテストで確かめる。
- I2、I3：照合のフォントを5つの包みで包み、展開して開いた結果を比べる。
- I4：`sofel-cli` の `unpack` を置きかえる前のコミットで、照合のフォントとファジングの種の入力から期待の値を作り、`sofel-container` の結果と比べる。
- `fuzz/` に `sofel-container` の対象を足す。

## トレードオフ

- 包まれたフォントを開くには、展開と開くことの2つの呼び出しが要る。代わりに、`sofel-font` の依存は増えず、sfnt だけを使う Rust の利用者は、展開のクレート（Brotli の辞書を含む）を取りこまずに済む。C ABI（`sofel-capi`）は `sofel-container` に依存するので、C と wasm の利用者は、これまでどおり展開のクレートをリンクする。
- クレートが1つ増える。代わりに、`sofel-cli` と `sofel-capi` が同じ展開の処理を使う。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0065](0065-legacy-faces-and-webfonts.md)、[ADR 0093](0093-geom-dependencies-of-shape-color-subset.md)、[ADR 0095](0095-glyph-render-math-and-colrv1.md)、[ADR 0100](0100-common-face-api.md)
- PR #392（2026-12-02）
