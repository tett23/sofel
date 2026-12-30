# ADR 0275: GSUB 文脈 format 3 の subtable 候補を試す

Status: discarded

## 文脈

後方スキップリンクの初回試行では Duployan のサイクル比が 1.003、Devanagari の命令数比が 1.561 となり、文字列描画の改善を示さなかった。GSUB の eager lookup は現在位置ごとに subtable を元順で試す。Context と ChainContext の format 3 に限り、先頭 Coverage が不一致の subtable を呼ばない候補表を別に試す。

## 調査した事項

`675e3109` の `apply_eager_lookup_at` は GSUB の複数 subtable に対し、digest を見て元順に適用し、最初の成功で停止する。`SequenceContext::Coverages` と `ChainedSequenceContext::Coverages` は入力の先頭 `Coverage` を持つ。`LazyLayoutCache::sync_gsub_only` と `sync_tables` はフォントの table key が変わると `reset_tables` を呼ぶ。先行 `poc/2x-shape` の `Candidates` は lookup/glyph ごとの候補を保持するが、より多い subtype と最適化を含む。

## 実装すること

基準 `675e3109` の隔離コピーに、GSUB の eager lookup の複数 subtable だけで使う候補 cache を追加する。キーを lookup index と glyph ID とし、現在の GSUB table 世代内でのみ保持する。format 3 の先頭 Coverage が読め、glyph が含まれない subtable だけ省く。Coverage が読めないか、ほかの subtype の subtable は候補に残す。候補は元の subtable 順とし、候補での実行にも既存 digest と apply 処理を用いる。

候補 cache は buffer の `LazyLayoutCache` に置き、既存の table key 切替と同じ `reset_tables` で消す。候補のキー数と総 index 数に上限を設け、上限超過または cache 不在では従来の全 subtable 走査へ戻す。初期構築、ヒット、候補数、上限超過数を記録し、同条件の前後ベンチマークとプロファイルを `docs/research/` に残す。

## 実装しないこと

動的列索引、三つ組 cache、GPOS、lazy subtable 経路、matcher、mask、glyph properties、buffer の変更、入れ替え、unsafe flags、再帰および `max_ops` の課金を変更しない。

## 不変条件

- I1: 候補の index は元順に並び、format 3 の先頭 Coverage が不一致と証明できる subtable だけを除外する。
- I2: cache hit、miss、上限超過、フォント切替のすべてで候補経路と旧経路の出力、unsafe flags、`max_ops` の結果が一致する。
- I3: フォント切替後は旧 table 世代の候補を参照しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| subtable 0 個、1 個 | 従来経路 | I1, I2 |
| format 3 の先頭 Coverage が一致/不一致 | 一致のみ候補に残す | I1, I2 |
| 読めない Coverage、ほかの subtype | 省略しない | I1, I2 |
| 重複候補と複数成功可能 | 元順の最初の成功を選ぶ | I1, I2 |
| cache 予算超過、別フォント | 従来走査、旧候補失効 | I2, I3 |

## 受けいれ条件

- A1: 既存の sofel-shape テストと候補の境界テストが `-j2` で通る。
- A2: 同じフォント、glyph、features の旧経路と PoC の出力、unsafe flags、課金結果が一致する。
- A3: cache の構築/ヒット/候補/上限超過の数と費用、および前後の profiler とベンチマークを記録する。退行も research に残す。

## テスト設計

`root_adr0275_i1_candidates_keep_order_and_unknown` は format 3 の一致/不一致と未知 subtype を混ぜて候補順を検査する。`root_adr0275_i2_i3_budget_and_generation` は予算境界と table key 切替で fallback/失効を検査する。A2 は既存の文脈シェーピングと出力対照で確かめる。A3 は旧版と PoC を同じ入力で交互に測る。

## トレードオフ

候補表は buffer ごとのメモリと初回の Coverage 判定を増やす。glyph の再訪が少ない入力では cache の費用が勝つため、予算と初回費用を性能値と併記する。

## 参考文献

- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `poc/2x-shape:crates/sofel-shape/src/layout/glyph_lookups.rs`
- `docs/research/2026-12-30-hb-ft-2x/raw/duployan-baseline-profile.txt`
