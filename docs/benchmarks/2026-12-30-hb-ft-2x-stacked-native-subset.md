# ラスタ・ヒンティング・サブセットを統合したビルドの固定比較

root [ADR 0325](../adr/0325-experiment-stacked-native-and-subset.md) では、直接ラスタと compact autofit を適用した root [ADR 0309](../adr/0309-experiment-combined-freetype-compatible-render.md) の試行版を対照とした。試行側に公開 Object API を維持してサブセットを高速化した root [ADR 0315](../adr/0315-experiment-subset-table-bulk-copy.md) の差分と、TrueType の縦 phantom と空命令の処理を減らした root [ADR 0314](../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md)・0320 の差分を重ねた。対照と試行は同じ serializer helper、ベンチマーク、HarfBuzz・FreeType 2.15.0 静的ライブラリを使った。Apple M1 Max、macOS 27.0、rustc 1.100.1、fat LTO、1 codegen unit の release ビルドで比較した。

両版の `--once` は終了コード 0 で、stderr 425 行と stdout がバイト一致した。サブセット実出力 72 件と、前処理を区別する空 marker 3 件が前後でバイト一致した。5 フォントの 7,749 glyph について Normal・Light の 15,498 件の点座標、生タグ、輪郭終点、送り幅が FreeType v40 に全件一致した。固定 387 項目の比較には以前と同じ条件と比較列を使い、追加した native 条件を別に集計した。既存の `Compare::No` 項目の対参照出力同等性は、`--once` の一致だけで判定しない。

## 性能

対照と試行を各 3 プロセスで交互に測り、第2組では順番を反転した。固定 387 項目のうち HB 比較が 253、FT 比較が 157 あり、同じ項目から両方を測る場合もある。サブセットの固定比較は従来どおり FNV-1a を含む。通常のサイクル数には、対応するプロセス比の中央値と全項目の幾何平均を使った。開始時の負荷平均は 355〜432 で、その間に別の試行のビルドと短い検証が進んだ。

| 対象 | 項目 | 自前 cycles 試行／対照 | 自前 instructions 試行／対照 | 対照の参照比 | 試行の参照比 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 固定全項目 | 387 | 0.924 | 0.900 | HB 0.715、FT 0.646 | HB 0.642、FT 0.641 |
| 直接ラスタ群 | 39 | 0.997 | 0.996 | FT 0.530 | FT 0.526 |
| autofit 群 | 18 | 1.002 | 0.997 | FT 0.928 | FT 0.926 |
| サブセット実出力 | 72 | 0.696 | 0.604 | HB 0.963 | HB 0.666 |
| サブセット前処理 | 3 | 1.079 | 1.066 | HB 0.208 | HB 0.223 |
| native warm | 10 | 0.501 | 0.500 | FT 2.270 | FT 1.130 |
| native cold face | 10 | 0.866 | 0.865 | FT 0.565 | FT 0.484 |

固定全項目の自前サイクル数は幾何平均で 7.6% 減った。中央値で参照の 0.50 以下だったのは HB が 54→66/253、FT が 41→43/157。3 回すべて 0.50 以下だったのは HB が 53→65/253、FT が 41→42/157 だった。native cold face では 3 回すべて 0.50 以下が 4→8/10、warm は 0/10。Roboto の前処理は 28.9% 後退した。ラスタと autofit のコストは対照と近い。サブセットと native の速度差が同じビルドでも確認できた。

## 記録

- [全項目の集計](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-summary.txt)、[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-host-load.log)、[計測スクリプト](../research/2026-12-30-hb-ft-2x/run-stacked-native-subset.zsh)
- [サブセット出力照合](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-output-check.tsv)、[native の出力照合](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-trial-native.err)、[ビルドと SHA-256](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-build-driver.log)

## CPU プロファイル

別の sofel-only プロセスで各 4 秒、1 ms 間隔で採取した。ラスタは最初の 48 px 条件、サブセットは Source Han Sans の 10,000 文字、native は Roboto の warm Normal。計時が終わる前に採取用プロセスを止めたため、sample 自体の paired TSV はない。

ラスタでは前後とも `Canvas::cubic`、CFF の `interpret` とトークン読み込みが上位だった。サブセットでは `ours_prepared` が対照 855/2,620、試行 1,282/2,609 標本で最多だった。この経路は出力 FNV-1a も含む。native では対照で上位だった縦送りの参照と `finish_hint_with_work` が試行側の上位から外れ、`Points::next`、`load_simple` と `parse_simple` が残った。

- ラスタの [対照](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-control-raster-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-trial-raster-profile.txt)
- サブセットの [対照](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-control-subset-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-trial-subset-profile.txt)
- native の [対照](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-control-native-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-trial-native-profile.txt)
