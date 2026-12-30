# 公開済み TrueType 関数の CALL frame を同じループで処理する試行

## 比較条件と出力

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で測った。対照は [root ADR 0320 の測定済み版](2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)であり、試行は `crates/sofel-outline/src/tt_hint.rs` の公開済み関数の CALL/LOOPCALL frame だけを変えた。5つの共通 benchmark ファイル、5フォント、FT/HB/shim の静的ライブラリは両版で SHA-256 が一致した。fat LTO、1 codegen unit で各版の release binary を用意した。[入力 manifest](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-manifest.txt)と[実装差分](../research/2026-12-30-hb-ft-2x/native-call-frame-trial.patch)を保存した。

計時外の `--native-verify` で、5フォントの7,749 glyph × Normal/Light の全15,498件は、対照と試行の双方で FreeType v40 2.15.0 と点座標、生タグ、輪郭終点、advance、成否が一致した。両版の照合出力も byte 一致した。新規 face と size を設定して最初の glyph を読む cold face のテストも、5フォント × 2 target × 3回の30組で FreeType と同じ各フィールドを返した。[対照の全件照合](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-base-verify.err)、[試行の全件照合](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-trial-verify.err)、[cold face 照合](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-cold-test.log)に残した。

`SOFEL_PAIRED_MS=150`、`--filter 'native hint 16px '` で対照→試行、試行→対照、対照→試行の3組を直列に採った。各プロセスは25項目で、warmとcold faceの各Normal/Light 10項目、保持済みの Font/instance と Scratch から新規 Outlines を作る first load 5項目を別に集計した。cold face は読み込み済みの同じ font bytes から新規 face と size を設定する。各項目の3プロセス中央値から自前 / FreeType および試行 / 対照の比を作り、条件間を幾何平均した。比較中の1分 load average は455.36～473.42であり、wall-clock ns は外部負荷の影響を受ける。サイクル数と命令数も併記する。

## 結果

| 経路 | 条件数 | 試行 / 対照 cycles | 試行 / 対照 instructions | 対照 / FT cycles | 試行 / FT cycles |
| --- | ---: | ---: | ---: | ---: | ---: |
| warm、Normal・Light | 10 | 1.0019 | 0.9901 | 1.1451 | 1.1056 |
| cold face、Normal・Light | 10 | 1.0293 | 1.0034 | 0.4846 | 0.4895 |
| first load | 5 | 1.0371 | 1.0070 | 対象なし | 対象なし |

warm の試行 / 対照 cycles は0.19%増え、cold face は2.93%増えた。Comfortaa Normal の warm cycles は試行 / 対照1.0793、Light は0.9936だった。warm で FT 比0.50以下は両版とも0/10。cold face で FT 比0.50以下は中央値で対照・試行とも8/10だが、試行の3反復すべてが0.50以下の条件は7/10で、[対照となる root ADR 0320 の測定](2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)の8/10より少ない。したがってこの単独変更は2倍目標への改善にならず、採用を見送る。FT を含む比は双方の測定変動も受けるため、自前の試行 / 対照 cycles を変更の主な評価値にした。

壁時計の試行 / 対照は warm 1.1472、cold face 1.2054、first load 1.0971、命令数の試行 / 対照は表の通りだった。各条件の値と3反復の範囲は[集計](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-summary.tsv)に、6プロセスの生値と実行時負荷は[raw](../research/2026-12-30-hb-ft-2x/raw/)に残した。

別の `--once --filter 'native hint'` で最大 RSS を1プロセスずつ採ると、対照131,825,664 B、試行135,102,464 Bで、試行は3,276,800 B（2.49%）多かった。両プロセスとも exit 0で、計時表示を除いた標準エラーの45行は byte 一致した。標準出力はともに0行だった。[対照の time ログ](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-base-once.err)と[試行の time ログ](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-trial-once.err)に残した。この RSS は単発実行の最大値であり、3組の中央値ではない。

## CPU プロファイル

Roboto と Comfortaa の warm Normal を `sample` で対照・試行それぞれ4秒ずつ採取した。Comfortaa の対照では `State::execute_frame` の再帰 frame が1,550→1,548→1,513→1,432→1,315標本と続く stack が見えた。試行ではその公開済み関数の深い再帰 stack は上位経路に現れず、`execute_frame` 内の処理が同じ frame に分布した。frame 処理の形は変わったが、上の paired cycles は改善しなかった。サンプル標本数は CPU 時間の削減率として扱わない。

- [Comfortaa 対照](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-comfortaa-base-profile.txt)、[Comfortaa 試行](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-comfortaa-trial-profile.txt)、[Roboto 対照](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-roboto-base-profile.txt)、[Roboto 試行](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-roboto-trial-profile.txt)

## テスト中の失敗

最初の合成テストは IDEF の定義数をテスト側で設定せず2/3で失敗した。設定を直した再試行は3/3、outline lib 全体は81/81、実フォントの TrueType hint は12/12に通った。[初回](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-targeted-test.log)、[再試行](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-targeted-test-retry.log)、[lib](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-lib-test.log)、[実フォント](../research/2026-12-30-hb-ft-2x/raw/native-call-frame-tt-hint-test.log)を保存した。
