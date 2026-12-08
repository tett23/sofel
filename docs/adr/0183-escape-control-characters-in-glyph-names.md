# ADR 0183: 直列化するグリフ名の制御文字をエスケープする

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「直列化」は、`sofel-shape` の `serialize_glyphs` と `serialize_glyphs_range` が、グリフの列をテキストか JSON の文字列に書くことを指す。
  CLI の `sofel shape` の出力は、この直列化で書く。
- 「グリフ名」は、`SerializeFont` が返すグリフの名前を、127 バイトと最初の 0 のバイトで切ったバイト列を指す（`glyph_to_string`）。
  名前は post と CFF から取るので、フォントの作り手が中身を決められる。
- 「制御文字」は、次の二つを指す。
  - 0x01 から 0x1F までと 0x7F の 1 バイト。
  - U+0080 から U+009F までの C1 の制御文字を UTF-8 で書いた 2 バイト（`C2 80` から `C2 9F`）。

2026-12-08 の 2 回目のセキュリティの監査（[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md) の指摘 5）は、`sofel shape` がグリフ名の制御文字をそのまま書くことを見つけた。
端末に出すと、フォントの作り手が端末のエスケープ列を差し込める（ウィンドウの題の変更、色、行の偽装）。
JSON の出力は、制御文字を含むと JSON として正しくない。

[ADR 0020](0020-shaping-foundation.md) は、直列化を HarfBuzz の `hb-buffer-serialize.cc` と同じにし、`sofel-shape` の CLI を `hb-shape` と同じ出力にすると決めた。
HarfBuzz も、グリフ名の制御文字をそのまま書く。
この ADR は、制御文字を含むグリフ名に限って HarfBuzz から外れ、直列化の出力で制御文字を `\u00xx` の形に書くことを決める。

## 調査した事項

調べたのは main の `589b9ed6` と、`testdata.lock` で固定した HarfBuzz 3df40d9b である。

### sofel の今の作り

- `glyph_to_string`（`crates/sofel-shape/src/serialize.rs:140-152`）は、グリフ名を 127 バイトと最初の 0 のバイトで切って、そのまま書き足す。
  名前が無ければ `gid<n>` と書く。
- テキストの直列化（`:268-273`）は、グリフ名をそのまま書く。
- JSON の直列化（`:318-333`）は、`"` と `\` の前に `\` を足すだけで、ほかのバイトはそのまま書く。
  文書のコメントも、エスケープするのは `"` と `\` だけと書く（`:216`）。
- CLI の `sofel shape` のグリフ名は、`crates/sofel-cli/src/shape.rs:965-966`、`:986-987` の `glyph_name` から来る。
- CLI のほかの出力は、フォントの文字列をエスケープして書く。
  - `sofel info` は、名前の表の値、タグ、診断を `escape_debug` で書く（`crates/sofel-cli/src/info.rs:176`、`:199`、`:210`、`:215`、`:241`、`:247`、`:261`）。
  - CLI の JSON は `json::string` で書き、`"`、`\`、0x20 未満をエスケープする（`crates/sofel-cli/src/json.rs:7-21`）。
  - `sofel validate` のテキストのタグは、0x20 から 0x7E のほかを `?` にする（`crates/sofel-read/src/types.rs:23-33`）。
  - フォントの文字列を書くほかの所は、`rg` で見つからなかった（網羅は未確認）。

### HarfBuzz 3df40d9b

- JSON の直列化（`src/hb-buffer-serialize.cc:144-157`）は、グリフ名を `hb_font_glyph_to_string` で 128 バイトの領域に書き、`"` と `\` の前だけに `\` を足す。
- テキストの直列化（`:311-318`）は、`/* TODO Escape delimiters we use. */` の注釈の後に、グリフ名をそのまま書く。
- post 表のグリフ名は、`min(buf_len - 1, 長さ)` バイトを写し、0 で終える（`src/hb-ot-post-table.hh:164-174`）。
  制御文字は残る。

### 確かめ

2026-12-08 に、post 2.0 のグリフ 1 の名前を次の三つにしたフォントを作り、HarfBuzz（固定した版の `hb_buffer_serialize` を `hb-shape` と同じ呼び方で呼ぶ小さなドライバ）と `sofel shape` で、文字列 `A` をテキストと JSON で書いた。
入力とドライバはリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の入力をテストの中で作る。

| グリフ名 | HarfBuzz と sofel の出力 | JSON として |
| --- | --- | --- |
| `ESC ] 0 ; PWNED BEL ESC [ 31m red LF line2` | 二つはバイト単位で同じ。テキストは `[` の後に ESC、BEL、LF をそのまま書く | HarfBuzz も sofel も `Invalid control character` |
| `01 09 7F 1F` の 4 バイト | 二つはバイト単位で同じ | HarfBuzz も sofel も `Invalid control character` |
| `a"b\c` | 二つはバイト単位で同じ | 正しい（`"a\"b\\c"`） |

### ADR と仕様書

- [ADR 0020](0020-shaping-foundation.md) は、`hb-buffer-serialize.cc` と同じ書き出しを置く（`:109`）。
  `sofel-shape` の CLI を `hb-shape` と同じオプションと出力とする（`:158`）。
- [ADR 0005](0005-conformance-tests.md) は、`hb-shape` と同じ形の文字列を期待値と比べる（`:38`）。
- 直列化の適合テストは、`crates/sofel-conformance/tests/harfbuzz_serialize.rs` で `tools/hb-dump --serialize` と比べる（`:605`）。
  `crates/sofel-shape/tests/serialize.rs:552-556` は、区切りを含む名前を HarfBuzz がエスケープしないことを前提に、その名前を読み戻しから除く。
- 仕様書 `docs/specifications/shaping.md` の「直列化」の節（`:43-46`）は、名前を 127 バイトと最初の 0 のバイトで切ると書く（`:45`）。
  制御文字の扱いは書いていない。

## 実装すること

- 直列化がグリフ名を書くときに、制御文字を `\u` と 4 桁の小文字の 16 進数（`\u001b`、`\u0085` など）に置き換える。
  - 0x01 から 0x1F までと 0x7F の 1 バイトは、そのバイトの値で書く。
  - `C2 80` から `C2 9F` の 2 バイトは、U+0080 から U+009F の符号位置で書く。
  - 小文字の 16 進数は、CLI の JSON の書き方（`crates/sofel-cli/src/json.rs:13-21` の `\u{:04x}`）に合わせる。
  - `gid<n>` には制御文字が無いので、変わらない。
- テキストの直列化は、`glyph_to_string` が書いた名前のバイト列を、置き換えながら書く。
- JSON の直列化は、名前のバイト列を書く今の繰り返し（`serialize.rs:323-331`）の中で、`"` と `\` の前に `\` を足すことに加えて、制御文字を置き換える。
  そのため、名前の中の `\` という文字は `\\` になり、置き換えた制御文字の `\u00xx` とは区別できる。
- 仕様書 `docs/specifications/shaping.md` の「直列化」の節に、制御文字の置き換えと、この点で HarfBuzz と違うことを書く。
- 採択したら、[ADR 0020](0020-shaping-foundation.md) のステータスの変更の配列に、`hb-shape` と同じ出力とする決まりのうち制御文字を含むグリフ名の部分を、この ADR が変えたことを足す。
- この違いを、直列化の適合テストの意図した違いとして扱う。
  制御文字を含むグリフ名を、HarfBuzz との突き合わせの入力から除くか、期待値を置き換える。

## 実装しないこと

- テキストの区切り（`|`、`=`、`+`、`@`、`#`、`[`、`]`）をエスケープすること。
  HarfBuzz も注釈で後回しにしており、制御文字ではないので端末を操作しない。
- `\` をテキストの直列化でエスケープすること。
  制御文字の無い名前の出力を、HarfBuzz と同じに保つためである。
- UTF-8 として正しくないバイト列を書き換えること。
  JSON の文字列としては正しくないが、端末の制御には C1 の制御文字の 2 バイトだけを置き換えれば足りる。
- 読み込み（`deserialize_glyphs`、`glyph_from_string`）で `\u00xx` を戻すこと。
  区切りを含む名前と同じく、制御文字を含む名前は読み戻せない。
- `sofel info` や `sofel validate` など、すでにエスケープしている出力を変えること。
- `glyph_to_string` と、それに当たる C の ABI の `sofel_font_glyph_to_string`（`crates/sofel-capi/src/shape.rs:1715-1725`）を変えること。
  これらは HarfBuzz の `hb_font_glyph_to_string` に当たり、名前のバイト列をそのまま返す。
  置き換えは、直列化の出力にだけ行う。

## 不変条件

- I1: 直列化の出力には、グリフ名に由来する制御文字が無い。
- I2: 制御文字を含まないグリフ名の直列化の出力は、この ADR の前と同じで、HarfBuzz と同じである。
- I3: グリフの列の全体を JSON で直列化した出力は、UTF-8 として正しいグリフ名だけのとき、JSON として正しい。
- I4: 制御文字を含むグリフ名の直列化の出力は、HarfBuzz の出力の制御文字を `\u00xx` に置き換えたものと同じである。

境界の入力は次のとおりである。
期待は、テキストの直列化に書くグリフ名である。
JSON では、これに `"` と `\` のエスケープを足したものになる。

| 入力（グリフ名） | 期待 | 不変条件 |
| --- | --- | --- |
| `a`（制御文字の無い名前） | 今と同じ | I2, I3 |
| `a"b\c` | 今と同じ（JSON は `a\"b\\c`） | I2, I3 |
| `x\|y` | 今と同じ | I2 |
| `\u001b` という 6 文字 | テキストは今と同じ。JSON は `\\u001b` | I2, I3 |
| 0x01 の 1 バイト | `\u0001` | I1, I3, I4 |
| 0x1F と 0x20 | `\u001f` の後に空白 | I1, I3, I4 |
| 0x7E と 0x7F | `~\u007f` | I1, I3, I4 |
| `C2 80`、`C2 9F`、`C2 A0` | `\u0080\u009f` の後に `C2 A0` | I1, I3, I4 |
| `ESC ] 0 ; PWNED BEL ESC [ 31m red LF line2` | `\u001b]0;PWNED\u0007\u001b[31mred\u000aline2` | I1, I3, I4 |
| 127 バイト目が 0x1B の名前 | 127 バイトで切り、`\u001b` で終わる | I1, I4 |
| 127 バイト目が `C2` で、128 バイト目が `80` の名前 | 127 バイトで切り、`C2` のまま終わる | I2, I4 |
| 名前の無いグリフ | `gid<n>` | I2 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-shape -p sofel-cli` で通る。
- A2: 直列化とシェーピングの適合テスト（`crates/sofel-conformance/tests/harfbuzz_serialize.rs`、`harfbuzz_shape.rs`、`harfbuzz_shape_dump.rs`）が、制御文字を含むグリフ名を除いて今と同じく通る。

## テスト設計

- 入力の名前は、`SerializeFont` をテストの中で実装して与える。
  CLI のテストの入力のフォントは、post 2.0 のグリフ名を書き換えてテストの中で作る。
- `adr0183_i1_i4_control_characters_are_escaped`（sofel-shape）：境界の表の制御文字を含む行を、テキストと JSON の両方で確かめる。
- `adr0183_i2_names_without_control_characters_are_unchanged`（sofel-shape）：制御文字の無い名前と `gid<n>` が今と同じ出力になることを確かめる。
- `adr0183_i3_json_output_parses`（sofel-cli）：`sofel shape --output-format=json` の出力を JSON として読めることを、制御文字を含む名前のフォントで確かめる。
  JSON を読む部分は、テストの中で `crates/sofel-cli/src/json.rs` の書き方と対になる最小の読み手を書くか、既存のテストの読み手を使う。
- I2 の HarfBuzz との一致は、A2 の適合テストで確かめる。

## トレードオフ

- 制御文字を含むグリフ名では、`hb-shape` と出力が違う。
  [ADR 0020](0020-shaping-foundation.md) の、CLI を `hb-shape` と同じ出力にする決まりから、この点だけ外れる。
- 制御文字を含む名前を `glyph_from_string` で読み戻せない。
  今も区切りを含む名前は読み戻せないので、読み戻せない名前の種類が増えるだけである。
- テキストの出力で、`\u001b` という 6 文字の名前と、ESC を含む名前を区別できない。
  テキストの直列化は `\` をエスケープしないので、区別には JSON の出力を使う。

## 参考文献

- [docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- HarfBuzz 3df40d9b: `src/hb-buffer-serialize.cc`、`src/hb-ot-post-table.hh`
- ECMA-48, Control Functions for Coded Character Sets（C0 と C1 の制御文字）
- RFC 8259, The JavaScript Object Notation (JSON) Data Interchange Format（7 節、文字列の制御文字）
- [ADR 0005](0005-conformance-tests.md)、[ADR 0020](0020-shaping-foundation.md)
