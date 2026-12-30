# ADR 0263: 混在文字列のカラー描画で作業領域を再利用する試行

Status: discarded

## 文脈

HB+FT との結合経路の比較には、[多様な文字の計測プログラム](../research/2026-12-06-diverse-char-rendering/src/main.rs) の `run_sofel_string` と `run_hb_ft_string` を使う。
混在文字列の `run_sofel_string` はカラーグリフごとに `glyph::render_color` を呼ぶ。
この関数は呼び出しごとに `ColorScratch::default()` を作るため、連続描画時に領域を再利用できる `render_color_with` を使う案を試す。

## 調査した事項

`run_sofel_string` は `Scratch`、`Rasterizer`、`BgraImage` を文字列のループ外で作り、カラー分岐だけで `glyph::render_color` を呼んでいる。
[`render_color`](../../crates/sofel-glyph-render/src/lib.rs) は `ColorScratch::default()` を `render_color_with` に渡す。
[`ColorScratch`](../../crates/sofel-glyph-render/src/lib.rs) は `COLR` 表のアドレスと長さを検査結果のキーとし、解放済みのフォントが同じ場所に置かれた場合は `clear()` を要求する。
`run_sofel_string` は複数の `face_idx` を含む `StringRun` を一つの呼び出しで処理する。
[`run_hb_ft_string`](../research/2026-12-06-diverse-char-rendering/src/main.rs) はフォントごとの `FT_Face` と `HbFtFont` を使って結合経路を実測する。

## 実装すること

1. 試行の前に、混在文字列のカラー項目について `sample` によるプロファイルとベンチマークを採る。プロファイルの A/B は同じ固定シードの 10,000 文字を使う。
2. `run_sofel_string` の旧経路を比較できる形で保持し、試行経路では生存中の `Corpus` の `face_idx` ごとに `ColorScratch` を一つ保持して `glyph::render_color_with` へ渡す。異なるフォントの `ColorScratch` は共有せず、`Corpus` を再生成するときはキャッシュも破棄する。
3. 計測の準備と反復の位置を旧経路と揃える。各グリフの `ColorScratch` の生成や再利用の差を測定範囲に明示し、フォント別キャッシュの構築費を別途記録する。
4. 同じシード、フォント、文字列、`ppem`、描画モードで旧経路と試行経路を交互に A/B 計測し、経過時間を記録する。プロファイラと独立に採れる場合はサイクル数と命令数も記録する。
5. 両経路で `ok`、`errors`、`empty_or_fallback`、`total_pixels`、`pixel_sum` を照合する。可能な場合は各グリフの位置、寸法、BGRA 画素と最終 canvas の画素も一致させる。
6. 各シードで `run_hb_ft_string` を同じ入力で計測し、統計と画素の照合範囲を記録する。処理条件と出力が同等な項目についてのみ HB+FT 比を判定する。
7. プロファイルとベンチマークの生ログ、出力の差、採否、失敗理由を `docs/research/` に追記し、性能のスナップショットを新しい `docs/benchmarks/` のファイルに置く。

## 実装しないこと

公開 API とライブラリの描画アルゴリズムは変更しない。
カラー、ヒンティング、フォールバックの条件が異なる項目を HB+FT の達成判定に使わない。

## 不変条件

- I1: 同じフォント、グリフ、`ppem`、描画モードでは、旧経路と試行経路の成功、フォールバック、エラーの分類が一致する。
- I2: 成功したカラーグリフでは、旧経路と試行経路の位置、寸法、全 BGRA 画素が一致する。
- I3: 複数フォントを交互に描いても、フォント別の `ColorScratch` が別フォントの検査結果や画素を使わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| カラーグリフを含まない文字列 | 統計と最終 canvas が一致する | I1 |
| 一つのフォントで同じカラーグリフを繰り返す | 統計と全 BGRA 画素が一致する | I1, I2 |
| 二つのフォントのカラーグリフを交互に描く | 各フォントの統計と全 BGRA 画素が一致する | I1, I2, I3 |
| カラー描画の後にグレーのフォールバックを描く | 分類と最終 canvas が一致する | I1, I3 |

## 受けいれ条件

- A1: A/B の各バイナリで、同じ入力の `ok`、`errors`、`empty_or_fallback`、`total_pixels`、`pixel_sum` が一致する。
- A2: 画素を比較できる項目では、各グリフと最終 canvas の全画素が一致する。比較できない項目と理由を記録する。
- A3: A/B の前後プロファイル、経過時間、フォント別キャッシュの構築費を保存する。サイクル数と命令数を採れない場合は未計測と理由を明記する。
- A4: HB+FT 比は、描画とフォールバックの処理条件、入力、出力が同等な項目だけで算出する。

## テスト設計

`adr0263_i1_i2_color_scratch_matches_fresh` は同じ `StringRun` を旧経路と試行経路へ与え、分類、位置、寸法、BGRA 画素を照合する。
`adr0263_i3_color_scratch_isolated_by_face` は二つの `face_idx` を交互に使い、各経路のグリフと canvas の画素を照合する。
`A1` は同じ固定シードとサンプル数で `RunStats` の五つの値を照合する。
`A2` は比較可能な画素の範囲と、比較できなかった項目を生ログに残す。
`A3` は `--profile sofel_string_mixed_10k` と `--profile sofel_string_mixed_scratch` の同じ 10,000 文字の結果と A/B 計測を保存する。この PoC の比較関数は `Instant` の経過時間を返し、`proc_pid_rusage` のサイクル数と命令数を返さないため、追加のカウンタ計測がない限り経過時間を主指標とする。
`A4` は `run_hb_ft_string` の `ft_mode` と sofel の `WorkloadMode`、出力統計を照合する。

## トレードオフ

フォントごとの作業領域は、同時に使うフォント数に応じてメモリを増やす。
この試行はカラー描画の領域再利用だけを変えるため、文字列のシェーピングや合成の時間が支配的なら全体の改善は小さいと予想する。
経過時間は同じ機械の負荷による揺れを受けるため、差が小さいときはプロファイルと追加の計測で採否を決める。

## 参考文献

- [混在文字列の計測プログラム](../research/2026-12-06-diverse-char-rendering/src/main.rs)
- [`render_color_with` と `ColorScratch`](../../crates/sofel-glyph-render/src/lib.rs)
- [root ADR 0165](0165-reuse-color-rendering-work-area.md)
- [root ADR 0245](0245-reuse-recording-and-paint-mask-in-colr-raster.md)
