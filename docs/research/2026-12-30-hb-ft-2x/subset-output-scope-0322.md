# root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md): サブセット出力ハッシュの計時範囲

## 概要

固定基準 `675e3109` と root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) の共通 helper およびベンチ差分から、対照とサブセット一括処理の試行を分けた。
提案した root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) は `docs/adr/0322-experiment-subset-output-hash-outside-timing.md` にある。
両版へ同じ[計測差分](subset-output-scope-common.patch)を適用し、FNV-1a を含む既定モードと、出力の生成および解放を残して FNV-1a を計時から除くモードを比較する。
計時外の固定72項目は Rust と HB の全バイトが対照・試行の両側で一致した。
実サブセット72項目の試行/対照 cycles は、FNV 込み0.681836、長さモード0.593683だった。
長さモードの HB 比は試行0.573729で、72項目全体の2倍には届かなかった。

## 測定経路

```mermaid
flowchart TD
  Font["固定フォントと選択文字"] --> Control["0315 共通 helper 対照"]
  Font --> Trial["0315 subset 差分試行"]
  Control --> Fnv["既定: 全出力の FNV-1a"]
  Trial --> Fnv
  Control --> Len["別モード: 出力長を消費"]
  Trial --> Len
  Control --> Bytes["計時外: Rust と HB の全バイト保存"]
  Trial --> Bytes
```

## 範囲と準備

`git archive 675e3109` から `.worktrees/hb-ft-2x-subset-output-scope` と `.worktrees/hb-ft-2x-subset-output-scope-trial` を作った。
両側へ `subset-table-bulk-shared-helper.patch` と `subset-table-bulk-bench.patch` を適用し、試行側の `crates/sofel-subset` 16ファイルだけに `subset-table-bulk-trial.patch` を適用した。
`git show 6b73da8f:<path>` とのバイト照合は16/16一致した。
`bench/src/subset.rs`、`bench/src/ffi.rs`、`bench/c/shim.c`、`bench/src/variation_deltas.rs` は両側で同一にした。

HarfBuzz と FreeType の固定 archive は root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) と同一で、それぞれ SHA-256 が `9dbd48d76d6e8a83ccfdccf2b26ff0369b4fe2e36320169d6aa09eff384800c3` と `da91384ae5bbcbeaf29d7549189bc747df9e84739a2b0f4c0d2c8e0fb328e6b8` だった。
共通 shim は `cc -O2 -DNDEBUG` でコンパイルし、`nm -g` で `bhb_subset_face_unhashed` と `bhb_subset_unhashed` の二つの symbol を確かめた。
`cc -fsyntax-only -Wall -Wextra` は終了コード0で、既存の未使用引数の警告が64件出た。

## 失敗と修復

最初の `cargo test --offline -j2 --manifest-path bench/Cargo.toml --bin sofel-bench root_adr0322_i2_output_paths_separate_rust_and_hb --target-dir target/diag` は、既存の `variation_deltas.rs` のテスト用 `Bench` 初期値に `number` がなく、E0063で停止した。
共通のテスト初期値に `number: 0` を1行足して再実行すると、対照と試行で対象テストが各1/1成功した。
[初回エラー](raw/subset-output-scope-control-test.log)、[対照再試験](raw/subset-output-scope-control-test-retry.log)と[試行試験](raw/subset-output-scope-trial-test.log)を保存した。

release driver の初回は `zsh` の `EPOCHSECONDS` が未定義で、trial 差分の逆適用直後、ビルド前に停止した。
`date +%s` に変更して対照のビルドから再開した。
[初回 driver](raw/subset-output-scope-build-driver.log)、[再開 driver](raw/subset-output-scope-build-driver-retry.log)と[実行スクリプト](raw/subset-output-scope-build.zsh)を残した。

## 短い検査

`cargo test --offline -j2 --manifest-path bench/Cargo.toml --bin sofel-bench root_adr0322 --target-dir target/diag` は両版2/2成功した。
Roboto の先頭10 Unicodeで、Rust の subset 出力と HB blob の保存バイト列および長さが一致した。
[対照](raw/subset-output-scope-control-tests-final.log)と[試行](raw/subset-output-scope-trial-tests-final.log)のログを保存した。

## release と全出力照合

`SOFEL_0322_RESUME_CONTROL=1 zsh /private/tmp/sofel-0322-build.zsh` は `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/paired` を対照・試行に順に実行した。
対照は464秒、試行は391秒で exit 0 だった。
固定実行体 SHA-256 は対照 `56c3802a37e9ed08aa9f587434e0eee5880915295323016575dc36e8dae2edf7`、試行 `df479a26a187fb4323b7532624bf32ae17ede28607f26e37125e979014cf91dd` だった。
[対照](raw/subset-output-scope-control-build.log)と[試行](raw/subset-output-scope-trial-build.log)のビルドログを保存した。

`zsh /private/tmp/sofel-0322-verify.zsh` は両固定実行体の `SOFEL_0322_NO_HASH=1 SOFEL_0322_DUMP_DIR=... --once --filter 'subset (|subset prepared |subset unicode range |preprocess' --testdata ...` を実行し、両側とも exit 0 だった。
各経路で Rust と HB のファイルが72件ずつ、計144件生成された。
`awk -F '\t'` による全項目表の検査では、72項目中の長さ0件数は0だった。
72項目ごとに対照 Rust/HB、試行 Rust/HB、対照/試行 Rust、対照/試行 HB の4組を `cmp -s` で全バイト照合し、288比較の相違は0件だった。
両側の stderr は各84行でバイト一致した。
[照合 driver](raw/subset-output-scope-verify-driver.log)、[全項目表](raw/subset-output-scope-byte-comparison.tsv)と[再実行スクリプト](raw/subset-output-scope-verify.zsh)を保存した。

| 確認対象 | 件数 | 不一致 | 根拠 |
| --- | ---: | ---: | --- |
| 対照の Rust/HB | 72 | 0 | 全項目表 |
| 試行の Rust/HB | 72 | 0 | 全項目表 |
| 対照/試行の Rust | 72 | 0 | 全項目表 |
| 対照/試行の HB | 72 | 0 | 全項目表 |

## 性能と CPU sample

`zsh /private/tmp/sofel-0322-paired.zsh` は FNV/長さモードそれぞれで対照と試行を3プロセスずつ実行し、全12 TSV が各75行だった。
`SOFEL_PAIRED_MS=150` を用い、第2組は対照と試行の順、およびモードの順を反転した。
各項目について同じ番号の試行/対照比を3個取り、その中央値を求めてから項目間の幾何平均を計算した。
[実行スクリプト](raw/subset-output-scope-paired.zsh)、[driver ログ](raw/subset-output-scope-paired-driver.log)、[FNV項目別](raw/subset-output-scope-fnv-summary.tsv)、[長さ項目別](raw/subset-output-scope-len-summary.tsv)と[群別集計](raw/subset-output-scope-route-summary.tsv)を保存した。

| モードと群 | 項目数 | 試行/対照 elapsed | cycles | instructions | HB比 対照→試行 | 試行 HB比≤0.5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| FNV、実出力 | 72 | 0.778229 | 0.681836 | 0.604035 | 0.962025→0.662757 | 13 |
| 長さ、実出力 | 72 | 0.669883 | 0.593683 | 0.565305 | 0.972488→0.573729 | 29 |
| FNV、preprocess | 3 | 1.285642 | 1.098467 | 1.065176 | 0.208021→0.221901 | 2 |
| 長さ、preprocess | 3 | 1.268196 | 1.080417 | 1.066710 | 0.209760→0.215628 | 2 |

長さモードで試行の HB 比が0.50以下の項目は、3回の中央値なら29/72、各反復すべてなら28/72だった。
長さ/FNV の cycles 比は自前対照0.794950、自前試行0.695450、HB対照0.784166、HB試行0.802402である。
同じ比較の elapsed 比は1.137524、1.076048、1.133948、1.248669で、cycles の方向と異なった。
この比較中には別試行0327のビルドが並行していたため、elapsed は負荷条件を含む値として扱う。
[モード間の群別集計](raw/subset-output-scope-hash-cost-summary.tsv)を保存した。

CPU profile は対照・試行の両モードに対して、`--filter 'subset unicode range 10000'`、`SOFEL_SHARD=1/4`、`SOFEL_ONLY=1`、`SOFEL_PAIRED_MS=30000` で起動した各プロセスを3秒後から5秒/1ms間隔で sample した。
この filter は Mplus1p と Source Han Sans の compact/retain の4項目を選び、shard は最初の Mplus1p compact だけを計測する。
sample 後に各プロセスを停止したので、30秒の paired TSV は生成されていない。
`SOFEL_ONLY=1` は `paired::run` 内で参照側の反復を省くが、事前のフォントと HB preprocess の準備は実行され得る。
4本の call graph は `main.rs:1480` の subset 経路と `ours_prepared` または `ours_prepared_len` を示す。

| モード | 対照/試行 | call graph 標本 | 主な top-of-stack 標本 |
| --- | --- | ---: | --- |
| FNV | 対照 | 3,191 | `ours_prepared` の FNV 行 995、`GlyfAccel::glyph` 529 |
| FNV | 試行 | 3,122 | `ours_prepared` の FNV 行 1,726、`cmap::kept_pairs` 144 |
| 長さ | 対照 | 3,652 | `GlyfAccel::glyph` 997、`parse_simple` 835 |
| 長さ | 試行 | 3,681 | `raw_add_vec` 354、`memmove` 285 |

FNV 行は `bench/src/subset.rs:134` の `fnv(&b)` で、長さモードでは同じ箇所が出力長の取得に替わる。
標本数の絶対値はモード間の処理時間が異なるため、個別関数の速度比には使わない。
[FNV対照](raw/subset-output-scope-fnv-control-profile.txt)、[FNV試行](raw/subset-output-scope-fnv-trial-profile.txt)、[長さ対照](raw/subset-output-scope-len-control-profile.txt)と[長さ試行](raw/subset-output-scope-len-trial-profile.txt)を保存した。

## 限界

この試行は計測範囲だけを変え、サブセット本体の追加最適化は行っていない。
72項目の幾何 HB 比0.573729と29/72の到達から、出力同等を伴う全項目2倍は確認できない。
root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) の旧 FNV 込み結果は[既存の性能記録](../../benchmarks/2026-12-30-adr0315-subset-table-bulk.md)に残している。

## 参考文献

- [P1] sofel `675e3109`、`bench/src/subset.rs`、`bench/c/shim.c`、`bench/src/ffi.rs`。
- [P2] sofel `6b73da8f`、`crates/sofel-subset` の16ファイル。
- [P3] sofel、[root ADR 0315 の記録](subset-table-bulk-0315.md)と[予備 FNV 計測](raw/subset-mplus-fnv-baseline.tsv)。
