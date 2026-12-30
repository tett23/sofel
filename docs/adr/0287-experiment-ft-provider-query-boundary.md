# ADR 0287: 非ヒント HB FT 互換プロバイダーの問い合わせ境界を診断する試行

Status: proposed

## 文脈

既定HB OT互換を維持し、元のHB FT font funcsとFT rasterへ同等出力を返す明示的なプロバイダーの最小範囲を確認する。
[root ADR 0283](0283-experiment-hb-ft-metrics-contract.md) の実測では、相違9行の191glyphでsofelとHB OTの全位置が一致し、HB FTとの差19glyphはFTの16.16丸めで説明できた。
横送りだけの一致を一般的なHB FT互換性と扱わず、実際に呼ばれる問い合わせを先に記録する。

## 調査した事項

実際の参照設定は要求ppemだけでは表せない。
`raw/advance-provider-diagnostic.txt` と `/private/tmp/sofel-0283-metrics.txt` は、HB FT scale=(2048,2048)、HB FT ppem=(0,0)、FT size ppem=(32,32)、FT load flags=2を記録している。
HB FTのshapingロードはNO_HINTINGであり、描画側のNO_HINTINGとNO_BITMAPを合わせたflagsとは区別する。
HB ppemはfallback kerningやDevice調整の条件に影響するので、要求値32で上書きして一致と判定しない。

既存 `SubFont` はnominal、variation、横縦advance、原点、extents、kerningの上書きに使える。
未設定の問い合わせは既定OTへ戻るため、横送りだけの上書きは混合プロバイダーになる。
`shape_with_subfont` は既存のshape内部へ入る公開入口である。
実装時には対象版でのInstance関連型と入口を確認し、存在しない `ShapeInstance` 型を前提にしない。

## 実装すること

最初の段階は非計時の問い合わせ診断とする。
既存の100、1000、10000字の固定入力をそのまま使い、元のHB FTとsofelの問い合わせ種類、引数、返値、成功フラグ、呼出順、回数を記録する。
HB FT側の計測は固定参照ソースのcallback内部へ診断を追加し、callbackを差し替えてfont funcsの既定値を変えない。
sofel側も基礎問い合わせとGSUB/GPOS後の出力を分けて記録する。

対象はnominal/variation glyph、横縦advance、横縦origin、glyph extents、fallback kerning、contour point、参照されるfont extentsとする。
scalarとbatchの問い合わせを同じ論理glyph単位に展開し、batch化による回数差を欠測と扱わない。
参照キャッシュhitで内部処理が省かれる場合も、問い合わせと返値は記録する。
フォントのblobハッシュ、face index、charmap、variation座標、HB scale/ppem/ptem、FT size/load flags、transform、synthetic設定を記録する。

元の9相違行に限定せず、固定入力の全行で使われる契約を確認する。
とくにHB FT ppem=0とsofelの設定差について、Device adjustmentとfallback kerningの有無を記録する。
未使用の問い合わせはこの固定入力だけの未使用として扱い、他のscriptや縦組みへ一般化しない。

## 診断後の最小実装境界

第一の実装候補は、診断で条件を満たした静的横組み入力に対する明示的なFT互換横advanceプロバイダーとする。
生のFT互換送りを既存sofel APIで取得し、FTのsize倍率、16.16送り、HB FTの26.6変換を同じ順序と精度で計算する。
upem=1000、32ppem、送り448なら倍率134218から917ではなく918を返す。
参照FTをsofel側から呼ばず、参照が返した値の表や修正差分も実装へ入力しない。

横advance以外については、実際に使われた問い合わせの全返値が元のHB FTと一致すると確認できた入力だけを適用対象にする。
未設定OTフォールバックの返値が異なる場合は、その入力を対象外にし、必要なFT互換問い合わせを別段階で実装する。
nominal/variationではcharmapとsymbol処理、advanceでは欠落メトリクスと符号、originとextentsではFTのロード結果と失敗値、kerningではUNFITTED条件を含める。
可変、縦組み、bitmap strike、合成変形、COLR、特殊charmapを診断せずに対象へ含めない。

FT互換プロバイダーの実装開始条件は、適用条件を設定とフォント構造から判定でき、対象の全問い合わせを説明できることである。
フォント名や相違glyph番号のハードコードで適用を決めない。
設定を揃える必要が判明した場合は、元の設定を保存し、HB FTとの契約を明示したsofel側の設定変更として記録する。
参照のshape経路、フォント、ppemを変更した系列を元の系列の達成として扱わない。

## 実装しないこと

既定HbScale、既存OT shapingの出力、GSUB/GPOS適用順、`max_ops` を変更しない。
問い合わせ診断と出力補正を同じ処理にしない。
診断だけで一般的なFT互換性や全体2倍達成を宣言しない。

## 型と記録

診断記録はエンジン、入力ID、問い合わせ種別、引数、単位つき返値、成功または失敗、呼出順を保持する。
適用判定は `Supported` または理由つき `Unsupported` とし、未確認を成功へ変換しない。
診断の回数と保持量を保存し、計時ビルドでは診断処理を除去する。

## 不変条件

- I1: 診断の有無で元の全glyph情報、位置、全行画像、終了状態が一致する。
- I2: FT互換の値はsofel自身の処理から得られ、参照FTの値を計時経路へ供給しない。
- I3: 適用対象の実際に使われる全問い合わせと全出力はHB FTと一致する。
- I4: 適用外と未確認の入力は理由を記録し、同等出力の達成数へ含めない。

| 入力または条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 固定9相違行と元の一致行 | 全問い合わせと全画像を診断する | I1, I3 |
| 送り448、32ppem、upem1000 | 16.16経由で918になる | I2, I3 |
| mark位置、kerning、Deviceの参照 | 未設定OTとの違いを検出する | I3, I4 |
| 欠落glyph、UVS、縦組み、可変 | 未確認の契約を対象外として残す | I3, I4 |

## 受けいれ条件

- A1: 固定入力の全行で問い合わせ一覧と設定を記録し、元の画像差が診断前後で変わらない。
- A2: 実装可能範囲と未対応範囲を問い合わせごとに記録してから、最小プロバイダーの実装に進む。
- A3: 対象入力は全位置と全画像がHB FTと一致し、既存OT適合テストも通る。
- A4: 性能は診断を除いた同一プロセスのHB FTとsofelで交互に3回以上測り、cold/warmの準備費と保持量を含めて報告する。
- A5: 診断、実装結果、退行、適用外を `docs/research/` に追記し、性能スナップショットを `docs/benchmarks/` に保存する。

## テスト設計

`root_adr0287_i1_query_trace_equivalence` で診断の有無による全出力を比較する。
`root_adr0287_i2_i3_ft_advance_rounding` で固定丸め境界と診断済み入力を照合する。
`root_adr0287_i4_unsupported_contracts` で範囲外の設定が達成判定から除かれることを検査する。
参照callback内部の診断差分と固定参照コミットも記録する。

## トレードオフ

横送りを揃えても、他の問い合わせやHB ppemの違いが新しい相違として現れる可能性がある。
既存SubFontで表現できない問い合わせが必要なら、公開APIの追加を別途設計する。
限定範囲での性能値は適用条件と分母を併記し、未対応を除いた値を一般性能へ外挿しない。

## 参考文献

- [root ADR 0283](0283-experiment-hb-ft-metrics-contract.md)
- `docs/benchmarks/2026-12-30-hb-ft-2x-metrics-provider-diagnostics.md` 3行から9行。
- `docs/research/2026-12-30-hb-ft-2x/raw/advance-provider-diagnostic.txt`。
- `crates/sofel-shape/src/font.rs` の `SubFont` と `crates/sofel-shape/src/shape.rs` 196行の `shape_with_subfont`。
- `.worktrees/hb-ft-2x-advance-provider/target/testdata/harfbuzz/src/hb-ft.cc` 719行、775行、1151行以降。
- 同worktreeの `docs/research/2026-12-06-diverse-char-rendering/c/ref_shim.c` の `rhb_ft_render_string`。
