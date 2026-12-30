# ADR 0273: glyf subset の検証済み連続コピーを独立試行する

Status: proposed

## 文脈

root [ADR 0270](0270-experiment-subset-serializer-bulk-copy.md) の直列化と連続コピーの複合試行は、`Serializer::object` の公開戻り型を `Option<&Object>` から `Option<Object>` に変える。公開 API の互換性を保ったまま部分的な効果を測るため、`glyf` subset の事前検証と連続コピーだけを基準コミット `675e3109` に適用する。先行試作 `6b73da8f` の `Prepared::glyf_trimmed` と `copy_glyphs` を参照し、今回の効果は独立に測定する。

## 調査した事項

現行経路は保持する glyph ごとに `GlyfAccel::glyph` と `trim_padding` を通り、単純 glyph の bytes を `Serializer::extend` で追加する。複合 glyph は成分番号を書き換え、穴は loca の同じ offset を繰り返す。出力後は `output_glyphs_validate` で glyph と loca の整合性を確かめる。先行試作の直接 `TableArena` 書き込みは変更後の serializer の `note_held` に依存するため、旧 serializer で採用すると room の記録が欠ける。今回の連続コピーは公開 serializer に書き込み、room と失敗診断を残す。

## 実装すること

隔離コピーの `sofel-subset` 内で、`Prepared` が単純 glyph の検証済み trim 長を保持し、通常の静的 `glyf` subset で連続する元データをまとめて `Serializer::extend` に渡す。複合 glyph は既存と同じ成分番号の書き換えを行う。可変 instancing、hint の削除、overlap flag の変更、拡張 `GLYF` は既存経路に任せる。高速経路の出力を既存 validator で確かめ、成立しない入力では既存経路と診断を使う。公開 `Serializer` と `Object` の型・実装を変更しない。

## 実装しないこと

layout、CFF、cmap 等の subset 最適化、serializer の共有アリーナ化、公開 API の変更は行わない。

## 不変条件

- I1: 単純 glyph、複合 glyph、glyph ID の穴の出力 `glyf` と `loca` は基準版とバイト単位で一致する。
- I2: 可変、hint flag、拡張 `GLYF` と異常入力は既存経路の成功・失敗、診断、上限を保つ。
- I3: 公開 `Serializer` と `Object` の API は基準版と同一で、room の上限判定は glyf bytes を含む。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 連続する単純 glyph | 同じ bytes と loca offset | I1 |
| 穴と複合 glyph | 同じ穴の offset と成分番号 | I1 |
| 可変・no hinting・overlap・拡張 GLYF | 既存経路と同じ結果 | I2 |
| 壊れた glyph、loca、head または room 超過 | 同じ失敗と診断 | I2, I3 |

## 受けいれ条件

- A1: 既存の subset、glyf、allocation テストが通り、固定入力の出力バイトと失敗診断が基準版と一致する。
- A2: `Serializer::object` を含む公開 API と room 上限を保つ。
- A3: 同じ条件のベンチマークと profiler を基準版と交互に採り、経過時間、サイクル数、命令数、出力の一致を記録する。

## テスト設計

`A1` は単純・複合・穴・不正 glyph の既存ケースと境界ケースを実行する。`A2` は公開型の照合と room/allocation テストを実行する。`A3` は事前準備あり・なし双方で出力検証後に測り、複合試行の先行値と区別して記録する。

## トレードオフ

旧 serializer へ連続コピーするので、直接 `TableArena` に書く試作よりコピー回数が残る。事前検証済み長の配列も glyph 数に比例するメモリを使う。速度が改善しない場合も research に記録する。

## 参考文献

- [root ADR 0270](0270-experiment-subset-serializer-bulk-copy.md)
- [subset の確保上限](0257-zero-alloc-subset-csr-dag-and-arena.md)
- [glyf subset の実装](../../crates/sofel-subset/src/tables/glyf.rs)
- [Prepared の実装](../../crates/sofel-subset/src/prepared.rs)
