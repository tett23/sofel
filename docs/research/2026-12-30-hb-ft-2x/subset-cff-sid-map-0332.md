# CFF SID map の直接索引試行

## 範囲と根拠

提案中の root [ADR 0332](../../adr/0332-experiment-cff-sid-map-dense-low.md) は `docs/adr/0332-experiment-cff-sid-map-dense-low.md` にある。[root ADR 0329 の診断](subset-small-prepared-0329.md)では、SourceSansPro-Regular.otf の prepared Unicode 10 retain-gids の CPU sample で `SidMap::add` が top-of-stack 817標本だった。固定 root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) 試行版の `crates/sofel-subset/src/tables/cff/mod.rs:342-370` は、非標準 SID ごとに `BTreeMap::entry` を呼ぶ。したがって、先行 `d8ed17aa` の低位直接索引は今回の timed 経路に届くとソースと sample の双方から判断した。

同じ先行コミットの `Remap::biased` の疎な subroutine `back.binary_search` は、SourceSans の top-of-stack 上位に現れない。`crates/sofel-subset/src/tables/cff/cs.rs:730-732` の `SubrClosure::iter` は昇順だが、`SidMap` の単独効果を見るため、この差分は含めない。CFF accelerator cache と連続コピーも含めない。

## 隔離差分と正しさ

`.worktrees/hb-ft-2x-subset-output-scope-trial` を `cp -c -R` で `.worktrees/hb-ft-2x-cff-sid-map` へ隔離した。差分は[再適用パッチ](subset-cff-sid-map-0332.patch)の `crates/sofel-subset/src/tables/cff/mod.rs` だけで、`SidMap` の低位 `Vec<u32>` と高位 `BTreeMap` fallback、境界テストを含む。`patch -p1 --dry-run < docs/research/2026-12-30-hb-ft-2x/subset-cff-sid-map-0332.patch` は基準ソースで exit 0 だった。低位の `k=sid-391` は最大65535、論理長は65536要素×4 byte=262144 byteだが、実容量の確認は残る。

`CARGO_INCREMENTAL=0 cargo test --offline -j2 -p sofel-subset adr0332_sid_map --manifest-path Cargo.toml --target-dir target/diag` は境界1/1成功した。標準/未定義、重複、k=65535/65536、`u32::MAX-1`、未登録の戻り値と挿入順を確認した。`CARGO_INCREMENTAL=0 cargo test --offline -j2 -p sofel-subset cff --manifest-path Cargo.toml --target-dir target/diag` は CFF unit 10/10、prepared CFF integration 2/2成功した。

## 計測

`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-build.zsh` は exit 0、offline release `-j2`、fat LTO のビルドは249秒だった。UTC 2026-12-30 10:00:55–10:05:04、基準 `/private/tmp/sofel-0322-trial` の SHA-256 は `df479a26a187fb4323b7532624bf32ae17ede28607f26e37125e979014cf91dd`、試行 `/private/tmp/sofel-0332-sid-map` は `6fbd7e165c693319e8b008afa47a40803f2c288bdb62d63c7896851cf3be3975`。ビルドの生ログは[こちら](raw/subset-cff-sid-map-build.log)である。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-verify.zsh` は exit 0、固定72項目について基準 Rust/試行 Rust、試行 Rust/HarfBuzz、基準 HarfBuzz/試行 HarfBuzz の216全バイト比較で差0だった。[比較 TSV](raw/subset-cff-sid-map-byte-comparison.tsv)、[試行の --once 標準出力](raw/subset-cff-sid-map-once.out)と[標準エラー](raw/subset-cff-sid-map-once.err)を保存した。これは root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) の固定基準出力を再利用した結果である。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-measure.zsh` は exit 0、SourceSans 10 retain の基準/試行×3組の6 TSVはすべて期待した1行だった。UTC 10:06:16–10:06:21に採取し、1/3組は基準→試行、2組は試行→基準だった。root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の全件計測と同じホストで併走した。実行順は[manifest](raw/subset-cff-sid-map-measure-manifest.tsv)、各回は `raw/subset-cff-sid-map-{base,trial}-measure-{1,2,3}.tsv` にある。

`python3 docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-aggregate.py` は exit 0、[集計 TSV](raw/subset-cff-sid-map-summary.tsv)へ3行を出力した。値は各組の「試行÷基準」または「Rust÷HarfBuzz」の比を3組で中央値にしたものである。

| 指標 | 基準中央値 | 試行中央値 | 試行/基準 | Rust/HB 基準→試行 |
| --- | ---: | ---: | ---: | ---: |
| elapsed ns | 271135.4 | 143940.1 | 0.536508 | 1.842900→0.978335 |
| cycles | 474715 | 251904 | 0.536450 | 1.842525→0.978139 |
| instructions | 1912509 | 1190534 | 0.622499 | 1.579688→0.983210 |

対象1件の Rust 側は基準より cycles が約46.4%減ったが、HarfBuzz 比は0.978139で2倍には届かない。root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の並行実行があったため、今回の短い elapsed は他の時期の値と混ぜない。

## 全75項目と CPU sample

`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-all-measure.zsh` は exit 0、3組×両版の6プロセスはすべて75行だった。UTC 10:08:00–10:10:17、1/3組は基準→試行、2組は試行→基準、root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の全件計測と併走した。[manifest](raw/subset-cff-sid-map-all-measure-manifest.tsv)と `raw/subset-cff-sid-map-all-{base,trial}-{1,2,3}.tsv` に各値を保存した。75行のうち3行は `preprocess` で出力72項目とは別である。

`python3 docs/research/2026-12-30-hb-ft-2x/raw/subset-cff-sid-map-all-aggregate.py` は exit 0、75行の[項目別集計](raw/subset-cff-sid-map-all-summary.tsv)を作った。72出力項目の試行/基準 cycles 比中央値0.994563、instructions 比中央値0.998816だった。Rust/HarfBuzz cycles 比が0.5以下の項目は基準29/72、試行30/72で、試行の3組すべてで0.5以下も30/72だった。SourceSans 8項目の試行/基準 cycles 比中央値は0.899920である。

5%以上の cycles 後退を示したのは Roboto-Regular の `subset (2322 characters)` が1.062314、同 `subset prepared (42 glyphs, retain-gids)` が1.064269、Roboto-Regular.ttf の `subset unicode range 512` が1.051370の3件だった。同じ3件の instructions 比はそれぞれ0.999139、0.996253、0.999062だった。変更箇所は CFF SID map だけで、これらの glyph は glyf 経路のため、0325併走と短い測定による揺れの可能性がある。ただし真の後退かどうかは単独再測定していない。

親が同じ SourceSans 10 retain を `SOFEL_0322_NO_HASH=1 SOFEL_ONLY=1 SOFEL_PAIRED_MS=30000` で各版5秒/1ms sample した。[基準 profile](raw/subset-cff-sid-map-base-profile-1.txt)の main thread は3103標本、`ours_prepared_len` の下の `SidMap::add` は top-of-stack 727標本だった。[試行 profile](raw/subset-cff-sid-map-trial-profile-1.txt)は main thread 2548標本、`SidMap::add` は85標本になった。両方の call graph は `Bench::item`→`ours_prepared_len`→CFF create を含む。sample は関数ごとの実行時間を厳密には示さないが、対比較の cycles 減少と経路が整合する。

固定 corpus の保持容量は、release 版から別に clone した `.worktrees/hb-ft-2x-cff-sid-map-diag` に[計時外の診断差分](subset-cff-sid-map-capacity-diagnostic.patch)を当てて測った。`patch -p1 --dry-run` は release 版ソースに対し exit 0だった。最初の `cargo test --offline -j2 -p sofel-subset source_sans_capacity_diagnostic -- --nocapture` は no-std crate で `std` と `println!` を明示せず E0433など3件で失敗した。[失敗ログ](raw/subset-cff-sid-map-capacity-test-first.log)を保存し、診断モジュールだけに `extern crate std` と `std::println!` を付けて再実行した。

最終的に同コマンドは1/1成功し、選択 Unicode は `[32,33,34,35,36,37,38,39,40,41]`、計時に使った固定 SourceSans 10 retain の出力全バイトと一致した。[診断ログ](raw/subset-cff-sid-map-capacity-bytecheck.log)では `SidMap.low` は長さ1714・容量3422要素=13688 byte、`vector` は長さ1536・容量2048要素=8192 byte、`high` は0要素だった。この2つの Vec の保持容量は合計21880 byteである。診断コードは release 実行体と[本試行パッチ](subset-cff-sid-map-0332.patch)に含まれず、計時値へ混入していない。

72出力項目の全バイト一致は確認済みで、性能達成は30/72の項目に限定される。Roboto の3件の cycles 後退は短い併走計測のため未確定であり、追加診断は別試行とする。
