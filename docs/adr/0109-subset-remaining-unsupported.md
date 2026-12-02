# ADR 0109: サブセット化に残る `Unsupported` の扱い（[ADR 0022](0022-subsetting.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0022](0022-subsetting.md) は、すべての段階を終えた後に `Unsupported` を返してよいのは、「後回しにしたもの」の入力だけと決めた（`docs/adr/0022-subsetting.md:58`）。
2026-12-03 に、[ADR 0022](0022-subsetting.md) の最後の段階（CFF2 のサブルーチン、PR #414）を実装した。
そのとき、「後回しにしたもの」に当たらない入力で `Unsupported` を返す箇所が残っていることが分かった。
そのため、[ADR 0022](0022-subsetting.md) は `superseded-pending` のままである。

この ADR は、残る `Unsupported` を一覧にして、それぞれの扱いを決める手順を決める。

## 調査した事項

- `sofel-subset` は、`Unsupported` を2つの形で作る。`SubsetError::Unsupported { … }` と、`Sub::unsupported("…")` である（`crates/sofel-subset/src/layout/common.rs:92-94`）。
- `rg -n 'SubsetError::Unsupported \{|::Unsupported \{ tag|\.unsupported\("' crates/sofel-subset/src` で、誤りを作る箇所を拾える（2026-12-03、main `a59b70b0`）。拾った箇所には、少なくとも次がある。
  - 壊れた Device と VariationIndex（存在しない行、知らない形式）：`plan.rs:200`、`:1026`、`:1059`、`:1071`、`tables/colr.rs:58`、`tables/base.rs:394`、`layout/gdef.rs:201`、`:344`、`:360`。理由の文に「([ADR 0022](0022-subsetting.md) stage 10)」などの段階の名前を書くものがある。
  - VARC の、単純な形に収まらない条件の列と補助の参照：`tables/varc.rs:132`、`tables/varc_complex.rs:690`。VARC の passthrough：`plan.rs:583`。
  - 形式1でない FeatureVariations の条件：`layout/common.rs:656`、`:670`。壊れたか深く入れ子の FeatureVariations：`layout/feature_variations11.rs:262`。
  - 65535 を超えるグリフ ID：`plan.rs:946`。
  - avar 版2のインスタンス化：`tables/avar.rs:178`。
  - 番号を付けなおせない CFF2 の呼び出しの引数：`tables/cff/cff2.rs:696`。
  - 理由を変数で渡す箇所：`plan.rs:598`、`:758`、`tables/varc.rs:184`、`tables/base.rs:463`。
- [ADR 0022](0022-subsetting.md) の「実装しないこと」は、壊れた表について HarfBuzz と一致させることを範囲の外とし、ビューを作れない表を `Malformed` として、検証器の通る出力か誤りを返すことだけを保証する（`:261`）。
- 複数の Font DICT を持つ CFF1 の CID フォントで、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) が CFF2 について書いた閉包のたどり方の差があるかは、まだ確かめていない。`Unsupported` は返さないが、HarfBuzz と出力が違いうる。

## 実装すること

### 一覧

- `crates/sofel-subset/unsupported.tsv` に、`Unsupported` を作るすべての箇所を書く。列は、ファイル、行の目印（理由の文か、理由を作る関数の名前）、分類、根拠とする。
- 分類は次の3つとする。
  - **後回し**：[ADR 0022](0022-subsetting.md) の「後回しにしたもの」の項目か、それを実装した ADR が範囲の外とした入力。根拠の列に、その項目の名前と ADR の番号を書く。
  - **壊れたデータ**：正しいフォントでは起きない入力。下の「壊れたデータ」のとおり、`Malformed` に改め、一覧から外す。
  - **調べる**：正しいフォントで起きうる入力。下の「調べる」のとおりに扱う。
- 理由の文は、根拠の列と同じ項目の名前を含む。段階の名前（「stage 10」など）だけの理由の文は、使わない。

### 壊れたデータ

- 存在しない行を指す VariationIndex と、知らない形式の Device は、壊れたデータとする。[ADR 0022](0022-subsetting.md) の `:261` に合わせ、`Malformed` を返す。`tag` は、その Device を持つ表とする。
- ほかの箇所も、正しいフォントでは起きないと分かったものは、同じく `Malformed` にする。

### 調べる

- `tools/hb-dump/` で、その場合を作った正しいフォントを HarfBuzz 15.1.0 でサブセット化する。
  - HarfBuzz が出力を書くなら、sofel も同じバイト列を書く（[ADR 0022](0022-subsetting.md) のバイト単位の一致）。
  - HarfBuzz が誤りを返すか出力を書かないなら、sofel は `Unsupported` を返し、一覧に「後回し」として残す。根拠の列には、HarfBuzz が扱わないことを書く。
- 複数の Font DICT を持つ CFF1 の CID フォントも、同じく調べる。HarfBuzz と出力が違えば、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) の CFF2 と同じたどり方にする。
- 調べた結果（作ったフォント、HarfBuzz の出力の有無、sofel の扱い）を、実装のプルリクエストと `docs/specifications.md` のサブセット化の節に書く。

### ADRのステータス

- この ADR を採択するプルリクエストで、[ADR 0022](0022-subsetting.md) のステータスの行の変更の配列に、`{"part":"目標（:58 の Unsupported の決まり）","by":["docs/adr/0109-subset-remaining-unsupported.md"]}` を足す（`superseded-pending` のまま）。
- この ADR の実装のプルリクエストで、[ADR 0022](0022-subsetting.md) を同じ配列の `superseded` に改める（[ADR 0022](0022-subsetting.md) の実装が、これで終わる）。

## 実装しないこと

- 壊れた表について、HarfBuzz と同じ出力を書くこと（[ADR 0022](0022-subsetting.md) の `:261` のとおり）。
- 「後回しにしたもの」の実装。

## 不変条件

- I1: 存在しない行を指す VariationIndex か、知らない形式の Device を持つフォントのサブセット化は、`Malformed` を返し、`Unsupported` を返さない。
- I2: `crates/sofel-subset/src` で `Unsupported` を作る箇所と、`unsupported.tsv` の行は、1対1に対応し、どの行の分類も「後回し」である。
- I3: 「調べる」とした各場合で、HarfBuzz 15.1.0 が出力を書く正しいフォントでは、sofel の出力は HarfBuzz の出力とバイト単位で等しい。
- I4: 「調べる」とした各場合で、HarfBuzz 15.1.0 が出力を書かない正しいフォントでは、sofel は `Unsupported` を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| GDEF の Device が存在しない VariationIndex の行を指す | `Malformed`（GDEF） | I1 |
| BASE の Device が知らない形式 | `Malformed`（BASE） | I1 |
| `Unsupported` を作る箇所を1つ足し、一覧に書かない写し | テストが失敗する | I2 |
| 単純な形に収まらない条件の列を持つ、正しい VARC のフォント | HarfBuzz が書くなら同じバイト列（I3）、書かないなら `Unsupported`（I4） | I3, I4 |
| global サブルーチンを2つの Font DICT から呼ぶ CFF1 の CID フォント | HarfBuzz と同じバイト列 | I3 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0109_i<n>_...` の形とする。

- I1：[ADR 0007](0007-sfnt-read-foundation.md) の組み立て方で、壊れた Device を持つ GDEF、COLR、BASE、MATH のフォントを作り、`Malformed` を確かめる。いまの `layout.rs` などの、`Unsupported` を期待するテストは直す。
- I2：`scripts/tests/` に、上の `rg` で拾った箇所と `unsupported.tsv` の行を突き合わせるテストを置く（名前に `ADR 0109 I2` を含む）。
- I3、I4：作ったフォントを `tools/hb-dump/` でサブセット化した結果を fixture に置き、sofel の出力と比べる。

## トレードオフ

- 壊れた Device を `Malformed` にするので、HarfBuzz が出力を書く壊れたフォントでも、sofel は誤りを返す。代わりに、壊れたデータの扱いを [ADR 0022](0022-subsetting.md) の決まりに揃えられる。
- 一覧を手で保つ手間がある。代わりに、`Unsupported` を足すたびに、その根拠が ADR にあるかを確かめられる。

## 参考文献

- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0022](0022-subsetting.md)、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)
- PR #414（2026-12-03）
