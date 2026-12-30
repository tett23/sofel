# ADR 0342: CFF INDEX の固定幅 offset 読み取りを明示する試行

Status: discarded

## 文脈

[root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の SourceSans 10文字 retain-gids の試行版プロファイルでは、主スレッド1,889標本中260標本が `HbIndex::get_at` にある。`cff::subset` の serialization が String INDEX を読む経路が親で、`get_at` は各項目で開始・終了・末尾の offset を読む。現在の `offset_at` は長さ1～4の slice をイテレータで1バイトずつ畳み込む。0341の ENDCHAR 一括出力は0337に既に含まれており、別の実行差分が必要である。

## 実装すること

測定済みの [root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の隔離版を対照とし、`crates/sofel-read/src/cff/hb.rs` の `HbIndex::offset_at` のバイト解釈だけを、offSize 1～4ごとの明示的な big-endian 読み取りに置換する。`with_data` の const 契約、offsetや data base のキャッシュ、`get_at` の range 判定、CFF sanitizer、subset の呼出順序、公開 API は変えない。範囲外では従来の0を返し、offSize 1～4以外は元のfoldへ戻す。

## 不変条件

offSize 1～4の値、切り詰め、範囲外、0または5以上のサイズ、極端な count/index/位置で旧実装と同じ値と失敗を返す。`with_data` 後は差し替えた slice から読む。固定72実出力は対照・試行・HBで全バイト一致し、前処理3項目は別に扱う。

## 検査と判定

短い全幅・境界テストと `sofel-read` の既存テストを `-j2` で実施する。0337と同じ C 参照、no-hash、QoS、75項目で対照・試行を交互に3プロセス以上測り、72実出力のHB cycles比の各プロセス値と幾何平均、instructions、後退を記録する。SourceSans 10文字 retain-gids の同じ処理範囲を前後で CPU sample し、`get_at` の残存と他のホット箇所を確認する。成功・失敗を `docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットを `docs/benchmarks/` に残す。
