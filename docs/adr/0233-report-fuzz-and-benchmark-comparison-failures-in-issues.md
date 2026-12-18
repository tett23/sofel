# ADR 0233: 定期の fuzz とベンチマークの比較の失敗を issue に記録する

Status: superseded [{"part":"不変条件 (I4)","by":["docs/adr/0259-zero-skipped-tests-budget.md"],"kind":"replace"},{"part":"実装しないこと (予算の一覧と bin/budget-check の導入)","by":["docs/adr/0259-zero-skipped-tests-budget.md"],"kind":"replace"}]

## 文脈

2026-12-14 に、指示者は、CI やベンチマークで確かめる受けいれ条件を待たずに ADR を採択し、条件を満たさなかったら issue を自動で立てると決めた。
同じ日に、PR #571 が、残りが CI とベンチマークの条件だけの 13 件を `accepted` に、2 件を `superseded` にした。
満たしていないか記録の無い条件は、手で立てた issue #565〜#570 で追っている。

リポジトリを横断する決まりは [dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md) が定める。
それによれば、成否の条件は、定期のワークフローの完了ごとに動く報告のワークフローが、dotfiles の `bin/report-ci-failure --run` で `ci-failure` の issue にする。
ある変更の前後を一度だけ比べる比較の条件は、比較のワークフローの報告のジョブが、`bin/report-ci-failure bench` で `ci-failure` の issue にする。
issue を手で立てると、題とラベルが仕組みの形とずれ、同じ条件に issue が二つできる。

この ADR は、sofel に二つの報告を足し、手で立てた issue を仕組みの issue に移す。

## 調査した事項

- `origin/main` (2026-12-14) で `schedule` を持つワークフローは、`fuzz-scheduled.yml` (名前 `Scheduled fuzzing`、cron `23 3 * * 1,4`) だけである。権限は `contents: read` だけで、issue に書くジョブは無い (14〜15 行)。
- `fuzz-scheduled.yml` のジョブは二つある。`fuzz` は 39 個の対象を `sh fuzz/run.sh --seeds <対象> 600` で (31 行、61〜62 行)、`fuzz-hb` は `diff_subset` と `diff_shape` を `sh fuzz-hb/run.sh --seeds <対象> 600` で動かす (86 行、116〜117 行)。どちらも `fail-fast: false` で、打ち切りは 60 分である。
- `bench-compare.yml` (名前 `Benchmark comparison`) は `workflow_dispatch` だけで動き、入力 `subject`、`base`、`head` (必須) と `bench`、`bench_base`、`harness`、`filter`、`rounds`、`runner_label` を取る (7〜52 行)。ジョブ `compare` は `sh scripts/bench-compare.sh` を動かし、記録を step summary とアーティファクト `bench-compare-<harness>-<runner>` に残す (136〜154 行)。権限は `contents: read` だけである。
- `scripts/bench-compare.sh` の記録の表は、最後の列が「判定」である (311 行、352 行)。判定は、B の値の最大が A の値の最小より小さいとき「短い」、B の値の最小が A の値の最大より大きいとき「長い」、ほかは「揺れの中」である (347〜349 行、395 行)。
- 手で立てた issue と、その条件は次のとおりである。

| issue | 条件 | 条件の形 |
| --- | --- | --- |
| #565 | [ADR 0165](0165-reuse-color-rendering-work-area.md) A2 (80 行): COLRv1、CBDT、sbix の単体描画が短くなり、COLRv0 と輪郭の描画に揺れを超える退行が無い | 比較 |
| #566 | [ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) A2 (53 行): ヒンティングの単体描画が短くなり、`Outlines::new` と輪郭だけの描画に揺れを超える退行が無い | 比較 |
| #567 | [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) A2 (62 行): "autohint 16px normal/light" と多様な文字種の自動ヒンティングが短くなり、輪郭だけの描画に揺れを超える退行が無い | 比較 |
| #568 | [ADR 0171](0171-reuse-unscaled-load-work-area.md) A3 (73 行): A、B、B、A の順に測り、B の 2 回の平均が、A の 2 回の大きいほうに A の 2 回の差を足した値を超えない | 比較 (判定の列では決まらない) |
| #569 | [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) A4 (110 行): 定期のワークフローを二回続けて動かし、どちらでも対象がすべて通る | 成否 |
| #570 | [ADR 0199](0199-linux-only-conformance-on-pull-requests.md) A2 (173 行): 3 回の run の Linux の照合のジョブの最長の中央値が 1188 秒より短い | CI の時間の比較 |

- 実装待ちの [ADR 0226](0226-report-unsorted-layout-script-tags-as-a-warning.md) A3、[ADR 0227](0227-report-invalid-avar-segment-maps-as-a-warning.md) A3、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) A3 は、マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、決まった対象が落ちないことを確かめる条件である (154 行、179 行、125 行)。

## 実装すること

### 定期の fuzz の報告

`.github/workflows/ci-failure.yml` を足す。
このワークフローは、`on.workflow_run` で `Scheduled fuzzing` の `completed` を受ける。
ジョブ `report` は一つで、次の式が真のときだけ動く。

```yaml
if: >-
  ${{ (github.event.workflow_run.event == 'schedule' || github.event.workflow_run.event == 'workflow_dispatch')
      && github.event.workflow_run.head_branch == 'main'
      && github.event.workflow_run.conclusion != 'cancelled' }}
```

ジョブの権限は `actions: read`、`contents: read`、`issues: write` だけとし、`timeout-minutes` は 5 とする。
ジョブは、dotfiles を固定したコミットで `.ci-tools` にチェックアウトし (`persist-credentials: false`)、`GH_TOKEN` と `GH_REPO` を渡して `sh .ci-tools/bin/report-ci-failure --run <実行の番号> fuzz` を動かす。
sofel のリポジトリはチェックアウトせず、ビルド、テスト、`cargo` は動かさない。
固定する dotfiles のコミットは、[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md) の `bin/report-ci-failure` を含む最初のコミット以降とする。

失敗した対象は、`定期の fuzz の失敗: fuzz (<対象>)` か `定期の fuzz の失敗: fuzz-hb (<対象>)` の `ci-failure` の issue になる。

### ベンチマークの比較の報告

`bench-compare.yml` に、任意の入力を二つ足す。

- `condition`: 比べる受けいれ条件 (`ADR 0165 A2` の形)。空なら、今のとおり記録だけを残す。
- `expect`: `shorter` か `not-longer`。既定は `not-longer`。

記録を作る段 (今の 136〜140 行) は、記録のパス (`file`) を `$GITHUB_OUTPUT` の `record` に書く。
`condition` が空でないとき、ジョブ `compare` は、その後の段で `sh scripts/bench-verdict.sh "<steps の record>" <expect>` を動かす。
出力が一行以上あれば、先頭に `比較: subject=<subject>, base=<base>, head=<head>, filter=<filter>, expect=<expect>` の一行を足して、ファイルに書く。
出力が無ければ、空のファイルを書く。
このファイルをアーティファクト `bench-verdict` に上げる。
この段とアップロードの段は `if: ${{ !cancelled() }}` で動かす。
空のファイルなら、`bin/report-ci-failure` は `gh` を呼ばずに終わるので、満たしたときに issue は立たない。

`scripts/bench-verdict.sh` を POSIX の `sh` と `awk` で足す。
このスクリプトは、記録の中の、最後の列の見出しが「判定」の表のデータの行を読む。
`expect` が `shorter` のときは判定が「短い」でない行を、`not-longer` のときは判定が「長い」の行を、`<一列目> | <二列目>: <判定> (<B ÷ A − 1>)` の形で一行ずつ出す。
判定の行が一つも無いときは、`判定の行が無い` の一行を出す。
どの場合も終了コードは 0 とし、記録を読めないときだけ 0 でない終了コードで終わる。

ジョブ `report` を足す。
このジョブは `needs: compare` を持ち、`if: ${{ !cancelled() && inputs.condition != '' }}` で動く。
権限は `contents: read` と `issues: write` だけとし、`timeout-minutes` は 5 とする。
ジョブは、dotfiles を固定したコミットで `.ci-tools` にチェックアウトし (`persist-credentials: false`)、`bench-verdict` をダウンロードして、`GH_TOKEN` と `GH_REPO` を渡して `sh .ci-tools/bin/report-ci-failure bench "<condition>" <ファイル>` を動かす。
issue の本文のコミットは `bench-compare.yml` の実行のコミット (`GITHUB_SHA`) で、比べた二つのコミットは、先頭の `比較:` の行に出る。
アーティファクトが無いときは、`比較のジョブが結果を残さなかった` の一行のファイルで同じく動かす。
sofel のリポジトリのビルドやベンチマークは動かさない。

同じ条件の二つの部分 (「短くなる」と「退行が無い」) は、`filter` と `expect` を変えて二回動かす。
二回とも題は `ベンチマークの比較の失敗: ADR NNNN A<番号>` なので、二回目の失敗は一回目の issue へのコメントになる。

### 手で立てた issue の移し替え

実装をマージした後に、エージェントは次を行う。

- #565、#566、#567: `bench-compare.yml` を、ADR の実装の前と後のコミット、条件、`filter`、`expect` を入力にして、条件の部分ごとに動かす。`ci-failure` の issue ができたら、手で立てた issue にリンクを書いて閉じる。満たしたときは、結果の実行の URL を書いて閉じる。
- #569: `fuzz-scheduled.yml` を `workflow_dispatch` で二回続けて動かす。失敗した対象があれば `ci-failure` の issue にリンクを書いて、無ければ二つの実行の URL を書いて、#569 を閉じる。[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) A4 の「二回目の実行が一回目のコーパスを取得する」は、ジョブの結論に出ないので、仕組みの外である。エージェントが二回目の実行の `actions/cache/restore` の段のログで確かめ、#569 に書く。
- #568 と #570: 判定の列でも、ジョブの結論でも決まらない条件なので、この ADR の仕組みにつながらない。[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md) の「すでに満たしていない条件と、手で立てた issue」のとおり、手で立てた issue のまま追う。

### 実装待ちの ADR の扱い

[ADR 0226](0226-report-unsorted-layout-script-tags-as-a-warning.md)、[ADR 0227](0227-report-invalid-avar-segment-maps-as-a-warning.md)、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の A3 は、`ci-failure.yml` が見張る成否の条件である。
A3 は「決まった対象が、決まった理由で落ちない」ことを求める。
報告のワークフローはジョブの結論だけを見るので、A3 は「その対象のジョブが通る」ことで確かめる。
これは、ほかの理由で落ちたときも issue が立つので、A3 より厳しい。
これらの ADR は、実装と、A3 のほかの受けいれ条件を終えたら、A3 の実行を待たずに `accepted` (0229 は `superseded [...]`) にする。
エージェントは、マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、実行の URL を実装の PR に書く。

### 仕様書

`docs/specifications/verification.md` の、定期の fuzz の段落 (56 行) に、失敗を `ci-failure.yml` が issue にすることを足す。
`bench-compare.yml` の段落 (248〜256 行) に、入力 `condition` と `expect`、`bench-verdict.sh`、`report` のジョブを足し、255 行の「判定の結果でジョブは失敗しない」に、判定の結果は `condition` があるときに issue になることを足す。
どちらにも、この ADR と [dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md) へのリンクを付ける。

## 実装しないこと

- `fuzz-scheduled.yml` に書き込みの権限や報告の段を足すこと。
- `bench-compare.yml` を定期に動かすこと。比べる二つのコミットが決まっているので、結果は変わらない。
- [ADR 0171](0171-reuse-unscaled-load-work-area.md) A3 の式と、[ADR 0199](0199-linux-only-conformance-on-pull-requests.md) A2 の CI の時間の比較を、自動で判定すること。
- 予算の一覧 (`docs/budgets.md`) と `bin/budget-check` の導入。今の sofel には、繰り返し確かめる数の条件が無い。
- issue を自動で閉じること。

## 不変条件

- I1: `ci-failure.yml` の `on.workflow_run.workflows` の集合は、`.github/workflows/` の中で `on.schedule` を持つワークフローの `name` の集合に等しい。
- I2: `ci-failure.yml` の唯一のジョブの `permissions` は `{actions: read, contents: read, issues: write}` に等しく、`if` は「定期の fuzz の報告」の式に等しい。
- I3: `ci-failure.yml` のジョブと `bench-compare.yml` の `report` のジョブのチェックアウトは `tett23/dotfiles` を 40 桁のコミットで固定した一つだけで、`persist-credentials` は `false` であり、`run` に `cargo` が無い。
- I4: `.github/workflows/` の中で `issues: write` を持つジョブの集合は、`{ci-failure.yml の report, bench-compare.yml の report}` に等しい。
- I5: `scripts/bench-verdict.sh` は、`expect` が `shorter` のとき判定が「短い」でない行の数だけ、`not-longer` のとき判定が「長い」の行の数だけ行を出す。判定の行が無いときは `判定の行が無い` の一行だけを出す。
- I6: `scripts/bench-verdict.sh` の出力の各行は、その行の一列目、二列目、判定、`B ÷ A − 1` の値を含む。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 今の `.github/workflows/` | 見張る集合が `{Scheduled fuzzing}` | I1 |
| `schedule` を持つワークフローを一つ足し、`ci-failure.yml` を変えない | テストが落ちる | I1 |
| `ci-failure.yml` のジョブの権限に `contents: write` を足す | テストが落ちる | I2 |
| dotfiles の `ref` を `master` にする | テストが落ちる | I3 |
| `bench-compare.yml` の `compare` に `issues: write` を足す | テストが落ちる | I4 |
| 判定の行が無い記録、`not-longer` | `判定の行が無い` の一行 | I5 |
| 「短い」が一行だけの記録、`shorter` | 出力なし | I5 |
| 「短い」「揺れの中」「長い」が一行ずつの記録、`shorter` | 二行 | I5, I6 |
| 同じ記録、`not-longer` | 一行 (「長い」の行) | I5, I6 |
| 判定の表が二つある記録 (bench と diverse) | 両方の表の行を数える | I5 |
| 記録のファイルが無い | 0 でない終了コード | I5 |

## 受けいれ条件

- A1: I1〜I6 のテストが、通常 CI で通る。
- A2: 実装をマージした後に、`fuzz-scheduled.yml` を `workflow_dispatch` で一度動かし、`ci-failure.yml` の実行が終了コード 0 で終わる。
- A3: 実装をマージした後に、#565 の条件で `bench-compare.yml` を動かし、`report` のジョブが終了コード 0 で終わる。

A2 と A3 は、この ADR が決める扱いにより、採択を待たせない。

## テスト設計

- I1〜I4: `scripts/ci/test-ci-failure-workflow.sh` で、`yq` (mikefarah 版) で `.github/workflows/*.yml` を読み、上の性質を確かめる。境界の表の「テストが落ちる」の行は、一時ディレクトリに写したワークフローを書き換えて確かめる。GitHub の Ubuntu ランナーに `yq` があるかは確かめていないので、無ければ実装で入れる段を足す。
- I5・I6: `scripts/test-bench-verdict.sh` で、境界の表の記録を一時ファイルに書き、出力の行の数と中身、終了コードを確かめる。記録の一つは、`docs/benchmarks/2026-12-08-adr0165-compare-bench-ci-linux-arm64.md` をそのまま使う。
- テストの名前は `ADR 0233 I1: ...` の形にする。
- A1: 上の二つのテストを、通常 CI のジョブから動かす。
- A2・A3: エージェントが `gh workflow run` と `gh run list` で確かめ、実行の番号を実装の PR に書く。

## トレードオフ

- 比較の条件の判定は、記録の判定の列だけで決める。判定の列は、A と B の値の範囲が重なれば「揺れの中」とするので、少しの退行は「長い」にならない。ADR の「揺れを超える退行が無い」は、この意味で読む。
- `filter` と `expect` は、エージェントが ADR の条件の文から選ぶ。選び方を誤ると、満たしていない条件で issue が立たない。選んだ入力は実装の PR と issue の本文の実行の URL から見えるので、後から確かめられる。
- #568 と #570 は、手で立てた issue のまま残る。題とラベルが仕組みの形と違うので、`ci-failure` のラベルで探しても見つからない。

## 参考文献

- [dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md)
- [tett23/ktav ADR 0068](https://github.com/tett23/ktav/blob/b7291c462fc0ff33f37f1adf91bf8407c784d40a/docs/adr/0068-accept-ci-checked-conditions-and-report-failures-in-issues.md)
- [ADR 0187](0187-compare-benchmarks-on-ci-arm-runner.md)
- [GitHub Docs: Events that trigger workflows (workflow_run)](https://docs.github.com/en/actions/writing-workflows/choosing-when-your-workflow-runs/events-that-trigger-workflows#workflow_run)
