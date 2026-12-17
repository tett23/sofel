# ADR 0234: サブセット化の CPAL でオフセット 0 の色配列を先頭から読む

Status: accepted-pending

## 文脈

定期の差分 fuzz の `fuzz-hb (diff_subset)` は、実行 `49315524365` の入力 `crash-610dc001e956680c070e37e748e1f65abf982d57` と実行 `49374219948` の入力 `crash-ba70238654b04ae6f126a1d45bf56de9d3d69e36` で、HarfBuzz 15.1.0 の `hb-subset` との違いを報告した（#580）。
どちらの入力でも、`sofel-subset` が出力した `CPAL` の長さは `hb-subset` より短く、`crash-610dc001` では 56 バイト対 76 バイト、`crash-ba702386` では 28 バイト対 40 バイトであった。

原因は、入力の `CPAL` の `colorRecordsArrayOffset` が `0` であるときの解釈が、sofel のサブセット化と HarfBuzz とで異なることである。
この ADR は、[ADR 0022](0022-subsetting.md) の方針に従い、サブセット化の `CPAL` が `colorRecordsArrayOffset` の `0` を null ではなく表の先頭として読むことを決める。

## 調査した事項

`crates/sofel-subset/src/tables/cpal.rs:71` は、`let records = t.follow(t.u32(8));` で `CPAL` の先頭から 8 バイト目にある `colorRecordsArrayOffset` を読んでいる。
しかし、`D::follow`（`crates/sofel-subset/src/layout/data.rs:58-63`）はオフセットが `0` のときに空のビュー `D(&[])` を返す。
その結果、`records` の読み取りはすべての色の記録を `[0, 0, 0, 0]` として扱い、すべてのパレット項目の色が同じであると誤って判定し、色の記録を 1 件にまとめて共有した。

一方、HarfBuzz 15.1.0 の `CPAL` の構造体（`src/OT/Color/CPAL/CPAL.hh:312, 378`）は、`colorRecordsZ` を null を許さない `NNOffset32To` として定義している。
そのため、HarfBuzz は `colorRecordsZ` が `0` のときに `this + colorRecordsZ` を `CPAL` の先頭からのオフセット `0` として読み、表の先頭にあるバイト列を色配列として解釈する。
また、`sofel-read` の `Cpal::new`（`crates/sofel-read/src/cpal.rs:51-54`）も同じく `colorRecordsArrayOffset == 0` を表の先頭からのオフセット `0` として読んでいる。

他方、`CPAL` バージョン 1 の 3 つの配列オフセット（`paletteFlags`、`paletteLabels`、`paletteEntryLabels`）は、HarfBuzz 15.1.0 で null を許す `Offset32To` として定義されており、`cpal.rs:36, 40, 128` はすでに `off == 0` のときだけ空として飛ばしている。

## 実装すること

- `crates/sofel-subset/src/tables/cpal.rs:71` の `t.follow(t.u32(8))` を `t.at(t.u32(8) as usize)` に改め、`colorRecordsArrayOffset` が `0` のときも `CPAL` の先頭から色配列を読む。
- `crates/sofel-subset/tests/fuzz-inputs/` に、`crash-610dc001e956680c070e37e748e1f65abf982d57` から縮小または抽出した回帰用入力（設定 6 バイトを除くフォントと設定）と説明の追記を置く。
- [docs/specifications/subsetting.md](../specifications/subsetting.md) の `CPAL` の記述に、`colorRecordsArrayOffset` が `0` のとき表の先頭から読むことをこの ADR へのリンクとともに書く。

## 実装しないこと

- `D::follow`（`crates/sofel-subset/src/layout/data.rs:58-63`）自体の仕様を変えること。
  ほかのレイアウト表の多くはオフセット `0` を null として扱うため、呼び出し側で非 null オフセットを明示する。
- `CPAL` バージョン 1 の `paletteFlags`、`paletteLabels`、`paletteEntryLabels` のオフセット `0` の扱いを変えること。
- 差分 fuzz で例外（`Allowed`）を追加すること。

## 不変条件

- I1: `colorRecordsArrayOffset` が `0` の `CPAL` をサブセット化すると、出力の `CPAL` を含むフォント全体のバイト列が HarfBuzz 15.1.0 の `hb-subset` と一致し、`CPAL` の色が表の先頭から読まれた値を持つ。
- I2: `colorRecordsArrayOffset` が非 `0` の `CPAL`、およびバージョン 1 の `paletteFlags`、`paletteLabels`、`paletteEntryLabels` が `0` の `CPAL` は、変更前と同じ出力を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `colorRecordsArrayOffset == 0` かつ複数のパレット項目を持つ最小のフォント | 先頭バイトを色配列として保持し、`hb-subset` とバイト単位で一致する | I1 |
| `crash-610dc001` と `crash-ba702386` の入力 | `sofel_subset::subset` と `hb-subset` の出力がバイト単位で一致する | I1 |
| `colorRecordsArrayOffset != 0` の `CPAL` バージョン 0 とバージョン 1（拡張オフセット 0 を含む） | 変更前と等しい出力を返す | I2 |
| `colorRecordsArrayOffset == 0` かつ記録の末尾が表の長さを超えない範囲で 0 でないバイトを含む `CPAL` | すべての記録が 0 に潰れず区別される | I1 |

## 受けいれ条件

- A1: I1 と I2 のテストが通る。
- A2: `crates/sofel-subset/tests/color.rs` および既存の適合テストが通る。
- A3: `fuzz-hb` の回帰テストで、`crash-610dc001` と `crash-ba702386` を `compare_subset` に渡して `Compared::Same` になる。

## テスト設計

- `crates/sofel-subset/tests/color.rs`（または `crates/sofel-subset/tests/adr0234.rs`）に、手組みの `colorRecordsArrayOffset == 0` のフォントと、`fuzz-inputs/` の縮小入力について、先頭から色配列が読まれることを確かめる `adr0234_i1_cpal_color_records_at_zero_offset` を足す。
- 既存の `color.rs` のテストで I2 が保たれることを確かめ、必要ならバージョン 1 の `0` オフセットを含むケースを `adr0234_i2_cpal_non_zero_records_and_null_v1_arrays` として足す。
- `fuzz-hb/tests/adr0234.rs` に、`crash-610dc001` と `crash-ba702386` の入力が `compare_subset` で一致することを確かめる `adr0234_a3_diff_subset_matches_harfbuzz` を足す。
- 実装の前に I1 と A3 のテストを先に書き、現在のコードで `CPAL` のバイト列が食い違って落ちることを確かめる。

## トレードオフ

`t.follow` から `t.at` への変更は 1 行であり、既存の非 `0` オフセットの挙動を変えない。
代わりに、壊れたフォントで `colorRecordsArrayOffset == 0` の場合に `CPAL` のヘッダ自体を色データとして読むが、これは [ADR 0022](0022-subsetting.md) の方針である HarfBuzz 15.1.0 とのバイト単位一致と `sofel-read` の既存の解釈に合致する。

## 参考文献

- [ADR 0022: サブセット化](0022-subsetting.md)
- `crates/sofel-subset/src/tables/cpal.rs:71`
- `crates/sofel-subset/src/layout/data.rs:58-63`
- `crates/sofel-read/src/cpal.rs:51-54`
- HarfBuzz 15.1.0 `src/OT/Color/CPAL/CPAL.hh:312, 378`
