# FreeType 互換 gvar の整数 delta 乗算を比較する

[root ADR 0340](../adr/0340-experiment-gvar-ft-integer-delta-product.md) の試行では、root [ADR 0264](../adr/0264-experiment-gvar-ft-original-points.md) の対照から `apply_ft` の４箇所を整数積へ置き換えた。固定 2 フォントで輪郭は一致したが、自前サイクル数の中央値は変更対象の 4 項目すべてで増えた。今回の最適化は採用を見送った。

## 出力照合

gvar の 13 テストには、全 65,536 種類の delta と符号・飽和境界を含む 14 種類の scalar の比較を含む。gvar の確保回数の検査 1 件、公開 API の予算の検査 2 件も通過した。Roboto Flex と Source Serif の全 glyph を対象に、wght 350、500、700、unscaled と 48 ppem で draw コマンドと load の点・タグ・輪郭終点・cbox を照合した。対照と試行の出力は各 28,536 行で SHA-256 が一致した。この全出力比較は sofel 内の前後比較で、外部参照側と同等の出力を証明するものではない。

- [単独差分](../research/2026-12-30-hb-ft-2x/gvar-ft-integer-delta-trial.patch)・[点とコマンドの比較プログラム](../research/2026-12-30-hb-ft-2x/gvar-ft-integer-delta-point-check.rs)
- [gvar テスト](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-tests.log)・[確保回数と予算のテスト](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-allocation.log)・[全出力の照合](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-exact-preflight.log)

## ベンチマーク

fat LTO、1 codegen unit の対照と試行で、各 6 項目を 3 組、対照→試行、試行→対照、対照→試行の順に測った。1 項目の予算は 150 ms。いずれも wght 500。各組の比の中央値を示す。

| フォント | 輪郭 | サイクル数の試行/対照 | 命令数の試行/対照 |
| --- | --- | ---: | ---: |
| Roboto Flex | unscaled | 1.004 | 1.007 |
| Roboto Flex | 48 ppem | 1.017 | 1.007 |
| Source Serif | unscaled | 1.014 | 1.013 |
| Source Serif | 48 ppem | 1.019 | 1.013 |
| Adobe VF Prototype | unscaled | 1.000 | 1.000 |
| Adobe VF Prototype | 48 ppem | 0.996 | 1.000 |

CFF2 の Adobe VF Prototype は変更の対象外。ホストの 1 分負荷平均は 362.72～365.62 で、別試行の計測と一部重なった。変更対象の 4 項目とも命令数が増え、3 項目は全組で自前サイクル数が増えた。外部参照との比も集計に掲載したが、全出力同等の 2 倍速の判定には使わない。

- [実行スクリプト](../research/2026-12-30-hb-ft-2x/run-gvar-ft-integer-delta.zsh)・[バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-binaries.sha256)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-load.log)・[集計](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-summary.tsv)
- 対照の [1 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-control-1.tsv)・[2 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-control-2.tsv)・[3 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-control-3.tsv)
- 試行の [1 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-trial-1.tsv)・[2 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-trial-2.tsv)・[3 組目](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-trial-3.tsv)

## CPU プロファイル

Roboto Flex の 48 ppem 輪郭を測る sofel 側だけを macOS の `sample` で各 4 秒、1 ms 間隔で採取した。`apply_ft` がトップスタックに現れた割合は対照 846/2,514（33.7%）、試行 966/2,645（36.5%）。`GlyphVariationData::from_offsets` は 631/2,514（25.1%）、588/2,645（22.2%）だった。標本から整数乗算の指示単位の費用は分離できない。

- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-control-profile.txt)・[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/gvar-ft-integer-delta-trial-profile.txt)
