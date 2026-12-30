# ADR 0304: 自動ヒンティングの点と区間と辺を縮小する隔離試行

Status: proposed

## 文脈

root [ADR 0301](0301-experiment-autofit-compact-points.md) は自動ヒンティングの点表現だけを縮小する H1 の再計測を定める。しかし先行コミット `f904f055` は H1 と、`Segment`、`Edge`、`Span` を縮小する H2 を一つのコミットへ含めた。現存するコミットから H1 だけをそのまま適用できないため、先行実装を変えずに検証する比較は H1+H2 として区別する。

## 調査した事項

固定ベース `675e3109` の `autofit` は `f904f055^` と同一である。`f904f055` は `cjk.rs`、`hints.rs`、`latin.rs`、`mod.rs`、`tests.rs` の五ファイルを変更し、点と区間と辺の表現、座標の読み書き、区間比較と青ゾーン処理を含む。先行記録では H1 が変更前比 0.78〜0.92、H2 が H1 後比で 18 項目の幾何平均 0.951 と報告されたが、対応する元 TSV は現存せず再現は未確認である。

## 実装すること

固定ベース `675e3109` の隔離コピーへ、`f904f055` の `autofit` 五ファイルだけを適用する。比較ハーネスはベースの `bench/src/paired.rs` を保つ。H1+H2 版と未変更版に同一の全点診断を加え、同じフォントとモードの出力を照合する。結果は H1 単独の効果として扱わない。

## 実装しないこと

TrueType バイトコードの N1/N2、ラスタの R1、root [ADR 0258](0258-flat-hint-ir-and-zero-alloc-autofit.md) の IR 化、結果キャッシュは対象外とする。

## 不変条件

- I1: H1+H2 前後で各グリフの全輪郭点、タグ、進行幅、およびエラー種別が一致する。
- I2: normal と light の FreeType 対応照合は、変更前後で同じ結果となる。
- I3: キャッシュを再利用したグリフ列でも、先行グリフの状態が次の結果に漏れない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空輪郭、単一点、複合グリフ | 点、タグ、進行幅、エラーが一致する | I1 |
| 同一フォントの全グリフを normal と light で処理 | 旧版と FreeType との照合結果が変わらない | I1, I2 |
| 異なる大きさのグリフを同一 Scratch で連続処理 | 状態が混じらない | I1, I3 |

## 受けいれ条件

- A1: `sofel-outline` および自動ヒンティングの既存適合テストが通る。
- A2: 固定九フォント、normal/light の全グリフについて I1 の値を出力し、前後の SHA-256 が一致する。
- A3: 自動ヒンティング 18 項目の paired サイクル数と FreeType 比を同一条件で前後比較する。
- A4: 代表的な normal/light の CPU プロファイルを前後で採り、生ログを保存する。

## テスト設計

`root_adr0304_i1_i3_all_autofit_points_match` として、固定九フォントの全グリフを normal/light で処理し、点、タグ、進行幅、エラーの順に書き出して SHA-256 を前後照合する。`--once --filter 'autohint 16px'` で FreeType の集計結果との照合も実行する。paired ベンチは同じ静的 C ライブラリを参照し、CPU プロファイルは固定 Roboto の normal/light を対象とする。

## トレードオフ

この試行では H1 と H2 の寄与を分離できない。採否は全出力一致と今回の実測で決め、H1 単独の評価は root [ADR 0301](0301-experiment-autofit-compact-points.md) の別試行に残す。

## 参考文献

- [先行 H1/H2 記録](../research/2026-12-30-hb-ft-2x/prior/raster.md)
- [固定ベースライン](../research/2026-12-30-hb-ft-2x/raw/baseline.tsv)
- [現行実装](../../crates/sofel-outline/src/autofit/hints.rs)
- `f904f055`（`poc/2x-raster`、自動ヒンティング変更）
