# ADR 0368: ネイティブ CPU 指定によるベンチマークを試行する

Status: discarded

## 文脈

`sofel` の HB、FT、HB+FT に対する 2 倍速を目標とする試行では、同じ入力を同じ機械で測り、各項目で `sofel` の CPU サイクル数を比較対象の 0.50 倍以下にする。
既存の [root ADR 0006](0006-performance-measurement.md) は比較する入力と相手を定めている。
2026 年 12 月 29 日の計測記録（`poc/hb-ft-2x` の `docs/audits/2026-12-29-hb-ft-2x-baseline.md`）には、`fat` LTO と `codegen-units=1` のビルドでも未達の項目が残る。
今回は同じローカル CPU を指定したコード生成が、それらの項目を改善するか試す。

## 調査した事項

計測記録の LTO ビルドでは `CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort` が指定されている。
同記録は M1 Max の CPU サイクル数と命令数を `proc_pid_rusage` で取得し、`sofel-bench --once` で一度ずつ出力を確かめている。
`poc/hb-ft-2x` の `bench/src/paired.rs` は `SOFEL_PAIRED` で項目ごとの sofel、FT、HB の値を書き、`SOFEL_PAIRED_MS` で計測時間を指定する。
HB+FT の結合処理には、[多様な文字の計測プログラム](../research/2026-12-06-diverse-char-rendering/src/main.rs) の `run_hb_ft_string` と `run_sofel_string` がある。
同プログラムは `string_unhinted` と `string_mixed` の処理を測れるため、結合経路の比較には前者を主として使い、後者は入力と出力の整合を確かめてから解釈する。

## 実装すること

1. 同一コミット、フォント、入力、計測プログラム、比較対象のバイナリを使い、既存の `fat` LTO と `codegen-units=1` のビルドを対照として計測する。
2. 試行する `sofel` のローカルベンチマーク用バイナリに `RUSTFLAGS="-C target-cpu=native"` を追加し、対照と同じプロファイル設定で別の `--target-dir` にビルドする。
3. ビルドごとに出力照合を実行し、同じ項目をペア計測する。
4. 両ビルドについて同じホット項目のプロファイルを採取し、観測できた関数と採取できなかった項目を区別して記録する。
5. 前後のサイクル数、命令数、HB と FT に対する比を項目ごとに保存する。
6. [多様な文字の計測プログラム](../research/2026-12-06-diverse-char-rendering/src/main.rs) の `run_hb_ft_string` と `run_sofel_string` を使い、`string_unhinted` を中心に同じフォントと文字列から同じ出力までを計測する。`string_mixed` はヒンティングとカラー処理の差を調べ、ワークロードの整合が確認できた項目だけ達成判定に使う。
7. 環境、コマンド、生ログ、出力照合結果、採否を `docs/research/` に追記し、計測のスナップショットを新しい `docs/benchmarks/` のファイルに置く。

## 実装しないこと

配布用の既定ビルド設定はこの試行では変更しない。
HB と FT の個別計測を足して HB+FT の実測値とみなさない。

## 不変条件

なし。
この ADR はローカルのコンパイラ設定と計測手順を決め、ライブラリの振る舞いを変更しない。

## 受けいれ条件

- A1: 対照と試行の両ビルドで、計測対象の出力照合が成功する。
- A2: 同じ入力と比較対象について、前後の CPU サイクル数と命令数、HB または FT に対する比を保存する。
- A3: 前後で同じホット項目のプロファイル結果または採取失敗の理由を保存する。
- A4: HB+FT の 2 倍速は、`run_hb_ft_string` と `run_sofel_string` の同等ワークロードを実測し、出力照合が成功し、比が 0.50 以下のときだけ達成と記す。

## テスト設計

`A1` は両バイナリの `sofel-bench --once` を実行し、終了コードと照合対象を記録する。
`A2` は `SOFEL_PAIRED` を使って同じ項目の TSV を採り、フォント名と項目名をキーにして値を照合する。
`A3` は同じフィルタで `sample` によるプロファイルを採り、利用できないときはエラー出力を保存する。
`A4` は `string_unhinted` の入力、出力、比較対象と生ログを照らして判定する。
`string_mixed` はカラー処理とヒンティングの条件を含めて処理内容を照合する。

## トレードオフ

`target-cpu=native` の結果は測定機の CPU に固有であり、別アーキテクチャや WASI の性能を代表しない。
ビルド設定だけの試行では、未達項目のコード上の原因は解消されない可能性がある。

## 参考文献

- [root ADR 0006](0006-performance-measurement.md)
- `poc/hb-ft-2x`、`docs/audits/2026-12-29-hb-ft-2x-baseline.md`（2026-12-29、試行前の計測）
- `poc/hb-ft-2x`、`bench/src/paired.rs`（個別比較の計測）
- [多様な文字の計測プログラム](../research/2026-12-06-diverse-char-rendering/src/main.rs)
