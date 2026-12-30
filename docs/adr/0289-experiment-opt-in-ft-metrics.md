# ADR 0289: 固定非ヒント入力で FT 互換メトリクスを明示的に試す

Status: proposed

## 文脈

既定のHB OT互換を保ち、明示的なプロバイダーで元のHB FTと同等出力の文字列比較を試す。
[root ADR 0287](0287-experiment-ft-provider-query-boundary.md) の観測は1310run、50154問い合わせで、nominal12018件、nominal batch11338件、横advance22554件、横kerning4238件、extents6件だった。
横kerningの実際の送りはすべて0で、extentsは10000字の3glyphを2回取得していた。
他のcallbackがこの入力で未使用だった事実は、一般入力での未使用を保証しない。

## 調査した事項

観測設定はHB scale=2048、HB ppem=0、FT ppem=32、load flags=2、default variation、identity transformだった。
extentsのglyph70、137、196は、それぞれ `(71,1055,958,-1449)`、`(53,1055,824,-1449)`、`(554,-124,133,-130)` を返した。
これらは照合用の期待値であり、実装の返値表にはしない。

既存 `SubFont` と `shape_with_subfont` で明示的な上書きを渡せる。
未設定の問い合わせはOTへ戻るため、そのままFT互換と称することはできない。
`Font::nominal_glyph_raw` は範囲外glyphを返し得て、format2と8を除くなどOT固有の条件がある。
FT互換のnominalを既存関数へ無条件に委譲しない。

## 実装すること

研究ハーネスにopt-inの `FtMetrics32` を追加し、既定経路と別の結果系列を出す。
shapingの設定は観測されたHB scale=2048、HB ppem=0、ptem=0に合わせ、rasterは既存の非ヒント32ppemを維持する。
既存HB FT参照のfont funcsとラスタ経路を変更しない。
元のOT系列も残し、メトリクス契約の変更を最適化単独の効果として報告しない。

nominalはFTと同じ選択charmap、glyph0と範囲外の扱いをsofelで計算する。
第一段階はUnicode charmap、symbol remapなし、同じ選択subtableを確認できた条件に限る。
scalarとbatchで同じ論理結果を返し、全観測問い合わせの成功フラグとglyphを照合する。
対応できないcmap形式や選択規則は適用外とする。

横advanceは既存のFT互換生送りを出発点に、FT size倍率、16.16送り、HB FTの26.6変換を同じ順序で計算する。
単純なhmtx送りと異なる複合glyphのUSE_MY_METRICS、CFFの幅、欠落メトリクスを個別に検証する。
未対応経路はOT値への黙ったフォールバックを行わず、適用外を返す。

fallback kerningは観測で0だったことだけを根拠に定数0へ置き換えない。
FTが利用するlegacy kernデータがなく、そのdriverで0を返すことを構造から確認できる場合だけ0を返す。
kernがある場合はUNFITTEDのFT互換計算を実装して検証するか、その入力を適用外にする。
GPOSによるkerningは従来のlayout処理で行う。

extentsはsofelの非ヒントoutline loadからCBoxとロードメトリクスを取得し、FTのbearing、width、heightおよびHB FTの符号と丸めに変換する。
既存のunscaled OT extentsをHB倍率で拡大した値では代用しない。
観測6呼出すべてについて、ロード結果と中間メトリクスを参照と照合する。
CallbackのSend/Sync条件を満たす作業領域を使い、たとえば研究ハーネス内のMutexで保護したScratchを再利用する場合、その費用を計時に含める。

## 適用条件と未対応

適用条件はフォント名ではなく設定とフォント構造から判定する。
32ppem、非ヒント、default variation、identity transform、非合成変形を最初の範囲とする。
縦advance、variation glyph、特殊origin、contour pointなど未実装の問い合わせが必要になった場合は、そのrunを未対応として扱う。
未設定OTの値で処理を続けたrunをFT互換の成功にしない。

固定入力ごとの非計時診断で全使用問い合わせを確認してから、評価対象へ登録する。
登録情報は入力とフォントのハッシュ、設定、対応可否だけを保持し、参照の返値や補正差分を実行へ渡さない。
本試行の適用集合を完全に判定できない場合、対象全体の性能達成判定を保留する。
適用外を除いた限定集合は分母と理由を明記する。

## 実装しないこと

既定HbScaleとOT shapingを変更せず、sofelの計時経路から参照FTを呼ばない。
参照値表、glyph番号やフォント名による補正、常に1を足す丸め補正は使わない。
この固定入力で使わなかったcallbackを一般的に実装済みとは扱わない。

## 不変条件

- I1: 適用対象でnominalの結果、全使用メトリクス問い合わせ、全glyph位置、全行画像が元のHB FTと一致する。
- I2: sofel側の値は入力フォントと設定だけから計算し、参照値やFT呼出を使わない。
- I3: 既定OT経路の全出力と適合テスト結果を維持する。
- I4: 未対応または未確認の問い合わせが必要な入力を達成数へ算入しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 全nominal scalar/batch問い合わせ | glyphと成功フラグが一致する | I1 |
| 差のある19glyphと差のないadvance | 中間丸めと最終送りが一致する | I1, I2 |
| kern欠落とkernあり | 構造に応じて0、実計算、適用外を区別する | I1, I4 |
| 6extents呼出 | ロードメトリクスと返値が一致する | I1, I2 |
| 未実装callback、設定変更 | 黙ったOTフォールバックを成功にしない | I3, I4 |

## 受けいれ条件

- A1: 100、1000、10000字の全runについて適用可否と全使用問い合わせを記録する。
- A2: 対象runの全glyph ID、cluster、advance、offset、flags、終了状態と全画素を照合する。
- A3: 診断なしの同一プロセスでHB FTとsofelを交互に3回以上測り、cold/warmの準備費、サイクル数、命令数、保持容量を報告する。
- A4: 元のOT系列、FT互換系列、適用外の件数を分離し、成功と失敗をresearchへ追記する。

## テスト設計

`root_adr0289_i1_nominal_and_advance` でcmap境界、glyph0、範囲外、複合glyph、丸め境界を照合する。
`root_adr0289_i1_i2_kern_and_extents` で構造的な0と実計算、および6extentsを含むロードを検査する。
`root_adr0289_i3_i4_scope_and_ot_defaults` で設定外入力と既定OTの非退行を検査する。
全位置と全画像の照合は、期待値の合計やハッシュだけで代用しない。

## トレードオフ

最小のプロバイダーでもcmap選択、kern、extentsの差で固定コーパス全体を覆えない可能性がある。
特に観測された0kerningの構造的な説明と6extentsのsofel再現は実装前には未確認である。
適用外を隠して比較範囲を縮めず、追加実装が必要な契約を記録する。

## 参考文献

- [root ADR 0287](0287-experiment-ft-provider-query-boundary.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/ft-provider-query-counts.tsv`。
- `/private/tmp/sofel-0287-hb-queries.txt` 23650行以降のextents記録。
- `crates/sofel-font/src/lib.rs` 998行から1024行、`var.rs` 2251行以降。
- `crates/sofel-outline/src/lib.rs` 183行のOutlineInfoと1210行のload。
- `crates/sofel-shape/src/font.rs` のSubFontと `shape.rs` 196行のshape_with_subfont。
