# 対照と試行の release build profile を照合する

2026-12-30 20:39 JST に、直近の試行で、Cargo の `target/<試行>/release/build/<crate>/<hash>/fingerprint/*.json` の `profile` を実行体と `sofel-outline` について比較した。profile hash は Cargo が同じ設定を識別する値で、試行側だけ別の設定だった場合は、従来の CPU サイクル数とプロファイルの差にビルド設定の影響が混ざる。

root [ADR 0338](../../adr/0338-experiment-direct-raster-walk-outlining.md)、[0342](../../adr/0342-experiment-cff-index-fixed-width-offset-read.md)、[0344](../../adr/0344-experiment-gvar-tuple-header-validation.md)、[0350](../../adr/0350-experiment-native-simple-glyf-bulk-points.md) で前後の profile hash が一致しなかった。記録した元の出力照合・計時・プロファイルは残し、性能差に基づく採否を保留した。対象ごとに固定対照と同じ release 設定で試行を作り直す。未コミットの元記録にも条件の差を追記した。

root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md)、[0347](../../adr/0347-experiment-subset-second-wave-replay.md)、[0348](../../adr/0348-experiment-probed-static-glyf-geometry.md) の対照・試行は、実行体と依存 crate の profile hash が一致した。CFF1・サブセット・HB+FT 混在前の warm の達成判定は、この不一致の影響を受けない。root [ADR 0349](../../adr/0349-experiment-shape-lookup-neighbor-prefilter-replay.md) は別の profile を使うが、前後は一致する。

- [Cargo profile hash の比較](raw/release-profile-audit-2039.tsv)

## 同じ設定での再計測

- root [ADR 0338](../../adr/0338-experiment-direct-raster-walk-outlining.md) は 3 サイズの warm でサイクル数と命令数が増えた。[再計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-walk-outlining-matched-profile.md)
- root [ADR 0342](../../adr/0342-experiment-cff-index-fixed-width-offset-read.md) は 72 サブセット出力が全バイト一致し、自前サイクル数の幾何平均は 0.987、命令数は 0.999 だった。主要な対 HB の集計値では改善を確認できなかった。[再計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cff-index-offset-matched-profile.md)
