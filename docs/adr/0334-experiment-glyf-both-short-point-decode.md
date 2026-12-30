# ADR 0334: glyf の X・Y がともに短い点を専用経路で読む

Status: discarded

## 文脈

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の FreeType と出力が一致するネイティブロードでも、`sofel-read::glyf::Points::next` は Roboto の warm Normal の CPU sample で上位に残る。[root ADR 0333](0333-experiment-native-glyf-run-decoder.md) の固定5フォント診断では、長さ2以上の repeat run に属する点は6,388/132,346（4.83%）にとどまり、run 一括処理は見送った。一方、X と Y の差分がともに1バイトの点は57,035/132,346（43.1%）だった。この静的な点数には、合成 glyph の構成要素をロード時に再訪する回数は含まない。

## 調査した事項

現在の `Points::next` は flag と repeat を更新し、X の `delta` を読んで `x` を飽和加算した後、Y の `delta` を読んで `y` を飽和加算する。データ不足時は iterator が `None` を返し、その直前までの内部状態はこの順序で更新される。`X_SHORT` と `Y_SHORT` の双方が立つ場合、各差分は符号 flag に従う1バイト値である。

## 実装すること

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の測定済み版を対照とし、`crates/sofel-read/src/glyf.rs` の `Points::next` に X・Y とも `SHORT` の場合だけ専用経路を加える。公開 iterator の型・入口と座標列の保持方法は変えない。X の1バイトを読み、既存の符号と飽和加算で `self.x` を更新してから、Y の1バイトを読んで `self.y` を更新する。X が不足すれば Y に進まず、Y が不足すれば更新済み X をそのまま残して `None` を返す。その他の flag と幅の組み合わせは既存の `delta` に渡す。追加の配列や、先行の SIMD・flags 展開は含めない。

## 実装しないこと

`Simple` の検証、flags の repeat 処理、座標の格納形式、ネイティブ VM、輪郭描画、FreeType 参照と benchmark の入口は変えない。`root ADR 0300` 以前の SIMD 化や flags の先行展開は再試行しない。

## アルゴリズム

flag の `X_SHORT | Y_SHORT` が両方立つ場合、`take(&mut self.xs, 1)` の結果で X を確定し、`X_SAME_OR_POSITIVE` に従って正負を付け、`saturating_add` する。その後に同じ操作を Y に行う。どちらかの `take` が失敗した場合、既存と同じ箇所で `None` を返す。片方でも `SHORT` が立たない場合は従来の X→Y の `delta` 呼出しを維持する。

## 不変条件

- I1: 全 flag 組合せで point の X/Y、on-curve、cubic と反復状態は対照と一致する。
- I2: X・Y の符号付けと `i32` の飽和は対照と一致し、X 不足、Y 不足の場合も読取・座標更新の順序が一致する。
- I3: FreeType v40 と両版が一致する固定5フォントの15,498件と、独立した新規 face の最初の glyph 30組で点座標、生タグ、輪郭終点、advance、成否が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 両 SHORT の正/負、0、repeat、on/off-curve、cubic | 点と反復状態が一致 | I1, I2 |
| X が不足、Y が不足、次回の `next` | `None` と途中状態の進み方が一致 | I1, I2 |
| i32 の上限・下限付近、片方または両方が非 SHORT | 飽和と従来経路が一致 | I1, I2 |
| 固定5フォントの normal/light と cold face | 全フィールドが参照と一致 | I3 |

## 受けいれ条件

A1 は `Points::next` の逐次点列と不足後の状態を、合成入力の対照・試行で照合し、既存 glyf/outline/native のテストを通す。A2 は両版と FreeType v40 の固定5フォント全15,498件と、5フォント×2 target×3回の fresh face の cold 30組を計時外で照合する。A3 は同じ25項目を3組交互に採り、warm、cold face、first load の ns、cycles、instructions と最大RSSを記録する。A4 は Roboto と Comfortaa の warm Normal を両版で4秒ずつ標準QoS CPU sample し、`Points::next` と呼出元の変化を見る。失敗、未達と採用見送りも research に残す。

## テスト設計

`root_adr0334_i1_i2_*` は X の読取前、X 更新後で Y が不足する場合、Y 更新後の次回、符号4通り、飽和上下限、repeat を既存 iterator と新経路で逐次比較する。対照と試行には同一の [root ADR 0319](0319-experiment-native-hint-freetype-paired.md) の benchmark と C 静的ライブラリを使い、計時前の完全照合と input manifest を保存する。

## トレードオフ

43.1%は静的な点の割合で、実際のロード回数や `Points::next` 全体の費用割合ではない。専用分岐の追加費用が、対象外の点や cold face を遅くする可能性がある。出力が一致しても cycles の改善がなければ採用しない。

## 参考文献

- [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)、[root ADR 0333](0333-experiment-native-glyf-run-decoder.md)。測定済み対照と幅の診断。
- [root ADR 0333 の診断記録](../benchmarks/2026-12-30-hb-ft-2x-native-glyf-flag-runs.md)。固定5フォントの静的点数と profile。
- `crates/sofel-read/src/glyf.rs:338–401`。`Points::next` と `delta` の読取順。
