# ADR 0274: DEFLATE の短い code を前引きする試行

Status: proposed

## 文脈

混在文字列のプロファイルでは `sofel_inflate::blocks::compressed` が目立つ。固定/動的 DEFLATE の Huffman `TreeRef::symbol` は code を 1 bit ずつ読むため、短い code を一度構築した 8-bit 表で引く試行を行う。

## 調査した事項

`docs/research/2026-12-30-hb-ft-2x/raw/sofel_string_mixed_10k-profile.txt` と `sofel_string_mixed_scratch-profile.txt` は比較前の標本であり、`compressed` の集計はそれぞれ 300/357 と記録された。`crates/sofel-inflate/src/blocks.rs` の `Tree::build_raw` は code 長の oversubscription と incomplete tree を検証し、`TreeRef::symbol` は最大 15 bit の canonical code を逐次読む。`Bits::take` は必要な byte だけ読み、末尾に 8 bit がなくても短い code を復号できる。

## 実装すること

`675e3109` の隔離 `sofel-inflate` に、長さ 8 以下の canonical code を 256 エントリの表に展開する。固定木は定数として、動的木は header の検証後に block ごと一度だけ表を作る。表のエントリは symbol と実際の code 長を持つ。8-bit lookahead に必要な byte がないとき、表に載らない長い code のときは既存の `TreeRef::symbol` に戻る。

lookahead は byte を先読み消費しない。表の hit 時は元の code 長だけ `Bits::take` で消費する。これにより stored block への切り替え、末尾の消費 byte 数、wrapper checksum の位置を従来どおりに保つ。旧版と PoC の同条件ベンチマークとプロファイルを `docs/research/` に記録する。

## 実装しないこと

`no_std`、`forbid(unsafe_code)`、公開 API、`Tree::new` の検証、出力上限、出力 buffer の再利用と再確保の契約を変えない。長い code の逐次デコーダーは置き換えない。

## 不変条件

- I1: 短い code の表引き結果と消費 bit 数は逐次 `TreeRef::symbol` と一致する。
- I2: 8-bit lookahead がなくても元の code 長があれば成功し、入力不足と不正 code は従来と同じエラーを返す。
- I3: fixed、dynamic、stored の連結、wrapper checksum、出力上限、出力 buffer の再利用結果は従来と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 1〜8 bit の code | symbol と消費 bit 数が一致 | I1 |
| 9〜15 bit の code | 逐次経路と一致 | I1, I2 |
| 終端に 8 bit 未満のみ残る短い code | 従来と同じ成功 | I2 |
| 途中で切れた code と不正 code | 従来と同じ `Error::Invalid` | I2 |
| fixed/dynamic/stored 混在、出力上限 | byte 列と `Error::Limit` が一致 | I3 |

## 受けいれ条件

- A1: 既存の `sofel-inflate` テストと境界合成テストが `-j2` で通る。
- A2: 短い code、長い code、末尾不足と block 境界で逐次デコーダーと出力/エラーが一致する。
- A3: 混在文字列の前後ベンチマークと profiler で準備費、総経過時間、`compressed` の標本を記録し、失敗も research に残す。

## テスト設計

`root_adr0274_i1_short_table_matches_sequential` は固定木と不完全な動的木の 256 個の lookahead を逐次結果と照合する。`root_adr0274_i2_short_tail_uses_original_length` は 8 bit 未満の末尾で 1 bit code と EOB を読み、EOF と不正 code を区別する。既存の fixed/dynamic/stored と wrapper のテストは I3 を確かめる。A3 は同じ入力を交互に実行して測る。

## トレードオフ

表二つの構築と 1 KiB 程度の stack 使用が block ごとに加わる。短い block では準備費が勝つ可能性があるため、cold と warm の計測を分ける。

## 参考文献

- [root ADR 0246](0246-stack-allocate-inflate-trees-and-png-passes.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/sofel_string_mixed_10k-profile.txt`
- `docs/research/2026-12-30-hb-ft-2x/raw/sofel_string_mixed_scratch-profile.txt`
