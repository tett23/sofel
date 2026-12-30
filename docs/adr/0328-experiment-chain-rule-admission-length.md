# ADR 0328: layout admission の chained rule を lookup バイト長だけで検査する試行

Status: proposed

## 文脈

[root ADR 0311](0311-experiment-prepared-font-fresh-plans.md) の Gulzar cold B では、主スレッド 2,922 標本のうち 1,154 が `ChainRule::new` のトップスタックだった。
`layout::sanitize::children::chain` は rule 全体を読み、得た 4 スライスのうち lookup record のバイト長だけを budget に使う。
厳密なレイアウト診断と shaping は別の経路で rule の内容を読む。

## 決定

admission の chained rule について、各 sequence のカウントと lookup record 列の終端を確認して、従来と同じ lookup record のバイト長を返す小さな検査入口を試す。
既存の rule set の offset 解決、順序、nullable offset、入力の長さ判定と budget の更新位置を維持する。
通常の `ChainRule::new`、公開 rule view、診断、shaping による rule の使用は維持する。

## 不変条件と受けいれ条件

- I1: 同じ rule と rule set で、admission の成否と費用が前後で一致する。壊れた count、切り詰め、空入力、null offset、最大幅と budget の終了位置を含める。
- I2: 未準備 Font、準備済み Font と builder で既存の shaping 出力が一致する。対 HB 比には、HB と出力が一致した 7 条件を使う。
- A1: 固定 4 フォントの 25,686 件と admission の既存テスト及び小さな前後一致テストを通す。
- A2: [root ADR 0311](0311-experiment-prepared-font-fresh-plans.md) の warm/cold の計測入口で前後各 3 プロセス以上を測定し、Gulzar cold builder の CPU プロファイルを前後で採る。

## トレードオフ

短い検査入口が view の構築を省けても、速度の上限は全検証の一部に限られる。元の rule parser と同じ入力を受理できることを固定テストと既存フォントで確かめる。

## 参考文献

- sofel、`docs/research/2026-12-30-hb-ft-2x/prepared-fresh-plans-0311.md`。
- sofel、`crates/sofel-read/src/layout/context.rs` と `crates/sofel-read/src/layout/sanitize/children.rs`。
