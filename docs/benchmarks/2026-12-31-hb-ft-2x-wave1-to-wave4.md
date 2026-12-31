# HB/FT 2x 計測記録: Wave 1 から Wave 4（`866e33f5` → `faf265cb`）

この記録は、Wave 1 完了時点の `origin/main`（`866e33f5`）と、Wave 2 から Wave 4 の 15 PR（root [ADR 0419](../adr/0419-reuse-glyph-scratch-in-hb-extents.md) から 0433、および root [ADR 0366](../adr/0366-experiment-native-hinted-slot-retention.md) の `rejected`）を統合した `origin/main`（`faf265cb`）を、同一の `fat` LTO ビルド条件で 2 パスずつ対計測した結果である。

## 計測条件

- ハーネス: `poc/hb-ft-2x` の `bench/` 一式（PR #645 の `bench/src/variation.rs` 変更を含む）、`SOFEL_PAIRED_MS=250`、`SOFEL_SHARD=0/3..2/3` の 3 並列 2 パス（各パス 449 行、495 比較）。
- ビルド条件: `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort cargo +1.99 build --release --manifest-path bench/Cargo.toml`。
- 比較対象: 事前ビルド済み HarfBuzz（`3df40d9b`）および FreeType（`37515cf5`）。
- 同値性: 計測前に `sofel-bench --once --testdata target/testdata` を実行し、終了コード 0 を確認した。
- 負荷平均（`uptime`）: Wave 1（`866e33f5`）は `11.42–14.68`、Wave 4（`faf265cb`）はビルド時 `14.75`、パス 1 開始 `5.53`、パス 2 開始 `7.03`、終了 `7.90`。
- 再現性（Wave 4 パス 1 対パス 2）: 495 比較中、10% 超の差は 0 件、`0.50` 境界の反転は 2 件であった。

## 全体サマリ（CPU サイクル比 `<= 0.50`）

| 指標 | Wave 1 (`866e33f5`) | Wave 4 (`faf265cb`) | 差分 |
| --- | ---: | ---: | ---: |
| 全 495 比較の `<= 0.50` | 342/495 (69.1%) | 388/495 (78.4%) | +46 |
| 契約差 43 件を除く 452 比較の `<= 0.50` | 342/452 (75.7%) | 388/452 (85.8%) | +46 |
| 全比較の幾何平均サイクル比 | 0.3348 | 0.2818 | 0.842x |

契約差 43 件の内訳は、`cid (no index)` 対 FT（1 件）、`cmap (no index)` 対 HB/FT（各 18 件、計 36 件）、および同一座標をキャッシュ省略する `location wght=500` 対 HB/FT（各 3 件、計 6 件）である。

## カテゴリ別比較（平均 2 パス）

| カテゴリ | 基準 | W1 `<=0.50` | W4 `<=0.50` | W1 幾何平均 | W4 幾何平均 | W4 最大 | 最悪残項目 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| cid (no index) | FT | 0/1 | 0/1 | 792.281 | 829.477 | 829.477 | `SourceHanSans-Regular_subset` (829.477) |
| location | FT | 2/6 | 2/6 | 1.941 | 1.948 | 25.461 | `RobotoFlex-Variable` (25.461) |
| location | HB | 3/6 | 3/6 | 0.542 | 0.540 | 2.412 | `SourceSerifVariable-Roman` (2.412) |
| first shaping | HB | 6/21 | 9/21 | 0.549 | 0.419 | 1.541 | `Amiri-Regular` (1.541) |
| shaping | HB | 1/22 | 3/22 | 0.881 | 0.740 | 1.213 | `extra/source-han` (1.213) |
| cmap (no index) | HB | 0/18 | 0/18 | 0.813 | 0.813 | 1.161 | `extra/source-han` (1.161) |
| cmap (no index) | FT | 0/18 | 0/18 | 0.992 | 0.991 | 1.115 | `extra/stix-math` (1.115) |
| color glyph extents | HB | 7/9 | 7/9 | 0.411 | 0.397 | 0.794 | `test_glyphs-glyf_colr_1` (0.794) |
| outline 48px | HB | 7/12 | 7/12 | 0.513 | 0.509 | 0.688 | `RobotoFlex-Variable` (0.688) |
| outline unscaled | HB | 7/12 | 7/12 | 0.475 | 0.474 | 0.675 | `RobotoFlex-Variable` (0.675) |
| subset range | HB | 54/60 | 55/60 | 0.386 | 0.381 | 0.647 | `SourceHanSans-Regular_subset.otf` (0.647) |
| autohint | FT | 0/18 | 16/18 | 0.752 | 0.041 | 0.642 | `SourceHanSans-Regular_subset` (0.642) |
| box | HB | 1/3 | 2/3 | 0.791 | 0.474 | 0.635 | `SourceSerifVariable-Roman` (0.635) |
| subset | HB | 10/12 | 10/12 | 0.411 | 0.386 | 0.595 | `SourceHanSans-Regular_subset` (0.595) |
| load | FT | 30/39 | 38/39 | 0.423 | 0.394 | 0.587 | `RobotoFlex-Variable` (0.587) |
| outline unscaled | FT | 24/25 | 24/25 | 0.302 | 0.305 | 0.587 | `RobotoFlex-Variable` (0.587) |
| outline 48px | FT | 11/12 | 11/12 | 0.370 | 0.370 | 0.561 | `RobotoFlex-Variable` (0.561) |
| cid | FT | 1/1 | 0/1 | 0.494 | 0.532 | 0.532 | `SourceHanSans-Regular_subset` (0.532) |
| advance | FT | 20/21 | 20/21 | 0.089 | 0.115 | 0.527 | `SourceSerifVariable-Roman` (0.527) |
| COLRv0 | FT | 2/8 | 5/8 | 0.434 | 0.421 | 0.526 | `TwemojiMozilla.subset` (0.526) |
| COLRv1 | FT | 1/3 | 1/3 | 0.475 | 0.469 | 0.504 | `extra/color-cff` (0.504) |
| raster | FT | 39/39 | 39/39 | 0.383 | 0.379 | 0.494 | - |
| glyph | HB | 15/15 | 15/15 | 0.140 | 0.138 | 0.492 | - |
| open | HB | 4/4 | 4/4 | 0.376 | 0.374 | 0.470 | - |
| preprocess | HB | 3/3 | 3/3 | 0.188 | 0.187 | 0.450 | - |
| bitmap | FT | 1/1 | 1/1 | 0.433 | 0.441 | 0.441 | - |
| SVG | HB | 1/2 | 2/2 | 0.484 | 0.360 | 0.422 | - |
| advance | HB | 20/21 | 21/21 | 0.122 | 0.141 | 0.389 | - |
| glyph names | HB | 1/2 | 2/2 | 0.291 | 0.171 | 0.381 | - |
| open | FT | 4/4 | 4/4 | 0.166 | 0.166 | 0.356 | - |
| vertical | HB | 1/1 | 1/1 | 0.253 | 0.335 | 0.335 | - |
| v | HB | 10/10 | 10/10 | 0.265 | 0.245 | 0.305 | - |
| COLRv1 | HB | 3/3 | 3/3 | 0.256 | 0.253 | 0.282 | - |
| bitmap | HB | 12/12 | 12/12 | 0.152 | 0.143 | 0.269 | - |
| Unicode | HB | 1/1 | 1/1 | 0.263 | 0.263 | 0.263 | - |
| native hint | FT | 0/10 | 10/10 | 0.668 | 0.065 | 0.148 | - |
| COLRv0 | HB | 3/3 | 3/3 | 0.115 | 0.099 | 0.138 | - |
| cmap | FT | 18/18 | 18/18 | 0.057 | 0.059 | 0.094 | - |
| cmap | HB | 18/18 | 18/18 | 0.046 | 0.048 | 0.068 | - |
| MATH | HB | 1/1 | 1/1 | 0.052 | 0.052 | 0.052 | - |

## 主な改善（Wave 2 から Wave 4）

- `native hint` 対 FT: root [ADR 0422](../adr/0422-retain-keyed-native-hinted-glyph-slots.md)（root [ADR 0366](../adr/0366-experiment-native-hinted-slot-retention.md) を `rejected`）により `0/10` から `10/10`（幾何平均 `0.668` → `0.065`）へ改善した。
- `autohint` 対 FT: root [ADR 0423](../adr/0423-streamline-autofit-contour-walks-and-loops.md) と root [ADR 0428](../adr/0428-retain-keyed-autohinted-glyph-slots.md) により `0/18` から `16/18`（幾何平均 `0.752` → `0.041`）へ改善した。
- `glyph names` 対 HB: root [ADR 0431](../adr/0431-simd-bgra-blend-and-cff-string-lookup.md) により `1/2` から `2/2`（`NotoSerifMyanmar-Regular` が `0.661` 相当から `0.381`）へ改善した。
- `SVG` 対 HB: root [ADR 0430](../adr/0430-reduce-color-and-glyph-name-lookup-overhead.md) により `1/2` から `2/2`（幾何平均 `0.484` → `0.360`）へ改善した。
- `advance` 対 HB: root [ADR 0421](../adr/0421-specialize-hvar-advance-and-gvar-tuple-scans.md) により `20/21` から `21/21` へ到達した。
- `load` 対 FT: root [ADR 0433](../adr/0433-streamline-glyf-load-and-gvar-tuple-streaming.md) により `30/39` から `38/39`（残りは `RobotoFlex-Variable load 24px wght=500` の `0.587`）へ改善した。
- `box` 対 HB: root [ADR 0419](../adr/0419-reuse-glyph-scratch-in-hb-extents.md) と root [ADR 0433](../adr/0433-streamline-glyf-load-and-gvar-tuple-streaming.md) により `1/3` から `2/3`（`SourceSerifVariable-Roman` が `1.492` → `0.635`）へ改善した。
- `first shaping` 対 HB: root [ADR 0426](../adr/0426-streamline-cold-shaping-scratch-and-sanitize.md) により `6/21` から `9/21`（幾何平均 `0.549` → `0.419`）へ改善した。
- `shaping` 対 HB: root [ADR 0420](../adr/0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)、[0425](../adr/0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md)、[0427](../adr/0427-specialize-props0-context-match-and-preslice-hot-loops.md) により `1/22` から `3/22`（幾何平均 `0.881` → `0.740`、`SourceSerifVariable-Roman react-dom.txt` が `1.455` → `0.548`）へ改善した。
- `COLRv0` 対 FT: root [ADR 0430](../adr/0430-reduce-color-and-glyph-name-lookup-overhead.md) と root [ADR 0431](../adr/0431-simd-bgra-blend-and-cff-string-lookup.md) により `2/8` から `5/8`（最大 `0.526`）へ改善した。
- `subset range` 対 HB: root [ADR 0424](../adr/0424-streamline-cff-subset-reloc-and-parsing.md)、[0429](../adr/0429-streamline-cff-direct-scan-fd-and-gap-skipping.md)、[0432](../adr/0432-streamline-hmtx-arena-sizing-and-sfnt-checksum.md) により `54/60` から `55/60`（最大 `0.647`）へ改善した。

## 統合された PR（`866e33f5..faf265cb`）

| PR | ADR | 内容 |
| ---: | --- | --- |
| #645 | root [ADR 0419](../adr/0419-reuse-glyph-scratch-in-hb-extents.md) | `HbExtents` での `GlyphScratch` 再利用 |
| #646 | root [ADR 0420](../adr/0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md) | `PairCache` での `Device` ペア許可と規則移動排除 |
| #647 | root [ADR 0422](../adr/0422-retain-keyed-native-hinted-glyph-slots.md)（0366 破棄） | キー付き native TrueType スロットキャッシュ |
| #648 | root [ADR 0423](../adr/0423-streamline-autofit-contour-walks-and-loops.md) | `autofit` 輪郭走査とループの整理 |
| #649 | root [ADR 0421](../adr/0421-specialize-hvar-advance-and-gvar-tuple-scans.md) | `HVAR` 送り幅と `gvar` タプル走査の特殊化 |
| #650 | root [ADR 0424](../adr/0424-streamline-cff-subset-reloc-and-parsing.md) | CFF サブセット再配置、FDSelect キャッシュ、解析の整理 |
| #651 | root [ADR 0430](../adr/0430-reduce-color-and-glyph-name-lookup-overhead.md) | 色と SVG とグリフ名の参照オーバーヘッド削減 |
| #652 | root [ADR 0425](../adr/0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md) | 規則マスクのコピー排除と連鎖オフセット保持 |
| #653 | root [ADR 0429](../adr/0429-streamline-cff-direct-scan-fd-and-gap-skipping.md) | CFF ヒント保持直接走査、使用 FD 限定、ギャップ跳躍 |
| #654 | root [ADR 0428](../adr/0428-retain-keyed-autohinted-glyph-slots.md) | キー付き自動ヒントスロットキャッシュ |
| #655 | root [ADR 0432](../adr/0432-streamline-hmtx-arena-sizing-and-sfnt-checksum.md) | `hmtx` 書き出し、`TableArena` 見積り、`sfnt` チェックサム整理 |
| #656 | root [ADR 0431](../adr/0431-simd-bgra-blend-and-cff-string-lookup.md) | `sofel-simd` BGRA ブレンドと CFF 文字列索引参照 |
| #657 | root [ADR 0426](../adr/0426-streamline-cold-shaping-scratch-and-sanitize.md) | 冷間シェーピングスクラッチ再利用、ダイジェスト早期終了、`sanitize` 整理 |
| #658 | root [ADR 0433](../adr/0433-streamline-glyf-load-and-gvar-tuple-streaming.md) | `load_base` 表再利用と `gvar` 1 パス走査 |
| #659 | root [ADR 0427](../adr/0427-specialize-props0-context-match-and-preslice-hot-loops.md) | `props0` 文脈照合特殊化とホットループ事前スライス化 |

## 残る公平比較の `> 0.50`（64 件）

| W4 比 | W1 比 | 基準 | フォント | ベンチ |
| ---: | ---: | --- | --- | --- |
| 1.541 | 1.784 | HB | `Amiri-Regular` | `first shaping fa-thelittleprince.txt` |
| 1.284 | 1.309 | HB | `NotoSansDuployan-Regular` | `first shaping duployan.txt` |
| 1.213 | 1.230 | HB | `extra/source-han` | `shaping role-default-und TTB` |
| 1.158 | 1.266 | HB | `extra/arabic` | `shaping role-default-und` |
| 1.148 | 1.266 | HB | `extra/devanagari` | `shaping role-default-und` |
| 1.112 | 1.653 | HB | `extra/balinese` | `first shaping role-default-und` |
| 1.030 | 0.999 | HB | `extra/amstelvar` | `shaping role-default-und` |
| 1.025 | 0.998 | HB | `Mplus1p-Regular` | `shaping ja-runs.txt TTB` |
| 1.018 | 1.071 | HB | `NotoSansDuployan-Regular` | `shaping duployan.txt` |
| 1.005 | 1.294 | HB | `extra/source-han` | `first shaping role-default-und TTB` |
| 0.999 | 0.988 | HB | `extra/khmer` | `shaping role-default-und` |
| 0.990 | 1.078 | HB | `extra/arabic` | `first shaping role-default-und` |
| 0.901 | 1.331 | HB | `extra/source-serif` | `shaping role-default-und` |
| 0.897 | 0.929 | HB | `extra/myanmar` | `shaping role-default-und` |
| 0.896 | 1.324 | HB | `extra/hebrew` | `shaping role-default-und` |
| 0.859 | 0.942 | HB | `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` |
| 0.855 | 0.856 | HB | `NotoSansDevanagari-Regular` | `shaping hi-words.txt` |
| 0.850 | 0.935 | HB | `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` |
| 0.845 | 0.991 | HB | `extra/khmer` | `first shaping role-default-und` |
| 0.806 | 0.915 | HB | `extra/hebrew` | `first shaping role-default-und` |
| 0.794 | 0.902 | HB | `test_glyphs-glyf_colr_1` | `color glyph extents` |
| 0.743 | 1.070 | HB | `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` |
| 0.733 | 0.747 | HB | `Mplus1p-Regular` | `shaping ja-runs.txt` |
| 0.709 | 0.889 | HB | `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` |
| 0.688 | 0.656 | HB | `RobotoFlex-Variable` | `outline 48px wght=500` |
| 0.675 | 0.809 | HB | `Roboto-Regular` | `first shaping en-thelittleprince.txt` |
| 0.675 | 0.637 | HB | `RobotoFlex-Variable` | `outline unscaled wght=500` |
| 0.660 | 0.777 | HB | `extra/source-serif` | `first shaping role-default-und` |
| 0.659 | 0.653 | HB | `SourceHanSans-Regular_subset` | `outline 48px` |
| 0.654 | 0.706 | HB | `SourceSerifVariable-Roman` | `outline 48px wght=500` |
| 0.647 | 0.652 | HB | `SourceHanSans-Regular_subset.otf` | `subset unicode range 10` |
| 0.646 | 0.694 | HB | `SourceHanSans-Regular_subset.otf` | `subset unicode range 10, retain-gids` |
| 0.642 | 0.628 | FT | `SourceHanSans-Regular_subset` | `autohint 16px light` |
| 0.637 | 0.627 | FT | `SourceHanSans-Regular_subset` | `autohint 16px normal` |
| 0.635 | 1.492 | HB | `SourceSerifVariable-Roman` | `box wght=500` |
| 0.627 | 0.671 | HB | `SourceSerifVariable-Roman` | `outline unscaled wght=500` |
| 0.611 | 0.611 | HB | `SourceHanSans-Regular_subset` | `outline unscaled` |
| 0.610 | 0.613 | HB | `SourceSansPro-Regular` | `outline 48px` |
| 0.595 | 0.717 | HB | `SourceHanSans-Regular_subset` | `subset (2322 characters)` |
| 0.587 | 0.577 | FT | `RobotoFlex-Variable` | `load 24px wght=500` |
| 0.587 | 0.559 | FT | `RobotoFlex-Variable` | `outline unscaled wght=500` |
| 0.583 | 0.584 | HB | `NotoSerifMyanmar-Regular` | `outline 48px` |
| 0.579 | 0.687 | HB | `SourceHanSans-Regular_subset` | `subset (1918 glyphs, retain-gids)` |
| 0.574 | 0.576 | HB | `SourceSansPro-Regular` | `outline unscaled` |
| 0.574 | 0.603 | HB | `Roboto-Regular` | `shaping en-words.txt` |
| 0.571 | 0.664 | HB | `TwemojiMozilla.subset` | `color glyph extents` |
| 0.568 | 0.593 | HB | `SourceHanSans-Regular_subset.otf` | `subset unicode range 64, retain-gids` |
| 0.567 | 0.670 | HB | `Gulzar-Regular` | `shaping fa-thelittleprince.txt` |
| 0.561 | 0.537 | FT | `RobotoFlex-Variable` | `outline 48px wght=500` |
| 0.561 | 0.766 | HB | `extra/myanmar` | `first shaping role-default-und` |
| 0.553 | 0.557 | FT | `RobotoFlex-Variable` | `location with reference queries wght=499/500` |
| 0.548 | 1.455 | HB | `SourceSerifVariable-Roman` | `shaping react-dom.txt` |
| 0.537 | 0.562 | HB | `Amiri-Regular` | `shaping fa-thelittleprince.txt` |
| 0.534 | 1.409 | HB | `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` |
| 0.534 | 0.536 | HB | `NotoSerifMyanmar-Regular` | `outline unscaled` |
| 0.532 | 0.494 | FT | `SourceHanSans-Regular_subset` | `cid` |
| 0.529 | 0.538 | HB | `SourceSansPro-Regular.otf` | `subset unicode range 10` |
| 0.527 | 0.646 | FT | `SourceSerifVariable-Roman` | `advance wght=500` |
| 0.526 | 0.569 | FT | `TwemojiMozilla.subset` | `COLRv0 raster 12px` |
| 0.525 | 0.555 | FT | `TwemojiMozilla.subset` | `COLRv0 raster 24px` |
| 0.520 | 0.648 | HB | `SourceSansPro-Regular.otf` | `subset unicode range 10, retain-gids` |
| 0.504 | 0.513 | FT | `extra/color-cff` | `COLRv1 paint` |
| 0.501 | 0.512 | FT | `test_glyphs-glyf_colr_1` | `COLRv0 raster 48px` |
| 0.500 | 0.509 | FT | `test_glyphs-glyf_colr_1` | `COLRv1 paint` |
