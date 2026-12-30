# ADR 0283: HB OT と HB FT のメトリクス契約を同一入力で切り分ける試行

Status: proposed

## 文脈

既存のHB+FT文字列比較で発生した1/64pxの送り差を、メトリクス取得経路まで分解して検証する。
[root ADR 0281](0281-experiment-hb-ft-string-difference-localization.md) の診断では、100字は6/6行、1000字は51/52行、10000字は589/597行が一致した。
相違9行の最初の相違glyphはID、ラスタ寸法、配置前の座標と画素ハッシュが一致し、sofelの `x_advance` が参照より1だけ小さかった。
単位は26.6であり、この差は1/64pxである。

## 調査した事項

既存の二つの経路は、同じppemでも異なるメトリクスプロバイダーを使っている。
sofelの `base_h_advance` は `Instance::advance` を `HbScale::em_scale_x` で変換する。
研究ハーネスの参照は `hb_ft_font_create` で作成し、HB FTの `FT_Get_Advance` を通る。
HB単体の参照は `hb_font_create` の既定OpenTypeプロバイダーを使う。

HB OTの倍率はfloat除算の後で整数へ切り捨てる。
`HbScale::new` はこの手順に従っており、[root ADR 0026](0026-harfbuzz-rounding.md) の丸め契約と一致する。
FTは `FT_DivFix` で倍率を丸め、`FT_Get_Advance` の16.16送りをHB FTが26.6へ丸める。
この二つの倍率はupemが1000、ppemが32のとき、それぞれ134217と134218になる。

実ファイルのhmtx値から、観測値と同じ差を算術で再現した。
`/System/Library/Fonts/Supplemental/` のNotoSans各フォントをPythonのstructで読み、固定参照ソースの式を適用した結果を次に示す。
診断のface番号とファイルのハッシュの対応、および同じblobを使ったHB OT直接照合は未確認である。

| フォント | glyph | 未スケール送り | OT式 | FT式 |
| --- | ---: | ---: | ---: | ---: |
| Saurashtra | 79、67 | 448 | 917 | 918 |
| PhagsPa | 143 | 823 | 1685 | 1686 |
| LinearB | 136 | 948 | 1941 | 1942 |
| Meroitic | 85、93 | 1552 | 3178 | 3179 |
| Khojki | 138 | 573 | 1173 | 1174 |
| Tifinagh | 49 | 698 | 1429 | 1430 |
| Hatran | 10 | 823 | 1685 | 1686 |

## 実装すること

既存の非計時診断へ、同じblobとface indexを使ったメトリクスの三者照合を追加する。
フォントのハッシュ、face index、upem、variation座標、ppem、HB scaleとmult、FT size scaleとload flagsを記録する。
各相違glyphについて、未スケール送り、sofelの既定送り、同じ設定のHB OT送り、HB FT送り、FTの16.16送りを保存する。

HB OT診断は明示的に `scale = ppem * 64` とし、元のtext、direction、script、language、features、cluster level、buffer flagsを揃える。
既存の `rhb_set_ppem` はscaleをupemへ戻すため、そのままこの診断には流用しない。
同じ設定を適用したHB OTでglyph列と全位置を取得し、sofelと照合する。
FT経路についてもHB FTが実際に持つscaleとppemを読み出し、要求値だけで同一設定と判定しない。

差の分類は実測値と取得経路の双方に基づく。
sofelと同設定HB OTが一致し、HB FTとの差をFTの値と丸めで説明できたglyphはプロバイダー差と記録する。
sofelとHB OTが違う場合は、GSUB/GPOS前の基礎送りと適用後の位置を分け、未説明の実装差として残す。
最初の相違だけで行全体を説明済みにせず、全glyphの位置と最終行画像も照合する。

## 同条件比較の境界

元の計時比較はフォント、ppem、shape経路、ラスタ経路、配置規則を固定して継続する。
HB FTをHB OTへ切り替えた結果を、元のHB+FT比較の改善や全画素一致として置き換えない。
プロバイダー差で画像が相違する行も、元の比較では相違として残す。

OTプロバイダーとFTラスタの組み合わせを測る場合は、追加系列 `HB OT metrics + FT raster / 32ppem unhinted` として分離する。
sofelの既定OTメトリクスとの同条件比較として、同じblobとbuffer設定で全位置と全画像が一致した入力だけを達成判定へ入れる。
この系列の採用は既定OT経路の実用的な比較を得るためであり、従来のHB FT系列の達成数には算入しない。

HB FTそのものと一致させる実装は、明示的なFT互換プロバイダーの追加として別の実装判断にする。
最小の適用範囲は固定された32ppem、非ヒント、非合成変形、同一variation設定の入力とする。
横送りだけの置換で互換性が成立したとは判定しない。
nominal/variation glyph、縦送りと原点、glyph extents、fallback kerning、contour point、およびshape中に参照されるfont extentsの契約を確認する。
各問い合わせが実際に未使用であると記録できた場合だけ、その機能を適用範囲から除外する。

既存 `SubFont` の上書き関数を利用する場合も、未設定項目の既定OTフォールバックを個別に点検する。
FT互換の返す単位、符号、丸め、失敗時の値、charmapとsymbol処理、size変更後のキャッシュ無効化を固定する。
FT互換値はsofel自身で計算し、参照FTから得た値をsofelの計時処理に供給しない。
両側の準備と再利用を同じcold/warm境界へ揃え、プロバイダーの追加費用を計時に含める。

## 実装しないこと

既定 `HbScale` の丸め変更、相違glyphへの1の加算、配置後の補正、フォントとppemの差し替えは行わない。
この診断試行ではFT互換プロバイダーと追加性能系列を実装しない。
プロバイダー差の確認を性能改善として数えない。

## 型とデータ構造

診断記録は `MetricsBackend` とフォント設定を含める。
`MetricsBackend` は `SofelOt`、`HbOt`、`HbFt` の三値とする。
各glyphの記録に未スケール送り、16.16送り、26.6送りを区別した整数フィールドを置き、存在しない値は `Option` で表す。
値0を欠測の代わりに使わない。

## 不変条件

- I1: 診断の前後で元の計時経路、入力、フォント、ppem、最終画像は変わらない。
- I2: 三者照合は同じblob、face index、variation、text、buffer設定を用い、取得したscaleとppemを記録する。
- I3: プロバイダー差の分類は、sofelとHB OTの一致およびHB FTの丸めとの照合が成立した値に限る。
- I4: 既定OT経路の出力とHB単体の適合テスト結果を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 相違9行と一致する100字 | 全glyph位置と全行画像を保存する | I1, I2, I3 |
| upem=1000、送り448、32ppem | 同設定のOTとFTの917/918を説明する | I2, I3 |
| 差が出ない送り、空text、欠落glyph | 差なしと欠測を区別する | I2, I3 |
| variation、symbol cmap、縦組み | 範囲を明示し、未対応を一致と扱わない | I2, I3, I4 |

## 受けいれ条件

- A1: 相違9行の全glyphで、フォント同一性と三者の位置照合を記録する。
- A2: 既定OTとHB OTの差がある場合は根拠を別記し、FTの丸めだけで説明できたと結論しない。
- A3: 元の全行画像照合とHB単体の適合テストが変更前と同じ結果になる。
- A4: 診断のコマンド、入力ハッシュ、参照コミット、数値、未説明の差を `docs/research/` へ追記する。

## テスト設計

`root_adr0283_i2_i3_rounding_trace` で倍率134217/134218と送り917/918の再現を検査する。
`root_adr0283_i1_i4_legacy_unchanged` で診断の有無による元のglyph列、位置、全行画像の一致を確認する。
診断のHB OT呼出が既存HB FTオブジェクトの設定を変更しないことも検査する。
固定入力に対する全glyphの三者比較を実行し、説明できない項目はそのまま記録する。

## トレードオフ

三者照合で診断時間とログ量が増えるが、元の計時へその費用は入らない。
原因がプロバイダー差であっても、従来系列の全画像一致という達成条件は満たされない。
FT互換プロバイダーは同条件比較の経路を増やす一方、全問い合わせの互換性と追加費用を別途検証する必要がある。

## 参考文献

- [root ADR 0026](0026-harfbuzz-rounding.md)
- [root ADR 0281](0281-experiment-hb-ft-string-difference-localization.md)
- `/private/tmp/sofel-0281-diag.txt` 22行から33行。2026-12-30に読解した。
- `crates/sofel-font/src/metrics.rs` 231行から276行、`crates/sofel-shape/src/font.rs` 577行から591行。
- `.worktrees/hb-ft-2x-string-diff/docs/research/2026-12-06-diverse-char-rendering/c/ref_shim.c` 142行、251行、471行と同 `src/main.rs` 2059行以降。
- 同worktreeの `target/testdata/harfbuzz/src/hb-font.hh` 1143行から1166行、`hb-ft.cc` 517行から563行と1144行以降。参照コミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`。
- 同worktreeの `target/testdata/freetype/src/base/ftadvanc.c` 27行から53行、`ftcalc.c` 233行から250行、`ftobjs.c` 3330行以降。参照コミット `37515cf56ba3349656049edbed89ffc6f6466f2d`。
