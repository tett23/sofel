# ADR 0307: 斜線の隣接セル加算を一回にまとめる試行

Status: discarded

## 文脈

直接ラスタの X 境界遷移では、直前と次の `Canvas::add` が同じ実効セルを一つ更新する。
[root ADR 0303](0303-experiment-raster-cell-update-diagnostics.md) の固定 eligible 集合では、100、1,000、10,000 字の隣接更新一致数はそれぞれ 3,004、44,655、394,805 だった。
これらは全て X 遷移で、全更新先の約 16% に当たる。
一致数だけでは分岐と flush の費用を上回るか分からないため、限定実装を対照と測る。

## 調査した事項

`Canvas::add` は `i & MASK` へ `rest`、`i.wrapping_add(1) & MASK` へ `area` を wrapping 加算する。
`walk` の X 正方向では直前の右セルと次の左セルが、負方向では直前の左セルと次の右セルが一致する。
Y 遷移は固定 corpus の診断で実効 index 一致が 0 件だったが、MASK による alias は一般にはあり得る。
根拠は `crates/sofel-raster/src/direct.rs` 53行から60行、135行から195行と `/private/tmp/sofel-0303-release-{100,1000,10000}.out` である。

## 実装すること

基準は [root ADR 0298](0298-experiment-ft-metrics-render-integration.md) の固定 source とし、[root ADR 0302](0302-experiment-raster-single-axis-walk.md) の軸特化と [root ADR 0303](0303-experiment-raster-cell-update-diagnostics.md) の診断処理を計時版へ含めない。
変更は `Canvas::walk` の各 `add` 呼出だけに限定する。
一つの walk に実効 index と値の pending 一個を置き、次の加算で同じ index を先に wrapping 加算する。
正 X では右セル、負 X では左セルを pending にし、他方を直ちに更新する。
Y の加算では pending を統合して両セルを更新し、pending を空にする。
最終セルでも pending を統合して両セルを更新し、walk の外へ持ち出さない。
実効 index が想定と異なるときは pending を元のセルへ書いてから通常の加算を行う。

## 実装しないこと

曲線分割、軸判定、除算、sweep、輪郭の反復、セルの値の計算式は変えない。
出力または glyph の cache と、別の walk への pending 持越しは加えない。

## 不変条件

- I1: sweep 前の全差分セルが基準と一致し、MASK 範囲外と wrap 先も一致する。
- I2: 四象限、X/Y 切替、終端、空と拒否時に全 glyph と行画像が基準および HB FT と一致する。
- I3: 固定 5/40/440 行の設定、計時範囲、eligible 順序、参照 C ライブラリを保つ。

| 境界 | 期待 | 不変条件 |
| --- | --- | --- |
| X 正と負、連続 X | 保留した一セルを次の実効 index に統合する | I1 |
| X から Y、Y から X | pending を空にして従来順の更新を続ける | I1 |
| MASK 境界と `usize` wrap | mask 後の index を照合する | I1 |
| 最終セル、水平、垂直、空 | pending が残らず画素が一致する | I1, I2 |

## 受けいれ条件

- A1: 合成境界と斜線の四象限で sweep 前の全差分セルを従来版と比較し、既存 60,000 random で画素と拒否を比較する。
- A2: 固定 eligible 5/40/440 行の全 shape、位置、flags、画素を対照および HB FT と比較する。
- A3: 同じ C ライブラリとビルド設定で対照と試行の時間、cycles、instructions を両方 3 プロセス以上採り、各 warm を 5 回以上測る。
- A4: 通常版の CPU sample と命令位置を比較し、退行も記録する。

## テスト設計

`root_adr0307_i1_adjacent_cells` と `root_adr0307_full_difference_cells` で正負 X、Y への切替、最終セル、MASK 境界の全セルを従来版と比較する。
既存の `random_outlines_match_the_pen` で 60,000 random の画像と拒否を比較し、paired harness で固定 5/40/440 行を比較する。
同条件の対比較ログに 3 プロセス分の run 数と side を保存する。

## トレードオフ

一セルの store を省けても、pending の分岐と最終 flush が増える。
診断で一致数が多くても、測定で利益が無い条件は reject し、research に残す。

## 参考文献

- [root ADR 0298](0298-experiment-ft-metrics-render-integration.md)
- [root ADR 0303](0303-experiment-raster-cell-update-diagnostics.md)
- `crates/sofel-raster/src/direct.rs` 53行から60行、135行から195行。
- `/private/tmp/sofel-0303-release-{100,1000,10000}.out`。
