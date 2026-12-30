# ADR 0300: 既存 Serializer 上で repack の寄与を分離計測する

Status: proposed

## 文脈

[root ADR 0270](0270-experiment-subset-serializer-bulk-copy.md) の試行は subset 関連 75 項目の HB サイクル比の幾何平均を 0.908 から 0.599 に下げたが、公開 `Serializer::object` の戻り値が変わるため採用を保留している。
この値には serializer、repack、連続コピーが含まれ、repack 単独の寄与は未確認である。
既存の `Vec<Object>` を使う Serializer を保ち、独立に移植できる repack 内部の変更を一つずつ測る。

## 調査した事項

`diff -u crates/sofel-write/src/repack/<file> .worktrees/hb-ft-2x-subset/crates/sofel-write/src/repack/<file>` で `queue.rs`、`set.rs`、`graph.rs`、`mod.rs`、`pack.rs` を照合した。
queue の sift は swap の反復から移動要素を最後に置く方法へ変わり、set は BTreeSet から低い値のビット集合と高い値の BTreeSet へ変わる。
両者は repack 内部型であり、flat serializer の型を参照しない。
試行版 set の境界は `1 << 20` で、低い値のビット領域は最大 131,072 bytes の長さになるが、Vec の容量と同時に存在する集合の総量は別に測る必要がある。

既存 `repack/mod.rs:371` は `with_resolved_offsets` が作った owned な一時 `Vec<Object>` を参照で `resolve_overflows` へ渡し、`graph.rs:337` の `Graph::create` が bytes と links を再び複製する。
この一時 Vec を消費する `Graph::from_objects` は flat serializer に依存せずに移植できる。
既存 `Serializer::packed_objects` は `&[Object]` なので、元の Serializer を移動させず、最初の複製と offset 解決は残せる。
PoC の graph 差分には、この所有権移動以外に検証、探索、整列の変更も含まれるため、ファイル全体のコピーでは寄与を分離できない。

## 実装すること

基準 `675e3109` の隔離 checkout に、次の独立した三つの試行を作る。
各試行は同じ基準から作り、ほかの試行の変更を含めない。
最初に G を測り、Q と S は別のビルドと記録として測る。

| 試行 | 変更する処理 | 維持する処理 |
| --- | --- | --- |
| G | `resolve_overflows` が一時 Vec を受け取り、`Graph::from_objects` が bytes と links を move する | `with_resolved_offsets(&[Object])` の既存検証と最初の複製、graph の検証と探索と整列 |
| Q | `PriorityQueue` の bubble up/down を PoC の移動式 sift にする | priority 比較と同順位時の選択順、graph、set |
| S | `HbSet` の内部を PoC の低位ビット集合と高位 BTreeSet にする | 集合の反転、昇順列挙、同値性、graph、queue |

G では `Packed::repack` と `serialize_objects` の公開引数を保ち、既に所有している作業用 Vec を内部で消費する。
`mask_bias` は移動したリンクに適用し、呼出側の Object へ書き戻さない。
試行元の全差分とビルド条件を記録し、移植のために追加変更が必要になれば、その依存と理由を実装前にこの提案へ追記する。

## 実装しないこと

flat serializer、別の公開 Serializer 型、hash 変更、連続コピー、`pack.rs` の offset 計算変更、graph の検証短絡、探索と整列の変更は含めない。
三試行を合成した結果を単独の寄与として示さない。
恒久的な予算や公開 API を変更しない。

## 不変条件

- I1: 同じ入力と操作列で、出力全バイト、成功と失敗、エラー種別が基準と一致する。
- I2: 公開型とメソッドのシグネチャ、`Send`、`Sync`、`Unpin`、`UnwindSafe`、`RefUnwindSafe`、共有後に参照で観測できるリンクが基準と一致する。
- I3: queue の取り出し順と set の各操作結果が、同じ操作列の基準と一致する。
- I4: snapshot、revert、pop_discard、reset、finish と repack の後も、既存の所有権と作業領域保持の契約を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、一つ、共有 object と virtual link | バイトとリンクを基準と照合 | I1, I2 |
| offset が収まる境界、一つあふれる、修復不能、不正な link | 同じ出力または同じエラー | I1 |
| 同じ priority、左右同順位、反転集合、0、63、64、2^20 前後、u32::MAX | 同じ順序と集合結果 | I3 |
| 共有後の snapshot/revert、overflow 後の reset と再利用 | 同じ観測結果と保持契約 | I1, I2, I4 |

## 受けいれ条件

- A1: 三試行を別々に既存 write/subset テストと不変条件の差分テストで照合し、公開 API と auto traits、no_std と safe-only の検査を通す。
- A2: 各試行で既存 75 項目を省略せず、同じフォントと文字列と retain-gids 条件の出力を基準と全バイト照合する。不一致の項目を性能達成に数えない。
- A3: 各試行と基準を同じ HB、コンパイラ、fat LTO、1 codegen unit、固定入力で交互に 3 回以上測り、cycles、instructions、時間、確保回数と bytes、保持容量、profiler を保存する。

## テスト設計

`root_adr0300_i1_*` は overflow、共有、無効リンクを、`root_adr0300_i2_*` は型と auto traits とリンク可視性を検査する。
`root_adr0300_i3_*` は境界値を含む固定 seed の操作列を旧 queue/set と比較し、`root_adr0300_i4_*` は snapshot と繰り返し利用を検査する。
既存テストの expected bytes とエラーを試行結果に合わせて変更しない。

A2 と A3 では項目名が `subset` または `preprocess` で始まる既存 75 項目の一覧を固定し、cold、prepared、preprocess を別集計する。
cold にはその API が毎回必要とする準備を含め、prepared は両側で同じ準備済み契約を使い、その準備費も別に報告する。
通常ハーネスの FNV 検査費と測定範囲を両側で維持する。
全バイト照合と repack 呼出回数の診断は計時外に行い、各項目が変更経路を通るかを記録する。
repack を通らない項目も全 75 項目の集計から除かない。

## トレードオフ

G は少なくとも作業用 Object の再複製を一段省く設計だが、overflow 経路を通らない項目への効果は期待しない。
Q と S の寄与も未計測であり、0270 の改善率を再現すると仮定しない。
S は疎な低位の値でも大きい領域を保持し得るため、既存の確保上限と実測のメモリを採否に含める。
成功、退行、効果なし、互換性違反をすべて `docs/research/2026-12-30-hb-ft-2x/` に追記し、計測スナップショットは `docs/benchmarks/` に新規保存する。
不採用でも記録を残す。

## 参考文献

- [既存 serializer](../../crates/sofel-write/src/serialize.rs)
- [repack の入口](../../crates/sofel-write/src/repack/mod.rs)
- [graph](../../crates/sofel-write/src/repack/graph.rs)
- [queue](../../crates/sofel-write/src/repack/queue.rs)
- [set](../../crates/sofel-write/src/repack/set.rs)
- [既存の確保上限](0257-zero-alloc-subset-csr-dag-and-arena.md)
- 基準と PoC の照合元: `.worktrees/hb-ft-2x-subset/crates/sofel-write/src/repack/`。
- 実測記録: main の `docs/benchmarks/2026-12-30-hb-ft-2x-subset-serializer.md:12–43`。
