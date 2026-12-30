# ADR 0277: lazy GSUB 文脈 subtable の候補を試す

Status: discarded

## 文脈

Gulzar の timed profile では `apply_lazy_lookup_at` が 865 標本を占める。root [ADR 0275](0275-experiment-gsub-context-subtable-candidates.md) の候補試行は eager lookup だけを対象とするため、この経路には当たらない。lazy GSUB の Context/ChainContext format 3 に限り、先頭 Coverage が不一致と分かる subtable を再走査しない試行を分けて行う。

## 調査した事項

`675e3109` の `next_lazy_sub_hit` は lookup の subtable を元順に走査する。`context_id` があり format 3 の先頭 Coverage を取得できる場合は `context_covers` を呼び、不一致ならその subtable を通過する。不正な parse、未知 subtype、空の records、Coverage index 不在は `Other` または既存 fallback に戻る。`LazyLayoutCache` は GSUB table key の変更時に `reset_tables` を実行する。

## 実装すること

`675e3109` の隔離コピーに、lazy GSUB lookup/glyph ごとの候補リストを buffer の `LazyLayoutCache` に追加する。対象は複数 subtable を持ち、少なくとも一つに検証済み format 3 の `context_id` がある lookup とする。構築時には、既存 `next_lazy_sub_hit` と同じ先頭 Coverage 判定で不一致となる Context/ChainContext subtable だけを除く。parse invalid、未知 subtype、未読 Coverage、`raw_len == 0` の subtable は候補に残す。候補を元順に保持し、後段の `next_lazy_sub_hit` と apply 処理は従来どおり使う。

候補 cache は一つの GSUB table 世代に閉じ、`reset_tables` で消す。キー数、subtable 数、総候補数の上限を設け、上限を越えれば元順の全走査へ戻す。構築、ヒット、候補、fallback の費用と件数を計測し、前後の benchmark と profiler を `docs/research/` に記録する。

## 実装しないこと

root [ADR 0275](0275-experiment-gsub-context-subtable-candidates.md) の eager 候補、動的列索引、GPOS、matcher、再帰課金、`max_ops`、unsafe flags、glyph 列の更新と buffer の入れ替えは変更しない。候補の情報だけで contextual match の成否を確定しない。

## 不変条件

- I1: 候補は元の subtable 順であり、format 3 の先頭 Coverage 不一致を確認したものだけを除外する。
- I2: cache hit、miss、予算超過、別フォントのすべてで旧経路と同じグリフ、位置、cluster、unsafe flags、`max_ops` の結果になる。
- I3: GSUB table key が変わった後は旧世代の候補を参照しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| subtable 0/1 個 | 旧走査 | I1, I2 |
| format 3 の一致/不一致 | 不一致だけ候補から除く | I1, I2 |
| parse invalid、未知 subtype、Coverage 不在 | 候補に残す | I1, I2 |
| 候補上限ちょうど/一つ超過 | 旧走査への fallback | I2 |
| 別フォント、同じ lookup/glyph | 旧候補を破棄 | I2, I3 |

## 受けいれ条件

- A1: 既存の sofel-shape テストと候補/予算/世代の限定テストが `-j2` で通る。
- A2: Gulzar とほかの固定入力で旧経路との出力、flags、課金結果が一致する。
- A3: 同条件の benchmark と profiler で cache 構築、ヒット、候補数、上限 fallback、時間、サイクル、命令数を記録する。改善しない結果も research に残す。

## テスト設計

`root_adr0277_i1_order_unknown_and_mismatch` は format 3 の一致/不一致と未確認 subtype を混ぜ、候補を旧順序と照合する。`root_adr0277_i2_i3_budget_and_generation` は上限と GSUB key 切替を検査する。A2 は既存の文脈シェーピングテストと旧版出力の比較で確かめる。A3 は前後を交互に計測する。

## トレードオフ

候補は lookup/glyph ごとのメモリを使い、初回は Coverage 判定と表の構築費を払う。小さい lookup と glyph の再訪が少ない入力は退行し得るため、上限と初回費用を明示する。

## 参考文献

- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [root ADR 0275](0275-experiment-gsub-context-subtable-candidates.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/shape-subtables-generic-profile.txt`
