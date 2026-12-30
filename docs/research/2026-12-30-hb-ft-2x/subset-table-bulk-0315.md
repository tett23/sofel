# root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md): サブセットのテーブル一括処理試行

## 実行前の差分検査

隔離コピー `.worktrees/hb-ft-2x-subset-table-bulk` は親 Git tree の下にあり、最初の `git apply --check /Users/tett23/repositories/src/github.com/tett23/sofel/docs/research/2026-12-30-hb-ft-2x/subset-table-bulk-trial.patch` は exit 0 を返したが、差分を検査していなかった。`git apply --check --verbose` の出力は `crates/sofel-subset` の16ファイルすべて `Skipped patch` だった。この exit 0 を適用可能性の確認成功と報告したのは誤りである。実行前に判明したため、試行コードと計測値には影響していない。

修正後の `/private/tmp/sofel-0315-run.zsh:12-19` は `patch -p1 --dry-run` の後に `patch -p1` で適用し、変更ファイルが16件あることを検査して、`git show 6b73da8f:<file> | cmp <file> -` によって最終 blob を照合した。`git diff --name-only c8bb480b 6b73da8f -- crates/sofel-subset | wc -l` は16件。隔離コピーでの `patch -p1 --dry-run < docs/research/2026-12-30-hb-ft-2x/subset-table-bulk-trial.patch` は16ファイルを表示して exit 0だった。

## 初回失敗と修復

`zsh /private/tmp/sofel-0315-run.zsh` の初回実行では、対照の fat LTO release が12分48秒で成功し、`/private/tmp/sofel-0315-control` を保存した。対照の `--once` は75件のサブセット出力を保存した。16ファイルを実適用して期待 blob との照合を通した後、試行のコンパイルは exit 101 で止まった。[失敗ログ](raw/subset-table-bulk-trial-build-first-failure.log)には `Serializer::alloc` が3箇所、`Serializer::note_held` が1箇所で不足した E0599 がある。この時点で試行の出力照合と計時は未実施である。

未コミットの root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) は共通 helper を `u16s`、`alloc`、`note_held` に訂正した。`alloc` は現行 `zeros` のゼロ初期化とピーク更新を用い、`note_held` は stack と packed object に外部保持量を加えてピークを更新する。両経路に同じ helper を置いて対照を再ビルドし、元の75件の出力バイト照合と3プロセスの対比較を実行した。初回の失敗を性能比較に含めない。

`cargo test --offline --manifest-path crates/sofel-write/Cargo.toml --test serialize -j2` は14件成功、`cargo test --offline --manifest-path crates/sofel-subset/Cargo.toml -j2` は38グループ計402件成功した。[write テストログ](raw/subset-table-bulk-write-tests.log)と[subset テストログ](raw/subset-table-bulk-subset-tests.log)を保存した。trial 差分を `patch -p1 -R` で反転した後、`git show 675e3109:<file> | cmp <file> -` を16ファイルすべてに実行して一致した。共通 helper 差分の逆適用 dry-run は2ファイル成功した。

共通 helper 付き対照を同じ `target/paired` で再ビルドし、fat LTO release は24分13秒、exit 0 だった。trial 差分を再適用して `git show 6b73da8f:<file> | cmp <file> -` の16件をすべて通し、試行版の増分 release は9分51秒、exit 0 だった。[対照ビルド](raw/subset-table-bulk-control-helper-build.log)と[試行ビルド](raw/subset-table-bulk-trial-helper-build.log)を保存した。固定バイナリの SHA-256 は対照 `070d57e2cf699f0da5f21ca1cdd50d74ae882d8ea5f0d39cd42adbd7d8804336`、試行 `68937e5e59b32e19978358cf05d69796fef2a3fe308891b2521f05f17ee0c884`。

両バイナリで `SOFEL_0300_G_DUMP_DIR=... sofel-bench --once --filter 'subset (|subset prepared |subset unicode range |preprocess' --testdata target/testdata` を実行し、各 exit 0。Python で75件のファイル名とバイト列を照合し、75/75一致、非空72、空の失敗 marker 3だった。[バイト比較](raw/subset-table-bulk-helper-byte-comparison.tsv)と[対照ログ](raw/subset-table-bulk-control-helper-once.err)、[試行ログ](raw/subset-table-bulk-trial-helper-once.err)を保存した。`diff -u` で両 `--once` ログも一致した。最初の広い `--filter 'subset|preprocess'` では control のログ113行のうち対象 item 75行、その他38行を拾った。明示フィルタのログ84行は対象 item 75行、フォント glyph 数9行であり、広いフィルタは対象外 item を29行余計に拾っていた。性能計時は明示フィルタを使う。

## 性能とプロファイル

`zsh /private/tmp/sofel-0315-paired-helper.zsh` は `SOFEL_PAIRED_MS=150`、上記の明示フィルタ、C-T / T-C / C-T の3組を実行し、6 TSV 全て75行と item prefix 正常、exit 0 だった。[計測スクリプトの写し](raw/subset-table-bulk-paired-helper.zsh)を保存した。[項目別集計](raw/subset-table-bulk-helper-summary.tsv)は `python3 docs/research/2026-12-30-hb-ft-2x/summarize-paired.py <control prefix> <trial prefix>` で作り、[経過時間集計](raw/subset-table-bulk-helper-elapsed-summary.tsv)も同じ3組の試行/対照比の中央値から作った。72実サブセットの幾何平均は cycles 0.687221、instructions 0.604088、経過時間 0.769747。HB 比は0.957853→0.664926、0.50以下は0→12件だった。3 preprocess は cycles 1.087886、instructions 1.067073、経過時間 1.339102。Roboto preprocess は cycles 1.319059、instructions 1.274928、経過時間 1.600546倍に退行した。

CPU sample は4項目混合範囲の[対照](raw/subset-table-bulk-control-profile.txt)と[試行](raw/subset-table-bulk-trial-profile.txt)を各8秒、`SOFEL_ONLY=1 SOFEL_SHARD=3/4 SOFEL_PAIRED_MS=15000` で Source Han Sans の `subset unicode range 10000` 一項目だけを実行した[対照](raw/subset-table-bulk-han-control-profile.txt)と[試行](raw/subset-table-bulk-han-trial-profile.txt)を各5秒保存した。後者の[対照 TSV](raw/subset-table-bulk-han-control-profile.tsv)と[試行 TSV](raw/subset-table-bulk-han-trial-profile.tsv)は各1行で項目名が一致する。preprocess の退行要因は複合差分からは確定できないが、`.worktrees/hb-ft-2x-subset-table-bulk/crates/sofel-subset/src/prepared.rs:314-329` の全 glyph の `glyf_trimmed` 準備は切り分け候補である。
