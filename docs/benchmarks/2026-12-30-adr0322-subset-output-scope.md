# root [ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md): サブセット出力ハッシュの計時範囲（未コミットの記録）

## 条件と正しさ

固定 `675e3109` と [root ADR 0315 の共通 helper・bench](../research/2026-12-30-hb-ft-2x/subset-table-bulk-0315.md)を両側に適用し、試行側だけ `c8bb480b..6b73da8f` のサブセット16ファイルを変更した。
提案した root [ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md) は `docs/adr/0322-experiment-subset-output-hash-outside-timing.md` にある。
両版には同じ[出力スコープ差分](../research/2026-12-30-hb-ft-2x/subset-output-scope-common.patch)を適用した。
固定実行体は fat LTO、1 codegen unit、`-j2 --offline --bin sofel-bench` でビルドし、対照464秒、試行391秒だった。
SHA-256 は対照 `56c3802a37e9ed08aa9f587434e0eee5880915295323016575dc36e8dae2edf7`、試行 `df479a26a187fb4323b7532624bf32ae17ede28607f26e37125e979014cf91dd` だった。

計時外の `SOFEL_0322_NO_HASH=1 SOFEL_0322_DUMP_DIR=... --once --filter 'subset (|subset prepared |subset unicode range |preprocess'` は両版で exit 0 だった。
実サブセット72項目の出力は両版とも Rust と HB 各72件を保存し、各項目で対照 Rust/HB、試行 Rust/HB、対照/試行 Rust、対照/試行 HB の全バイト288比較に相違は0件だった。
長さ0の実出力は0件で、双方の stderr は84行ずつでバイト一致した。
[全バイト照合](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-byte-comparison.tsv)と[実行ログ](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-verify-driver.log)を保存した。

## 計測範囲

旧モードは Rust/HB とも出力生成後に全バイト FNV-1a を計時内で計算する。
別モードは両側とも出力を生成し、長さを消費してから解放するが、全バイト FNV-1a は行わない。
両モードの項目名、flags、入力、C 参照と計測ハーネスは同じである。
従来の [root ADR 0315 の FNV 込み性能](2026-12-30-adr0315-subset-table-bulk.md)は別の既存基準として保持する。
同記録の実出力72項目の試行/対照 cycles 0.687221に対し、この試行の FNV 既定モードは0.681836だった。

## 性能

`zsh /private/tmp/sofel-0322-paired.zsh` で、FNV/長さの各モードについて対照と試行を3プロセスずつ交互に測った。
各項目の予算は `SOFEL_PAIRED_MS=150` で、12 TSVは各75行だった。
同じ番号の試行/対照比3個の中央値を項目ごとに取り、幾何平均を求めた。
別試行0327のビルドが並行したため、elapsed は負荷の影響を受け得る。

| 計測範囲 | 項目 | 試行/対照 elapsed | cycles | instructions | HB比 対照→試行 | HB比≤0.5 試行 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| FNV、実出力 | 72 | 0.778229 | 0.681836 | 0.604035 | 0.962025→0.662757 | 13/72 |
| 長さ、実出力 | 72 | 0.669883 | 0.593683 | 0.565305 | 0.972488→0.573729 | 29/72 |
| FNV、preprocess | 3 | 1.285642 | 1.098467 | 1.065176 | 0.208021→0.221901 | 2/3 |
| 長さ、preprocess | 3 | 1.268196 | 1.080417 | 1.066710 | 0.209760→0.215628 | 2/3 |

長さモードの29/72は3反復比の中央値による件数で、3回すべて0.50以下は28/72だった。
長さ/FNV の cycles 比は自前対照0.794950、自前試行0.695450、HB対照0.784166、HB試行0.802402だった。
[FNV項目別](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-fnv-summary.tsv)、[長さ項目別](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-len-summary.tsv)、[群別比較](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-route-summary.tsv)と[範囲差](../research/2026-12-30-hb-ft-2x/raw/subset-output-scope-hash-cost-summary.tsv)を保存した。

## CPU sample と限界

対照・試行の両モードを `--filter 'subset unicode range 10000'` と `SOFEL_SHARD=1/4` で Mplus1p compact 一項目に絞り、`SOFEL_ONLY=1`、`SOFEL_PAIRED_MS=30000` で起動した。
起動3秒後から5秒/1ms間隔で各プロセスを sample し、その後停止したため、profile 用の paired TSV はない。
参照側の反復は省いたが、HB preprocess など事前準備は測定入口より前に実行され得る。
FNV対照3,191標本では `ours_prepared` の FNV 行が top-of-stack 995標本、FNV試行3,122標本では1,726標本だった。
長さ対照3,652標本は `GlyfAccel::glyph` 997、`parse_simple` 835、長さ試行3,681標本は `raw_add_vec` 354、`memmove` 285が上位だった。
[4本の profile](../research/2026-12-30-hb-ft-2x/subset-output-scope-0322.md#性能と-cpu-sample)と条件・失敗・再現手順は[調査記録](../research/2026-12-30-hb-ft-2x/subset-output-scope-0322.md)に保存した。

全バイトが一致した72項目でも、長さモードの HB 比の幾何平均は0.573729で、全項目の2倍達成は確認できなかった。
この試行は出力ハッシュの計測範囲を変更したもので、サブセット本体は root [ADR 0315](../adr/0315-experiment-subset-table-bulk-copy.md) の対照・試行のままである。
