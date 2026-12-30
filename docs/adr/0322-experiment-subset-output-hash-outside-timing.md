# ADR 0322: サブセットの出力ハッシュを計時外へ移した比較を試す

Status: proposed

## 文脈

[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) は公開 `Serializer::object` API を維持したままサブセットのテーブル一括処理を試した。
その75項目の共通ベンチマークでは、Rust の `sofel_subset::subset` と HarfBuzz の `hb_subset_or_fail` が出力を生成し、双方とも出力全体の FNV-1a を計時中に計算する。
大きい出力では、このハッシュがサブセット処理の比を左右する。

## 調査した事項

既存の `bench/src/subset.rs` の `ours` と `ours_prepared` は、返されたバイト列全体を `fnv` に渡す。
`bench/c/shim.c` の `bhb_subset_face` も `hb_face_reference_blob` の全バイトを FNV-1a に通してから blob と face を破棄する。
固定 Mplus1p 出力1,625,396 byteの予備計測では、ハッシュ単体が6.51M cycles、サブセット API が13.73M cyclesだった。
[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の記録 `docs/research/2026-12-30-hb-ft-2x/subset-table-bulk-0315.md` では、出力を持つ72項目の対照と試行のバイト列が一致した。

## 実装すること

`675e3109` と [root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の共通 serializer helper、共通 bench 差分を対照と試行に同じように適用し、試行側だけに [root ADR 0315](0315-experiment-subset-table-bulk-copy.md) のサブセット処理差分を適用する。
共通 bench に明示的な別モードを追加し、従来の FNV 込みの項目と結果を既定モードとして残す。
別モードでは Rust と HarfBuzz の双方が毎回サブセット出力を生成し、結果の長さを消費した後に出力を解放するが、全バイトのハッシュは計時中に作らない。
既存の入力生成、`Prepared` と HB preprocess、flags、フィルタと72実出力項目は両モードで共有する。
HarfBuzz 側には同じ `hb_subset_or_fail` と `hb_face_reference_blob` を通るハッシュなしの計測入口を共通 shim として追加する。
計時外では固定72項目の Rust 出力と HB blob の全バイトを対照・試行のそれぞれから保存して照合する。
共通 bench の単体テストが `Bench::number` の追加を反映していない場合は、そのテスト初期値だけを両版で同じように補う。

## 実装しないこと

サブセット本体、公開 API、FNV 込み既存ベンチの意味、および前処理だけの3項目は変更しない。
長さだけを返す項目を、出力同等性が未確認のまま性能達成の判定には使わない。

## 不変条件

- I1: 別モードの各反復で、Rust と HB の双方は元のモードと同じ入力から出力を生成し、その出力の所有権を反復内で解放する。
- I2: 計時外の72実出力項目では、同じ経路の Rust と HB、および対照と試行の出力バイト列をそれぞれ比較し、不一致を件数と項目名で残す。
- I3: 既定モードの75項目は FNV 込みの旧入口を使い、別モードとの結果を混ぜない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| subset 失敗 | 長さ0と空の失敗 markerを記録する | I1, I2 |
| 固定の10文字 subset | 両側で生成と解放を行い、計時外で全バイトを比較する | I1, I2 |
| 固定72実出力項目 | Rust と HB の全出力を照合する | I1, I2 |
| 前処理だけの3項目 | 旧項目として残し、出力照合の母数から除く | I3 |

## 受けいれ条件

- A1: 両版の別モードで75項目の識別子を照合し、出力を持つ72項目のバイト差分を件数付きで報告する。
- A2: FNV 込みの旧モードとハッシュなしの別モードをそれぞれ対照・試行・HBで3プロセス以上、順序を交替して測り、経過時間・cycles・instructionsを保存する。
- A3: 同一バイナリで両モードの CPU sample を採り、ハッシュの標本と、なお残る処理の標本を分けて記録する。

## テスト設計

[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の固定コーパスとフィルタを再利用し、まず小さい範囲の `--once` で両モードの項目名と失敗挙動を確認する。
次に計時外の保存入口で72項目の Rust と HB の長さおよび全バイトを比較し、差分を個別に残す。
I1 は Rust の出力 `Vec` と HB の blob と face の破棄箇所をコードで確認し、短い反復 smoke で両側の非ゼロ長を確かめる。
I3 は既定モードの既存 FNV 経路と新モードの切り替え、および両版へ同じ補助差分が適用されたことを検査する。
A2 と A3 の重い release build、計時、sampling は正しさの検査を終えてから実施する。

## トレードオフ

長さを消費する計測は、出力全体を読む FNV 込みの計測とは CPU cache とメモリ帯域の負荷が異なる。
この二つは別の作業範囲として報告し、出力の生成と解放が含まれること、および出力バイトの照合が計時外であることを併記する。

## 参考文献

- sofel `675e3109`、`bench/src/subset.rs:48-77, 112-166, 207-240`、`bench/c/shim.c:594-634`。
- sofel、[root ADR 0315](0315-experiment-subset-table-bulk-copy.md)。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/subset-mplus-fnv-baseline.tsv` と `docs/benchmarks/2026-12-30-adr0315-subset-table-bulk.md`。
