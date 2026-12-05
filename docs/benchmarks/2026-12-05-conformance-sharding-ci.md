# 適合テストを二つのジョブに分けた CI の計測

[root ADR 0129](../adr/0129-shard-conformance-by-test-binary.md) の実験ブランチで、一括実行と二分割の所要時間を計った。
各 OS で、分割版は `autohint`、`cff_hint`、`ft_charmap_lookup` の3本を heavy とし、残り94本を rest とした。
一括版と分割版のすべてのジョブ内で、実行ファイルの同時実行数を2とした。
ジョブ内の実行順は、Linux で Cargo 順、macOS で先行バイナリを優先する順とした。
[実験のワークフローとコミット](https://github.com/tett23/sofel/tree/073c93d79c6dfa0b412c97803633e938cb401659)

## 計測条件

両方式を同じコミット `073c93d79c6dfa0b412c97803633e938cb401659` から起動した。
`workflow_dispatch` の `conformance_mode` に `baseline` または `sharded` を指定した。
組1と組3は一括版を先に、組2は分割版を先に起動した。
各 run の起動を短い間隔で続けたため、別の run が Linux または macOS のランナーを同時に要求した。
以下の結果はこの発行順と実行時の混雑を含む。

## CI 全体

全体時間はワークフロー作成から `ci-result` 完了までとし、秒で示す。
最後の先行ジョブは、その run で `ci-result` の前に最後に終了したジョブである。
比較欄の負の値は分割版の短縮を示す。
6件の run はすべて初回の試行で成功した。

| 組 | 一括版 | 一括最後の先行ジョブ | 分割版 | 分割最後の先行ジョブ | 分割−一括 |
| --- | ---: | --- | ---: | --- | ---: |
| 1 | [2,273](https://github.com/tett23/sofel/actions/runs/47481001613) | Linux all | [1,917](https://github.com/tett23/sofel/actions/runs/47481021524) | macOS heavy | −356 |
| 2 | [4,914](https://github.com/tett23/sofel/actions/runs/47481088738) | macOS all | [3,187](https://github.com/tett23/sofel/actions/runs/47481086304) | macOS heavy | −1,727 |
| 3 | [4,171](https://github.com/tett23/sofel/actions/runs/47481091044) | macOS all | [5,436](https://github.com/tett23/sofel/actions/runs/47481093257) | macOS rest | +1,265 |

## 適合ジョブの内訳

ジョブ作成は、ワークフロー作成から適合ジョブ作成までの時間である。
待ちは適合ジョブ作成から `Set up job` 開始までとし、準備はその後の `Compare with FreeType and HarfBuzz` 開始までとする。
比較は同ステップの時間であり、Rust のテスト実行ファイルのビルド、バイナリの実行、割り当てに応じた doctest を含む。
後続は同ステップ完了からジョブ終了までで、成果物のアップロードとキャッシュ後処理も含む。
C キャッシュは、C 参照ツールのビルドステップがスキップされた場合を命中とする。
時間の単位は秒である。

| 組 | OS | ジョブ | ジョブ作成 | 待ち | 準備 | 比較 | 後続 | 実行時間 | ワークフロー作成から終了 | C キャッシュ |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | Linux | all | 10 | 2 | 763 | 1,379 | 110 | 2,252 | 2,264 | 不命中 |
| 1 | Linux | heavy | 9 | 2 | 242 | 777 | 6 | 1,025 | 1,036 | 不命中 |
| 1 | Linux | rest | 9 | 32 | 762 | 464 | 112 | 1,338 | 1,379 | 不命中 |
| 1 | macOS | all | 10 | 3 | 473 | 1,284 | 99 | 1,856 | 1,869 | 不命中 |
| 1 | macOS | heavy | 9 | 751 | 162 | 976 | 11 | 1,149 | 1,909 | 不命中 |
| 1 | macOS | rest | 9 | 528 | 509 | 564 | 115 | 1,188 | 1,725 | 不命中 |
| 2 | Linux | all | 272 | 209 | 729 | 1,447 | 109 | 2,285 | 2,766 | 不命中 |
| 2 | Linux | heavy | 251 | 55 | 313 | 1,125 | 7 | 1,445 | 1,751 | 不命中 |
| 2 | Linux | rest | 251 | 46 | 533 | 297 | 65 | 895 | 1,192 | 不命中 |
| 2 | macOS | all | 272 | 2,729 | 336 | 1,443 | 128 | 1,907 | 4,908 | 命中 |
| 2 | macOS | heavy | 251 | 1,727 | 82 | 1,110 | 9 | 1,201 | 3,179 | 命中 |
| 2 | macOS | rest | 251 | 1,700 | 366 | 461 | 115 | 942 | 2,893 | 命中 |
| 3 | Linux | all | 286 | 446 | 338 | 781 | 65 | 1,184 | 1,916 | 命中 |
| 3 | Linux | heavy | 287 | 701 | 60 | 699 | 5 | 764 | 1,752 | 命中 |
| 3 | Linux | rest | 287 | 704 | 368 | 286 | 64 | 718 | 1,709 | 命中 |
| 3 | macOS | all | 286 | 2,890 | 169 | 703 | 93 | 965 | 4,141 | 命中 |
| 3 | macOS | heavy | 287 | 3,152 | 99 | 1,074 | 7 | 1,180 | 4,619 | 命中 |
| 3 | macOS | rest | 287 | 4,065 | 407 | 553 | 117 | 1,077 | 5,429 | 命中 |

組1では、Linux の最後の適合ジョブが885秒早く終了し、macOS の最後の適合ジョブが40秒遅く終了した。
macOS の分割版では比較工程が短縮した一方で、heavy の開始待ちが751秒あった。
全体 CI の最後の先行ジョブは、分割後に Linux から macOS に変わった。
組3の分割版には、macOS arm64 ランナーの確保に時間が掛かりうるという GitHub Actions の容量制約の注記も出た。
[組3の分割実行](https://github.com/tett23/sofel/actions/runs/47481093257)

分割版の適合ジョブの実行時間を合算し、一括版を引くと、組1は Linux で111ランナー秒、macOS で481ランナー秒の増加だった。
組2では Linux で55ランナー秒、macOS で236ランナー秒の増加だった。
組3では Linux で298ランナー秒、macOS で1,292ランナー秒の増加だった。
組1で確認したランナー画像は Linux が `ubuntu-26.04 20261129.15.1`、macOS が `macos-26-arm64 20261130.0538.1` だった。
組1の各 OS と組2の Linux では、一括版と分割版が Rust 成果物のキー `9bf7ff6c` を前方一致で復元した。
組2の macOS の一括版と分割版は、Rust 成果物のキー `073c93d7` に完全一致した。
組3の Linux では、一括版が前方一致、分割版が完全一致だった。
組3の macOS では、一括版と分割版が完全一致だった。

## 採用条件の判定

一括版の中央値は4,171秒、中央絶対偏差は743秒だった。
分割版の中央値は3,187秒、中央絶対偏差は1,270秒だった。
差984秒は分割版の中央絶対偏差を超えないため、A1を満たさない。
通常CIへの分割版の導入を見送る。

## 適合結果

計測用成果物で、分割版のバイナリ名に重複が無く、一括版と同じ97本を実行したことを確認した。
バイナリ別のログからバイナリ名、テスト名、結果を取り出し、各バイナリの集約件数に照らして520件の一覧を得た。
3組の両 OS で、一括版と分割版の一覧が一致した。
成功は515、無視は5、失敗は0だった。
ソート後の一覧の SHA-256 は全組の両 OS で `3227923366c88e6bad5df6b80772eb0e3e94bccaeb03ec7d15dd2a59faf13e99` だった。

全組の両 OS では、doctest を一括版と rest で1回ずつ実行し、heavy では省いた。
分割外の検査は一括版と rest が Linux で17工程、macOS で11工程実行した。
macOS で Linux 専用の6工程がスキップされ、heavy ではすべての分割外検査がスキップされた。
模擬 Cargo 出力を使った境界試験と、ローカルの CI 集約および文書分類のテストは成功した。
片側失敗・キャンセルの実ランへの注入と、分割版を使う文書のみの CI の検証は未実施である。

## 再集計

同じコミットで両方式を実行し、各 run の時刻、ジョブ、成果物を取得する。

```sh
gh workflow run ci.yml --ref codex/measure-adr0129 -f conformance_mode=baseline
gh workflow run ci.yml --ref codex/measure-adr0129 -f conformance_mode=sharded
gh api "repos/tett23/sofel/actions/runs/$run"
gh api "repos/tett23/sofel/actions/runs/$run/jobs?per_page=100"
gh run download "$run" -p 'conformance-results-*' --dir "$out"
gh api --allow-escape-sequences "repos/tett23/sofel/actions/jobs/$job/logs"
```

ジョブの時刻は API の `created_at` と `completed_at`、各工程の `started_at` と `completed_at` を使う。
結果一覧はアーティファクトのバイナリ別ログから、リストの `test 名前 ...` と結果を抽出する。
出力が複数行に分かれる結果は、後の単独の `ok` または `FAILED` 行に対応させる。
各一覧はバイナリ名、テスト名、結果をタブで区切り、結果を `passed`、`ignored`、`failed` のいずれかとする。
`LC_ALL=C sort` で並べ、バイナリ別の `test result:` の集計と照合してから前後を比較する。
