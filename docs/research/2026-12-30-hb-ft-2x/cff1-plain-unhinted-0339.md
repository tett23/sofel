# CFF1 のヒントなし短縮解釈器試行

## 根拠と対象

提案中の [root ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) は、固定済み [root ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) 試行を対照にする。旧 `poc/2x-outline` の0.34〜0.59という HB 比には元 TSV が残っておらず、今回の結果へ転用しない。対照の SourceSansPro `raster 48px` で採った [CPU sample](raw/stacked-native-subset-trial-raster-profile.txt) は main thread 2238標本中、CFF `interpret` 518、`next_ft_token_slice` 263、`push_prev_segment` 141だった。これらは短縮経路の採用率を示さない。

[再適用可能な差分](cff1-plain-unhinted-0339.patch)は `sofel-read/src/cff/plain.rs`、INDEXの同モジュール内部参照、`sofel-font::CffAccel` の CFF1 static プログラム、`sofel-outline` の draw/load・scratch と専用検査だけを含む。CFF2、hinted、HB extents、glyf phantom は変更していない。`patch -p1 --dry-run < ../../docs/research/2026-12-30-hb-ft-2x/cff1-plain-unhinted-0339.patch` は固定0325隔離コピーで8ファイルとも適用可能、exit 0だった。ソースは `.worktrees/hb-ft-2x-cff1-plain-unhinted` に未コミットで置く。

## 正しさ

`cargo test --offline -j2 -p sofel-outline --test cff` は既存11/11成功した。`cargo test --offline -j2 -p sofel-outline --test cff adr0339_ -- --nocapture` は2/2成功した。[生ログ](raw/cff1-plain-unhinted-synthetic-test.log)には、固定シード4000 charstring×2 scale の点・タグ・輪郭終点と draw 命令列の full interpreter 比較、invalid・unsupported 4種の成功結果とエラーの fallback 比較を含む。

`SOFEL_TESTDATA="$PWD/target/testdata" cargo test --offline -j2 -p sofel-glyph-render --test adr0339_cff1_pixels adr0339_source_sans_exact_pixels -- --nocapture` は、SourceSansPro の1942 glyph×32/96 ppem=3884 件で、試行と既存 full interpreter の load 成否、bitmap の位置・寸法・全画素を一致させた。[生ログ](raw/cff1-plain-unhinted-pixels-test.log)は exit 0である。これは FreeType bitmap との全画素照合ではない。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-0339-verify.zsh` は対照・試行の SourceSans 指定 `--once` で stderr各42行、stdoutも含めてバイト一致した。固定全件 `--once --testdata ...` は対照・試行とも exit 0、stderr各425行とstdoutがバイト一致した（[対照](raw/cff1-plain-unhinted-base-all-once.err)、[試行](raw/cff1-plain-unhinted-trial-all-once.err)）。CFF2 と hinted は対象外分岐を通る全件検査に含まれるが、全glyphの個別差分検査ではない。

計時外の別コピー `.worktrees/hb-ft-2x-cff1-plain-diagnostic` に[診断差分](cff1-plain-unhinted-0339-diagnostic.patch)を適用し、`SOFEL_TESTDATA="$PWD/target/testdata" cargo test --offline -j2 -p sofel-outline --lib source_sans_adoption_and_capacity -- --nocapture` は1/1成功した。[生ログ](raw/cff1-plain-unhinted-adoption-test.log)で SourceSans 1942/1942 glyph成功・fallback 0、`PlainWork` inline 2112 byte、point Vec容量256要素=2048 byte、step Vec容量256要素=256 byteだった。追加の[3フォント診断](raw/cff1-plain-unhinted-adoption-all-test.log)は NotoMyanmar 725/725・fallback 0、SourceHan 10452/10452・fallback 0、SourceHan の point Vec容量768要素=6144 byte、step Vec容量256要素=256 byteを報告した。これらの容量は計時本体へ診断を入れずに採った。最初の診断テストは no_std module への `format!` import不足でコンパイル失敗し、診断側だけ修正した。cold準備費は未採取である。

## 計測と照合範囲

`CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/stacked` は2分15秒、exit 0だった。固定対照実行体 SHA-256 は `f2ff0f23acdd7eaee0dc43a678a64b41978d91acc917036956924376187c3351`、試行は `86cea01caab04b48f6a384e0192c260dbc0ccd3e4772a86f7ed69ce7ed467d8d`。双方の C参照、testdata、bench sourceは固定0325版と共通である。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-0339-paired.zsh` は、`outline unscaled|outline 48px|raster 48px` の48項目、対照・試行各3プロセス6 TSVを採った。順序は対照→試行、試行→対照、対照→試行、各項目の予算150msである。値は各版3回の中央値の比で、[全48項目集計](raw/cff1-plain-unhinted-summary.tsv)と[ホスト負荷・時刻](raw/cff1-plain-unhinted-host-load.log)を保存した。

| フォント | 項目 | 試行/対照 cycles | 試行/対照 instructions | 対照→試行 FT cycles 比 | 対照→試行 HB cycles 比 |
| --- | --- | ---: | ---: | ---: | ---: |
| SourceSansPro | outline unscaled | 0.413 | 0.368 | 0.575→0.238 | 1.369→0.563 |
| SourceSansPro | outline 48px | 0.442 | 0.385 | 0.564→0.242 | 1.392→0.612 |
| SourceSansPro | raster 48px | 0.732 | 0.689 | 0.500→0.319 | 参照なし |
| NotoSerifMyanmar | outline unscaled | 0.390 | 0.352 | 0.775→0.299 | 1.378→0.536 |
| NotoSerifMyanmar | outline 48px | 0.416 | 0.373 | 0.753→0.312 | 1.409→0.587 |
| NotoSerifMyanmar | raster 48px | 0.756 | 0.723 | 0.512→0.389 | 参照なし |
| SourceHanSans subset | outline unscaled | 0.379 | 0.335 | 0.655→0.244 | 1.568→0.590 |
| SourceHanSans subset | outline 48px | 0.446 | 0.356 | 0.596→0.259 | 1.467→0.609 |
| SourceHanSans subset | raster 48px | 0.709 | 0.648 | 0.393→0.276 | 参照なし |

`python3 docs/research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-0339-ft-ranges.py` は9条件の各組FT比を[別TSV](raw/cff1-plain-unhinted-ft-ranges.tsv)へ10行で保存した。上表は各版の中央値を割った集約比である一方、各組の試行FT比はSourceSans outline unscaled 0.206〜0.243・48px 0.208〜0.244・raster 0.318〜0.358、NotoMyanmar 0.295〜0.301・0.312〜0.318・0.388〜0.389、SourceHan 0.228〜0.256・0.259〜0.263・0.272〜0.279であり、全3組とも0.5以下だった。

ベンチの `bench/src/main.rs:703-720` は outline の FreeType 参照を `Compare::Yes` とし、全 glyph の Close 以外の**命令件数総和**だけを照合する。HarfBuzz は `Compare::No` で throughput だけを計る。`bench/src/main.rs:950-994` は raster の FreeType 参照と画素値**総和**を別の `checks` で照合するが、timed `b.item` 自体は `Compare::No` である。`--once` 成功は FT の命令列または各 bitmap の直接一致を示さない。上表の FT 値は集約値同等の対象の throughput 比、HB 値は結果照合なしの throughput 比として扱う。この時点では SourceSans の試行と既存 full interpreter の bitmap だけが一致した。後続の root [ADR 0345](../../adr/0345-experiment-cff1-ft-exact-output.md) で3フォントの48px FT bitmapを全件照合した。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-0339-profile.zsh` の最初の試みは `/usr/bin/sample` exit 255、「sample cannot examine process」で失敗し、反復プロセスを停止した。[失敗ログ](raw/cff1-plain-unhinted-base-raster-profile.sample.log)を保存した。parent側の同一scopeの sample を別に採取する。

親が同じ固定実行体の `SOFEL_ONLY=1 SOFEL_SHARD=1/100 SOFEL_PAIRED_MS=30000 --filter 'raster 48px'` で SourceSansPro 1942 glyph を各4秒・1msの `/usr/bin/sample` にかけ、双方成功した。[対照 profile](raw/cff1-plain-unhinted-base-cpu-profile.txt)の main thread は3346標本、full `interpret` が742、`next_ft_token_slice` が351、`push_prev_segment` が198標本だった。[試行 profile](raw/cff1-plain-unhinted-trial-cpu-profile.txt)の main thread は2594標本、`plain_outline` が709、`plain close` が38標本で、旧 full interpreter の上位経路から短縮経路へ移った。raster `cubic` は706→867標本となった。これはサンプリングされた呼出経路の分布であり、単独関数の厳密な実行時間ではない。各[対照 sample log](raw/cff1-plain-unhinted-base-cpu-profile.sample.log)と[試行 sample log](raw/cff1-plain-unhinted-trial-cpu-profile.sample.log)は成功を記す。

FT 向けの三つの CFF1 フォントでは集約値照合を満たし、outline の FT cycles 比は試行で0.238〜0.312、raster 48px は0.276〜0.389だった。後続の[root ADR 0345 直接照合](cff1-ft-exact-0345.md)では3フォント全13,119 glyphについて、対照・試行それぞれ unscaled/48px outline の全命令と48px raster の寸法・全画素が FreeType v40 に一致した。この9条件は FT 出力同等を条件にした性能達成へ算入できる。32/96 ppemの FT 直接画像照合は未実施。HB の `outline` は出力比較が無く、試行比0.536〜0.612で2倍には届かない。
