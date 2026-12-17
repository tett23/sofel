# ADR 0166: TrueType の tricky の判定を、確保せずに、輪郭のビューを作るときに一度だけ行う

Status: superseded [{"part":"実装すること","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"supplement","note":"Outlines::new での先行判定をやめ、初回使用時に原子変数へ一度だけ記憶する"},{"part":"実装しないこと","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"replace","note":"内部可変性によるキャッシュを禁止しない"},{"part":"受けいれ条件 A2","by":["docs/adr/0240-defer-truetype-trickiness-out-of-outlines-new.md"],"kind":"replace","note":"Outlines::new に退行が無いことを遅延判定で満たす"}]

## 文脈

2026-12-06 の計測で、TrueType の tricky の判定が、単体の混在条件の CPU の11.0%、文字列の混在条件の CPU の10.3%を占めた。
判定はフェイスで決まるのに、グリフごとに `name` の表を走査し、確保もしている。
FreeType は、フェイスの初期化で一度だけ判定し、フラグに持つ。

この ADR は、判定を確保せずに行い、輪郭のビュー `Outlines` を作るときに一度だけ求めて持つことを決める。

## 調査した事項

調べたのは main の `1be40c00`（2026-12-07）と、[多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md) である。

- 計測の値は、[単体の描画の報告](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-single-char.md)の `:72`（11.0%）と、[ヒープ確保と CPU の報告](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)の `:64`（文字列の混在条件で10.3%）にある。
- `tt_policy::tricky`（`crates/sofel-outline/src/tt_policy.rs:125`）は、`ascii_name`（`:68`）で `name` の全レコードを線形に走査し、`Vec<u8>` に集める。
- 判定の入力は、OS/2 の `fsSelection` の bit 8、family の名前、`cvt `、`fpgm`、`prep` の長さとチェックサムで、どれもフェイスで決まり、位置とサイズによらない。
- 判定は、ネイティブのヒンティングの準備（`crates/sofel-outline/src/tt_hint.rs:633`）と、自動ヒンタの入口（`crates/sofel-outline/src/autofit/mod.rs:837`）で、グリフごとに走る。
  tricky なフォントでは、自動ヒンタの入口で判定した後にネイティブの準備へ進むので、グリフごとに2回走る。
- 輪郭のビュー `Outlines`（`crates/sofel-outline/src/lib.rs:568`）は、`Outlines::new`（`:578`）で作り、呼び出し側がグリフをまたいで持つ不変の値である。
- FreeType は、`tt_face_init` で `tt_check_trickyness` を一度だけ実行し、`FT_FACE_FLAG_TRICKY` に持つ（`src/truetype/ttobjs.c:716-719`、`:541-567`）。
- [ADR 0003](0003-crate-layers.md) は、値を不変とし、重い前処理はそれを使う値を作るときに行うと決めている（`docs/adr/0003-crate-layers.md:75-77`）。

## 実装すること

- `ascii_name` は `Vec` を作らず、`name` のレコードの文字列をその場で比べる。
- `Outlines::new` で、glyf の輪郭を持つフォントだけ、tricky の判定を一度だけ行い、`Outlines` に持つ。
- ネイティブのヒンティングの準備と自動ヒンタの入口は、`Outlines` が持つ値を使い、判定し直さない。

## 実装しないこと

- 判定の規則（名前の一覧、署名の一覧）を変えること。
- 内部可変性によるキャッシュ。

## 不変条件

- I1: 各フェイスで、新しい判定の結果は、今の `tt_policy::tricky` の結果に等しい。
- I2: tricky の判定を使うヒンティングの出力は、変更の前の出力に等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| FreeType の tricky の一覧にある名前のフォント（WWS の有無の両方） | 今と同じ判定 | I1 |
| 名前の接頭辞（6文字の大文字と `+`）を持つフォント | 今と同じ判定 | I1 |
| 署名の一覧に長さが合い、チェックサムが合うものと合わないもの | 今と同じ判定 | I1 |
| `name` の無いフォントと、glyf の無いフォント | 今と同じ判定 | I1 |
| tricky なフォントを、ネイティブと自動ヒンタで描く | 今と同じ出力 | I2 |

## 受けいれ条件

- A1: `adr0064_i1_tricky_family_selection_matches_freetype`（`crates/sofel-conformance/tests/hint_selection.rs:850`）と、ヒンティングの適合テストが通る。
- A2: 同じランナーで変更の前後を交互に測り、ネイティブのヒンティングと自動ヒンティングの単体描画が短くなる。`Outlines::new` と輪郭だけの描画に、繰り返しの揺れを超える退行が無い。

## テスト設計

- I1：手で組んだフォントと既存のテストのフォントで、新しい判定と今の判定を比べるテスト（`adr0166_i1_...`）。
- I2：ヒンティングの適合テストで確かめる。

- A2：`bench/` に、ネイティブのヒンティングの単体描画の項目を足す（今は無い）。変更の前、後、後、前の順に同じランナーで測る。

## トレードオフ

- glyf のフォントの `Outlines::new` で、`name` の表の走査が一度増える。ヒンティングをしない呼び出し側にも、この費用がかかる。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)
- [多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md)、[単体の描画の報告](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-single-char.md)、[ヒープ確保と CPU の報告](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)
- FreeType 2.15.0 `src/truetype/ttobjs.c`
