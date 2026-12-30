# 除外した巨大な生ログと未参照ファイル

`docs/research/2026-12-30-hb-ft-2x/raw/` には計 4,138 ファイル（約 974 MiB）があったため、リポジトリ肥大化を避けて次のとおり選別した。
Markdown から参照されている 1 MiB 未満のファイル 947 件と `backtrack-diagnostics-Gulzar-Regular-prefix.tsv.gz`（1.01 MiB）の計 948 件（約 36.6 MiB）は同梱している。
一方、どの Markdown からも参照されていない 3,179 ファイル（約 602 MiB）と、次の 1 MiB 以上の照合用ダンプ 11 件（計約 335 MiB）は Git に含めない。
元ファイルは作業時のローカル作業ツリーに保存している。

| ファイル | バイト数 | SHA-256 |
| --- | ---: | --- |
| `glyf-both-short-trial-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `gvar-header-scan-lto-verify.out` | 45682597 | `f2d368b740dc5b0c299056ad0c6407cc16498ea02eff0c28c4fdf18ffdf7d060` |
| `gvar-header-scan-verify.out` | 45682597 | `f2d368b740dc5b0c299056ad0c6407cc16498ea02eff0c28c4fdf18ffdf7d060` |
| `native-bulk-glyf-fat-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-bulk-glyf-trial-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-call-frame-trial-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-empty-glyph-zone-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-ft-reference-base-verify-initial.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-geometry-lazy-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-prepared-geometry-trial-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
| `native-stack-slots-trial-verify.out` | 28885147 | `16c4db6093901ebcfd09290d415193e57e31f53cbc8656f6a6f9f512d1e204ed` |
