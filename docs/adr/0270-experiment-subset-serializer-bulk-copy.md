# ADR 0270: subset の直列化と連続コピーを隔離試行する

Status: proposed

## 文脈

HarfBuzz との subset 比較では、オブジェクトごとの直列化と、glyph・layout・CFF の要素ごとのコピーが処理時間を使う。先行 PoC の固定コミット `c8bb480b` は共有バッファによる serializer と repack の構造変更、`6b73da8f` は subset 内の連続コピーを含む。両変更を基準コミット `675e3109` に限定して移植し、後続の WIP を含めずに効果と互換性を再測定する。

## 調査した事項

先行作業の手元の記録では、LTO を使った 75 項目の HB に対するサイクル比の幾何平均が 0.904 から 0.592 に変わり、比が 0.50 以下の項目は 2 から 20 に増えた。元の TSV は消失しており、この値は生データから再計算できないため、今回の採否には再測定した生ログを使う。既存の subset ベンチマークは両側の出力を FNV-1a で検査し、その費用も処理時間に含む。大きな出力ではこの共通費用が 2 倍速の到達を制約するため、総時間と FNV を差し引いた値を区別して記録する。

## 実装すること

`675e3109` の隔離コピーへ `c8bb480b` と `6b73da8f` の `sofel-write` と `sofel-subset` の関連差分だけを移植する。serializer の共有バッファと repack、および glyf、layout、CFF 等の検証済み連続範囲のコピーを試す。既存のエラー診断、出力、確保上限を維持する。`Serializer::object` は元の `Option<&Object>` と試作の `Option<Object>` で型が異なるため、従来の public API を復元できるか調べ、復元できなければ採用を保留する。

## 実装しないこと

後続 WIP の `cmap_accel`、ID 対応表、CFF の追加案、ベンチマークの検証費用の除外は行わない。

## 不変条件

- I1: 同じ入力で subset の出力バイト列が基準実装と一致する。
- I2: 不正な入力で成功・失敗とエラー診断が基準実装と一致する。
- I3: 既存の確保上限を超えず、`sofel-write` の public API が互換である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| glyf と layout を含むフォント | 出力をバイト単位で照合する | I1 |
| CFF を含むフォント | 出力をバイト単位で照合する | I1 |
| 不正な offset や範囲 | 失敗と診断を照合する | I2 |
| 大量の object と glyph | 確保上限と API を照合する | I3 |

## 受けいれ条件

- A1: 既存の `sofel-write`、`sofel-subset` のテストが通り、同じ入力の出力バイト列と失敗診断を基準と照合する。
- A2: 既存の allocation テストの上限を満たし、`Serializer::object` の戻り値を含む public API の互換性を保つ。
- A3: 同じ条件で HB との subset の総時間・サイクル・命令数を測り、生ログと profiler を保存する。FNV を除いた正味の値を併記するときは総値と混同しない。

## テスト設計

`A1` は serializer と subset の既存テストを実行し、固定入力の出力と不正入力のエラーを基準版と突き合わせる。`A2` は allocation テストと API の型検査を行う。`A3` は同じフォント、文字数、retain-gids 条件で交互に測定し、少なくとも先行 75 項目の比較を再現する。再現不能な項目は件数と理由を記録する。

## トレードオフ

共有バッファは object ごとの確保を減らす一方、従来 `Object` への参照を返していた API と衝突する。互換性のために object の複製を常時保持すれば、確保量と性能を悪化させる可能性がある。性能が改善しても API と確保上限を満たさない場合は試行を reject とし、結果を research に残す。

## 参考文献

- [subset の既存の確保上限](0257-zero-alloc-subset-csr-dag-and-arena.md)
- [serializer の実装](../../crates/sofel-write/src/serialize.rs)
- [subset ベンチマーク](../../bench/src/subset.rs)
- [HB の subset shim](../../bench/c/shim.c)
- 先行値の手元の記録: `/private/tmp/claude/sofel-2x/notes/subset.md`。元の TSV は消失している。
