# TrueTypeネイティブヒンティングのサイズ準備の再利用

この記録は、[ADR 0144](../adr/0144-cache-native-truetype-size-preparation.md) の実装を、同じランナーで `main` と比べた結果である。
最初の比較では、初めて要求する場合がネイティブで延びた。
そのため、命令定義の持ち方を直した版で測り直した。

## 比較条件

各比較は、ワークフロー `.github/workflows/tt-native-0144-measure.yml` と計測用の実行ファイル `bench/src/bin/tt_native_0144.rs` を使った。
ワークフローは、基準の `crates/sofel-outline` で版Aを、計測ブランチの `crates/sofel-outline` で版Bを、ネイティブと `wasm32-wasip1` 向けにビルドする。
計測はA1 B1 B2 A2 B3 A3 A4 B4の順で交互に行い、各欄は4回の値の中央値である。
各回の値は、1回の実行で7回測った時間の中央値である。
フォントはHarfBuzzの `test/subset/data/fonts` のComfortaa-Regular-newとRobotoFlex-Variableで、16 ppemの `HintTarget::Normal` の v40 で読む。
計測の種類は次のとおりである。

- 初回: 新しい `Outlines` を256回作り、それぞれでグリフ36を1回読む。
- 固定: 一つの `Outlines` で全グリフを16 ppemで読む。
- 交互: 一つの `Outlines` で全グリフを16 ppemと17 ppemで交互に読む。

## 最初の比較で初回が延びた

最初の比較では、基準は `4ef44da6`、版Bは計測ブランチ `codex/measure-adr0144-production` の `8a80ec22` である。
ランナーはUbuntu x86-64で、ネイティブの初回の中央値は次のとおりだった。
WASIの初回は延びなかった。
[最初の比較のCI](https://github.com/tett23/sofel/actions/runs/47600673188)

| フォント | A ms | B ms | B/A−1 |
| --- | ---: | ---: | ---: |
| Comfortaa | 12.300 | 12.564 | +2.1% |
| RobotoFlex | 54.607 | 56.616 | +3.7% |

Comfortaaの延びは、命令定義の参照カウントのアトミック操作と考えた。
版Bは関数と命令定義の本体を `Arc<[u8]>` で持ち、CALL、LOOPCALL、定義した命令ごとに本体を複製して捨て、FDEFとIDEFごとに `Arc::make_mut` を通していた。
一時的な計数器で数えると、Comfortaaの初回の1回の読み込みは、CALLとLOOPCALLが100回、FDEFが140回だった。
コマンドは `cargo test -q -p sofel-outline --lib tmp_count_calls -- --nocapture` で、計数器と試験はコミットしていない。

一方、RobotoFlexは `fpgm` と `cvt ` を持たず、同じ計数器でCALL、定義した命令、FDEFがどれも0回だった。
aarch64のmacOSでTime Profilerを取ると、RobotoFlexの初回の時間の約85%は `tt_policy::tricky` の名前の表の走査で、この走査は版Aと版Bで同じコードである。
したがって、RobotoFlexの延びの原因は命令定義ではない。
原因は確かめていないが、変更していない走査のコード配置の違いと推測している。

## 命令定義を貸す版の比較

直した版では、準備を終えたプログラムの定義を共有の表に移し、`execute` がその表を実行中のフレームに貸す。
呼び出しは本体を借りるので、参照カウントに触れない。
実行中のプログラムが定義した本体は、共有の表より優先する手元の表に置き、準備を終えたときに共有の表に移す。

比較の基準は `main` の `3a2e93e1` で、版Bは計測ブランチ `codex/measure-adr0144-fix` の `c184ceda` である。
ランナーはUbuntu 26.04.1 LTS、AMD EPYC 9V45、論理CPU 0、Rust 1.99.1である。
「A範囲」は版Aの4回の最小値と最大値である。
[直した版の比較のCI](https://github.com/tett23/sofel/actions/runs/47793185846)

| 環境 | フォント | 計測 | A ms | B ms | B/A−1 | A範囲 ms |
| --- | --- | --- | ---: | ---: | ---: | --- |
| ネイティブ | Comfortaa | 初回 | 9.861 | 9.811 | -0.51% | 9.650〜10.182 |
| ネイティブ | Comfortaa | 固定 | 37.131 | 12.055 | -67.53% | 36.256〜42.229 |
| ネイティブ | Comfortaa | 交互 | 37.409 | 11.968 | -68.01% | 37.155〜37.604 |
| ネイティブ | RobotoFlex | 初回 | 46.507 | 46.698 | +0.41% | 46.344〜46.687 |
| ネイティブ | RobotoFlex | 固定 | 178.234 | 1.335 | -99.25% | 174.955〜513.414 |
| ネイティブ | RobotoFlex | 交互 | 174.183 | 1.348 | -99.23% | 168.777〜176.217 |
| WASI | Comfortaa | 初回 | 15.018 | 14.528 | -3.26% | 14.797〜15.233 |
| WASI | Comfortaa | 固定 | 54.934 | 17.006 | -69.04% | 53.627〜55.471 |
| WASI | Comfortaa | 交互 | 54.434 | 16.768 | -69.20% | 53.790〜54.976 |
| WASI | RobotoFlex | 初回 | 112.450 | 112.848 | +0.35% | 110.807〜113.719 |
| WASI | RobotoFlex | 固定 | 407.488 | 2.655 | -99.35% | 403.106〜414.863 |
| WASI | RobotoFlex | 交互 | 421.543 | 2.338 | -99.45% | 416.667〜432.738 |

初回の差は、どれも版Aの4回の範囲の幅より小さい。
固定と交互は、ネイティブとWASIのどちらでも短くなった。
RobotoFlexの固定と交互が大きく短くなったのは、版Aがグリフごとに準備をやり直し、そのたびに名前の表を走査していたためと考えている。
同じワークフローで、版Aと版Bの公開関数とC ABIのシンボルの一覧が一致し、`sofel-outline` の単体テストと `tt_hint` のテスト、FreeType適合の `hint_slot` と `hint_selection`、`wasm32-unknown-unknown` のビルドが通った。
