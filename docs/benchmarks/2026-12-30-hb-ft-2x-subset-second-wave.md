# 先行した少数文字サブセット改善の後半を固定版へ再生する

## 対照、差分、出力

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1で[root ADR 0347](../adr/0347-experiment-subset-second-wave-replay.md)を測った。対照は[root ADR 0337の固定版](2026-12-30-hb-ft-2x-subset-prepared-replay.md)である。先行 `poc/2x-subset` の `1731fd61..556f91e7` から`sofel-subset`と`sofel-read/src/cff`の14ファイルを適用した。[先行差分](../research/2026-12-30-hb-ft-2x/subset-second-wave-prior.patch)は739行追加、254行削除だった。`sofel-write`、共通benchmark、Cライブラリ、font bytes、公開`Object` APIは固定し、対照・試行のsource差分はこの14ファイルだけだった。[manifest](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-manifest.txt)を保存した。

固定版の`sofel-write::Serializer`に先行版の`object_serial`と`extend_with`がないため、最初の`cargo test --offline -j2 -p sofel-subset --lib`は3箇所の未定義メソッドでexit101となった。14ファイル内の[互換補正](../research/2026-12-30-hb-ft-2x/subset-second-wave-compat.patch)では、revert後に再利用され得る非空coverageのobject indexをmemo化せず、空coverageだけを再利用した。pairのbulk書込みは、保持レコードを数えてから固定版の`Serializer::alloc`で必要なバイト数だけ確保する2パスにした。したがって性能値は先行差分を**固定版APIに合わせて補正した版**の値であり、先行branchのbinaryをそのまま測ったものではない。[初回のコンパイル失敗](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-short-test.log)と[修正後の短いテスト](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-short-test-retry.log)を残した。

補正後の`cargo test --offline -j2 -p sofel-subset`は406/406件、`sofel-write --test serialize`は14/14件を通した。前者にroot [ADR 0257](../adr/0257-zero-alloc-subset-csr-dag-and-arena.md)の専用確保テストが含まれる。[subsetテスト](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-tests.log)と[serializerテスト](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-write-tests.log)を保存した。試行のreleaseビルドはfat LTO、1 codegen unit、`-j2 --offline`でexit0となり、`sofel-read`、`sofel-subset`、`sofel-bench`を再コンパイルした。対照binary SHA-256は`b29f16b273c969a36e431afe99ef6b38de62713f940cd6ceb1dcc77c225180af`、試行は`d128f40c5cff2d3f162b9a92059e1c3227d0c353b757b33121fc468607f95abd`である。[ビルドログ](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-release-build.log)を残した。

`SOFEL_0322_NO_HASH=1`の計時外`--once`で、固定72実項目の対照Rust、対照HB、試行Rust、試行HBの144出力を作った。四方向288組を`cmp`で調べると不一致0で、標準エラー84行も対照・試行でbyte一致した。前処理だけの3項目は出力比較から外した。[出力比較](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-byte-comparison.tsv)と[再現コマンド](../research/2026-12-30-hb-ft-2x/verify-subset-second-wave.zsh)を保存した。

## 性能

同じ72実出力と前処理3項目、合計75項目を対照→試行、試行→対照、対照→試行の3組で測った。各processは`SOFEL_PAIRED_MS=150`で、自前cycles・instructionsとHarfBuzzを同じ入力で採った。表は72項目について各項目の3組中央値から比を作り、条件間で幾何平均した値である。1分load averageは386.27～406.28で、短いCPU sampleとの併走可能性があった。壁時計nsは外部負荷の影響を受ける。[計時コマンド](../research/2026-12-30-hb-ft-2x/paired-subset-second-wave.zsh)、[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-host-load.log)、[項目別集計](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-summary.tsv)と6processのTSVを保存した。

| 指標 | 対照/HB | 試行/HB | 試行/対照 |
| --- | ---: | ---: | ---: |
| cycles | 0.4972 | 0.4392 | 0.8903 |
| instructions | 0.5117 | 0.4619 | 0.9031 |
| ns | 0.4878 | 0.4198 | 1.0822 |

実出力72項目の試行/HB cycles幾何平均は、3processそれぞれ0.4379、0.4378、0.4387だった。全体の平均では毎回HBの半分以下を満たすが、項目ごとに3回すべて0.50以下だった件数は対照31/72、試行45/72である。自前cyclesは全体で10.97%減り、命令数は9.69%減った。一方、Robotoの42 glyph retain-gidsは自前cyclesが1.2247倍となり、試行の対HB比は0.3565～0.5061で1回は半分を超えた。自前cyclesが10%を超えて後退した項目はこの1件だった。複数の先行変更と互換補正を合わせた結果なので、個々の寄与はこの測定から分けられない。

## CPU プロファイル

Source Sansの少数文字とRobotoの42 glyph retain-gidsで、対照・試行それぞれ標準QoSの`sample`を4秒採った。Source Sansの主スレッド標本数は対照2,959、試行2,067で、`tables::cff::subset`は523/2,959と481/2,067、`SidMap::add`は39/2,959と43/2,067だった。Robotoの主スレッドは対照2,902、試行2,989で、`Sub::gsubgpos`は585/2,902と600/2,989、`gpos::pair`は181/2,902と104/2,989だった。サンプルの構成と呼出し経路を記録した値であり、これらの標本差を速度比として扱わない。[採取コマンド](../research/2026-12-30-hb-ft-2x/profile-subset-second-wave.zsh)と[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-profile-host-load.log)も保存した。[Source Sans対照](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-sans10-control-profile.txt)、[Source Sans試行](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-sans10-trial-profile.txt)、[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-roboto42-control-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/subset-second-wave-roboto42-trial-profile.txt)を保存した。
