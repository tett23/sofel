# ADR 0269: 前方向 GSUB の後方 glyph-property スキップリンクを試す

Status: discarded

## 文脈

Duployan のシェーピングでは、後方文脈照合の `iter_prev` が目立つ。確定済み出力にある連続した glyph-property 不適合グリフを再走査しない方法を隔離試行で評価する。

## 調査した事項

`docs/research/2026-12-30-hb-ft-2x/raw/duployan-baseline-profile.txt` の比較前標本には sofel-shape の subtree 1,441、`iter_prev` 948 とある。この標本だけでは変更後の改善を示せない。`apply.rs` の `iter_prev` は出力配列を後ろへ走査し、`iter_match_soa` の結果に応じて一致、失敗、スキップを区別する。先行 `poc/2x-shape` の `skip_links.rs` は前後両方向と複数 lookup props のリンクを含む。

## 実装すること

前方向 GSUB の確定済み出力を対象に、`iter_prev` が glyph-property 判定を false とした連続区間だけを飛ばす後方リンクを追加する。候補位置の既存 `iter_match_soa` は必ず実行し、default-ignorable の `Skip::Maybe`、マスク、音節、matcher、`unsafe` 境界と操作回数の課金は従来のまま扱う。

リンクは対象の一つの後方ルールセット照合に閉じる。prefix の巻き戻し、書き換え、lookup props の変更、出力配列の切り替え、および結果が false の pause で失効する。安全に失効を証明できない経路ではリンクを使わない。

`675e3109` の隔離コピーに実装し、前後の同一フォント、同一入力、同一ビルド条件で正しさと性能を比べる。各試行でベンチマークとプロファイラを採り、成功も失敗も `docs/research/` に記録する。

## 実装しないこと

前方走査、GPOS、未確定入力、既存 matcher、公開 API、`unsafe` 境界と操作回数の課金は変更しない。先行 `poc/2x-shape` のほかの WIP は移さない。

## 不変条件

- I1: リンクが返す位置と終端は、同じ lookup props における glyph-property 判定だけを逐次適用した結果と一致する。
- I2: リンクの有無でシェーピングのグリフ、位置、クラスタ、`unsafe` 境界および操作回数制限の結果が一致する。
- I3: 失効条件の後に古いリンクは参照されない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の出力 | 終端が一致する | I1, I2 |
| 不適合が一つ | 直前の適合位置または終端に着く | I1, I2 |
| 不適合が連続し、直前に適合 | 逐次走査と同じ候補を検査する | I1, I2 |
| default-ignorable と不適合が混在 | default-ignorable の照合を省かない | I1, I2 |
| prefix 巻き戻しまたは書き換え | 古いリンクを使わない | I2, I3 |
| lookup props 切替、出力切替、false pause | 古いリンクを使わない | I2, I3 |

## 受けいれ条件

- A1: 既存の sofel-shape テストと I1–I3 の限定テストが通る。
- A2: 同一入力の旧版と PoC の出力、境界、失敗時の結果が一致する。
- A3: Duployan と代表的なほかの入力の前後ベンチマークとプロファイルを保存し、HB、FT、HB+FT との比を計算する。
- A4: 改善がないか退行した場合も `docs/research/` に理由と数値を残し、試行を reject へ移せる。

## テスト設計

`root_adr0269_i1_backward_link_matches_scan` は不適合区間と境界を逐次走査と対照する。`root_adr0269_i3_reset_drops_rewritten_prefix` は書き換え前後のリンク失効を検査する。props 切替、出力切替、false pause、および I2 は既存のシェーピングテストと旧版との同一入力比較で確かめる。A3 はプロファイルを採った後に同条件のベンチマークを複数回行う。

## トレードオフ

後方リンクの構築と失効処理には追加の CPU とメモリを使う。失効の粒度を粗くすると利益は小さくなるが、古いリンクによる誤照合を防げる。

## 参考文献

- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `poc/2x-shape:crates/sofel-shape/src/layout/skip_links.rs`
- `docs/research/2026-12-30-hb-ft-2x/raw/duployan-baseline-profile.txt`
