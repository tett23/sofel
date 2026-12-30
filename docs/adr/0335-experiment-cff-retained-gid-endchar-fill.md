# ADR 0335: CFF の保持 glyph ID の空き区間をまとめて出力する試行

Status: proposed

## 文脈

[root ADR 0329](0329-experiment-small-prepared-subset-profile.md) では、Source Han Sans の 10 文字 retain-gids で `cff::create` が最多のトップスタックだった。
CFF のサブセットは glyph ID の空き位置に 1 バイトの ENDCHAR を置く。通常の subroutine remap 経路では、連続した空き区間でもプログラム長と ENDCHAR を別々の配列に 1 glyph ずつ追加する。

## 決定

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) のサブセット試行版を対照とし、通常の subroutine remap 経路の空き区間の出力に限り、同じ長さと ENDCHAR を連続して追加する。
次に保持する glyph の直前までと、最後の保持 glyph の後ろを対象とする。直前に保留中の連続プログラムを出力する順序を維持し、保持 glyph と desubroutinize の経路は従来のままにする。

## 不変条件と受けいれ条件

- I1: 各プログラムの長さ、CFF INDEX の offset、データ bytes、公開 API は前後で一致する。
- I2: 空き区間の直前に保留されていた実プログラムを先に出力する。同じ glyph ID 契約を維持する。
- A1: 空き区間が 0、1、複数、末尾にある場合を確認し、固定 72 実出力を対照・試行・HarfBuzz 間で全バイト照合する。
- A2: ハッシュなしの固定比較を各 3 プロセス測る。Source Han Sans の 10 文字 retain-gids の sofel を前後で CPU sample する。

## トレードオフ

空き区間がないケースは通常のプログラムの出力が支配的である。まとまった書き込みの効果と、他の入力での後退を分けて記録する。

## 参考文献

- sofel、`crates/sofel-subset/src/tables/cff/mod.rs` の `create` と `ProgramIndex`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/subset-small-prepared-0329.md`。
