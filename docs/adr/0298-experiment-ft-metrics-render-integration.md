# ADR 0298: FT 互換メトリクスと計画保持および描画最適化を統合して測る試行

Status: proposed

## 文脈

全出力が一致したFT互換メトリクスへ、既存の計画保持と描画の試行を重ねて測る。
[root ADR 0294](0294-experiment-prepared-ft-charmap.md) は37833callbackと全位置および全画素が一致し、固定eligible集合のwarm HB+FT比は100字0.849、1000字0.631、10000字0.705だったと報告された。
この系列はrunごとにShapePlanを構築し、両エンジンのworkspaceも呼出ごとに作る。
その比と既存のworkspace保持系列を直接掛け合わせて統合効果としない。

## 調査した事項

[root ADR 0291](0291-experiment-combined-face-cache-glyf-draw.md) の旧OT系列は100字でHB+FT比0.611、レイアウト保持だけよりサイクル数6.8%減、命令数1.0%増だった。
1000字のメタデータ保持はhit0、miss104であり、保持が長い入力にも効くとは断定できない。
[root ADR 0293](0293-experiment-disjoint-gray-row-copy.md) は非重複のgray行だけコピーし、重なりは従来合成する。
いずれもFT互換メトリクスとの組合せは別途検証を要する。

## 実装すること

基準 `675e3109` と同じ固定Cライブラリ、Rust 1.100.1、fat LTO、1 codegen unitを使う。
0294のprepared charmapとFT互換メトリクスを全条件に共通化する。
参照は元のHB FT font funcsとFT rasterを維持し、HB OTへの切替を行わない。

次の4条件を同じeligible集合で比較する。

| 条件 | sofel | HB FT |
| --- | --- | --- |
| legacy | 0294の毎run planと毎call workspace | 毎call workspace |
| reuse | planとworkspaceを呼出間保持 | bufferとcanvasを呼出間保持 |
| draw | reuseに0291のlayout保持とglyf-batch-drawを追加 | reuseと同じ |
| copy | drawに0293の非重複gray行コピーを追加 | reuseと同じ |

legacyとreuseの双方を残し、各側のworkspace保持の効果を個別に示す。
drawとcopyの評価はreuseを対照とし、準備境界が異なるlegacyとの差だけで採用を決めない。
同一バイナリの切替が難しい変更は二つのビルドに分け、共通設定と差分を記録する。

sofelはScratch、Rasterizer、画像、canvas、UnicodeBufferを一組保持する。
フォント別layout保持は0291の実装と0288の容量条件を維持し、glyph配列や大きい描画領域をフォント数分作らない。
planキーは登録face同一性、解決済みproperties、features、variation条件を含め、FT互換設定との組合せを明示する。
同じplanを使っても各回に全入力のshape、全glyphの描画、配置、行合成を行う。

HB FTはfaceごとの既存準備と内部plan cacheを維持する。
sofelだけに参照側にない事前shapeや結果cacheを加えない。
準備済みFT charmap、sofel plan、layout metadata、HB側の保持領域の容量と構築回数を別々に記録する。

## 厳密な適用集合

100、1000、10000字の元入力とseedを固定し、0294と同じ5、40、440行だけを同等出力の評価集合にする。
font blob、face index、text、元のrun番号、設定、eligibility理由のmanifestを保存する。
各側が同じ行順を処理し、除外でplanやcacheの訪問順が変わることも記録する。
旧OT系列の6行などを混ぜず、集合が変わった場合は統合効果の比較を保留する。

設定は非ヒント32ppem、default variation、identity transform、既存のFT互換適用条件を維持する。
未対応のkern、cmap、outline形式、使用callbackを最適化済みとして扱わない。
ヒント付き、カラー、一般の可変座標、縦組みへの互換性と性能は本試行では検証しない。
0290等の診断カウンターを計時版へ入れない。

## cold と warm

coldは両側の空のface準備状態、plan保持領域、layout pool、workspaceから始める。
blobと入力の取得は両側とも計時前とし、face構築、charmap検証と選択、plan構築、workspace確保、初回処理をcold合計に含める。
既存0294の初回値がこの範囲と異なる場合はlegacy初回として別記し、同じcoldと呼ばない。

warmは両側で同じ固定eligible集合を一回処理した後の反復とする。
失敗や適用外が発生した場合は、その回の性能を達成判定へ入れない。
runごとに必要な設定同期と保持領域の探索、追い出し、破棄費を計時に含める。
参照用の準備をsofelの計時区間で実行しない。

## 不変条件

- I1: 全条件のeligible集合、行順、設定、参照ライブラリが一致する。
- I2: 全callback、全glyph ID、cluster、位置、flags、終了状態と全行画素が0294およびHB FTと一致する。
- I3: 同じfaceのplan条件変更と別faceへの切替で必要な無効化と寿命制約を維持する。
- I4: coldとwarmの準備境界を両側で明示し、各回のshapeと描画を省略しない。

| 条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 固定5/40/440行 | 集合と全出力が一致する | I1, I2 |
| plan再利用、face切替、pool追い出し | 同じ出力と無効化になる | I2, I3 |
| 重複、mark、負位置、逆順 | コピー条件を満たさない場合は従来合成になる | I2 |
| 空状態と一回処理済み状態 | 準備と処理費を対応づける | I4 |

## 受けいれ条件

- A1: 非計時で全37833callbackの照合と全位置および全画像照合を再実行する。
- A2: 同一プロセスでHB FT/sofelを交互に実行し、条件順も交替して3プロセス以上、各warm5回以上測る。
- A3: 各条件のcold合計、warmサイクル数、命令数、時間、HB FT比、保持容量、ピーク、hit/missを報告する。
- A4: 同じprofile入口でreuseと最終統合条件を採取し、残る負荷と退行を記録する。
- A5: 結果は限定集合の達成として記録し、全HB、FT、HB+FT入力の一般達成へ外挿しない。

## テスト設計

`root_adr0298_i1_i2_integration_outputs` で全条件のmanifest、callback、位置、画像を照合する。
`root_adr0298_i3_plan_and_face_switch` で新規planとの一致と寿命を検査する。
I4は準備の呼出回数と計時範囲を非計時診断で確認する。
失敗と退行もresearchへ追記し、測定スナップショットをbenchmarksへ保存する。

## トレードオフ

planとworkspace保持でメモリが増え、少数faceに有利な結果になる可能性がある。
描画と行合成の追加改善が保持費を上回るかは統合後に測る。
各条件を残し、最終条件だけの成功で途中の退行を隠さない。

## 参考文献

- [root ADR 0294](0294-experiment-prepared-ft-charmap.md)
- [root ADR 0291](0291-experiment-combined-face-cache-glyf-draw.md)
- [root ADR 0293](0293-experiment-disjoint-gray-row-copy.md)
- [root ADR 0288](0288-experiment-bounded-face-layout-cache.md)
- `docs/benchmarks/2026-12-30-hb-ft-2x-combined-cache-glyf.md` 7行から15行。
- `docs/benchmarks/2026-12-30-hb-ft-2x-opt-in-ft-metrics.md` の適用集合とcallback照合。
- 0294の37833callback一致とwarm比0.849/0.631/0.705は指示者の実測報告による。実行時に生ログとソース差分を固定して保存する。
