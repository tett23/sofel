# CI の待ち時間を短くする手法の調査

通常 CI の完了を律速する工程について、ジョブ順、適合テストの分割、キャッシュを個別に試した。実際の GitHub Actions で観測した値、ローカルの試行、実行時刻を固定したリプレイを分けて示す。基準のソースは PR #442 をマージした `origin/main` の `9bf7ff6c` とする。

## ジョブ順

ジョブ順の前倒しは、マージ後の実行を使った固定時間リプレイで最大3秒の短縮にとどまった。main の [CI run 47447760166](https://github.com/tett23/sofel/actions/runs/47447760166) では、`changes` 完了から3秒後に始まった macOS の `conformance` が最後に終わった。`origin/main` の `.github/workflows/ci.yml:175-178` は `conformance` を `changes` に依存させ、同:622-624 は `ci-result` を各ジョブに依存させる。短いジョブは最長の `bench` でも23:44:21 UTCに終わり、macOS の `conformance` は00:07:13 UTCまで動いた。

次の表は実CIの全体時間と、依存関係を保ったリプレイを比べる。全体時間はワークフロー作成から `ci-result` 完了までである。PR の [run 47442169292](https://github.com/tett23/sofel/actions/runs/47442169292) とマージ後の main は `git diff --quiet 0e7626db 9bf7ff6c` が終了コード0で、同じファイル内容だった。

| 実CI run | 最後のジョブ | 実測全体 | `changes` 完了からその開始まで | `conformance` を先にするリプレイ | 全下流ジョブを先にするリプレイ |
| --- | --- | ---: | ---: | ---: | ---: |
| main 47447760166 | macOS `conformance` | 2008秒 | 3秒 | 2005秒（3秒短縮） | 2005秒（3秒短縮） |
| PR 47442169292 | Ubuntu `conformance` | 2395秒 | 64秒 | 2331秒（64秒短縮） | 2331秒（64秒短縮） |

リプレイの入力は、`gh run view 47447760166 --repo tett23/sofel --json status,conclusion,headSha,createdAt,startedAt,updatedAt,jobs` と、run ID を `47442169292` に替えたコマンドの JSON である。各ジョブの実測所要時間を `completedAt − startedAt` とし、`conformance` または `changes` に依存する全ジョブの開始を `changes.completedAt` に移す。変更しないジョブの終了時刻と移したジョブの `開始 + 所要時間` の最大値に、実測の `ci-result.startedAt − 最後の先行ジョブ.completedAt` と `ci-result.completedAt − ci-result.startedAt` を足す。`adr` は `changes` から独立しているため動かさない。

このリプレイは runner の確保、同時実行の負荷、キャッシュや失敗を再現しない。PR の Ubuntu `conformance` は2240秒、main は1747秒で、同じファイル内容でも493秒違った。したがって3秒と64秒は固定時間モデルの短縮幅であり、変更後のワークフローで得る実測値ではない。`changes` 依存を外す試算は main で10秒短縮だが、`.github/workflows/ci.yml:21-37,175-178` の文書のみの変更を省く条件を失うため、候補に含めない。

## 適合テストの分割

適合テストの97バイナリを二つのジョブに分ける案は、現行順を基準にすると Linux で約313秒、macOS で約340秒の短縮を試算した。現行の `origin/main` の `.github/workflows/ci.yml:175-182,335-339` は Linux で Cargo 順、macOS で priority 順を選び、各 OS の1ジョブで走らせる。`scripts/test-conformance.sh:24-49` は Cargo JSON の実行ファイルを取得し、同時実行数を2にする。

入力は [CI run 47433923830](https://github.com/tett23/sofel/actions/runs/47433923830) の6 Artifactで、`gh run download 47433923830 --repo tett23/sofel --pattern 'conformance-*' --dir <保存先>` で取得した。各 OS の3組に、Cargo 順と priority 順それぞれ97バイナリの開始・終了時刻と GNU `time` または macOS `time` の実時間がある。各組の各順で515テストが成功し、5テストは無視、失敗は0だった（[計測記録](../benchmarks/2026-12-05-conformance-queue-orders.md)）。計測ワークフローの6ジョブはテスト後の `rg: command not found` で失敗したため、成功した CI の記録としては扱わない。

試算では `autohint`、`cff_hint`、`ft_charmap_lookup` の3本を一方、残る94本を他方に割り当て、各シャードの同時実行数を2のままとした。各 Artifact の現行順について、`*.start` の時刻と名前でバイナリを並べ、`*.time`（Linux）の `Elapsed` または `*.stderr`（macOS）の `real` を所要時間として読む。再生関数は二つのワーカーの終了時刻を0で始め、次のバイナリを空く時刻が早いワーカーに足し、最大の終了時刻を返す。分割後は3本と94本を別々に再生し、二つの終了時刻の最大値を取る。各 OS で3組の中央値を取った。

| 現行順 | 現行の実測中央値 | 現行順の再生中央値 | 分割後の試算中央値 | 中央値の差 | 追加のテスト実行 runner 時間 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Linux、Cargo 順 | 1303秒 | 1303.56秒 | 990.10秒 | 313.46秒 | 107.97 runner 秒 |
| macOS、priority 順 | 1251秒 | 1249.42秒 | 909.55秒 | 339.87秒 | 64.55 runner 秒 |

追加のテスト実行 runner 時間は、各組の二シャードの時間の和から現行順の再生時間を引き、その中央値を取った。Linux と macOS に各1台を足す。run 47433923830 の計測専用ワークフローでは、ジョブ開始から計測開始まで90～104秒、中央値99秒だった。この準備時間を追加の2台に仮置きすると、テスト部分172.52秒と準備部分198秒の計370.52秒、約6.18 runner 分となる。この値は通常 CI の準備を複製する費用ではなく、runner を確保するまでの待ちも含まない。

通常 CI の準備は計測専用ワークフローより長かった。main の run 47447760166 のジョブ `startedAt` から `Compare with FreeType and HarfBuzz` 工程の `startedAt` までは、Linux 603秒、macOS 549秒だった。仮に二つの追加 runner がこの全工程を繰り返すと、準備だけで1152 runner 秒となり、上のテスト差と合わせて1324.52 runner 秒、約22.08 runner 分となる。これも固定時間の試算で、キャッシュ状態や runner の確保待ちを再現しない。

ローカルでは既存の短いバイナリ2本を、各シャードの `xargs -n 2 -P 2` で動かし、2テスト成功、終了コード0だった。入力は `expect` の `nothing_to_report` と `shape` の `buffers_are_reused` で、`cargo test --release -p sofel-conformance --no-run --message-format=json` の Cargo JSON から両バイナリの `executable` を得て、各シャードで `"$executable" --exact "$test_name" --test-threads=1` を並行起動する。これは二シャードの起動機構だけを確かめた**ローカル試行**で、分割後の GitHub Actions の実測ではない。

起動機構はリポジトリのルートで次のコマンドから再現する。二つの `wait` が成功し、各バイナリが `test result: ok. 1 passed` を出すことを確かめる。

```sh
cargo test --release -p sofel-conformance --no-run --message-format=json > /tmp/sofel-build.json
expect_bin=$(jq -r 'select(.reason=="compiler-artifact" and .profile.test and .target.name=="expect") | .executable' /tmp/sofel-build.json | tail -n 1)
shape_bin=$(jq -r 'select(.reason=="compiler-artifact" and .profile.test and .target.name=="shape") | .executable' /tmp/sofel-build.json | tail -n 1)
printf '%s\0%s\0' "$expect_bin" nothing_to_report | xargs -0 -n 2 -P 2 sh -c 'exec "$1" --exact "$2" --test-threads=1' sh & a=$!
printf '%s\0%s\0' "$shape_bin" buffers_are_reused | xargs -0 -n 2 -P 2 sh -c 'exec "$1" --exact "$2" --test-threads=1' sh & b=$!
wait "$a"
wait "$b"
```

分割後の CI 時間には、別 runner での CPU、キャッシュ、I/O の競合の変化と、`cargo test --no-run` と参照ツールの準備の重複が加わる。97本の試算は doctest とギャラリー生成などの後続工程を含まない。ギャラリーと SVG の検査は `.github/workflows/ci.yml:267-285` の別工程なので、この分割に含めない。

## キャッシュ

`ft-dump` と `hb-dump` のキャッシュキーを C 参照ツールの入力に絞る案は、無関係な CI 編集による再ビルドを避けられる可能性がある。現行の `origin/main` の `.github/workflows/ci.yml:309-331` は、`target/ft-dump` と `target/hb-dump` を一つのキャッシュに入れ、キーの `hashFiles` にワークフロー全体を含める。`git diff --name-only 0ae8ab4b..9bf7ff6c -- .github/workflows/ci.yml testdata.lock tools/ft-dump tools/hb-dump tools/variation-sample.h` は `.github/workflows/ci.yml` の1件を返し、C ツールの入力だけに絞った同コマンドの件数は0だった。

GitHub Actions の**過去の実測**では、[run 47368432772](https://github.com/tett23/sofel/actions/runs/47368432772) は両 OS で参照ツールのキャッシュに命中し、PR #442 後の [run 47447760166](https://github.com/tett23/sofel/actions/runs/47447760166) は両 OS で不命中だった。両 run の native toolchain ハッシュは Linux `60c9e3cd…`、macOS `094eb74e…` で一致し、キャッシュキーの末尾は `b4f331d5…` から `15a7cf5d…` に変わった。不命中の run では `Build ft-dump` が Linux 約85.6秒、macOS 約87.3秒、`Build hb-dump` が Linux 約88.2秒、macOS 約63.6秒を占めた。これらは各工程の時間であり、キャッシュキー変更後の CI 短縮量ではない。

**隔離したローカル試作**では、`git archive 9bf7ff6c tools/ft-dump tools/hb-dump tools/variation-sample.h testdata.lock | tar -x -C /tmp/sofel-ci-techniques/cache` で入力を取り出し、固定した FreeType `37515cf5…` と HarfBuzz `3df40d9b…` を参照した。macOS arm64 で `/usr/bin/time -p sh tools/ft-dump/build.sh target/testdata/freetype target/ft-dump/ft-dump` は7.79秒、同様の `sh tools/hb-dump/build.sh target/testdata/harfbuzz target/hb-dump/hb-dump` は45.53秒で成功した。生成した2本のローカルコピーは `real 0.00` 秒で、コピー前後の SHA-256 はそれぞれ一致した。このコピーは GitHub Actions のネットワーク復元を測っていない。

試作キーの入力は `testdata.lock`、`tools/ft-dump/**`、`tools/hb-dump/**`、`tools/variation-sample.h`、4本の出力と `--filtered-lcd`・`--harfbuzz` を定める専用ビルドスクリプト、OS、アーキテクチャ、runner 画像、C/C++ コンパイラ版とする。二つのコミットの入力ファイルを `git archive` で展開し、`git ls-tree -r --name-only <commit> -- <対象>` のパス順に各ファイルの `shasum -a 256` を連結して再度 SHA-256 にかけると、現行入力集合は `89d95ca9…` と `7523a1c1…` に分かれ、ワークフローを除いた集合はどちらも `49f30b96…` だった。後者の比較値には、まだ作っていない専用スクリプトは含まない。これらは GitHub の `hashFiles` の値ではなく、入力集合の比較値である。比較と自動ヒンター表の再生成は、キャッシュ命中時も実行する。

試作集合のハッシュは、リポジトリのルートから次のコマンドで再計算する。現行集合との差を調べるときは、`git archive` と `git ls-tree` の両方の対象に `.github/workflows/ci.yml` を加える。

```sh
repo=$(pwd)
for commit in 0ae8ab4b 9bf7ff6c; do
  dir=$(mktemp -d)
  git archive "$commit" testdata.lock tools/ft-dump tools/hb-dump tools/variation-sample.h | tar -x -C "$dir"
  (cd "$dir" && git -C "$repo" ls-tree -r --name-only "$commit" -- testdata.lock tools/ft-dump tools/hb-dump tools/variation-sample.h |
    while IFS= read -r file_name; do shasum -a 256 "$file_name" | cut -d ' ' -f 1; done | tr -d '\n' | shasum -a 256)
done
```

試作キーを使った GitHub Actions のキャッシュ命中は未実測である。ローカルでビルドしたのは標準の `ft-dump` と `hb-dump` の2本で、`ft-dump-filtered` と `ft-dump-harfbuzz` は試していない。Linux の再ビルド時間は CI ログから読み、手元ではビルドしていない。`run 47368432772` と `run 47447760166` はソースツリーが異なるため、全体時間の差をキャッシュだけの効果として扱わない。

## 判断

次の実測対象は適合テストの分割である。現行の実行順を基準にした試算は Linux 313.46秒、macOS 339.87秒のテスト工程短縮で、検討した変更の中では最大の試算値だった。ただし追加の2 runner、準備の重複、別 runner でのバイナリ時間の変化を含めた通常 CI の結果は未測定であり、三手法の全体時間への効果は直接比較できない。実験ブランチの matrix で二シャードを動かし、現行 CI と同じ入力とテスト件数で全体時間を比較する必要がある。

キャッシュキーの局所化は、その次に実CIで確かめる。現行キーによる不命中と Linux 約174秒・macOS 約151秒の C 参照ツール再ビルドは実測したが、試作キーでの GitHub Actions の命中は未測定である。専用ビルドスクリプトを含むキーを実験ブランチで試し、命中・不命中のジョブ時間と参照結果の一致を確かめる。ジョブ順の前倒しは main の固定時間リプレイで3秒にとどまり、先行する実験の対象から外す。
