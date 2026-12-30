# ADR 0290: backtrack 先頭判定の反復と失敗境界を診断する試行

Status: proposed

## 文脈

GulzarとDuployanで、backtrackの先頭判定を共有できる余地を計測する。
[root ADR 0284](0284-experiment-shaping-cold-steady-diagnostics.md) のGulzarはbacktrack比較6964887回のうち位置0失敗が6835704回だった。
Duployanは比較34817779回、位置0失敗1729816回で、後続位置にも失敗が分散した。
この集計はcompiled rule試行総数やキー別反復数を網羅せず、共有の効果をまだ示さない。

## 調査した事項

現行のcompiled rule適用はinput、lookahead、backtrackの順で比較する。
backtrack失敗時は先に求めたend_indexと失敗境界を使い、unsafe-to-concat範囲を更新する。
`layout/apply.rs` の3656行から3680行で確認した。
同ファイル330行以降のiterator判定はmatcher、skip、mask、syllableを組み合わせるため、単なる隣接glyphの比較とは異なる。

## 実装すること

診断対象は既存baselineのGulzar-Regular / fa-thelittleprince.txtとNotoSansDuployan-Regular / duployan.txtだけとする。
既存の全行と順序、フォントblob、face index、default features、default variation、unscaled設定を維持する。
fontとtextのハッシュは `shape-diagnostics-counts.tsv` の値と照合する。

診断ビルドで全compiled rule試行を観測し、inputやlookaheadで終了した試行も分母へ含める。
backtrackを実際に開始したとき、先頭比較のキー、結果、skip距離、失敗境界を記録する。
その試行で既に実施したinput比較数、lookahead比較数と走査数を、成功または失敗に対応づける。
新しい比較を実行して推定値を埋めず、現行経路が実際に行った処理だけを数える。

比較キーはlookup番号、subtable番号、buffer位置、backtrack開始位置、適用世代、matcher種別と先頭期待値を含む。
class定義、coverage列などのmatcher参照先は同じrun内の安定した識別子で表す。
lookup flags、mark filtering条件、mask、syllable、方向、contextの状態も含める。
キーが同じでも結果または失敗境界が異なる場合は、キーが不十分だった証拠として別集計する。

適用世代は規則適用を開始するとき、nested lookupへ入るときと戻るとき、buffer内容や位置対応を変更するときに進める。
規則の比較だけでは進めず、変異を伴わない同一位置の連続試行を観測できるようにする。
変異箇所を網羅できない経路では世代を保守的に進め、共有可能回数の下限を報告する。
世代は診断専用で、既存のbufferやlookupの制御に利用しない。

失敗時に要求されたunsafe-to-concat範囲を、使用した座標系とともに記録する。
inputまたはlookaheadの失敗範囲と、backtrackのoutbuffer座標による失敗範囲を区別する。
既存のflags更新は元の場所で実行し、診断が範囲を統合したり更新を省いたりしない。
要求された範囲と最終glyph flagsの双方を対照へ照合する。

## 型と容量

通常の合計カウンターと固定長のキー集計表を診断専用に置く。
キー集計表は最大65536slot、全所有領域16MiB以内の実験条件とし、実際の型サイズからslot数を縮小してもよい。
キーの可変長要素はrun内の借用参照と正確な比較で扱い、glyph列の複製を保持しない。
ハッシュは探索だけに使い、ハッシュ一致だけで同じキーと判定しない。

表は行ごとにクリアして集計を出力する。
満杯の場合は新しいキーを保存せず、overflow件数を数える。
既存キーの反復数は継続して数え、失われたキーを含む全体分布とは扱わない。
カウンターはu64の飽和と飽和フラグを持ち、完全なログを全イベント分メモリへ蓄積しない。

## 計測の分離

通常性能版と診断版を別ビルドにする。
通常性能版ではキー生成、世代、集計表、カウンター更新をコンパイル時に除去する。
同じ入力の通常版でCPUプロファイルとサイクル数、命令数、時間を採取する。
診断版の処理時間と保持容量は診断費用として別に報告し、高速化率に使わない。

## 実装しないこと

新しい候補索引、判定cache、skip index、規則順序の変更、backtrackの先行評価は実装しない。
比較回数だけから時間削減率を推定しない。
未観測キーや表のoverflowを反復なしと数えない。

## 不変条件

- I1: 診断の有無で全glyph ID、cluster、advance、offset、flags、終了状態が一致する。
- I2: lookupとruleの訪問順、比較順、nested適用順、`max_ops` の消費とunsafe範囲更新を維持する。
- I3: 診断用の所有領域は所定の上限内で、overflowと飽和を明示する。
- I4: 通常性能版は診断処理と追加保持領域を含まない。

| 条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 同じ先頭比較の反復 | キー一致、結果、失敗境界を照合する | I1, I2 |
| skipするmark、maskやsyllableの違い | 異なる条件を区別する | I1, I2 |
| nested適用とbuffer変異 | 世代を越えた反復を混ぜない | I2 |
| input、lookahead、backtrackでの各失敗 | 前払い比較数と座標系を区別する | I1, I2 |
| 空表、上限直前、満杯 | overflowを記録して処理を続ける | I3 |

## 受けいれ条件

- A1: 代表2入力で全出力とflagsが診断前後および既存HB比較と一致する。
- A2: キー別反復数、compiled試行総数、前払い比較数、skip距離、失敗境界の分布を保存する。
- A3: 既存の訪問順と操作数が維持され、表のoverflowと診断費用が報告される。
- A4: 同じ入力の通常版プロファイルと3回以上の性能計測を保存する。
- A5: 結論が共有不能または根拠不足だった場合も `docs/research/` に追記する。

## テスト設計

`root_adr0290_i1_i2_observation_equivalence` で両入力の全出力と順序を照合する。
短い境界入力の `root_adr0290_i2_prefix_keys` で世代、matcher、skip条件の違いを検査する。
`root_adr0290_i3_table_overflow` で小さい表を使い、満杯と飽和の報告を確認する。
I4はビルド設定と生成コードの確認で検証する。
長い入力の順序照合はストリーム比較などを使い、全イベントを無制限に保持しない。

## トレードオフ

厳密なキー比較は診断費用が大きいが、その費用は通常性能測定から除外する。
保守的な世代更新や容量制限による反復数の過小評価を明示する。
次の最適化は、十分な同条件反復と意味論の一致が確認できた場合だけ別のADRで提案する。

## 参考文献

- [root ADR 0284](0284-experiment-shaping-cold-steady-diagnostics.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-counts.tsv` 4行と5行。
- `crates/sofel-shape/src/layout/apply.rs` 330行、2177行、3656行、3690行以降。
