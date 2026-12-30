# TrueType ネイティブロードの flag run を調べる

root [ADR 0333](../adr/0333-experiment-native-glyf-run-decoder.md) の診断では、root [ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md) が FreeType v40 と完全照合した 5 フォントの `glyf` を読み、単純 glyph の連続 flag run を数えた。Roboto、Comfortaa、Noto Nastaliq Urdu、Roboto Flex、Source Serif を使った。フォントの bytes と規格上のレコード順から集計するため、実際のネイティブロードで再訪する合成 glyph の構成要素は回数に含まない。

| フォント | 単純 glyph の点数 | 長さ 2 以上の run に入る点 | 割合 |
| --- | ---: | ---: | ---: |
| Roboto | 46,515 | 202 | 0.43% |
| Comfortaa | 15,458 | 820 | 5.30% |
| Noto Nastaliq Urdu | 35,455 | 3,125 | 8.81% |
| Roboto Flex | 9,778 | 18 | 0.18% |
| Source Serif | 25,140 | 2,223 | 8.84% |
| 合計 | 132,346 | 6,388 | 4.83% |

長い run に含まれる点は、最も点数の多い Roboto でも 0.43% だった。各 run をまとめて処理する設計は見送った。一方、X・Y の差分がどちらも 1 バイトの点は 57,035/132,346（43.1%）あり、座標の幅に応じて処理を短くする案の対象になり得る。

## 対照の再測定

root [ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md) の固定 release を `--native-verify` で再実行し、FreeType v40 と一致した全 15,498 件の出力が前回とバイト一致した。同じバイナリを `SOFEL_PAIRED_MS=150 --filter 'native hint 16px '` で 3 プロセス各 25 項目計測した。warm 10 項目の対 FT サイクル数比は幾何平均 1.140、cold 10 項目は 0.483 で、3 回とも 0.50 以下の cold は 8/10 だった。固定 387 項目を測る別の試行と一部の時間帯が重なった。

Roboto warm Normal の sofel を 4 秒間プロファイルした。主スレッド 3,052 標本のうち `Points::next` が 1,084、`load_simple` が 511、`parse_simple` が 490 で上位だった。run の集約版は実装せず、改善後の性能値はない。

- [診断スクリプト](../research/2026-12-30-hb-ft-2x/count-native-glyf-flag-runs.py)、[幅と run の集計](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-counts.tsv)、[FreeType との照合](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-verify.err)
- [測定 1](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-baseline-1.tsv)、[測定 2](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-baseline-2.tsv)、[測定 3](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-baseline-3.tsv)、[CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/native-glyf-flag-run-baseline-profile.txt)
