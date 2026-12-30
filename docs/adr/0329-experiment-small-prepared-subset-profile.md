# ADR 0329: 小さい prepared サブセットの計時経路を診断する

Status: proposed

## 文脈

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) の長さモードは、計時外で Rust と HarfBuzz の出力72項目を全バイト照合した。
しかし、同じ出力範囲の試行版でも SourceSansPro-Regular の10文字 retain-gids は HB 比1.824012、SourceHanSans-Regular_subset の10文字 retain-gids は1.497845、Roboto-Regular の42 glyph retain-gids は1.250277だった。
全体の2倍に届かない小さい prepared の CFF 2件と、unprepared の glyf 1件の時間を、全フォント準備と区別して調べる。

## 調査した事項

先行コミット `d8ed17aa` の `collect_unicodes_of` は、対象の Unicode が交わる cmap 区間だけを収集する。
しかし、[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の prepared 経路では、`Prepared::new` が cmap subtable の full set を `cmap_sets` に保存し、`tables/cmap.rs::unicodes_of` は cache hit 時に走査せず返す。
したがって、その差分の単独適用が、上記 prepared ケースの高い HB 比を直接改善する根拠はまだない。

固定フォントの table directory では、SourceSansPro-Regular.otf と SourceHanSans-Regular_subset.otf に `CFF ` があり `glyf` はなく、Roboto-Regular.ttf には `glyf` があり `CFF ` はなかった。
`Prepared::new` は `cff::prepare` を保持するが、`bench/src/subset.rs::unicode_range_items` は `Prepared::new` を `b.item` の前に呼ぶ。
Roboto の42 glyph retain-gids は `subset_items` の unprepared 経路を使う。
`CFF ` のサブセット本体は `cff::subset` が `create` と `serialize` を呼ぶ。

## 実装すること

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) で固定した対照・試行の release 実行体と同じ C 参照を再利用し、`SOFEL_0322_NO_HASH=1` で全出力生成・解放を含む長さモードを使う。
既存 `Bench::wanted` の font filter と `SOFEL_SHARD` を組み合わせ、SourceSansPro、SourceHanSans、Roboto の対象を各1行に絞る再実行スクリプトを用意する。
短い paired 検査で選択した font と item を TSV で照合してから、対照・試行の同じ範囲を計時し、`SOFEL_ONLY=1` の試行版へ CPU sample を接続する。
sample の call graph を `Prepared::new` の準備、`Plan::with_prepared`、CFF の `create`/`serialize`、glyf、cmap の経路へ対応づけ、標本にない経路を推測と分ける。

## 実装しないこと

サブセット、cmap、CFF、glyf の実装はこの診断では変更しない。
未到達と分かった `collect_unicodes_of` の差分を、準備済み corpus の改善として移植しない。

## 不変条件

なし。
この ADR は既存実行体と固定 corpus の診断入口を定め、製品の振る舞いを変更しないためである。

## 受けいれ条件

- A1: 3ケースそれぞれのフィルタと shard の TSV が、期待した font と item の1行だけである。
- A2: 対照・試行の同じケースの elapsed、cycles、instructions と HB 比を保存し、5秒/1ms の CPU sample が実際に対象 item を反復したか call graph で確認する。
- A3: 診断で観測した CFF/glyf/準備経路と未到達箇所を file:line で記録し、次の最適化の根拠と未確認事項を分ける。

## テスト設計

SourceSansPro-Regular.otf は font filter と `SOFEL_SHARD=2/8`、SourceHanSans-Regular_subset.otf は font filter と `SOFEL_SHARD=2/10`、Roboto の42 glyph retain-gids は item filter と `SOFEL_SHARD=0/1` を使う。
`SOFEL_PAIRED_MS=150` の smoke で各 TSV の行数、font、item と参照側の非ゼロ測定値を確認する。
本計時は同じ3ケースを対照と試行で順序を反転して3プロセスずつ測る。
CPU sample は `SOFEL_ONLY=1`、同じ filter/shard、30秒の反復を起動してから対象のスタックを5秒採る。
取得した profile が準備段階や別 item の場合は対象の sample と見なさず、その失敗と再試行を記録する。

## トレードオフ

`SOFEL_ONLY=1` は paired 反復中の HB 計時を省くが、`HbPreprocessed::new` など起動時の準備は残る。
sample の対象は call graph で確かめ、準備を測る場合は別の計測範囲として明記する。
filter と shard は現行ベンチの項目順に依存するため、A1 の1行照合を省かない。

## 参考文献

- sofel `675e3109`、`bench/src/main.rs:181-205`、`bench/src/paired.rs:98-119`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/subset-output-scope-len-summary.tsv` と [root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md)。
- sofel `d8ed17aa`、`crates/sofel-subset/src/cmap_accel.rs:183-226, 298-370` と `crates/sofel-subset/src/tables/cmap.rs:35-52`。
- sofel `6b73da8f`、`crates/sofel-subset/src/prepared.rs:395-399, 433`、`crates/sofel-subset/src/tables/cmap.rs:40-49, 136-142`。
