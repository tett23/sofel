# HarfBuzz / FreeType 2 倍速試行の総括（2026-12-30）

## 概要

本資料は、2026-12-29〜2026-12-30 に Claude（ブランチ `poc/hb-ft-2x`）と Codex（`docs/research/2026-12-30-hb-ft-2x/`）が並行して行った性能試行、計測記録、および ADR の状態を横断的にまとめる。
対象は `sofel` を HarfBuzz（HB）、FreeType（FT）、HB+FT に対して 2 倍の速さ（サイクル数比 `0.50` 以下）に近づけるための試行であり、本体のコード変更は本 PR には含まない。

すべての ADR 番号は `origin/main` のライセンス修正 [ADR 0262](../adr/0262-complete-the-licenses-in-release-archives.md) と衝突しないように整理した。
Codex が下書き時に `0262` を割り当てていたネイティブ CPU 指定の試行は [ADR 0368](../adr/0368-experiment-native-codegen.md) へ改番した。
また、Claude が今後の本実装案として `.worktrees/proposal-adrs` に置いている `ADR 0401`〜`0409` と `ADR 0418` は未実装の提案のまま同 worktree に残した。

## 記録ツリーの一覧

| 系統 | パス | 内容 |
| --- | --- | --- |
| Claude ベースライン計測 | [2026-12-29-hb-ft-2x-baseline.md](../audits/2026-12-29-hb-ft-2x-baseline.md) | 試行前の 387 項目 / 410 比較（TSV とスクリプトを同梱） |
| Claude 統合試行計測 | [2026-12-30-hb-ft-2x-trials.md](../audits/2026-12-30-hb-ft-2x-trials.md) | 5 領域の試行をまとめた比較結果（TSV とスクリプトを同梱） |
| Claude 考察 | [2026-12-30-hb-ft-2x-trials.md](2026-12-30-hb-ft-2x-trials.md) | 効いた工夫、効かなかった工夫、再利用バッファの不具合 |
| Claude ノートと差分 | `bench/2x/` | 分野別メモ、不採用差分、再現テスト片 |
| Codex ベンチマーク | `docs/benchmarks/2026-12-30-*.md` | 個別、結合、プロファイルの計測記録 102 件 |
| Codex 調査と差分 | [2026-12-30-hb-ft-2x/README.md](2026-12-30-hb-ft-2x/README.md) | 試行 1〜104 の記録、差分パッチ、スクリプト、選別済み生ログ |
| 除外した生ログ一覧 | [EXCLUDED.md](2026-12-30-hb-ft-2x/raw/EXCLUDED.md) | 1 MiB 超の照合ダンプ 11 件（SHA-256 付き）と未参照分の扱い |

## うまくいった試行と採用候補

### Claude 側（`.worktrees/proposal-adrs` に提案を残したもの）

`poc/hb-ft-2x` の統合計測では、変更前後の両方にある 410 比較のうち `0.50` 以下が 84 個から 316 個へ増えた。
これらの設計案は未実装のため `.worktrees/proposal-adrs` に `Status: proposed` のまま残している。

- `ADR 0401`: 色つき字形の索引、ビットマップ表、COLRv1 固定変形の先計算
- `ADR 0402`: 小さい字形の差分配列 1 本への直接描画
- `ADR 0403`: 命令の無い字形の準備省略、TrueType `CALL` の非再帰化、自動ヒント縮小
- `ADR 0404`: サブセット直列化と repack の共有配列化、表の連続領域コピー
- `ADR 0405`: `glyf` の点と `gvar` 差分のバッチ復号
- `ADR 0406`: 整った CFF 命令列の短縮解釈器
- `ADR 0407`: `cmap` と字形名の索引、箱、縦原点、送り、`open`、`Location` の固定費削減
- `ADR 0408`: シェーピングの lookup と規則の控え、行をまたぐ文字対応表
- `ADR 0409`: 配布バイナリの fat LTO、`codegen-units=1`、`panic=abort`
- `ADR 0418`: 使い回すシェーピングバッファでフォントを通し番号で見分ける修正案（`main` に存在する不具合への対策）

### Codex 側（`docs/adr/` に `Status: proposed` で記録）

改善が確認された実験 ADR のうち主な成果は次のとおりである。
いずれも本体の `main` への組み込み前のため `Status: proposed` のままとする。

- サブセット: [ADR 0315](../adr/0315-experiment-subset-table-bulk-copy.md)（一括コピーで 72 件 0.6872）、[ADR 0332](../adr/0332-experiment-cff-sid-map-dense-low.md)（低位 SID 直接引きで Source Sans 10 字 -46.4%）、[ADR 0335](../adr/0335-experiment-cff-retained-gid-endchar-fill.md)（ENDCHAR 一括出力で Source Han 10 字 -16.1%）、[ADR 0337](../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md)（72 件 0.5773→0.5012）、[ADR 0347](../adr/0347-experiment-subset-second-wave-replay.md)（後半再生で 72 件 0.4972→0.4392、3 回とも `0.50` 以下が 31→45/72）
- 輪郭とヒンティング: [ADR 0264](../adr/0264-experiment-gvar-ft-original-points.md)（`gvar::apply_ft` 元点列コピー省略）、[ADR 0304](../adr/0304-experiment-compact-autofit-points-and-edges.md)（autofit 構造縮小 -18.3%）、[ADR 0312](../adr/0312-experiment-prepared-dense-cff-cid.md)（準備済み CFF CID 配列）、[ADR 0314](../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md)、[ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md)、[ADR 0350](../adr/0350-experiment-native-simple-glyf-bulk-points.md)、[ADR 0363](../adr/0363-experiment-native-geometry-lazy-first-use.md)（ネイティブヒンティング改善、cold 10 項目の FT 比 0.491〜0.492）、[ADR 0339](../adr/0339-experiment-cff1-plain-unhinted-outline.md)（CFF1 短縮解釈器で FT 比 0.238〜0.389、全 9 条件 `<= 0.50`、照合専用の [ADR 0345](../adr/0345-experiment-cff1-ft-exact-output.md) で 78,714 件一致確認）
- 結合経路とラスタライズ: [ADR 0266](../adr/0266-experiment-direct-raster-render-path.md)（直接ラスタで FT `<= 0.50` が 1→13/31）、[ADR 0272](../adr/0272-experiment-string-shape-plan-reuse.md)（ShapePlan 再利用）、[ADR 0288](../adr/0288-experiment-bounded-face-layout-cache.md)、[ADR 0291](../adr/0291-experiment-combined-face-cache-glyf-draw.md)、[ADR 0293](../adr/0293-experiment-disjoint-gray-row-copy.md)、[ADR 0294](../adr/0294-experiment-prepared-ft-charmap.md)、[ADR 0298](../adr/0298-experiment-ft-metrics-render-integration.md)、[ADR 0309](../adr/0309-experiment-combined-freetype-compatible-render.md)、[ADR 0325](../adr/0325-experiment-stacked-native-and-subset.md)（統合改善）、[ADR 0346](../adr/0346-experiment-retained-static-glyf-geometry.md)、[ADR 0348](../adr/0348-experiment-probed-static-glyf-geometry.md)、[ADR 0355](../adr/0355-experiment-static-cff1-retained-geometry.md)、[ADR 0357](../adr/0357-experiment-mixed-outline-retention-budget.md)、[ADR 0360](../adr/0360-experiment-expanded-mixed-retention-budget.md)（輪郭保持 6 MiB で混在 543 行の warm 全 9 回 `<= 0.50`）
- シェーピングとカラー: [ADR 0317](../adr/0317-experiment-colrv1-fixed-tape-and-palette.md)（COLRv1 固定変換とパレット再利用）、[ADR 0327](../adr/0327-experiment-shape-plan-static-feature-lookups.md)、[ADR 0331](../adr/0331-experiment-shape-plan-langsys-feature-map.md)、[ADR 0349](../adr/0349-experiment-shape-lookup-neighbor-prefilter-replay.md)（warm builder と隣接先絞り改善、ただし 2 倍は未達）
- その他 cold 改善: [ADR 0364](../adr/0364-experiment-cold-aat-cmap-composition.md)（AAT 行検証と cmap group 検証の組合せ、2 倍未達）

## うまくいかなかった試行（`Status: discarded`）

明確に不採用または見送りとなった Claude の 7 件（[ADR 0411](../adr/0411-skip-uniform-blocks-in-color-layer-blend.md)〜[ADR 0417](../adr/0417-cache-contextual-rules-by-neighboring-glyphs.md)）と Codex の 32 件（[ADR 0263](../adr/0263-experiment-string-color-scratch.md)〜[ADR 0368](../adr/0368-experiment-native-codegen.md) の一部）は `Status: discarded` に遷移させ、破棄理由を[仕様書の「試して効かなかった速さの工夫」](../specifications.md#試して効かなかった速さの工夫)に一覧化した。

## 診断、保留、未記載の ADR

診断、計測ハーネス、照合専用の ADR（24 件: [ADR 0268](../adr/0268-experiment-hb-ft-string-pixel-check.md)、[ADR 0281](../adr/0281-experiment-hb-ft-string-difference-localization.md)、[ADR 0283](../adr/0283-experiment-hb-ft-metrics-contract.md)、[ADR 0284](../adr/0284-experiment-shaping-cold-steady-diagnostics.md)、[ADR 0287](../adr/0287-experiment-ft-provider-query-boundary.md)、[ADR 0289](../adr/0289-experiment-opt-in-ft-metrics.md)、[ADR 0290](../adr/0290-experiment-backtrack-prefix-diagnostics.md)、[ADR 0292](../adr/0292-experiment-cold-plan-profile-entry.md)、[ADR 0295](../adr/0295-experiment-sanitize-local-memo.md)、[ADR 0300](../adr/0300-experiment-owned-serializer-repack.md)、[ADR 0303](../adr/0303-experiment-raster-cell-update-diagnostics.md)、[ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md)、[ADR 0310](../adr/0310-experiment-autofit-span-block-diagnostics.md)、[ADR 0311](../adr/0311-experiment-prepared-font-fresh-plans.md)、[ADR 0319](../adr/0319-experiment-native-hint-freetype-paired.md)、[ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md)、[ADR 0329](../adr/0329-experiment-small-prepared-subset-profile.md)、[ADR 0330](../adr/0330-experiment-conic-same-cell-segment-fold.md)、[ADR 0333](../adr/0333-experiment-native-glyf-run-decoder.md)、[ADR 0345](../adr/0345-experiment-cff1-ft-exact-output.md)、[ADR 0351](../adr/0351-experiment-cold-integrated-profile.md)、[ADR 0352](../adr/0352-experiment-static-cff1-integrated-admission.md)、[ADR 0356](../adr/0356-experiment-cff1-subset-native-composition.md)、[ADR 0358](../adr/0358-experiment-integrated-legacy-kern-admission.md)）は `Status: proposed` のまま保存している。

保留、重複、一部改善にとどまる試行（[ADR 0265](../adr/0265-experiment-unified-unicode-properties.md)、[ADR 0270](../adr/0270-experiment-subset-serializer-bulk-copy.md)、[ADR 0273](../adr/0273-experiment-subset-glyf-bulk-copy.md)、[ADR 0274](../adr/0274-experiment-deflate-short-code-table.md)、[ADR 0299](../adr/0299-experiment-render-native-pgo-training.md)、[ADR 0301](../adr/0301-experiment-autofit-compact-points.md)、[ADR 0305](../adr/0305-experiment-batched-workspace-measurement.md)、[ADR 0318](../adr/0318-experiment-shape-plan-stage-feature-borrow.md)、[ADR 0328](../adr/0328-experiment-chain-rule-admission-length.md)、[ADR 0336](../adr/0336-experiment-chain-rule-admission-with-static-langsys.md)、[ADR 0341](../adr/0341-experiment-prepared-subset-endchar-runs.md)、[ADR 0353](../adr/0353-experiment-aat-extended-state-row-admission.md)、[ADR 0354](../adr/0354-experiment-native-prepared-simple-geometry.md)、[ADR 0359](../adr/0359-experiment-cmap-group-record-scan.md)、[ADR 0365](../adr/0365-experiment-cold-without-geometry-retention.md)）および `README.md` 未記載の 3 件（[ADR 0362](../adr/0362-experiment-native-geometry-admission-budget.md) は `native-geometry-budget-trial.md` で診断とテスト済み、[ADR 0366](../adr/0366-experiment-native-hinted-slot-retention.md) と [ADR 0367](../adr/0367-experiment-shape-rule-cache-diagnostics.md) は未実施の起案のみ）も `Status: proposed` のまま保存している。

## 次の判断事項

- 本実装に向けて `.worktrees/proposal-adrs` の `ADR 0401`〜`0409` と、既存の不具合を直す `ADR 0418`（再利用バッファのフォント識別）の採択順を決める。
- 2 倍速が未達の領域（定常シェーピング、TrueType 命令、自動ヒント、結合経路の cold、少数文字 CFF サブセット）について、上記の結果と高負荷でない環境での再計測方針を決める。
