# ADR 0367: shape rule 候補キャッシュの再利用と保持量を計時外で診断する

Status: proposed

## 文脈

[root ADR 0349](0349-experiment-shape-lookup-neighbor-prefilter-replay.md) は候補 index を含む一群の warm shape を測ったが、`Rules` の mask と list の再利用率および実際の Vec 保持量を分けていない。候補をさらに変更する前に、固定4フォントの反復で失効と再生成の場所を特定する。

## 調査した事項

`crates/sofel-shape/src/layout/rules.rs` の `Rules` は `lists`、`masks`、`same` の slot table と `units`、`wide` の Vec を持つ。`make_room` は `refused` が上限を超えると `clear` を呼び、mask は list と隣接 glyph をキーとする。`crates/sofel-shape/src/layout/glyph_lookups.rs` の `GlyphLookups` は lookup bit を Vec へ保持する。

## 実装すること

0349試行を別隔離へ複製し、`shape-diagnostics` feature のみで `Rules`、`Slots`、`GlyphLookups` の hit、miss、new、evicted、growth discard、wide拒否、保持容量を計数する。1、2、3周を同一プロセスの固定4入力で実行する計時外入口と raw TSV、replay command を用意する。`Rules::clear` の理由、同一キー再生成を区別する。既存0349の計時とCPU sampleだけを速度の基準として引用し、新しい診断版の時間を速度判定へ用いない。

## 実装しないこと

0349試行sourceとtarget、公開 API、通常 timed build、cache の消去方針、shape結果は変更しない。

## 不変条件

- I1: 診断ありの各周の全出力は診断なしと全バイト一致する。
- I2: 各計数は診断featureなしの実行体に含まれない。
- I3: Vec保持量はcapacityと要素型のサイズの積で報告する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空のmask表 | 0件、0B | I2, I3 |
| 同一キーの再訪 | hitと再生成を別計数 | I1, I3 |
| 上限超え | clear理由と拒否を別計数 | I1, I3 |

## 受けいれ条件

- A1: 固定4入力の1、2、3周の計数と保持量をrawへ残す。
- A2: 上位要因を実数で示し、0349の既存3組とprofileを引用する。
- A3: 診断ありと通常版の全出力を照合する。

## テスト設計

`cargo test --offline -j2 -p sofel-shape --features shape-diagnostics` で境界を確認する。固定4入力の各周で同じダンプとHB照合入口を使い、差分を `cmp -s` で確認する。計数の合計と保持容量は各周終了後に記録する。

## トレードオフ

feature内の計数と保持量取得は実行時間とメモリを変えるため、速度には既存0349計測だけを使う。

## 参考文献

- [root ADR 0349](0349-experiment-shape-lookup-neighbor-prefilter-replay.md)。
- `docs/research/2026-12-30-hb-ft-2x/shape-lookup-neighbor-0349.md`。
