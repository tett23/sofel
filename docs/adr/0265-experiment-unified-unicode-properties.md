# ADR 0265: Unicode の四属性を統合表で引く試行

Status: proposed

## 文脈

HB と比較する Unicode properties の処理では、General_Category、Canonical_Combining_Class、Script、Bidi_Mirroring_Glyph を同じコードポイントについて取得する。
既存の実装は各属性を別の表から引く。
これらを一つの表にまとめる試行を、シェーピングの別の WIP から切り離して行う。

## 調査した事項

`poc/2x-shape` と `675e3109` の差分では、統合表の変更は `crates/sofel-unicode/src/lib.rs`、同 `tables.rs`、`tools/gen-unicode/src/main.rs`、同 `emit.rs` の四ファイルに収まる。
先行の `notes/shape.md` は Unicode properties の HB 比が 0.57 から 0.26、サイクル数の比が 0.46 と記す。
先行計測の生ログは現存しないため、その数値は今回の採否の根拠にせず再計測する。
[root ADR 0019](0019-unicode-character-data.md) は `ucd.lock` による入力の固定と、生成物の再現性検査を定めている。

## 実装すること

1. `675e3109` から隔離した作業ツリーへ、`poc/2x-shape` の上記四ファイルだけを移す。
2. 生成器は四属性の組を一つのパレットに格納し、コードポイントから組の番号を一度引く。公開の四関数の戻り値と範囲外の既定値を維持する。
3. `ucd.lock` と取得済みの UCD 入力を変えずに生成器を実行し、生成後の `tables.rs` が移したファイルと一致することを確かめる。
4. 同じ Rust プローブを旧版と試行版の `sofel-unicode` にリンクし、U+0000 から U+10FFFF までと代表的な範囲外の入力で四関数の出力をバイト単位で比較する。
5. 四属性を一緒に読むケースと、各属性だけを読むケースを前後でプロファイルし、サイクル数、命令数、経過時間を同じ入力で比較する。
6. 出力、再現性、性能の生ログと採否を `docs/research/` に追記し、性能のスナップショットを新しい `docs/benchmarks/` に置く。

## 実装しないこと

`crates/sofel-shape` の先行 WIP は移さない。
UCD の版と公開 API は変更しない。

## 不変条件

- I1: U+0000 から U+10FFFF のすべてのコードポイントで、四つの公開関数が旧実装と同じ値を返す。
- I2: U+110000 以上の入力では、General_Category は Unassigned、Canonical_Combining_Class は 0、Script は Unknown、Bidi_Mirroring_Glyph は入力値を返す。
- I3: 固定された `ucd.lock` と同一の入力から生成した `tables.rs` は、実行を繰り返してもバイト単位で一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| U+0000 | 旧実装と一致する | I1 |
| U+10FFFF | 旧実装と一致する | I1 |
| U+110000 | 四属性が既定値になる | I2 |
| `u32::MAX` | 四属性が既定値になる | I2 |
| 同じ UCD 入力を二回生成 | `tables.rs` が一致する | I3 |

## 受けいれ条件

- A1: 既存の `sofel-unicode` と `gen-unicode` のテストが通る。
- A2: 全コードポイントと範囲外の旧版・試行版のバイト列が一致する。
- A3: `ucd.lock` の入力から生成した `tables.rs` が試行版と一致する。
- A4: 四属性一括の速度を再測定し、単一属性ごとの退行も結果に残す。

## テスト設計

`adr0265_i1_i2_all_property_values_match_baseline` は、同じプローブを二つの版にリンクして各入力の General_Category、Canonical_Combining_Class、Script、Bidi_Mirroring_Glyph を固定長のバイト列に書き、`cmp` で比較する。
`I3` は、既存の UCD 取得物の SHA-256 を `ucd.lock` と照合してから生成器を二回実行し、各回の `tables.rs` を比較する。
`A4` は四属性一括と各属性単独を別々に測り、改善と退行を項目ごとに記録する。

## トレードオフ

統合表は四属性を同時に読むときの表引きを減らす一方、単一属性だけを読む経路では不要な属性を含むパレット参照が増える可能性がある。
そのため一括の値だけで採否を決めず、単一属性の計測も残す。

## 参考文献

- [root ADR 0019](0019-unicode-character-data.md)
- `poc/2x-shape`、`notes/shape.md`（先行試行の記録）
- `poc/2x-shape`、`crates/sofel-unicode/src/lib.rs`、同 `tables.rs`、`tools/gen-unicode/src/main.rs`、同 `emit.rs`（試行する差分）
