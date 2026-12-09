# ADR 0199: プルリクエストの照合を Linux だけで細かく分けて走らせ、macOS の照合を main への push で走らせる

Status: accepted-pending

## 文脈

CI の照合のジョブ（`conformance`）は、OS（ubuntu、macOS）と組（heavy、rest）の 4 つのジョブで走る（[ADR 0129](0129-shard-conformance-by-test-binary.md)、[ADR 0151](0151-roll-out-shorter-conformance-shards.md)）。
プルリクエストの CI が終わるまでの時間は、このジョブで決まっている。

macOS のランナーは、同時に動かせる数が Linux より少ない（推測。GitHub の資料では確かめていない）。
そのため、プルリクエストが並ぶと、macOS の照合のジョブは、走り始めるまでに長く待つ。
一方、Linux の照合のジョブは、heavy の組のテストの実行が長く、ジョブ 1 つで 15 分を超えることがある。

メンテナーは、2026-12-09 に、プルリクエストでは Linux の照合だけを走らせ、macOS の照合は main への push で走らせると決めた。
この ADR は、その形と、Linux の照合をさらに分ける形を決める。

## 調査した事項

### 標本

- 標本は、`gh run list --workflow ci.yml --branch main` で取った main の run のうち、照合の 4 つのジョブがすべて成功した 4 件（`48044584859`、`48049523708`、`48092167110`、`48251557514`）である。
  同じ範囲の main の run のうち 4 件（`48056020496`、`48232785860`、`48259221737`、`48265049380`）は文書だけの変更で、照合のジョブは省かれていたので除いた。
- プルリクエストの run は、`48261091003`（PR #519、新しい push で取り消し）の 1 件である。
- 時間は、`gh run view --json jobs` の `startedAt` と `completedAt` の差である。
  照合の工程の内訳は、各ジョブのログ（`gh run view --job <id> --log`）による。

### ジョブの時間

照合のジョブの実行時間（秒）は次のとおりだった。

| run | ubuntu heavy | ubuntu rest | macOS heavy | macOS rest |
| --- | --- | --- | --- | --- |
| `48044584859` | 1265 | 993 | 604 | 1251 |
| `48049523708` | 1261 | 834 | 1165 | 604 |
| `48092167110` | 925 | 1115 | 1140 | 1208 |
| `48251557514` | 986 | 976 | 1221 | 1219 |

- run ごとの Linux の照合のジョブの最長は、1265、1261、1115、986 秒で、中央値は 1188 秒である。
- run `48251557514` では、macOS の heavy のジョブが走り始めるまでに 982 秒、rest のジョブが 421 秒待った。
  ほかのジョブの待ちは 34 秒だった。
- プルリクエストの run `48261091003` では、macOS の rest のジョブは 1430 秒、heavy のジョブは 2424 秒待ってから走り始めた。
  ubuntu の heavy のジョブは 36 秒待ち、1478 秒走った。

### 照合の工程の中身

- 照合の工程（`Compare with FreeType and HarfBuzz`、`.github/workflows/ci.yml:344-350`）は、`scripts/test-conformance.sh` を、同時に走らせるテストの実行ファイルの数 2 で動かす。
  スクリプトは、`sofel-conformance` のテストの実行ファイルをすべてビルドし（`scripts/test-conformance.sh:33`）、`autohint`、`cff_hint`、`ft_charmap_lookup` を heavy の組、ほかを rest の組とする（`:36`、`:59-62`）。
  各実行ファイルは `--test-threads=1` で、`--ignored` を付けずに走る（`:71`）。
  doctest は、組が `heavy` でないときに走る（`:74-76`）。
- run `48251557514` の照合の工程の内訳は次のとおりだった。

  | ジョブ | 工程（秒） | ビルド（秒） | テストの実行（秒） |
  | --- | --- | --- | --- |
  | macOS heavy | 1041 | 149 | 892 |
  | macOS rest | 573 | 117 | 456 |
  | ubuntu heavy | 779 | 82 | 697 |
  | ubuntu rest | 314 | 57 | 257 |

- 同じ run の ubuntu で、heavy の組の 3 つの実行ファイルの時間は、`autohint` 696.14 秒、`cff_hint` 392.25 秒、`ft_charmap_lookup` 234.91 秒だった。
  実行ファイルの名前は、ログの結果の行のテストの数と、ソースの `#[test]` の数（11、7、4）を突き合わせて決めた。
- `autohint` のテストのうち、`adr0086_a1_three_property_configs_slots_and_bitmaps_all_targets` は、ログの時刻から約 461 秒かかったと推定した（出力が混ざるので推定）。
  テストごとに分けても、heavy の組のジョブは、このテスト 1 つの時間より短くならない。
- heavy の 3 つのテストのファイルの一時ファイルのパスは、どれもプロセス ID を含む（`crates/sofel-conformance/tests/autohint.rs:113-116`、`cff_hint.rs:1041-1045`、`ft_charmap_lookup.rs:349`）。
  `cff_hint` と `ft_charmap_lookup` は、テストの中で `available_parallelism` 本のスレッドを使う（`cff_hint.rs:713`、`:1049`、`ft_charmap_lookup.rs:253`）。
- rest の組だけで走る工程は、`if: matrix.shard == 'rest'` の工程である（`ci.yml:214` から `:406`）。
  ubuntu では、実際の古いフォントの比較 108 秒、HarfBuzz の描画との色のグリフの比較 104.5 秒、描画見本 85 秒、C ABI のシェーピングとサブセット化のテスト 68.5 秒、PDF のページの比較 57 秒、VARC の参照のビルド 47.5 秒だった（run `48251557514` と `48092167110` の平均）。
  これらのうち、古いフォントの比較（`ci.yml:254-266`）と HarfBuzz の参照の確かめ（`:351-355`）は、rest の組の実行ファイルの一部のテストを、環境変数を付けてもう一度走らせる。
  `-- --ignored` を付けた工程（`:223`、`:231`、`:271`、`:283`）は、照合の工程では走らないテストを走らせる。
- rest の組の照合は、UCD（`ci.yml:305-312`）と描画見本のフォント（`:251-253`）も使う。
- ビルドの成果物と追加のフォントのキャッシュは、rest のジョブだけが保存する（`ci.yml:398-413`）。
- 参照ツールのビルド（`ci.yml:330-332`）は、組によらずすべての照合のジョブで走る。
  run `48251557514` では、キャッシュが 4 つのジョブとも外れ、ubuntu の heavy で 183 秒かかった。
  キーを決める入力のうち、`tools/ft-dump` の 3 つのファイルが [ADR 0192](0192-aat-table-validators-and-gxvalid.md) の変更（`1f72d735`）で変わっていた。
  run `48092167110` では、キャッシュが当たり、ビルドは飛ばされた。
- `ci-result` のジョブは、各ジョブの結果を集め（`ci.yml:707-728`）、`scripts/ci-result.sh:7-17` で、文書だけの変更でなければ各ジョブが `success` であることを求める。
  matrix のジョブの結果は、matrix 全体で 1 つである。
- ワークフローは、`push`（main）と `pull_request` で動く（`ci.yml:3-6`）。
  concurrency の group は、プルリクエストでは番号、push では `github.ref` で、`cancel-in-progress: true` である（`:11-13`）。
  そのため、main への push が続くと、前の push の run は取り消される。
- [ADR 0121](0121-start-long-conformance-tests-first.md) の順序の比較の計測では、ランナーの論理 CPU 数を記録した（`docs/benchmarks/2026-12-05-conformance-queue-orders.md:35-36`）。
  通常の CI のログには、CPU の数の出力は無い。
- [ADR 0020](0020-shaping-foundation.md) と [ADR 0022](0022-subsetting.md) は、x86-64 と aarch64 の CI で同じ結果になることで決定性を確かめると決めている（`0020:261`、`0022:205`）。
  ネイティブのハッシュの工程（`ci.yml:357-380`）は、macOS では rest のジョブで走る。
- このリポジトリは公開である（`gh repo view --json visibility`）。

## 実装すること

### macOS の照合を走らせる時

- `conformance` の matrix を、イベントで変える。
  `pull_request` では Linux のジョブだけ、`push` では Linux のジョブと macOS の heavy と rest のジョブとする。
  matrix を 1 つのジョブのまま保ち、`ci-result` の集め方は変えない。
- push の run は取り消さない。
  concurrency の `cancel-in-progress` を、`pull_request` のときだけ真にする。
- main への push で macOS の照合が落ちたときは、直すプルリクエストを出す。
  macOS の照合の工程と組は、今のまま（heavy と rest の 2 つ）とする。
- macOS が疑わしい変更は、プルリクエストを出す前に、手元の macOS で `sh scripts/test-conformance.sh` を走らせて確かめる。

### Linux の照合の分け方

- Linux の照合は、`heavy-1`、`heavy-2`、`rest`、`extra` の 4 つのジョブに分ける。
- `test-conformance.sh` の組の引数に `heavy-1` と `heavy-2` を足す。
  `heavy` は、今のとおり heavy の組のすべての実行ファイルを走らせる（macOS と手元で使う）。
- `heavy-1` と `heavy-2` では、heavy の実行ファイルのテストを `--list --format terse` で並べ、1 つのテストを `--exact` で 1 つのプロセスとして走らせる。
  同時に走らせるプロセスの数は 2 のままとする。
- heavy の組のテストを `heavy-1` と `heavy-2` に振り分ける表を、`scripts/conformance-heavy-shards.txt` に置く。
  表は、実装のプルリクエストで ubuntu のテストごとの時間を測り、2 つの組の時間の和が近くなるように作る。
  表に無いテストは `heavy-2` に入れ、スクリプトはその名前をログに出す。
- doctest は、組が `rest` か `all` のときだけ走らせる。
- `rest` のジョブは、rest の組の照合の工程と、その準備（UCD、描画見本のフォント、VARC の参照、参照ツール）を走らせる。
- `extra` のジョブは、今 rest の組だけで走っている工程のうち、照合の工程とその準備のほかのもの（実際の古いフォント、PDF、PNG、WOFF、sbix、色のグリフ、描画見本、自動ヒンティングの表の再生成、HarfBuzz の参照の確かめ、ネイティブのハッシュ、C ABI のテストなど）を走らせる。
- 準備の工程（取得、キャッシュの復元、参照ツールのビルド）は、それを使うジョブごとに走らせる。
- ビルドの成果物と追加のフォントのキャッシュは、`extra` のジョブで保存する。
  `extra` は、保存の前に、照合の工程と同じ `sofel-conformance` のテストもビルドする。

### 計測の記録

- 照合の工程の前に、ランナーの論理 CPU 数（`getconf _NPROCESSORS_ONLN`）をログに出す。
  ジョブの時間を run の間で比べるためである。

### 文書

- [docs/specifications/verification.md](../specifications/verification.md) の CI の照合の項に、OS と組と走らせる時を書く。
- `README.md:92` の分け方の文を、プルリクエストでは Linux の 4 つのジョブ、main への push では加えて macOS の 2 つのジョブ、と書き換える。
  [docs/readme.ja.md](../readme.ja.md) の CI の記述（`:315`）も同じく直す。

### ADR のステータス

この ADR を採択するプルリクエストで、次の ADR の Status に変更を記録する。
どの ADR も今は `accepted` か `superseded [...]` なので、`superseded` に変更を足す。

- [ADR 0151](0151-roll-out-shorter-conformance-shards.md)：`{"part":"不変条件 I1","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"]}` と `{"part":"受けいれ条件 A2","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"]}`
- [ADR 0129](0129-shard-conformance-by-test-binary.md)：`{"part":"不変条件 I1","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"]}`、`{"part":"不変条件 I2","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"]}`、`{"part":"実装しないこと（OS の削減）","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"]}`
- [ADR 0121](0121-start-long-conformance-tests-first.md)：`{"part":"不変条件 I3","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"],"kind":"supplement","note":"heavy-1 と heavy-2 では、実行ファイルをテストごとに --exact で起動する"}`
- [ADR 0033](0033-ci-latency-and-ligature-iteration.md)：`{"part":"不変条件 I1","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"],"kind":"supplement","note":"heavy-1 と heavy-2 では、heavy の実行ファイルをテストごとに起動し、doctest を走らせない"}` と `{"part":"不変条件 I3","by":["docs/adr/0199-linux-only-conformance-on-pull-requests.md"],"kind":"supplement","note":"heavy-1 と heavy-2 では、同時に起動するのはテストごとのプロセスで、その数は JOBS 以下"}`

## 実装しないこと

- macOS の `generators` のジョブを動かす時を変えること。
  実行は約 1 分で、この ADR は照合のジョブだけを扱う。
- macOS の照合をさらに分けること。
  同時に動かせる数が少ないので、ジョブを増やすと待ちも増える。
- 同時に走らせるプロセスの数（2、[ADR 0033](0033-ci-latency-and-ligature-iteration.md)）を変えること。
  [ADR 0121](0121-start-long-conformance-tests-first.md) の計測では、Linux のランナーは CPU の待ちがすでに長かった（`docs/research/2026-12-05-ci-runtime-variance.md:126-131`）。
- 手で macOS の照合を走らせるワークフロー（`workflow_dispatch`）。
  `adr` のジョブの比べる範囲と、プルリクエストのチェックへの付き方を、別に決める必要がある。
- `rust`、`wasm`、`bench` のジョブの変更と、参照ツールのキャッシュのキーの変更。

## 不変条件

- `I1`：`test-conformance.sh` が走らせる `sofel-conformance` のテスト（ignore されたものを除く）は、Linux の run で、`heavy-1`、`heavy-2`、`rest` のどれか 1 つのジョブで、ちょうど 1 回走る。
- `I2`：`heavy-1` と `heavy-2` で走る heavy の組のテストの和集合は、`heavy` で走るテストの集合に等しく、共通部分は空である。
- `I3`：`pull_request` の run には macOS の `conformance` のジョブが無く、main への `push` の run には macOS の heavy と rest のジョブがある。
- `I4`：今 rest の組だけで走る工程のうち、準備の工程でないものは、Linux の run で、`rest` か `extra` のどちらか 1 つのジョブだけで走る。
- `I5`：doctest は、Linux の run で `rest` のジョブだけで 1 回走る。
- `I6`：`pull_request` の run のどれかの照合のジョブが失敗するか取り消されると、`ci-result` は失敗する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 振り分けの表にあるテスト | 表の組で 1 回走る | I1, I2 |
| 振り分けの表に無い新しい heavy のテスト | `heavy-2` で 1 回走り、名前がログに出る | I1, I2 |
| heavy の実行ファイルのテストが 1 つ | 1 回走る | I1 |
| 組が `heavy-1` か `heavy-2` | doctest は走らない | I5 |
| `pull_request` の run | Linux の 4 つのジョブだけ | I3 |
| main への `push` の run | Linux の 4 つと macOS の 2 つ | I3 |
| main への `push` が続いたとき | 前の push の run も取り消されずに終わる | I3 |
| Linux の 4 つのうち 1 つだけが失敗 | `ci-result` が失敗 | I6 |
| 文書だけの変更 | 照合のジョブは走らない（[ADR 0151](0151-roll-out-shorter-conformance-shards.md) I2 のまま） | I3 |

## 受けいれ条件

- `A1`：I1 から I6 のテストが通る。
- `A2`：実装のプルリクエストで、全体の CI が走った 3 回の run の、run ごとの Linux の照合のジョブの最長の中央値が、上の main の 4 件の中央値（1188 秒）より短い。
- `A3`：実装をマージした後の main への push の run で、macOS の照合の 2 つのジョブが走り、通る。

## テスト設計

- I1、I2、I5 は、`scripts/test-conformance.sh` の既存のスクリプトのテストの形で、Cargo の出力とテストの実行ファイルを置きかえ、`heavy`、`heavy-1`、`heavy-2`、`rest` で走るテストの名前と doctest の回数を集めて比べる。
  テストの名前は `adr0199_i1_…`、`adr0199_i2_…`、`adr0199_i5_…` とする。
  テストを先に書き、`heavy-1` を受け付けない今のスクリプトで失敗することを確かめる。
- I3 と I4 は、`.github/workflows/ci.yml` を読むスクリプトのテストで、`pull_request` と `push` のそれぞれで走るジョブと工程を確かめる。
  テストの名前は `adr0199_i3_…`、`adr0199_i4_…` とする。
- I6 は、`scripts/ci-result.sh` の既存のテストに、照合のジョブの結果が `failure` と `cancelled` の入力を足して確かめる。
- A2 は、実装のプルリクエストの run の `gh run view --json jobs` の値を、プルリクエストの説明に記録する。
- A3 は、マージの後の main の run で確かめ、結果をメンテナーに知らせる。

## トレードオフ

- macOS だけで起きる照合の失敗は、マージの後に見つかる。
  直すまでの間、main の macOS の照合は落ちたままになる。
  aarch64 での決定性の確かめ（[ADR 0020](0020-shaping-foundation.md)、[ADR 0022](0022-subsetting.md)）も、マージの後になる。
  プルリクエストの待ち時間を短くすることを優先する。
- push の run を取り消さないので、main へのマージが続くと、run が重なって走る。
  どのコミットでも macOS の照合が走ることを優先する。
- Linux のジョブが 2 つ増える。
  それぞれのジョブで、ランナーの準備、キャッシュの復元、参照ツールのキャッシュの確かめ、テストのビルドを繰り返す。
  公開のリポジトリの Linux のランナーは料金がかからないので、時間の短さを優先する（推測。料金の条件は確かめていない）。
- 振り分けの表は、テストの時間が変わると古くなる。
  表に無いテストも `heavy-2` で走るので、テストが抜けることは無い。
- heavy の組のジョブは、最も長いテスト（約 461 秒と推定）より短くならない。

## 参考文献

- [ADR 0020](0020-shaping-foundation.md)、[ADR 0022](0022-subsetting.md)：決定性の確かめ。
- [ADR 0033](0033-ci-latency-and-ligature-iteration.md)：CI の完了時間。
- [ADR 0121](0121-start-long-conformance-tests-first.md)：長い適合テストを先に起動する。
- [ADR 0129](0129-shard-conformance-by-test-binary.md)：適合テストをバイナリ単位で二つの CI ジョブに分ける。
- [ADR 0151](0151-roll-out-shorter-conformance-shards.md)：適合テストの分割を導入する。
- [CI の実行時間のばらつきの調査](../research/2026-12-05-ci-runtime-variance.md)。
- [適合テストの実行順の計測](../benchmarks/2026-12-05-conformance-queue-orders.md)。
