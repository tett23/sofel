# ADR 0288: フォント別の lazy layout cache を上限つきで保持する試行

Status: proposed

## 文脈

文字列workspaceのフォント切替によるlayout cacheの再構築を減らす試行を行う。
[root ADR 0285](0285-experiment-pairglyph-digest-record-walk.md) の実測では、100字の初回とwarmの双方でGPOSキー切替5回、PairGlyphs digest3件、10893レコードの読み込みがあった。
1000字でも双方で39回、38件、19279レコードだった。
同試行はwarmのサイクル比1.071で不採用となったため、走査の変更を含めず、保持寿命だけを独立に評価する。

## 調査した事項

現在のworkspaceはScratch、Rasterizer、BgraImage、canvas、一つのUnicodeBufferを共有する。
buffer内の `LazyLayoutCache` は `sync_tables` でGSUBまたは同期済みGPOSのキーが変わるとリセットされる。
GDEFのvariation値は別途 `sync_gdef_var` が正規化座標の違いで無効化する。
保持する索引だけでなく、class cacheやchain処理の一時領域も同じ構造体に含まれる。

## 実装すること

研究用の明示的な機能で、bufferからlayout cacheだけを取り外し、フォント別の有限poolへ退避できる経路を追加する。
既存の公開APIと既定動作は維持し、研究用入口と型を通常の安定APIへ混ぜない。
UnicodeBuffer/GlyphBufferのglyph配列、位置配列、正規化作業領域、描画workspaceは一組のままにする。
Rasterizer、画像、outline Scratchをフォント数分複製しない。

poolのキーは所有されたフォント登録の世代番号とface indexとする。
フォントblobを借用するpoolの寿命は、登録した全blobより短く制限する。
生ポインターと長さだけで別のblobを同じ登録と扱わず、登録削除時には対応entryも破棄する。
研究ハーネスの固定corpus内でも登録世代を明示し、メモリアドレスの再利用を同一性と扱わない。

run開始時に対象entryのcacheをbufferへ移し、run終了後にglyph出力を消費してから退避する。
既存の `sync_tables`、cmap、GDEF、variationの同期を省略しない。
同じfaceで異なるscript、features、plan、variationへ切り替える試験を含める。
入力依存の一時状態は退避前に破棄し、保持可能な索引と作業用配列を実装時に全フィールド単位で分類する。
入力依存性を確認できないフィールドは保持しない。

## 実験上の保持上限

最初の試行は最大8entry、退避中の追加保持領域合計8MiBを上限とする。
これは研究用の実験パラメーターであり、ライブラリの恒久予算を変更しない。
LRUで追い出し、上限を超える単一cacheは退避せず破棄する。
entry数だけでメモリ上限を満たしたと扱わない。

容量の計数はVecのcapacity、Box、索引の内部配列、BTreeMapのノード領域を含む。
正確な計数または保守的な上界を得られない所有領域は、保持対象から外す。
退避時に上限を判定し、追い出しと破棄の費用を計時に含める。
上限は退避領域に対するものであり、既存の実行中cacheを加えたピーク、allocator overhead、RSSは別に報告する。

## 実装しないこと

全glyph形状のメモ化、lookup結果のメモ化、全layoutの事前構築、既存の操作上限変更は行わない。
未選択lookupを新たに構築しない。
失敗やpanic後のcacheを正常entryとして再登録しない。

## 不変条件

- I1: 対照と試行の全glyph ID、cluster、advance、offset、flags、成功または失敗、全行画像が一致する。
- I2: 同じfaceのplan変更とvariation変更、別faceへの切替で必要な無効化を維持する。
- I3: poolはblobの寿命を越えず、登録世代の違うフォントへcacheを渡さない。
- I4: 退避領域は8entryと8MiBの両上限を満たし、描画用の大きい作業領域を複製しない。

| 入力または条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 同一face、A→B→A | 出力一致と再構築回数の変化を記録する | I1, I2 |
| 同じblobの別face、登録世代変更 | 他のentryを誤使用しない | I2, I3 |
| 同一faceでscript、features、variation変更 | 同期後の出力が新規cacheと一致する | I1, I2 |
| 8件、9件、容量直前と超過 | 所定の追い出しまたは破棄になる | I4 |
| エラー後に別run | 一時状態を持ち越さない | I1, I2 |

## 受けいれ条件

- A1: 固定100、1000、10000字で対照との全位置と全画像が一致する。
- A2: strict 100字はHB FTとも全画像一致を確認し、既存の不一致入力を性能達成に算入しない。
- A3: coldは空pool、warmは同じ事前runを実行した状態として、同一プロセスのHB FTと交互に3回以上測る。
- A4: サイクル数、命令数、経過時間、プロファイル、構築回数、hit/miss/eviction、保持容量、ピーク、RSSを記録する。
- A5: 失敗と退行も `docs/research/` に追記し、計測スナップショットを `docs/benchmarks/` に保存する。

## テスト設計

`root_adr0288_i1_i2_cache_switch` で表の切替条件を新規cacheと全要素比較する。
`root_adr0288_i3_registration_lifetime` で寿命制約と世代変更を検査する。
`root_adr0288_i4_retention_limits` でentry数と容量の境界、巨大cacheの破棄を検査する。
診断カウンターは性能測定ビルドから除去する。
HB FT側の既存face別cacheも同じcold/warm準備範囲で扱い、準備費を隠さない。

## トレードオフ

保持容量とentry探索が増え、9face以上では追い出しが再構築費を増やす可能性がある。
保持によって省ける処理はdigest以外も含むが、既存181/2420標本の7.48%をそのまま全効果と見積もらない。
100字だけの改善を全入力へ一般化せず、容量と命令数の退行も採否へ含める。

## 参考文献

- [root ADR 0285](0285-experiment-pairglyph-digest-record-walk.md)
- `docs/benchmarks/2026-12-30-hb-ft-2x-gpos-pairglyph-digest.md` 9行から13行。
- `crates/sofel-shape/src/buffer.rs` 1198行、1333行、1368行、1405行。
- `crates/sofel-shape/src/layout/apply.rs` 4725行。
- `.worktrees/hb-ft-2x-string-workspace/docs/research/2026-12-06-diverse-char-rendering/src/main.rs` 1848行。
