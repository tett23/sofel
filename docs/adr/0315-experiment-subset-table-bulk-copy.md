# ADR 0315: 公開 Object API を維持してサブセットのテーブル一括処理を試す

Status: proposed

## 文脈

[root ADR 0270](0270-experiment-subset-serializer-bulk-copy.md) の試行では、固定の 75 項目でサイクル数比の幾何平均が HarfBuzz 比 0.908 から 0.599 に下がり、0.50 以下は 2 件から 17 件になった。元の差分は serializer、repacker、サブセットのテーブル処理を同時に変更した。serializer の `object` は公開の戻り値を `Option<&Object>` から `Option<Object>` に変更するため、そのままでは採用できない。

`git diff --stat c8bb480b 6b73da8f` では、後者の差分はサブセットの 16 ファイルに限られる。テーブルの連続コピーと変換、CFF プログラムの保持、既定フィルタの準備を含む。この差分だけを移植して、serializer の表現を維持したときの効果を測る。

## 変更

固定基準 `675e3109` に `c8bb480b..6b73da8f` の `crates/sofel-subset` の差分を適用する。この差分が呼ぶ `Serializer::u16s`、`alloc`、`note_held` を共通 helper として対照と試行の両方へ追加し、テーブル処理の差を測る。`u16s` は [root ADR 0306](0306-experiment-bulk-coverage-words.md) の試行からピーク値更新を守る実装を取り出す。`alloc` は現行 `zeros` と同じゼロ初期化とピーク更新を行って追加範囲を返し、エラーまたは対象 object がない場合は空 slice を返す。`note_held` は現在の stack と packed object に外部で保持した bytes を加えてピークだけを更新する。既存 `Serializer::object` の公開シグネチャと object の表現、repacker は変えない。

## 不変条件

- I1: `Serializer::object` と既存の公開型・メソッドのシグネチャを維持する。
- I2: 基準が出力するサブセットは同じバイト列とし、エラー入力の結果も維持する。
- I3: 固定の項目、C 参照、ビルドと入力を共有する。出力のハッシュを含む通常の対比較と、API 単体の診断を別に測る。

## 受けいれ条件とテスト設計

`sofel-write` と `sofel-subset` の既存テストおよび通常の `--once` を実行し、`alloc` のゼロ初期化・エラー時の空 slice・ピーク更新と `note_held` の保持量を個別に検査する。[root ADR 0270](0270-experiment-subset-serializer-bulk-copy.md) の 75 項目を 3 プロセスで対比較し、2 回目に対照・試行の順を反転する。実出力は計時外に保存してバイト照合し、前処理のみの項目は別に報告する。サイクル数、命令数、経過時間、HB 比 0.50 以下の件数を記録する。元の試行で改善幅の大きかった Mplus1p と Source Han Sans を CPU サンプリングし、スタックと測定入口を残す。試行全体で改善した場合も、この結果から個々のテーブル処理の寄与は決めない。
