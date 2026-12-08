# ADR 0187: 変更の前後の計測を、CI の ARM のランナーで交互に取る

Status: accepted-pending

## 文脈

性能の改善の ADR の多くは、受けいれ条件に、変更の前後を同じ機械で交互に測る計測を置く。
たとえば、[ADR 0165](0165-reuse-color-rendering-work-area.md)、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)、[ADR 0168](0168-autovectorize-pixel-loops.md) の A2 は、同じランナーで交互に測ると書き、[ADR 0171](0171-reuse-unscaled-load-work-area.md) の A3 は、A、B、B、A の順に測ると書く。
この五つの ADR の計測は、どれも開発者の手元の機械で、ほかの作業と同時に取られた。
[ADR 0165](0165-reuse-color-rendering-work-area.md)、[0167](0167-reuse-autohint-face-data-and-work-area.md)、[0168](0168-autovectorize-pixel-loops.md)、[0171](0171-reuse-unscaled-load-work-area.md) の記録は、揺れが変化より大きいか、外れた値のために、受けいれ条件を判定できなかった。
[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) の記録は、`Outlines::new` が glyf のフォントで遅くなったと書き、A2 の「退行が無い」を満たしていない。
そのため、五つの ADR は実装を終えても `accepted-pending` のままである。

一方、CI での計測には、二つの仕組みがある。
一つ目は [ADR 0080](0080-ci-benchmark-records.md) の `bench.yml` で、一つのコミットの記録を取る。
このワークフローでは、前後の版を同じジョブで交互に測れない。
二つ目は、ADR ごとに一時的に作った計測のワークフローで、[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md) と [ADR 0144](0144-cache-native-truetype-size-preparation.md) の計測に使われた。
このワークフローは ADR ごとに作り直され、main には残っていない。

メンテナーは、2026-12-08 に次のことを決めた。

- 揺れで判定できない計測を、CI での計測に切り替える。
- 手元の機械で取った前の計測も、CI でやり直す。
- 計測には、GitHub のホストする ARM のランナーを使う（AWS の機械は使わない）。

この ADR は、前後の版を同じ CI のジョブで交互に測る仕組みと、その結果から「短い」「長い」を決める規則と、五つの ADR の計測のやり直しを決める。

## 調査した事項

調べたのは main の `c5788d29` である。

### 判定できなかった計測

五つの ADR の計測の記録は、次のとおりである。
どれも Apple M1 Max の手元の機械で取られ、同じ機械でほかのエージェントのビルドやテストが動いていた（または動いていた可能性がある）。

| ADR | 記録 | 結論の行 |
| --- | --- | --- |
| 0165 | `docs/benchmarks/2026-12-07-adr0165-color-work-area.md` | `:4`「計測の揺れが変化より大きく、A2 を満たしたとも満たさないとも判定できない」、`:5` 同時に動いた作業、`:9` 機械、`:11-12` A と B の項目 |
| 0166 | `docs/benchmarks/2026-12-07-adr0166-truetype-trickiness.md` | `:9` 機械、`:11` 同時に動いた可能性、`:90-91` `Outlines::new` が glyf のフォントで遅くなった |
| 0167 | `docs/benchmarks/2026-12-07-adr0167-autohint-reuse.md` | `:5`「機械の負荷による揺れが変更の効果より大きく」、`:12` 同時に動いた作業 |
| 0168 | `docs/benchmarks/2026-12-07-adr0168-autovectorize.md` | `:6`「A2 の後半の…退行が無いは、この機械では判定できない」、`:7` 同時に動いた作業、`:13-22` 書きかえのコミットごとの A と B |
| 0171 | `docs/benchmarks/2026-12-08-adr0171-unscaled-work-area.md` | `:7-8` A3 を2巡とも一つの N で満たさず、外れたのは B の2回のうち1回、`:13-15` 機械と同時に動いた作業 |

[ADR 0165](0165-reuse-color-rendering-work-area.md) の記録は、A と B で別の `bench/` を使った。
A は `f7ba9fb0` に項目 `render_color raster {ppem}px` だけを足したもので、項目は `render_color` を呼ぶ。
B の同じ名前の項目は、`render_color_with` を一つの `ColorScratch` で呼ぶ（記録の `:11-12`）。
A には `render_color_with` が無く、項目を足した A の版はコミットに無い。

### 計測の枠組み

計測の枠組みは二つある。

- `sofel-bench`（`bench/`）は、`--once`、`--filter`、`--testdata` の引数を取る（`bench/src/main.rs:140-142`）。
  一つの項目の計測は、10ミリ秒以上の束で、ウォームアップが3回、標本が30個である（`bench/src/harness.rs:39-44`）。
  標準出力の表は、「項目」「フォント」「sofel (µs)」「FreeType (µs)」「sofel ÷ FreeType」「HarfBuzz (µs)」「sofel ÷ HarfBuzz」の列を持つ（`bench/src/harness.rs:133-152`）。
  時間の欄は `<中央値> ±<中央絶対偏差>` の形で、小数1桁であり、計測しなかった実装は `—` である（`bench/src/harness.rs:119-123`）。
  一回の起動で、sofel と FreeType と HarfBuzz のすべてを測る。
  計測用の C ライブラリは、`bench/` の親の `target/bench-c/<ターゲット>` から読む（`bench/build.rs:8-9`）。
- 多様な文字種の描画の調査の枠組み（`docs/research/2026-12-06-diverse-char-rendering/`）は、独立した Cargo のパッケージで、`Cargo.toml`、`build-c.sh`、`fetch-fonts.sh`、`run-bench.sh` を持つ。
  sofel のクレートは、`Cargo.toml` の相対パス（`../../../crates/…`）で取る。
  引数が無いときは時間の計測だけを行い（`src/main.rs:2643-2648`）、一行に一つの条件と N の値を `<名前> N=<N> med=<ミリ秒> ms (min=…, max=…)` の形で、小数4桁で書く（`src/main.rs:2066`）。
  N は 1、10、100、1000、10000、100000 である。
  フォントを探す根は、環境変数 `SOFEL_ROOT` で渡す（`src/main.rs:175`）。
  入力のフォントは、根の下の `target/testdata` に加えて、`/System/Library/Fonts`、`/System/Library/AssetsV2`、`/Library/Fonts`、`$HOME/Library/Fonts` から探す（`src/main.rs:299-305`、`:325`）。
  したがって、Linux で動かすと、入力は手元の記録と別のものになる。
  [ADR 0171](0171-reuse-unscaled-load-work-area.md) の A3 と、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) の A2 の「多様な文字種の自動ヒンティング」は、この枠組みの値である。

### CI での計測

- `bench.yml` のランナーは `ubuntu-latest` と `macos-latest` で（`.github/workflows/bench.yml:31`）、時間の上限は120分である（`:33`）。
  準備の手順は、ツールチェーン、テストのデータ、追加のフォント、wasmtime、wasi-sdk、計測用の C ライブラリ（`scripts/build-bench-c.sh`）である。
- `macos-latest` の記録の名前は `-ci-macos-arm64.md` で終わる（`docs/benchmarks/2026-12-04-post-compatibility-baseline-ci-macos-arm64.md`）。
  したがって、`macos-latest` も arm64 のランナーである。
- `bench/wasi-sdk.lock` は、`Darwin-arm64`、`Darwin-x86_64`、`Linux-x86_64` の三つの行だけを持つ（`bench/wasi-sdk.lock:3-5`）。
  `bench/fetch-wasi-sdk.sh` は、`uname -s` と `uname -m` をハイフンでつないだ名前で行を探す（`bench/fetch-wasi-sdk.sh:17`）。
  したがって、今のままでは Linux の arm64 で wasm の計測を準備できない。
- wasi-sdk-34 の配布物には `wasi-sdk-34.0-arm64-linux.tar.gz` があり、GitHub の API が返す SHA-256 は `f7e243dff54d60bcc576e94d6166b69f410f2500ae4a9ceef34315be10e77971` である（`gh release view wasi-sdk-34 -R WebAssembly/wasi-sdk --json assets`）。
  同じ出力の `x86_64-linux.tar.gz` の値は、`bench/wasi-sdk.lock:5` の値と一致した。
- [ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md) の同じバイナリの診断は、Ubuntu の x64 のランナーの CPU 0 に固定して、A/A/A/A、A/B/B/A、B/A/A/B の順で測った（`docs/benchmarks/2026-12-05-raster-regression-isolation.md:4`、`:15`）。
  [ADR 0144](0144-cache-native-truetype-size-preparation.md) の前後の計測は、一時的なワークフロー `tt-native-0144-measure.yml` で、A1 B1 B2 A2 B3 A3 A4 B4 の順で測った（`docs/benchmarks/2026-12-07-adr0144-truetype-size-preparation.md:9-11`）。
- [ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md) の A1 は、計測の機械を「Linux x64 の同一ランナー」と決めている。

### 確かめていないこと

- GitHub のホストする `ubuntu-24.04-arm` のランナーの CPU の名前、論理 CPU の数、実行ごとに同じ種類の CPU に割り当てられるか（未確認）。
- そのランナーと `macos-latest` で、同じ版どうしを交互に測ったときの揺れの大きさ（未確認）。
- `macos-latest` のシステムのフォントが、手元の macOS 27 のものと同じか（未確認）。
- 多様な文字種の調査の枠組みの、時間の計測の一回の所要時間（未確認）。

## 実装すること

### 用語

この ADR では、次の語を使う。

- 版：Git のコミットを指す名前。
- 対象：一つの枠組みの一つのビルドの形。`bench` の枠組みは `native` と `wasm` の二つ、`diverse` の枠組みは `native` だけを持つ。
- 回：一つの対象の枠組みを、A か B の木で一度起動すること。
- 巡：同じ対象の4つの回のまとまり。
- 鍵：一つの回の出力から値を取り出すときの、行の名前。

### 比べるスクリプト

`scripts/bench-compare.sh` を足す。
このスクリプトは、二つの版を同じ機械で交互に測り、比べた記録の Markdown を一つ書く。

引数は次のとおりである。

| 引数 | 意味 | 省略したとき |
| --- | --- | --- |
| `--subject <主題>` | 記録の主題。`^[a-z0-9]+(-[a-z0-9]+)*$` に限る | 省けない |
| `--base <版>` | 変更の前の版（A） | 省けない |
| `--head <版>` | 変更の後の版（B） | 省けない |
| `--bench <版>` | B の木に重ねる枠組みのソースの版 | `--head` と同じ |
| `--bench-base <版>` | A の木に重ねる枠組みのソースの版 | `--bench` と同じ |
| `--harness <枠組み>` | `bench` か `diverse` | `bench` |
| `--filter <文字列>` | `bench` の枠組みの `--filter` に、そのまま渡す | 渡さない |
| `--rounds <数>` | 対象ごとの巡の数。1以上20以下の整数 | 4 |
| `--out <ディレクトリ>` | 記録を書くディレクトリ | `docs/benchmarks` |

次のどれかに当たるとき、引数は決まりに合わない。

- 表の「省けない」引数が無い。
- 主題、巡の数、枠組みが、表の決まりに合わない。
- `--harness diverse` と `--filter` が、いっしょに与えられた。多様な文字種の調査の枠組みには、項目を絞る引数が無いためである。
- 版のどれかが `git rev-parse --verify <版>^{commit}` で解けない。
- 書く記録と同じ名前のファイルが、すでに `--out` にある。
- Linux で `taskset` が無い。

#### 版の準備

スクリプトは、A と B のそれぞれを、一時的なディレクトリに `git worktree add --detach` で取り出す。
A の木の枠組みのディレクトリは `--bench-base` の版の同じディレクトリで、B の木の枠組みのディレクトリは `--bench` の版の同じディレクトリで置き換える。
枠組みのディレクトリは、`bench` なら `bench/`、`diverse` なら `docs/research/2026-12-06-diverse-char-rendering/` である。
置き換えでは、木の枠組みのディレクトリを消してから、`git archive <版> <ディレクトリ> | tar -x` で取り出す。
既定では A と B に同じ枠組みが重なり、違いはライブラリのソースだけになる。
`--bench-base` を与えると、A と B で項目の名前だけがそろい、項目の中身は違ってよい。

各木の `target/testdata`、`target/bench-c`、`target/diverse-bench-c` は、スクリプトを動かした木の同じ名前のディレクトリへのシンボリックリンクにする。
ビルドは各木で次のとおり行う。

- `bench`：`cargo build --release --manifest-path bench/Cargo.toml` と、同じマニフェストの `--target wasm32-wasip1` のビルド。
- `diverse`：`cargo build --release --manifest-path docs/research/2026-12-06-diverse-char-rendering/Cargo.toml --target-dir target/diverse-bench`。

#### 回の起動

回は、その木を作業ディレクトリにして、次のコマンドで起動する。

| 対象 | コマンド |
| --- | --- |
| `bench` の `native` | `bench/target/release/sofel-bench --testdata target/testdata [--filter <文字列>]` |
| `bench` の `wasm` | `wasmtime run -W exceptions=y --dir target/testdata bench/target/wasm32-wasip1/release/sofel-bench.wasm --testdata target/testdata [--filter <文字列>]` |
| `diverse` の `native` | 環境変数 `SOFEL_ROOT` にその木の絶対パスを入れて、`target/diverse-bench/release/sofel-diverse-char-research` |

Linux では、どの回も `taskset -c 0` を前に付けて、CPU 0 に固定する。
ほかの OS では固定せず、固定しなかったことを記録に書く。

#### 交互の順

対象は、`native`、`wasm` の順に一つずつ測り、一つの対象のすべての巡を終えてから次の対象に進む。
一つの対象では、奇数の巡は A、B、B、A の順に、偶数の巡は B、A、A、B の順に、回を起動する。
したがって、一つの対象の回の数は巡の数の4倍で、A と B がちょうど半分ずつである。

#### 値の取り出し

回ごとに、鍵と値の組を取り出す。

- `bench` の枠組み：鍵は「項目」と「フォント」の組、値は「sofel (µs)」の欄の ` ±` より前の数（中央値）である。
  欄が `—` の行は取らない。
  記録の「回ごとの値」には、欄の文字列（`<中央値> ±<中央絶対偏差>`）を変えずに置く。
- `diverse` の枠組み：鍵は名前と N の組、値は `med=` の後のミリ秒である。
  記録の「回ごとの値」には、`med=` の値を変えずに置く。

一つの回の出力に同じ鍵が二度現れたとき、その鍵は、その回に現れなかったものとして扱う。

#### 判定の規則

対象ごとに、その対象のすべての回に現れた鍵について、A の回の値の集まりを SA、B の回の値の集まりを SB として、次のように判定する。

- SB の最大が SA の最小より小さいとき、「短い」とする。
- SB の最小が SA の最大より大きいとき、「長い」とする。
- どちらでもないとき、「揺れの中」とする。

この規則は、A と B の値の範囲が重ならないときだけ、差があるとする。
受けいれ条件の「短くなる」は「短い」で、「繰り返しの揺れを超える退行」は「長い」で判定する。
ADR が判定の規則を自分で決めているときは、その ADR の規則で判定する（「前の計測のやり直し」の表）。

その対象の一部の回にしか現れなかった鍵は判定せず、「欠けた項目」の節に挙げる。

#### 記録

記録のファイルの名前は、`<YYYY-MM-DD>-<主題>-compare-<枠組み>-ci-<ランナー>.md` とする。
日付とランナー（`linux-arm64` のように OS と CPU の種類をつないだもの）の決め方は、[ADR 0080](0080-ci-benchmark-records.md) の `scripts/bench-record.sh` と同じである。

記録の本文は、「環境」「判定」「回ごとの値」「欠けた項目」の節をこの順に持つ。

- 「環境」の節は、[ADR 0080](0080-ci-benchmark-records.md) の環境の表のすべての行に、A、B、`--bench`、`--bench-base` のコミット（`git rev-parse` の値）、枠組み、巡の数、CPU の固定を足したものである。
  取れなかった値は、行を省かずに `未取得` と書く。
- 「判定」の節は、対象ごとの表で、列は鍵の二つの列（`bench` は「項目」「フォント」、`diverse` は「名前」「N」）と、「A の中央値」「B の中央値」「B ÷ A − 1」「A の幅」「判定」である。
  中央値は、値を小さい順に並べた中央の二つの平均である（SA と SB は常に偶数個である）。
  中央値は丸めずに、枠組みの出力より1桁多い小数の桁（`bench` は2桁、`diverse` は5桁）で書く。
  二つの値の平均なので、この桁で値は変わらない。
  A の幅は (SA の最大 − SA の最小) ÷ SA の中央値である。
  「B ÷ A − 1」と A の幅は、丸める前の中央値から求め、百分率にして awk の `printf "%.1f%%"` で書く。
- 「回ごとの値」の節は、対象ごとの表で、行は鍵、列は回を起動の順に並べたもの（見出しは `A1`、`B1`、`B2`、`A2`、…）である。
- 「欠けた項目」の節は、対象ごとに、判定しなかった鍵を挙げる。
  無いときは「なし」と書く。

#### 失敗

- 引数が決まりに合わないときは、版を取り出さず、何も起動せずに、終了コード 2 で終わる。
- 版の取り出し、ビルド、回の起動のどれかが 0 以外の終了コードで終わったときは、記録を書かず、その終了コードで終わる。
- 取り出した木は、成功しても失敗しても、終わる前に `git worktree remove --force` で消す。

#### テストのための差し替え

環境変数 `SOFEL_COMPARE_RUN` があるとき、スクリプトは版の取り出しとビルドと `taskset` を行わず、回ごとに `$SOFEL_COMPARE_RUN <A か B> <対象> [--filter <文字列>]` を起動して、その標準出力を回の出力とする。
このときも、引数の確かめ（版を `git rev-parse` で解くことを含む）は行う。
ただし、`taskset` の有無は確かめない。

### ワークフロー

`.github/workflows/bench-compare.yml` を足す。

- 起動は手動（`workflow_dispatch`）だけとする。
  入力は、`subject`、`base`、`head`（必須）と、`bench`、`bench_base`、`harness`、`filter`、`rounds`、`runner_label`（省略可）である。
  `runner_label` はジョブのランナーを選び、ほかの入力はスクリプトの対応する引数に渡す（`bench_base` は `--bench-base`）。
- `runner_label` はランナーのラベルの選択で、`ubuntu-24.04-arm`、`macos-latest`、`ubuntu-24.04` のどれかとし、既定は `ubuntu-24.04-arm` とする。
  `macos-latest` は、macOS のシステムのフォントを入力にする `diverse` の枠組みのために置く。
  `ubuntu-24.04` は、[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md) の A1 のように x64 を決めた計測のために置く。
- ジョブは一つで、すべての回を同じジョブで起動する。
- 取り出しは `fetch-depth: 0` で行い、入力のどの版も取り出せるようにする。
- 準備の手順は `bench.yml` と同じものを使い、`harness` が `diverse` のときは、調査の枠組みの `fetch-fonts.sh` と `build-c.sh` も動かす。
- ジョブは記録を artifact（名前は `bench-compare-<枠組み>-<ランナー>`）として上げ、同じ内容をジョブの要約にも書く。
- 権限は `contents: read` とし、リポジトリには書き込まない。
- 時間の上限は、GitHub のホストするランナーの上限の 360 分とする。
  絞り込まずに測ると上限を超えうるので、やり直しでは、[ADR 0168](0168-autovectorize-pixel-loops.md) のほかは `--filter` で対象の項目に絞る。

### wasi-sdk の Linux の arm64

`bench/wasi-sdk.lock` に、次の行を足す。

```
Linux-aarch64 https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-34/wasi-sdk-34.0-arm64-linux.tar.gz f7e243dff54d60bcc576e94d6166b69f410f2500ae4a9ceef34315be10e77971
```

### 受けいれ条件の判定に使う記録

性能の ADR の受けいれ条件のうち、`sofel-bench` か多様な文字種の調査の枠組みで、変更の前後を交互に測ると決めたものは、`bench-compare.yml` で取った記録で判定する。
手元の機械の計測は、調べものとして取ってよいが、受けいれ条件の判定には使わない。
「交互計測の両組」のように、巡の組を受けいれ条件が決めているときの当てはめ方は、この ADR では決めず、その計測をするときに決める。

### 前の計測のやり直し

実装を main に取り込んだ後に、五つの ADR の計測をやり直す。
A は各 ADR の実装をマージしたコミットの第一の親、B はそのマージのコミットとする。
各 ADR の計測は、次の表の一行を、ワークフローの一回の実行とする。
`--bench-base` の欄が「既定」の行は、`--bench-base` も `--bench` も与えない。
判定の欄が「この ADR の規則」の行は、ADR の受けいれ条件の項目を「短い」と「長い」で判定する。

| ADR | 主題 | 枠組み | ランナー | `--bench-base` | `--filter` | 巡 | 判定 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0165 | `adr0165` | `bench` | `ubuntu-24.04-arm` | A に項目 `render_color raster {ppem}px`（`render_color` を呼ぶ）だけを足したコミット。このコミットは、計測のブランチ `measure/adr0165-base` に置く | `raster`（手元の記録と同じ） | 4 | この ADR の規則 |
| 0166 | `adr0166-hint` | `bench` | `ubuntu-24.04-arm` | 既定 | `hint 16px` | 4 | この ADR の規則 |
| 0166 | `adr0166-outlines-new` | `bench` | `ubuntu-24.04-arm` | 既定 | `outlines new` | 4 | この ADR の規則 |
| 0166 | `adr0166-raster` | `bench` | `ubuntu-24.04-arm` | 既定 | `raster 24px` | 4 | この ADR の規則 |
| 0167 | `adr0167-autohint` | `bench` | `ubuntu-24.04-arm` | 既定 | `autohint 16px` | 4 | この ADR の規則 |
| 0167 | `adr0167-raster` | `bench` | `ubuntu-24.04-arm` | 既定 | `raster 24px` | 4 | この ADR の規則 |
| 0167 | `adr0167` | `diverse` | `macos-latest` | 既定 | 無し | 4 | `sofel_hint_auto` のすべての N が「短い」 |
| 0168 | `adr0168` | `bench` | `ubuntu-24.04-arm` | 既定 | 無し（A2 は「ほかの項目」の退行も見るため） | 2 | A2 の対象の各項目が「短い」で、ほかの項目に「長い」が無い |
| 0171 | `adr0171` | `diverse` | `macos-latest` | 既定 | 無し | 1 | [ADR 0171](0171-reuse-unscaled-load-work-area.md) の A3 の規則を、A1、B1、B2、A2 の4回にそのまま当てはめる |

[ADR 0168](0168-autovectorize-pixel-loops.md) の実行が時間の上限を超えたときは、巡を 1 にしてやり直し、そのことを取り込みのプルリクエストに書く。
巡が 1 でも超えたときは、やり直しを止めてメンテナーに知らせる。

[ADR 0168](0168-autovectorize-pixel-loops.md) の手元の記録は、書きかえのコミットごとに A と B を取った。
やり直しでは、マージの前後の一つの比較で、A2 の対象の項目ごとに判定する。
[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) は、手元の記録の `Outlines::new` の退行が、CI の記録でも「長い」になるかを確かめる。

記録は、[ADR 0080](0080-ci-benchmark-records.md) と同じく `gh run download` で取り、変えずに `docs/benchmarks/` に置くプルリクエストで取り込む。
プルリクエストは ADR ごとに一つとする。
受けいれ条件をすべて満たした ADR は、同じプルリクエストでステータスを `accepted` にする。
満たさなかった ADR は `accepted-pending` のままとし、満たさなかった鍵と値をメンテナーに知らせる。
「揺れの中」のために満たさなかったときに、巡を増やしてやり直すかは、メンテナーが決める。

### 文書

- [docs/specifications/verification.md](../specifications/verification.md) の「性能の計測」の節に、`bench-compare.yml` と `scripts/bench-compare.sh`、判定の規則、受けいれ条件の判定に使う記録を書く。
- README の性能の記録の段落は、記録の場所を指すだけなので変えない。

## 実装しないこと

- AWS などの、GitHub のホストしない機械での計測。
- セルフホストのランナー（[ADR 0080](0080-ci-benchmark-records.md) の決定のまま）。
- 判定の結果でジョブを失敗させること。記録を書くだけで、判定はプルリクエストで人が読む。
- プルリクエストや main への push を契機にした計測。
- 異なる実行の記録どうしの比較。比べるのは同じジョブの中の A と B だけである。
- [ADR 0127](0127-opt-in-chain-rule-preparation.md)、[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md)、[ADR 0131](0131-specialize-validated-layout-record-reads.md) の計測。この三つは、揺れではなく、退行の切り分けや計測の未実施で止まっている。
- [ADR 0169](0169-limited-unsafe-for-explicit-simd.md) の `bench/simd/` の計測。この計測は、同じプロセスの中で A と B を測るもので、この ADR の枠組みに無い。
- 手元の機械での計測の禁止。調べものとしての計測は、これまでどおり取ってよい。

## 不変条件

`scripts/bench-compare.sh` について、次が成り立つ。

- `I1`: 引数が決まりに合い、すべての回が終了コード 0 で終わったとき、記録のファイルは一つだけ書かれ、その名前は `<YYYY-MM-DD>-<主題>-compare-<枠組み>-ci-<ランナー>.md` の形である。
- `I2`: 巡の数が k のとき、一つの対象の回の起動の列は、奇数の巡が A、B、B、A、偶数の巡が B、A、A、B をつないだ長さ 4k の列である。`bench` の枠組みでは、`native` の列の後に `wasm` の列が続く。
- `I3`: 対象のすべての回に現れた鍵について、判定は、SB の最大 < SA の最小のとき「短い」、SB の最小 > SA の最大のとき「長い」、それ以外のとき「揺れの中」である。
- `I4`: 対象の一部の回にしか現れなかった鍵と、一つの回に二度現れた鍵は、その対象の「判定」の表に現れず、「欠けた項目」の節に現れる。
- `I5`: 記録の本文は、「環境」「判定」「回ごとの値」「欠けた項目」の節をこの順に持ち、「環境」の節は「実装すること」の決めたすべての行を持ち、取れなかった値は `未取得` と書く。
- `I6`: どれかの回が 0 以外の終了コードで終わったとき、スクリプトはその終了コードで終わり、記録のファイルを書かない。
- `I7`: 引数が決まりに合わないとき、スクリプトは何も起動せずに終了コード 2 で終わる。
- `I8`: `--filter` を与えたとき、どの回にも同じ文字列が `--filter` として渡り、与えないときはどの回にも渡らない。
- `I9`: 「判定」の表の中央値は、値を小さい順に並べた中央の二つの平均を、枠組みの出力より1桁多い小数の桁で書いたものであり、「B ÷ A − 1」と「A の幅」は、丸める前の中央値から求めた百分率を小数1桁で書いたものである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `bench`、巡 1、すべて成功 | 起動の列は native の A、B、B、A の後に wasm の A、B、B、A。記録が一つ書かれる | I1, I2 |
| `diverse`、巡 2 | 起動の列は native の A、B、B、A、B、A、A、B | I2 |
| 巡 20 | 一つの対象の列の長さは 80 | I2 |
| 巡 0、21、`x`、空 | 何も起動せず、終了コード 2 | I7 |
| 主題 `Stage2`、`stage2-`、空、`--subject` 無し | 何も起動せず、終了コード 2 | I7 |
| `--base` か `--head` が無い | 何も起動せず、終了コード 2 | I7 |
| `--base` が解けない名前 | 何も起動せず、終了コード 2 | I7 |
| `--harness foo` | 何も起動せず、終了コード 2 | I7 |
| `--harness diverse` と `--filter x` | 何も起動せず、終了コード 2 | I7 |
| 同じ名前の記録がすでにある | 何も起動せず、終了コード 2 | I7 |
| SA = {10, 11}、SB = {8, 9} | 「短い」 | I3 |
| SA = {10, 11}、SB = {9, 10} | 「揺れの中」（境界が等しい） | I3 |
| SA = {10, 11}、SB = {11, 12} | 「揺れの中」（境界が等しい） | I3 |
| SA = {10, 11}、SB = {12, 13} | 「長い」 | I3 |
| 鍵が native の A1 にだけ無い | native の判定の表に無く、欠けた項目にある | I4 |
| 鍵が一つの回に二度ある | その対象の判定の表に無く、欠けた項目にある | I4 |
| 欠けた鍵が無い | 欠けた項目の節は「なし」 | I4, I5 |
| `lscpu` と `sysctl` が無い | CPU の名前の行が `未取得` | I5 |
| 3回目の起動が終了コード 3 | 終了コード 3、記録は書かれない | I6 |
| `--filter raster` | すべての回に `--filter raster` が渡る | I8 |
| `--filter` 無し | どの回にも `--filter` が渡らない | I8 |
| SA = {1.0, 2.0, 3.0, 4.0}（`bench`） | A の中央値は `2.50`、A の幅は `120.0%` | I9 |
| SA = {10.1, 10.2}、SB = {9.0, 9.2}（`bench`） | A の中央値は `10.15`、B の中央値は `9.10`、B ÷ A − 1 は `-10.3%` | I9 |

## 受けいれ条件

- `A1`: `scripts/tests/test-adr0187-i1-i9-bench-compare.sh` が、不変条件の I1 から I9 のテストを含んで通る。
- `A2`: `bench-compare.yml` を `ubuntu-24.04-arm` で、`base` と `head` に同じコミットを与え、`bench` の枠組みで、`filter` に `raster 24px`、`rounds` に 4 を与えて動かすと、記録が artifact に上がり、その記録の「環境」の節に CPU の名前と論理 CPU の数が書かれる。
  この記録の「判定」の表で「短い」か「長い」になった鍵の数と、A の幅の中央値を、実装のプルリクエストに書く。
- `A3`: A2 と同じ条件で `wasm` の対象も測られる（Linux の arm64 の wasi-sdk が準備できる）。
- `A4`: `harness` に `diverse` を与えて `macos-latest` で動かすと、記録が artifact に上がる。
  動かないときは、その理由を実装のプルリクエストに書き、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) の `diverse` の記録と [ADR 0171](0171-reuse-unscaled-load-work-area.md) のやり直しを後回しにして、メンテナーに知らせる。
- `A5`: 五つの ADR のそれぞれについて、やり直しの記録が `docs/benchmarks/` に取り込まれ、ステータスが `accepted` になるか、満たさなかった鍵と値がメンテナーに知らされている。

## テスト設計

- I1 から I9 は、`scripts/tests/test-adr0187-i1-i9-bench-compare.sh` に、`SOFEL_COMPARE_RUN` で回の起動を差し替えたテストとして書く。
  版には、テストの中で作る一時的なリポジトリのコミットを使う。
  差し替えのスクリプトは、受け取った引数を一行ずつファイルに書き、決めた表を標準出力に書き、決めた回で決めた終了コードを返す。
  テストの名前は `adr0187_i<番号>_…` の形とする。
- I2 と I8 は、差し替えのスクリプトが書いたファイルの行の列を、期待する列と比べる。
- I3 は、境界が等しい二つの場合（SB の最大 = SA の最小、SB の最小 = SA の最大）を含める。
- A2 から A4 は、手で `gh workflow run bench-compare.yml` を起動し、`gh run download` で記録を取って確かめる。
- A5 は、取り込みのプルリクエストの差分とステータスの行で確かめる。

## トレードオフ

- GitHub のホストするランナーは、ほかの利用者と機械を共有する仮想の機械である。
  専有の機械（AWS の metal など）より揺れは大きいと考えられるが、大きさは確かめていない。
  代わりに、認証の準備が要らず、公開のリポジトリでは費用がかからない。
  揺れの大きさは A2 で測り、足りなければ別の ADR で機械を変える。
- 判定の規則は、A と B の範囲が重ならないときだけ差があるとする。
  中央値の差の検定より保守的で、差が小さい変更は「揺れの中」になりやすい。
  一方で、規則が単純で、記録の値から人が手で確かめられる。
- 回ごとに枠組みを起動し直すので、起動の費用とキャッシュの冷えが回ごとに入る。
  その代わり、一回の起動が外れた値を出しても、ほかの回に影響しない。
- `bench` の枠組みは、回ごとに FreeType と HarfBuzz も測るので、sofel だけを測るより時間がかかる。
  その代わり、記録の参照実装の値が、同じ回の負荷の目安になる。
- `diverse` を `macos-latest` で測ると、CPU を固定できない。
  その代わり、手元の記録と同じ種類のシステムのフォントを入力にできる。
- 計測用の C ライブラリは、スクリプトを動かした木のものを使う。
  `bench/c/` や `bench/build-c.sh` が A と B で違う版を測ると、C ライブラリと枠組みのソースが食い違いうる。
  やり直しの五つの ADR の範囲では、この二つは変わっていない。

## 参考文献

- [ADR 0080](0080-ci-benchmark-records.md)：CI での計測の記録。
- `docs/benchmarks/2026-12-05-raster-regression-isolation.md`：[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md) の CI での診断と前後の計測。
- `docs/benchmarks/2026-12-07-adr0144-truetype-size-preparation.md`：[ADR 0144](0144-cache-native-truetype-size-preparation.md) の CI での前後の計測。
