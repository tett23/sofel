# ADR 0167: 自動ヒンタのフェイスの情報と作業領域を、作業領域の値で再利用する

Status: accepted-pending

## 文脈

2026-12-06 の計測で、自動ヒンティングは FreeType より遅かった（30.427 µs/ch 対 24.369 µs/ch）。
自動ヒンタは、グリフごとにフェイスの情報を作りなおし、メトリクスを複製し、座標の配列を確保している。
FreeType は、フェイスの情報を一度だけ作って持ち、グリフの解析は固定長の構造で行う。

この ADR は、自動ヒンタのフェイスの情報と作業領域を、呼び出し側が持つ `AutoHintCache` に持ち、グリフをまたいで再利用することを決める。

## 調査した事項

調べたのは main の `1be40c00`（2026-12-07）と、[多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md) である。

- `autofit::load` は、グリフごとに `Face::new(outlines)` を呼ぶ（`crates/sofel-outline/src/autofit/mod.rs:854`）。
  `Face::new` は `unicode_subtable`（`:492`）で cmap の部分表を `Vec` に集める。
  混在の10万字の計測で、34.10 MB（54,377回）を確保した。
- フェイスの cmap を使うのは、`has_unicode`、`unicode_mappings`、`char_index` だけで、どれもスタイルのメトリクスを作るときと、スタイルの対応づけ（`:688`）の中にある。
  メトリクスを作り終えた後のグリフごとの処理では、cmap を使わない。
- `autofit::hint` は、グリフごとに `metrics.clone()`（`:911`）と、座標の `Vec<i64>`（`:962-963`）を作る。
  `LatinMetrics` は、逆引きの対応（`latin.rs:104`）と、軸ごとの幅とブルーゾーンの `Vec`（`latin.rs:90`、`:94`）を持つ。
- `load_unscaled` の `Scratch::default()`（`:596`）は、スタイルのメトリクスを作る関数（`latin.rs:139`、`:231`、`cjk.rs:107`）からだけ呼ばれる。
  一方、混在の計測では `load_unscaled` が58.66 MB を確保した（[ヒープ確保の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)）。
  メトリクスを作る回数がスタイルの数だけで済んでいるかは、確かめていない。
- 拡大縮小したメトリクスは、スタイル、ppem、ターゲットのほか、設定の `increase_x_height` にも依る（`mod.rs:886-909`）。
- `AutoHintCache`（`:197-206`）は、グリフのスタイル、遅延して作るスタイルのメトリクス、再利用する `hints: GlyphHints`、シェーピングのデータを持つ。
  寿命の引数を持たないので、フォントのバイト列を借りる値は持てない。
- FreeType は、`af_face_globals_new` でフェイスの情報を一度だけ作り（`src/autofit/afglobal.c:331-393`）、グリフの解析の構造は固定長の配列を持つ（`src/autofit/afhints.h:311-375`）。

## 実装すること

- `Face::new` は cmap の部分表を読まない（`mod.rs:522` の `unicode_subtable` を外す）。
  cmap を使う関数（`has_unicode`、`unicode_mappings`、`char_index`）は、呼ばれたときに部分表を読む。
  これらはスタイルのメトリクスを作るときと、スタイルの対応づけのときだけ呼ばれるので、グリフごとの処理では cmap を読まなくなる。
- 拡大縮小したメトリクスを、スタイル、ppem、ターゲット、メトリクスに効く設定（`increase_x_height` など）を鍵にした枠に `AutoHintCache` で持ち、同じ鍵のグリフでは複製しない。
  枠の数は、実装のプルリクエストで計測して決める。
- 座標の作業領域を `AutoHintCache` に持ち、`hints` と同じく使い回す。
- 実装のまえに、混在の計測で `load_unscaled` が何回呼ばれたかを数え、スタイルの数より多ければ、その原因も直す。

## 実装しないこと

- 自動ヒンタの結果を変えること。
- 固定長の配列への書きかえ（FreeType の `AF_GlyphHintsRec` の形）。作業領域の再利用で足りないと計測で分かったら、別の ADR で決める。

## 不変条件

- I1: 同じ `AutoHintCache` を持ち回して読んだ各グリフの輪郭、cbox、送り幅、誤りは、毎回新しい `AutoHintCache` で読んだ結果に等しい。
- I2: ppem、ターゲット、設定、スタイルを切り替えても、前の鍵のメトリクスを使わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 同じ ppem で、ラテン、CJK、インド系のグリフを交互に読む | 毎回新しく読んだ結果に等しい | I1 |
| ppem とターゲットを交互に変える | それぞれの単独の結果に等しい | I1, I2 |
| `increase_x_height` の違う設定を交互に使う | それぞれの単独の結果に等しい | I1, I2 |
| 枠の数を超える鍵を交互に使う | それぞれの単独の結果に等しい | I1, I2 |

## 受けいれ条件

- A1: 自動ヒンティングの適合テスト（`autohint`、`autohint_gsub`、`legacy_autohint` など）が通る。
- A2: 同じランナーで変更の前後を交互に測り、`bench/` の "autohint 16px normal/light" と、多様な文字種の自動ヒンティングが短くなる。輪郭だけの描画に、繰り返しの揺れを超える退行が無い。

## テスト設計

- I1、I2：同じ `AutoHintCache` で鍵を切り替えながら読み、毎回新しく読んだ結果と比べるテスト（`adr0167_i1_...`、`adr0167_i2_...`）。
- A2：変更の前、後、後、前の順に同じランナーで測る。

## トレードオフ

- `AutoHintCache` が、拡大縮小したメトリクスの枠と座標の作業領域の分だけ大きくなる。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0064](0064-freetype-hinting-and-render-modes.md)
- [多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md)、[ヒープ確保の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)
- FreeType 2.15.0 `src/autofit/afglobal.c`、`src/autofit/afhints.h`
