# ADR 0186: fuzz の RSS の上限を libFuzzer の既定に戻し、変更ごとの実行でも失敗した入力を残す（[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の修正）

Status: accepted-pending

## 文脈

[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) は、すべての fuzz の対象に `-timeout=10`、`-rss_limit_mb=512`、`-malloc_limit_mb=256` を置くと決めた。
その実装のプルリクエスト（#501）の CI で、二つの問題が出た。

一つめは、`repack` の対象が、一つの入力ではなく、長く動かすうちに RSS の上限の 512 MB を超えたことである。
生きている確保は小さいのに、ピークの RSS が上がり続けていた。
二つめは、`subset` の対象が本当の不具合を見つけたのに、変更ごとの CI のジョブが失敗した入力を残さないので、入力が取れなかったことである。
[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) は、失敗した入力を成果物として残すことを、定期の実行にだけ決めた（`0177:77`）。

この ADR は、`-rss_limit_mb` を libFuzzer の既定の 2048 に戻すことと、変更ごとの実行でも失敗した入力を成果物として残すことを決める。
そのため、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の次の部分を変える。

- 「実行のスクリプト」の `-rss_limit_mb=512`（`0184:87` のコマンドと、`0184:94` の上限の値の箇条）。
- 「トレードオフ」の `-rss_limit_mb=512` の項（`0184:126-128`）。

## 調査した事項

調べたのは、ブランチ `implement-adr0184`（`b018f000`）と、その CI の実行である。

- CI の `fuzz (repack)` のジョブは、43871 回目の実行で `libFuzzer: out-of-memory (used: 608Mb; limit: 512Mb)` で落ちた。
  libFuzzer が表示する `rss:` は 208 MB から 608 MB まで少しずつ上がっていた。
  この値と `-rss_limit_mb` の判定は、どちらもピークの RSS（`getrusage` の `ru_maxrss`）である。
  AddressSanitizer の報告は `Live Heap Allocations: 24944710 bytes ... quarantined: 266955745 bytes` だった。
  ログの Base64 から取り出した入力を単体で動かすと、2 ms、RSS 49 MB で終わり、再現しなかった。
- 手元（macOS、aarch64）でも、`sh fuzz/run.sh repack 300` は `used: 603Mb` で落ちた。
- AddressSanitizer が解放した領域を置いておく quarantine を小さくしても、直らなかった。
  手元で `ASAN_OPTIONS=quarantine_size_mb=64 sh fuzz/run.sh repack 300` を動かすと、158231 回目の実行で `libFuzzer: out-of-memory (used: 521Mb; limit: 512Mb)` で落ちた。
  そのときの報告は `Live Heap Allocations: 25652516 bytes ... quarantined: 66824700 bytes` で、表示の `rss:` は 47 MB から 318 MB、398 MB、459 MB と上がっていた。
  生きている確保のうち 21,233,960 バイトは libFuzzer の `FuzzerDriver` の確保で、`repack` の確保ではなかった。
  libFuzzer の `Mb` を MiB として、生きている確保と quarantine を除いた約 440 MiB の内訳は確かめていない（AddressSanitizer の shadow のメモリか、確保の断片化と推測する）。
- 上限を 2048 にしたときの `repack` のピークの RSS は、確かめていない。
- [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の実験では、`outline` に種を流し終えたときの RSS は 104 MB だった。
  `-malloc_limit_mb=256` は、2 回の監査の 2 GiB から 4 GiB の一回の確保を失敗にする（`0184` の「実行のスクリプト」）。
- CI の `fuzz (subset)` のジョブは、`fuzz/src/lib.rs:1563` の assert で落ちた。
  メッセージは `Diagnostic { table: STAT, offset: 0, severity: Error, kind: Truncated { needed: 20, available: 0 } }` で、部分集合の出力の STAT の表を、検証器が切り詰められていると報告した。
  libFuzzer は入力を `fuzz/artifacts/subset/crash-0517e3b0…` に書いたが、ログに Base64 の形を出さず（理由は未確認）、変更ごとのジョブは成果物を残さないので、入力は取れなかった。
  手元で `sh fuzz/run.sh subset 300` を 819,608 回動かしても、再現しなかった。
- 定期のワークフローは、失敗したときだけ（`if: failure()`）、失敗した入力を `actions/upload-artifact` で `fuzz/artifacts/<対象>` から残し、ファイルが無ければ何もしない（`if-no-files-found: ignore`）（`.github/workflows/fuzz-scheduled.yml:69-75`）。
  変更ごとの fuzz のジョブには、この手順が無い。

## 実装すること

- `fuzz/run.sh` の `-rss_limit_mb` を 512 から 2048 にする。
  2048 は libFuzzer の既定の値で、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の時点の値と同じである。
  既定と同じ値でも、`fuzz/run.sh` に明示して書く。
- `-timeout=10` と `-malloc_limit_mb=256` は、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) のまま変えない。
- 変更ごとの CI の fuzz のジョブに、失敗したときだけ `fuzz/artifacts/<対象>` を `actions/upload-artifact` で残す手順を足す。
  名前、`if: failure()`、`if-no-files-found: ignore` は定期のワークフローと同じにし、名前は `fuzz-artifacts-<対象>` とする。
  版の固定は [ADR 0178](0178-pin-ci-tools-and-ignore-agent-files.md) に従う。
- `docs/specifications/verification.md` と `docs/readme.ja.md` のファジングの記述の上限の値を直し、変更ごとの実行でも失敗した入力が成果物に残ることを書く。
- この ADR は、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の実装のプルリクエスト（#501）に含めて実装する。
  順番は次のとおりとする。
  #501 にこの ADR の変更を足して push し、`subset` が落ちた実行の成果物から入力を取る。
  `subset` の不具合を別のプルリクエストで直して main に入れ、#501 に main を取り込んでから、A3 を確かめてマージする。

## 実装しないこと

- `repack` の対象でピークの RSS が上がり続ける原因を調べること。
  一つの入力の確保は小さく、上限を既定に戻せば `out-of-memory` で落ちないと推測するので、別の機会に調べる。
- AddressSanitizer の設定（quarantine の大きさなど）を変えること。
  手元の実験で、quarantine を 64 MB にしても `out-of-memory` で落ちたためである。
- 対象ごとに上限を変えること。
- `subset` の不具合を直すこと。
  入力を取ってから、別のプルリクエストで直す。

## 不変条件

なし。
この ADR は、fuzz の動かし方と CI の手順を決めるもので、ライブラリの振る舞いを変えない。

## 受けいれ条件

- A1: `sh fuzz/run.sh repack 600` が、手元で `out-of-memory` で終わらない。
  600 秒は定期の実行の長さである。
  手で確かめ、コマンドと最後の行を実装のプルリクエストに書く。
  マージの後の [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の A6 の定期の実行でも、`repack` が通ることを見る。
- A2: 変更ごとの CI の fuzz のジョブが落ちたときに、`fuzz-artifacts-<対象>` の成果物ができる。
  失敗した実行の成果物の一覧（`gh run view <id> --json artifacts` などで見る）を、実装のプルリクエストに書く。
  #501 の実行で落ちる対象が無いときは、対象の一つを必ず panic させる一時のコミットを #501 に push して確かめ、確かめた後にそのコミットを戻す。
- A3: [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の A5（変更ごとの CI の fuzz のジョブが通る）を、この ADR の変更と `subset` の不具合の修正の後に満たす。

## テスト設計

- A1 は、手元で `sh fuzz/run.sh repack 600` を動かして確かめる。
- A2 は、CI の実行の成果物の一覧で確かめる。
- A3 は CI で確かめる。

## トレードオフ

- RSS が 512 MB から 2048 MB の間に収まる資源の枯渇は、fuzz で見つからない。
  一回の確保が 256 MB を超えるものは、`-malloc_limit_mb=256` で見つかる。
  [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) がもともと見つけないとしていた CFF の確保のピーク（344 MB）と同じく、こうした枯渇は各 ADR の境界のテストで守る。
- 成果物は失敗したときだけ残すので、通った実行の保存の量は増えない。

## 参考文献

- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0178](0178-pin-ci-tools-and-ignore-agent-files.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)
- LLVM, libFuzzer（`-rss_limit_mb`、`-malloc_limit_mb`）: https://llvm.org/docs/LibFuzzer.html
- AddressSanitizer Flags（`quarantine_size_mb`）: https://github.com/google/sanitizers/wiki/AddressSanitizerFlags
- tett23/sofel#501
