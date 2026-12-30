# CFF1 の FreeType 全glyph直接照合

## 範囲と方法

提案中の [root ADR 0345](../../adr/0345-experiment-cff1-ft-exact-output.md) は、[root ADR 0339 の短縮試行](cff1-plain-unhinted-0339.md)の性能を判定する前に、固定 CFF1 3フォントの FreeType 出力を各glyphで直接確かめる診断である。`bench/src/main.rs:703-720, 950-994` の outline は命令件数総和、raster は画素値総和の照合に留まる。既存 `ft-dump --outline unscaled`、`--outline 48`、`--raster 48` と `sofel-conformance` の同形式の出力を使い、通常の計時コードと production は変更していない。

対照は固定 root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) 試行版 `.worktrees/hb-ft-2x-stacked-native-subset`、試行は root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) `.worktrees/hb-ft-2x-cff1-plain-unhinted` から、診断用の別コピー `.worktrees/hb-ft-2x-cff1-ft-exact-{base,trial}` を作った。[共通テスト差分](cff1-ft-exact-0345.patch)だけを両側に適用し、`cmp` と SHA-256 `4ae040ebdd0e3b4e6f165a0e8f40139f8eb5536a5dc22c5c3bc766ac41850150` で同一テストコードを確認した。`patch -p1 --dry-run < ../../docs/research/2026-12-30-hb-ft-2x/cff1-ft-exact-0345.patch` は固定対照コピーへ exit 0で適用可能だった。最初に手で作ったパッチには hunk header が無く、dry-run が「I can't seem to find a patch in there anywhere.」で停止した。`difflib.unified_diff` で再生成して修復した。

`tools/ft-dump/build.sh "$PWD/target/testdata/freetype" /private/tmp/sofel-0345-ft-dump` は exit 0。FreeType source HEAD は `37515cf56ba3349656049edbed89ffc6f6466f2d`、診断実行体の SHA-256 は `c6042a9e13ce45dd2024d0d1d9146b5b01f24098bb9c3cff4b06980c0aeae6e2` である。フォント SHA-256 は SourceSansPro `cd978d919f1c6015f2b61530ece710215762bc39ba54e0b977005582c9b86a1d`、NotoSerifMyanmar `d79096e7dd8c9d50700ce29db334e7d5fd14c8581c166d215698fde3ed21d3c4`、SourceHanSans subset `c1d1f7809747a8b6e1b1392fcd6563d0ae82f984a0492719f1e07122938cccab`。SourceSans の FreeType stdout は[unscaled outline](raw/cff1-ft-exact-0345-reference-sans-outline-unscaled.txt.gz)、[48px outline](raw/cff1-ft-exact-0345-reference-sans-outline.txt.gz)、[48px raster](raw/cff1-ft-exact-0345-reference-sans-raster.txt.gz)に gzip で保存した。

## 全件照合

両コピーで `SOFEL_TESTDATA="$PWD/target/testdata" SOFEL_FT_DUMP=/private/tmp/sofel-0345-ft-dump SOFEL_0345_FONT=NAME cargo test --offline -j2 -p sofel-conformance --test adr0345_cff1_exact adr0345_ -- --nocapture` を SourceSansPro、NotoSerifMyanmar、SourceHanSans subset ごとに実行した。先行の48px試験は `adr0345_outline_48` と `adr0345_raster_48` の2/2、追加の unscaled は `adr0345_outline_unscaled` の1/1で全フォント・両版に通った。`ft_stream::reference` は参照の全glyphを逐次読み、コマンドと overlap/CBox、bitmapの位置・寸法・全画素、エラーを文字列単位で比較した。各ログに `reference_ok=true`、全件数、`mismatches=0` が残る。

| フォント | glyph数 | 対照 unscaled/48 outline/48 raster | 試行 unscaled/48 outline/48 raster | 差分 |
| --- | ---: | ---: | ---: | ---: |
| SourceSansPro | 1,942 | 各1,942 | 各1,942 | 0 |
| NotoSerifMyanmar | 725 | 各725 | 各725 | 0 |
| SourceHanSans subset | 10,452 | 各10,452 | 各10,452 | 0 |
| 合計 | 13,119 | 39,357 | 39,357 | 0 |

[対照 SourceSans](raw/cff1-ft-exact-0345-base-sans.log)、[試行 SourceSans](raw/cff1-ft-exact-0345-trial-sans.log)、[対照 Noto](raw/cff1-ft-exact-0345-base-NotoSerifMyanmar-Regular.log)、[試行 Noto](raw/cff1-ft-exact-0345-trial-NotoSerifMyanmar-Regular.log)、[対照 SourceHan](raw/cff1-ft-exact-0345-base-SourceHanSans-Regular_subset.log)、[試行 SourceHan](raw/cff1-ft-exact-0345-trial-SourceHanSans-Regular_subset.log)に48pxの各2試験を保存した。unscaled は同じ basename に `-unscaled.log` を付けた6本へ保存した。初回の試行側コンパイルは1分12秒、SourceSans 48pxの2試験は試行2.37秒、対照1.03秒だった。これは診断時間であり、root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) の paired throughput とは混ぜない。

`ft-dump --outline unscaled` は `tools/ft-dump/ft-dump.c:198-200, 622-630` で `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` を使う。共通ベンチの `outline unscaled` も同じ unscaled 意味であり、`--outline 0` は `tools/ft-dump/ft-dump.c:1432-1437` のサイズ検査で受け付けない。48pxの outline/raster はそれぞれ `FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP` を使う。これにより root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) の3フォントについて、先の FT throughput 比の全3条件は個別出力の一致を満たした。HB outline の出力一致は依然として検証していない。

固定対照・試行は同じ診断実行体と同じフォント実体を参照し、診断テスト source の SHA-256 も両側で一致した。[指紋とflagsの manifest](raw/cff1-ft-exact-0345-manifest.txt)には、共通 bench 3ソースの `cmp` 成功と共通 FreeType archive の SHA-256 `da91384ae5bbcbeaf29d7549189bc747df9e84739a2b0f4c0d2c8e0fb328e6b8` も記した。`tools/ft-dump/build.sh:100-113` の診断実行体は `-O2 -w -DFT2_BUILD_LIBRARY -DSOFEL_FT_DUMP_SVG -DSOFEL_FT_DUMP_GXVALID` でビルドした。`--outline unscaled/48` は `FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP` と、unscaled時だけ `FT_LOAD_NO_SCALE`、`--raster 48` は同じ無ヒント load と `FT_RENDER_MODE_NORMAL` を使う（`tools/ft-dump/ft-dump.c:622-630, 675-707`）。共通ベンチ C shim の `bft_outline`・`bft_render` も同じフラグと描画モードを使う（`bench/c/shim.c:118-124, 205-212`）。この出力段の条件は両側で同一である。

共通テストを `rustfmt --edition 2024` で整形し、`rustfmt --edition 2024 --check` exit 0を確認した。この整形後の source SHA-256 は上記 `4ae040eb...` で両コピーに一致する。整形前と同じ比較ロジックで、SourceSans の3条件を対照・試行それぞれ再実行して3/3・差0だった（[対照](raw/cff1-ft-exact-0345-base-formatted-sans.log)、[試行](raw/cff1-ft-exact-0345-trial-formatted-sans.log)）。NotoMyanmarとSourceHanのログは整形前の同一比較ロジックによる結果である。

空き容量の減少により、照合完了後に対照・試行の診断で生成した dev cache だけを片付けた。診断ソースと生ログ、前後の release ベンチマークバイナリは保持した。移動先を分けた Cargo の dry-run と実行の出力を保存した。[対照 dry-run](raw/cff1-ft-exact-0345-base-dev-clean-dry.log)・[試行 dry-run](raw/cff1-ft-exact-0345-trial-dev-clean-dry.log)・[対照 clean](raw/cff1-ft-exact-0345-base-dev-clean.log)・[試行 clean](raw/cff1-ft-exact-0345-trial-dev-clean.log)
