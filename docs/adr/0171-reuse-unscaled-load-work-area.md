# ADR 0171: 自動ヒンタのメトリクスを作るときに、未拡大の輪郭の作業領域を使い回す

Status: accepted-pending

## 文脈

自動ヒンタは、スタイルのメトリクスを作るときに、標準幅とブルーゾーンのためのグリフを拡大縮小せずに読む。
読むグリフは FreeType と同じだが、sofel は一回読むごとに作業領域を新しく作り、読んだ輪郭を別の配列に写している。
2026-12-07 の計測では、この読み込みの下の確保が、計測の条件 `sofel_hint_auto` の確保の回数の6割を占めた。

この ADR は、メトリクスを作るあいだ、未拡大の輪郭の作業領域を一つだけ持って使い回すことを決める。
メトリクスを作る回数そのものを減らすことは、[ADR 0172](0172-autohint-cache-for-property-loads.md) が扱う。

## 調査した事項

調べたのは main の `201f81d4`（2026-12-08）と、[多様な文字種の描画の調査の 2026-12-07 の計測](../research/2026-12-06-diverse-char-rendering/2026-12-07-a78d9fd0/report-comparison-with-2026-12-06.md) である。

- `Face::load_unscaled`（`crates/sofel-outline/src/autofit/mod.rs:657`）は、呼ぶたびに `Scratch::default()` を作って輪郭を読み（`:658-659`）、`Unscaled::from_scratch`（`:496-503`）で x、y、タグ、輪郭の終わりを4本の `Vec` に写す。
- `load_unscaled` を呼ぶのは、次の三か所だけである。
  - すべての書記体系の標準幅を求める `latin::init_widths`（`crates/sofel-outline/src/autofit/latin.rs:139`。CJK とインド系も `crates/sofel-outline/src/autofit/cjk.rs:179` から呼ぶ）。
  - ラテンのブルーゾーン（`latin.rs:231`）。
  - CJK とインド系のブルーゾーン（`cjk.rs:107`）。

  どの呼び出しも、読んだ輪郭を次のグリフを読む前に使い終える。
- FreeType は、標準幅で1つのグリフを（`src/autofit/aflatin.c:152`）、ブルーゾーンでブルー文字列の各文字のグリフを（`aflatin.c:487`）、同じグリフのスロットに読み直す（`37515cf5`）。
  sofel の三か所も、同じグリフを同じ順に読む。
- メトリクスは、`AutoHintCache` とスタイルにつき一度だけ作る（`mod.rs:814-845` の `style_metrics`）。
  そのため、キャッシュを使い回す読み込みでは、読む回数を減らす余地は無く、減らせるのは一回あたりの確保である。
- 2026-12-07 の計測の確保の記録で、呼び出しの積み重ねに `load_unscaled` を含む確保を足し合わせると、次のとおりだった。
  足し合わせは、`docs/research/2026-12-06-diverse-char-rendering/2026-12-07-a78d9fd0/profiles/rust_alloc_sofel_*.txt` の `load_unscaled` を含む行の `count` と `bytes` を `awk` で合計した。
  全体の値は、同じファイルの `ALLOC_TOTAL` の行である。

| 計測の条件 | `load_unscaled` の下の確保 | 条件の全体の確保 |
| --- | --- | --- |
| `sofel_hint_auto` | 472,682回、137.69 MB | 757,133回、202.02 MB |
| `sofel_mixed_cached` | 364,825回、131.44 MB | 911,408回、554.48 MB |

- 同じ記録では、`load_unscaled` の下の確保の多くは、`Scratch` の `Vec` を伸ばす確保（`load_glyph` の下の `grow_one`）だった。
- `AutoHintCache` は、グリフの座標の作業領域 `coords` をすでに持ち、使い回している（`mod.rs:217`、`:1011`、`:1131`。[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)）。

## 実装すること

- `AutoHintCache` に、未拡大の輪郭の作業領域を持たせる。
  作業領域は、輪郭を読む `Scratch` と、x、y、タグ、輪郭の終わりの4本の `Vec` からなる。
- `load_unscaled` は、作業領域を借りて、`Vec` を空にしてから読んだ輪郭を書き、作業領域の中の輪郭への参照を返す。
  新しい `Vec` は作らない。
- ラテン、CJK、インド系のメトリクスを作る関数は、作業領域を引数に受け取り、各グリフの輪郭を使い終えてから次のグリフを読む。
- [ADR 0100](0100-common-face-api.md) の共通のフェイスから作る `AutoHintCache`（`Source::Legacy` の読み込み、`mod.rs:652`）でも、同じ作業領域を使う。

## 実装しないこと

- メトリクスを作るときに読むグリフ、回数、順を変えること。
- 自動ヒンタの結果を変えること。
- 作業領域を固定長の配列にすること。
  [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) と同じく、作業領域の使い回しで足りないと計測で分かったら、別の ADR で決める。

## 不変条件

- I1: どのフォントとスタイルでも、作業領域を使い回して作ったメトリクスは、呼ぶたびに新しい作業領域を渡して作ったメトリクスに等しい。
- I2: 同じ `AutoHintCache` で、どの順にスタイルのメトリクスを作っても、各スタイルのメトリクスは、新しい `AutoHintCache` でそのスタイルだけを作ったメトリクスに等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| ラテンの書記体系で、ブルーゾーンのグリフが1つも無いスタイル | 今と同じくダミーのスタイルに移る | I1 |
| 点の数が2以下のグリフを含むブルー文字列 | そのグリフを飛ばす | I1 |
| 点の多いグリフの後に点の少ないグリフを読む | 後のグリフに前の点が残らない | I1, I2 |
| ラテン、CJK のスタイルを交互に作る | それぞれ単独で作ったものに等しい | I2 |

## 受けいれ条件

- A1: `sofel-conformance` の自動ヒンタの FreeType との突き合わせが、すべてのフォントで今と同じく通る。
- A2: [多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/) の確保の計測で、`sofel_hint_auto` と `sofel_mixed_cached` の、呼び出しの積み重ねに `metrics_init` を含む確保の回数が、どちらも上の表の `load_unscaled` の下の回数の10分の1以下になる。
- A3: 同じ調査の時間の計測で、変更の前（A）と後（B）を A、B、B、A の順に測り、`sofel_hint_auto` と `sofel_mixed_cached` のすべての N で、B の2回の平均が、A の2回の大きいほうに、A の2回の差を足した値を超えない。

## テスト設計

- 参照は、呼ぶたびに新しい作業領域を作って渡す手順とする。
  メトリクスを作る関数が作業領域を引数に取るので、テストは同じ関数に新しい作業領域を渡して参照を作る。
- メトリクスの比べ方は、`LatinMetrics`、`CjkMetrics`、`StyleMetrics` に `#[cfg_attr(test, derive(PartialEq))]` を付けて、`==` で比べる。
- `crates/sofel-outline/src/autofit/tests.rs` に、`target/testdata` のラテンのフォント（Roboto-Regular）と CJK のフォントで、各スタイルのメトリクスを参照と比べる `adr0171_i1_metrics_match_fresh_work_area` を足す。
  点の多いグリフの後に点の少ないグリフを読む場合と、点の数が2以下のグリフは、Roboto-Regular のブルー文字列で起きるかを実装のときに確かめ、起きなければ同じテストで作業領域に点を残してから読む。
- 同じファイルに、ラテンと CJK のスタイルを交互に作る順で確かめる `adr0171_i2_metrics_independent_of_build_order` を足す。
- A1 は、CI の今の `sofel-conformance` のジョブで確かめる。
- A2 と A3 は、調査のハーネスで確保と時間を測り、`docs/benchmarks/` に記録する。

## トレードオフ

- `AutoHintCache` が、メトリクスを作り終えた後も、作業領域の分のメモリを持ち続ける。
  大きさは、そのキャッシュで読んだ中で最も点の多いグリフの分である。
- メトリクスを作る関数の引数が一つ増える。

## 参考文献

- FreeType `src/autofit/aflatin.c`（`af_latin_metrics_init_widths`、`af_latin_metrics_init_blues`）（`37515cf5`）
- [ADR 0100](0100-common-face-api.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)、[ADR 0172](0172-autohint-cache-for-property-loads.md)
- [多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/)
