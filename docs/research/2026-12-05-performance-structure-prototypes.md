# 性能の構造別試作と受けいれ条件

[root ADR 0118](../adr/0118-profile-roadmap-performance-cases.md) は、互換機能の完了時点を基準に全項目を測り、改善ごとに差の原因と出力を確かめる手順を定めた。この文書は、その基準計測の証拠と、後続の試作で確かめた範囲を記録する。試作の結果は採用する実装の決定ではない。

## 基準計測と A1

互換機能の完了時点は sofel `cf5660ad430d03f47fdf7d9cfa9a24dcb160354c` である。[Benchmark records の run 47350971500](https://github.com/tett23/sofel/actions/runs/47350971500) の試行2から、[Linux x64 の原本](../benchmarks/2026-12-04-post-compatibility-baseline-ci-linux-x64.md) と [macOS arm64 の原本](../benchmarks/2026-12-04-post-compatibility-baseline-ci-macos-arm64.md) を取得した。Artifact の ZIP の SHA-256 は GitHub が示す digest と一致し、配置した Markdown は原本とバイト単位で一致した。

両 OS の記録には、CPU、ランナー画像、Rust、Wasmtime、HarfBuzz、FreeType の版がある。各 OS のネイティブと wasm の表はそれぞれ350行で、4表の項目名とフォント名の並びが一致した。各表では FreeType の値が157行、HarfBuzz の値が253行、両方の値が74行にある。参照の無い14行は COLRv1 の記録と HVAR/MVAR の内部計測で、参照欄を `—` としている。sofel と、値のある参照側の中央値および中央絶対偏差に欠落は無かった。これらは [root ADR 0118 A1](../adr/0118-profile-roadmap-performance-cases.md#受けいれ条件) の入力、環境、時間の確認に使える。

原本の取得コマンドは `gh api repos/tett23/sofel/actions/artifacts/15863327871/zip > /tmp/sofel-adr0118-linux.zip` と `gh api repos/tett23/sofel/actions/artifacts/15862872283/zip > /tmp/sofel-adr0118-macos.zip` だった。`shasum -a 256` の結果は順に `7d026a1d3b424f91a3c0c44aca64492416673225c392997dd9165a8671ac2d29` と `5ba5f62020c5f9dadf1574a5072b76b8a361b16d20be1b04c639c72f1594962f` である。`awk -F'|'` で表と数値欄を数えると各表350行、中央値と中央絶対偏差の欠落0件だった。項目名とフォント名の列を抜き出して `cmp -s` で比べた3組は、すべて終了コード0だった。

## 改善ごとの証拠と A2

既に実装した CFF charset の範囲探索には、[root ADR 0119](../adr/0119-stream-cff-subset-charset-ranges.md) に原因と変更範囲があり、[変更前後の記録](../benchmarks/2026-12-05-cff-charset-ranges.md) に同条件の2回の計時と4組の照合がある。連鎖コンテキストの ClassDef には、[root ADR 0120](../adr/0120-cache-chaining-context-classdefs.md) にプロファイルと変更範囲があり、[容量別の記録](../benchmarks/2026-12-04-chaining-classdef-cache.md) に変更前後と対照項目の時間がある。[PR #439 の CI](https://github.com/tett23/sofel/actions/runs/47353125668) と [PR #440 の CI](https://github.com/tett23/sofel/actions/runs/47361934971) は成功し、両 PR とも Linux と macOS の適合テストのジョブが成功した。

今後の改善で [root ADR 0118 A2](../adr/0118-profile-roadmap-performance-cases.md#受けいれ条件) を満たすには、採用する変更の ADR にプロファイルと一つずつ切り分けた結果を記し、対象と対照を同じ条件で変更前後に測る必要がある。改善 PR では対象の適合テストを通し、出力が変わらないこと、または採択した例外の内側だけで変わることを確かめる。

## Duployan の mark filtering set 試作

隔離コピー `target/wt/probe-shaping-structures` では、GDEF の mark filtering set を、各集合の整列したグリフ ID の連続 arena と範囲索引に展開した。元の実装は lookup ごとに集合のオフセットから Coverage を探す。Coverage が読めない場合や容量上限を超える場合などは元の探索に戻す。Duployan では123集合に3847要素あり、70集合が Coverage 形式1、53集合が形式2だった。最大の集合は459要素で、索引用 Vec の capacity に基づく確保量は13,192 Bだった（Vec 本体と allocator の管理領域を除く）。

`CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 cargo test --release --offline -p sofel-shape duployan_mark_sets_match_original -- --nocapture` は1件成功し、123集合×11,529グリフについて元の Coverage と索引の判定が一致した。`sh bench/build-c.sh aarch64-apple-darwin` と基準・試作それぞれの `cargo build --release --offline --manifest-path bench/Cargo.toml --bin sofel-bench` は終了コード0だった。ベンチのシェーピング照合は、HarfBuzz の全行とグリフ、クラスタ、位置、フラグを比較する。

計時は macOS 27.0 arm64、Apple M1 Max、Rust 1.100.0 で、標本数だけ30から7へ減らし、ウォームアップ3回、最短バッチ10 ms とした。先行計時では Duployan 全文の sofel が基準7,851,733.9 ±195,061.2 µs、試作4,860,621.5 ±101,253.4 µsだった。ただし、先頭行では基準26,209.9 ±131.3 µs、試作26,986.9 ±715.9 µsで、参照 HarfBuzz も計時間で6,431.5 →10,624.8 µsと変動した。Roboto 英文の対照は基準23,621.1 ±97.3 µs、試作23,656.1 ±310.3 µsだった。いずれも中央値 ±中央絶対偏差で、ベンチの出力照合は成功した。

最終ソースの隣接再計時では、試作→基準の順で Duployan 全文が7,358,812.8 ±420,001.3 →8,327,403.8 ±658,338.4 µs、同じ回の HarfBuzz 全文が1,808,109.2 →2,827,800.1 µsと56%変動した。この組の差は効果判定に使わない。

ほかのビルドと計時が終わった後の基準→試作の再試行では、全文が7,865,117.4 ±387,298.6 →4,791,063.6 ±32,019.5 µsで39.1%減り、先頭行は26,628.8 ±331.0 →16,983.7 ±71.5 µsだった。両コマンドは終了コード0で出力照合も通ったが、HarfBuzz 全文は同じ組でも2,686,204.1 →1,799,204.9 µsと33.0%動いた。先頭行の HarfBuzz は6,343.9 →6,560.0 µsだった。再現コマンドは基準が `target/sofel-bench-base-7 --testdata target/testdata --filter duployan.txt`、試作が `bench/target/release/sofel-bench --testdata target/testdata --filter duployan.txt` で、最終組の原表は `/tmp/sofel-shape-{base,index}-last-duploy.txt` にある。

最終組の試作は先行組と近い一方で、中間組の大きな揺れは残るため、改善幅と原因の帰属は暫定であり、別ホストで再確認する必要がある。

## RobotoFlex のラスタライズ試作

隔離コピー `target/wt/probe-raster-structures` の `9bf7ff6c` から、`crates/sofel-raster/src/lib.rs` の `add_samples` を、画素内の端と連続する全画素の区間に分けて加算する試作を行った。元の実装は画素ごとに対象の範囲を計算する。参照用の `sh scripts/build-bench-c.sh` は取得時に DNS エラーが出たが、手元の C 静的ライブラリ3個を生成した。試作のビルドは `cargo build --release --manifest-path bench/Cargo.toml` が終了コード0、`cargo test -p sofel-raster` は41件成功、失敗0件だった。`SOFEL_BENCH_FONT=RobotoFlex-Variable bench/target/release/sofel-bench --once --testdata target/testdata --filter 'raster '` は5項目の参照照合を通った。

最初の計時はほかの C 参照ライブラリのビルドと重なったため、性能の判断には使わない。別のシェーピング計測が終わった後、`SOFEL_RASTER_OUT=/tmp/sofel-raster-runs-quiet sh /tmp/sofel-raster-measure.sh` で、基準、試作、対照の試作、対照の基準、試作、基準の順に測り直した。対象は RobotoFlex の12、24、48、96 ppem、対照は SourceSerifVariable である。開始直前の1分負荷平均は6.78〜7.76だった。

| RobotoFlex | 基準1 | 試作1 | 試作2 | 基準2 |
| --- | ---: | ---: | ---: | ---: |
| 12 ppem | 6753.8 ±120.8 | 4894.2 ±23.2 | 4482.1 ±73.0 | 4145.2 ±29.3 |
| 24 ppem | 15904.9 ±204.5 | 8658.1 ±35.1 | 9786.4 ±115.8 | 7634.6 ±148.4 |
| 48 ppem | 39901.5 ±791.5 | 19050.2 ±179.4 | 24160.5 ±1261.3 | 17139.4 ±186.5 |
| 96 ppem | 86076.3 ±2990.6 | 54252.9 ±121.6 | 66564.3 ±490.8 | 54732.1 ±1452.6 |

表は sofel の1回当たりの中央値 ±中央絶対偏差、単位は µs である。`/tmp/sofel-raster-runs-quiet/target-{base,trial}-{1,2}.table` に各回の原表がある。対照の SourceSerifVariable 96 ppem は、試作12040.1 ±181.1 µs、基準12230.2 ±289.4 µsだった。同じ基準バイナリでも RobotoFlex 96 ppem は86.08 msから54.73 msへ変わった。外部負荷とキャッシュの影響を分けられないため、この試作の高速化は未確認である。

`sofel-raster` のテストは41件成功した。そのうち [掃き出しのテスト](../../crates/sofel-raster/tests/sweep.rs) は画素列を参照と比べる。実フォントの bench も基準と試作の両方で FreeType との照合を通った。ただし、この bench は画素の集約値を照合し、全画素のバイト列は比べない。RobotoFlex の全画素一致は別の確認が必要である。区間加算は画素ごとの範囲計算を減らす一方、端と連続区間の分岐を増やす。処理区間ごとの計時と安定した対象・対照の再計測を経て、採用するか判断する。

## 可変フォントの位置を作る試作

`9bf7ff6c` の隔離コピーでは、通常の `Location::new` を保ち、試験用の `Location::new_hvar_hb_probe` だけで HVAR の HarfBuzz 用係数を先に作った。座標と gvar の係数は従来どおり作り、GDEF などほかの store と FreeType 用の HVAR 係数は問い合わせるときに計算する。この方式は HVAR/HarfBuzz の位置切り替えに限定され、通常 API の汎用最適化ではない。先に作る係数を減らすかわりに、ほかの store の最初の問い合わせの費用が増える。

計時は macOS 27.0 arm64、Apple M1 Max、Rust 1.100.0 の1つの Rust プロセスで、full と試作を順に測った。`CARGO_TARGET_DIR=/tmp/sofel-var-probe/target cargo run --release --manifest-path /tmp/sofel-var-probe/Cargo.toml > /tmp/sofel-var-probe/results.csv` を実行し、各相を300回ずつ11標本取った。表は中央値 ±中央絶対偏差、単位は µs/回である。「構築+advance」は位置を作ってから `A` の advance を引く。「advance 初回」は計時外で作った位置で最初の advance を引き、「再利用」は同じ位置で照会を繰り返す。

| フォントと指定 | 構築 full → 試作 | 構築+advance full → 試作 | advance 初回 full → 試作 | 再利用 full → 試作 |
| --- | ---: | ---: | ---: | ---: |
| RobotoFlex `wght=499/500` | 16.3006 ±0.1267 → 11.9696 ±0.0781 | 16.2162 ±0.1243 → 12.0828 ±0.3089 | 0.1174 ±0.0072 → 0.0990 ±0.0026 | 0.0992 ±0.0001 → 0.0964 ±0.0001 |
| RobotoFlex `wght=499/500,wdth=130,opsz=72` | 18.5325 ±0.1456 → 12.9068 ±0.1065 | 18.8194 ±0.1561 → 13.2554 ±0.1250 | 0.1237 ±0.0078 → 0.1196 ±0.0122 | 0.1049 ±0.0001 → 0.1046 ±0.0001 |
| SourceSerif `wght=499/500` | 0.8300 ±0.0021 → 0.4886 ±0.0010 | 0.8907 ±0.0121 → 0.5432 ±0.0022 | 0.0414 ±0.0001 → 0.0410 ±0.0001 | 0.0399 ±0.0001 → 0.0400 ±0.0001 |
| AdobeVF `wght=499/500,CNTR=50` | 14.4750 ±0.1847 → 0.3928 ±0.0008 | 14.7497 ±0.1049 → 0.4369 ±0.0007 | 0.0507 ±0.0058 → 0.0397 ±0.0006 | 0.0401 ±0.0001 → 0.0401 ±0.0001 |

上の表は同じプロセスでの sofel の変更前後だけを比べる。RobotoFlex の1軸では構築の所要時間が26.6%、構築+advance が25.5%減少した。省いた経路の最初の照会は遅くなり、RobotoFlex の GDEF は0.4612 → 0.5381 µs、FreeType 用 HVAR は0.0294 → 0.0914 µs だった。AdobeVF の大きな差は CFF2 などの先行構築も省いたためかもしれない（推測）。各表の構築費用と位置の保持メモリはまだ分けていない。

出力は、4条件それぞれで2位置と6グリフの advance 計48結果、2位置と7 store と3行と2算術の計336結果について、full と試作の一致を確認した。座標と FreeType のエラーも一致した。隔離コピー `target/wt/probe-variation-structures` での `CARGO_TARGET_DIR=/tmp/sofel-var-probe/target cargo test --manifest-path Cargo.toml -p sofel-font --lib` は22件成功、失敗0件だった。ただし、全フォントと全グリフ、シェーピングとラスタライズの出力は未照合である。HarfBuzz の独立した計時も無いため、既存の [全項目の基準](2026-12-05-performance-data-structures.md#計測の根拠) にある HarfBuzz 比を更新する値ではない。

## リリースと互換性の条件

[root ADR 0118 A3](../adr/0118-profile-roadmap-performance-cases.md#受けいれ条件) は v1 リリース時の全数計測と、目標を超える項目の記録を求める。`cf5660ad` の350項目×4は開始時の計測であり、v1 の結果ではない。[ロードマップ](../roadmap.md#性能) にもリリース時の計測が残っている。

[root ADR 0118 A4](../adr/0118-profile-roadmap-performance-cases.md#受けいれ条件) は、互換性を外す改善で対象の入力と変わる振る舞いを定め、従来の一致条件との関係を記録するよう求める。性能を理由にする場合は、互換処理を省いた試作の前後計測と、例外の境界を挟むテストも必要である。今回の基準計測と既存の2改善は新しい互換性の例外を採択していない。[root ADR 0117](../adr/0117-omit-redundant-lookup-variation-records.md) の既存の例外は入力と出力差を定め、実行時間の改善は未計測としている。
