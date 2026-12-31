# HB/FT 2x 計測記録: Wave 5 から Wave 7（`faf265cb` → `07bd0f2d`）

この記録は、Wave 4 完了時点の `origin/main`（`faf265cb`）と、Wave 5 から Wave 7 の 17 PR（root [ADR 0434](../adr/0434-split-color-scratch-borrows-for-extents.md) から 0450、うち root [ADR 0437](../adr/0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) は `rejected`）を統合した `origin/main`（`07bd0f2d`）を、同一の `fat` LTO ビルド条件で 2 パスずつ対計測した結果である。

## 計測条件

- ハーネス: `poc/hb-ft-2x` の `bench/` 一式（`SOFEL_PAIRED_MS=250`、`SOFEL_SHARD=0/3..2/3` の逐次 2 パス、各パス 449 行、495 比較）。
- ビルド条件: `CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=1.99 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort cargo +1.99 build --release --manifest-path bench/Cargo.toml`。
- 比較対象: 事前ビルド済み HarfBuzz（`3df40d9b`）および FreeType（`37515cf5`）。
- 負荷平均（`uptime`）: ビルド開始 `6.74 6.07 6.94`、パス 1 `6.90 -> 4.31`、パス 2 `4.31 -> 9.18`。
- 再現性（Wave 7 パス 1 対パス 2）: 495 比較中、10% 超の差は 0 件、`0.50` 境界の反転は 0 件であった。
- 生データ: `wave7-1.tsv`、`wave7-2.tsv`（各 449 行）。

## 全体サマリ（CPU サイクル比 `<= 0.50`）

| 指標 | Wave 1 (`866e33f5`) | Wave 4 (`faf265cb`) | Wave 7 (`07bd0f2d`) | W4→W7 差分 |
| --- | ---: | ---: | ---: | ---: |
| 全 495 比較の `<= 0.50` | 342/495 (69.1%) | 388/495 (78.4%) | 418/495 (84.4%) | +30 |
| 契約差 43 件を除く 452 比較の `<= 0.50` | 342/452 (75.7%) | 388/452 (85.8%) | 418/452 (92.5%) | +30 |
| 全比較の幾何平均サイクル比 | 0.3348 | 0.2818 | 0.2542 | 0.902x |
| 契約差を除く幾何平均サイクル比 | 0.2924 | 0.2421 | 0.2181 | 0.901x |
| 契約差を除く `> 0.50` 残件数 | 110 | 64 | 34 | -30 |

契約差 43 件の内訳は、`cid (no index)` 対 FT（1 件）、`cmap (no index)` 対 HB/FT（各 18 件、計 36 件）、および同一座標をキャッシュ省略する `location`（`reference` なし）対 HB/FT（各 3 件、計 6 件）である。

## カテゴリ別比較（平均 2 パス）

| カテゴリ | 基準 | W4 `<=0.50` | W7 `<=0.50` | W4 幾何平均 | W7 幾何平均 | W7 最大 | 最悪残項目 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| cid (no index) | FT | 0/1 | 0/1 | 829.477 | 795.013 | 795.013 | `SourceHanSans-Regular_subset` (795.013) |
| location | FT | 2/6 | 3/6 | 1.948 | 1.366 | 19.132 | `RobotoFlex-Variable` (19.132) |
| location | HB | 3/6 | 3/6 | 0.540 | 0.373 | 1.589 | `SourceSerifVariable-Roman` (1.589) |
| cmap (no index) | FT | 0/18 | 0/18 | 0.991 | 0.945 | 1.119 | `extra/stix-math` (1.119) |
| first shaping | HB | 9/21 | 9/21 | 0.419 | 0.390 | 1.106 | `Amiri-Regular` (1.106) |
| shaping | HB | 3/22 | 5/22 | 0.740 | 0.620 | 1.058 | `extra/arabic` (1.058) |
| cmap (no index) | HB | 0/18 | 0/18 | 0.813 | 0.776 | 1.044 | `extra/stix-math` (1.044) |
| subset | HB | 10/12 | 10/12 | 0.386 | 0.396 | 0.693 | `NotoNastaliqUrdu-Bold` (0.693) |
| cid | FT | 0/1 | 0/1 | 0.532 | 0.535 | 0.535 | `SourceHanSans-Regular_subset` (0.535) |
| subset range | HB | 55/60 | 58/60 | 0.381 | 0.361 | 0.504 | `Mplus1p-Regular.ttf` (0.504) |
| outline unscaled | HB | 7/12 | 12/12 | 0.474 | 0.332 | 0.493 | - |
| outline 48px | HB | 7/12 | 12/12 | 0.509 | 0.344 | 0.491 | - |
| COLRv0 | FT | 5/8 | 8/8 | 0.421 | 0.391 | 0.488 | - |
| raster | FT | 39/39 | 39/39 | 0.379 | 0.346 | 0.479 | - |
| open | HB | 4/4 | 4/4 | 0.374 | 0.375 | 0.471 | - |
| color glyph extents | HB | 7/9 | 9/9 | 0.397 | 0.310 | 0.452 | - |
| COLRv1 | FT | 1/3 | 3/3 | 0.469 | 0.406 | 0.445 | - |
| advance | FT | 20/21 | 21/21 | 0.115 | 0.114 | 0.444 | - |
| preprocess | HB | 3/3 | 3/3 | 0.187 | 0.185 | 0.441 | - |
| bitmap | FT | 1/1 | 1/1 | 0.441 | 0.433 | 0.433 | - |
| glyph | HB | 15/15 | 15/15 | 0.138 | 0.132 | 0.427 | - |
| SVG | HB | 2/2 | 2/2 | 0.360 | 0.355 | 0.419 | - |
| glyph names | HB | 2/2 | 2/2 | 0.171 | 0.170 | 0.381 | - |
| open | FT | 4/4 | 4/4 | 0.166 | 0.167 | 0.361 | - |
| box | HB | 2/3 | 3/3 | 0.474 | 0.290 | 0.354 | - |
| load | FT | 38/39 | 39/39 | 0.394 | 0.285 | 0.351 | - |
| vertical | HB | 1/1 | 1/1 | 0.335 | 0.344 | 0.344 | - |
| advance | HB | 21/21 | 21/21 | 0.141 | 0.143 | 0.337 | - |
| outline unscaled | FT | 24/25 | 25/25 | 0.305 | 0.227 | 0.332 | - |
| v | HB | 10/10 | 10/10 | 0.245 | 0.232 | 0.328 | - |
| outline 48px | FT | 11/12 | 12/12 | 0.370 | 0.251 | 0.325 | - |
| bitmap | HB | 12/12 | 12/12 | 0.143 | 0.141 | 0.273 | - |
| Unicode | HB | 1/1 | 1/1 | 0.263 | 0.263 | 0.263 | - |
| COLRv1 | HB | 3/3 | 3/3 | 0.253 | 0.220 | 0.247 | - |
| native hint | FT | 10/10 | 10/10 | 0.065 | 0.065 | 0.147 | - |
| COLRv0 | HB | 3/3 | 3/3 | 0.099 | 0.099 | 0.138 | - |
| autohint | FT | 16/18 | 18/18 | 0.041 | 0.062 | 0.125 | - |
| cmap | FT | 18/18 | 18/18 | 0.059 | 0.059 | 0.094 | - |
| cmap | HB | 18/18 | 18/18 | 0.048 | 0.049 | 0.068 | - |
| MATH | HB | 1/1 | 1/1 | 0.052 | 0.052 | 0.052 | - |

## 統合された PR（`faf265cb..07bd0f2d`）

| PR | ADR | 状態 | 内容 |
| ---: | --- | --- | --- |
| #661 | root [ADR 0434](../adr/0434-split-color-scratch-borrows-for-extents.md) | accepted-pending | `painted_extents_known` での `Scratch` 分割借用 |
| #662 | root [ADR 0435](../adr/0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md) | accepted-pending | 非可変縦書き `GlyphScratch` 回避、`SkipLinks` 世代タグ、16 枠 `LazyParsedCache` |
| #663 | root [ADR 0437](../adr/0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) | rejected | CFF Font DICT 遅延解析と小規模疎写像（退行のため棄却） |
| #664 | root [ADR 0436](../adr/0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md) | accepted-pending | CFF plain `Program::run`、`PlainPath`、`CharsetCursor` |
| #665 | root [ADR 0439](../adr/0439-streamline-color-blend-raster-and-v1-tape-exec.md) | accepted-pending | `COLRv0`/`COLRv1` 直接書込・ゼロ埋め削減・NEON 2 行並列走査 |
| #666 | root [ADR 0438](../adr/0438-deduplicate-cold-shaping-and-sanitize-lookups.md) | accepted-pending | cold shaping 遅延 `TableMemo` と `ColdGlyphs` 整理 |
| #667 | root [ADR 0441](../adr/0441-accelerate-prepared-cff-charset-and-layout-closure.md) | accepted-pending | `Prepared` 経路 CFF 文字集合キャッシュとレイアウト閉包高速化 |
| #668 | root [ADR 0442](../adr/0442-compact-autohint-slot-ring-within-budget.md) | accepted-pending | `AutoHintSlotCache` の 4 MiB 内差分符号化リング＋8-way 化 |
| #669 | root [ADR 0440](../adr/0440-streamline-gvar-scanning-deltas-and-location.md) | accepted-pending | `gvar` タプル一括スキップ、`Location` インライン化、`item_delta` |
| #670 | root [ADR 0443](../adr/0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md) | accepted-pending | warm shaping 遅延スロット、`wipe_shaper`、連続 `apply_known_pairs`、`VerticalCache` |
| #671 | root [ADR 0444](../adr/0444-streamline-cff-plain-decode-and-outline-replay.md) | accepted-pending | CFF plain 統合ディスパッチ、`Objects` ウィンドウ、1 パス再生融合 |
| #672 | root [ADR 0445](../adr/0445-fuse-unprepared-cff1-direct-scan-and-subr-summary.md) | accepted-pending | 非 `Prepared` CFF1 直接走査融合と 8 B `SubrSummary` |
| #673 | root [ADR 0446](../adr/0446-streamline-glyf-decode-gvar-loops-and-hvar-advance.md) | accepted-pending | `glyf` 復号、`gvar` 再突入、分岐なし `hb_roundf` |
| #674 | root [ADR 0447](../adr/0447-streamline-present-dispatch-skip-iters-and-cold-coverage.md) | accepted-pending | `apply_present_inner` 分離、`SkipLinks` 高速走査、`Digest::is_full` |
| #675 | root [ADR 0448](../adr/0448-fuse-gvar-all-points-and-streamline-glyf-paths.md) | accepted-pending | `gvar` 全点タプル直接加算融合と `hb_glyf` 省経路 |
| #676 | root [ADR 0450](../adr/0450-cache-composite-glyf-children.md) | accepted-pending | 複合グリフ子要素の遅延キャッシュ（約 336.3 KiB） |
| #677 | root [ADR 0449](../adr/0449-streamline-shaping-skip-links-candidate-dispatch-and-cold-paths.md) | accepted-pending | `SkipLinks` 128 枠オーバーフロー表、候補 `cov_index` 直接適用、ゼロ確保音節分割 |

## 新たに検出された退行と残課題（契約差除く 34 件）

本全体計測で、命令数は減っているにもかかわらず IPC が急落して `0.50` を超えた `subset` 系 4 件を検出した（別 ADR で原因究明中）。

- `NotoNastaliqUrdu-Bold | subset prepared (2322 characters)`: W4 `0.407` → W7 `0.693`（命令数は `-6.1%` 減少し、サイクル数が `+69.6%` 増加、IPC `5.05 -> 2.80`）
- `Roboto-Regular | subset prepared (2322 characters)`: W4 `0.404` → W7 `0.602`（命令数は `-3.2%` 減少し、サイクル数が `+50.3%` 増加、IPC `5.24 -> 3.37`）
- `Mplus1p-Regular.ttf | subset unicode range 10000`: W4 `0.428` → W7 `0.504`（命令数は `-0.4%`、サイクル数が `+13.8%`、IPC `4.19 -> 3.66`）
- `Mplus1p-Regular.ttf | subset unicode range 10000, retain-gids`: W4 `0.426` → W7 `0.503`（命令数は `-0.4%`、サイクル数が `+15.1%`、IPC `4.20 -> 3.63`）

## 契約差除く `> 0.50` 全 34 件（Wave 7 平均）

| W7 比 | W4 比 | 基準 | フォント | 項目 |
| ---: | ---: | --- | --- | --- |
| 1.106 | 1.541 | HB | `Amiri-Regular` | `first shaping fa-thelittleprince.txt` |
| 1.058 | 1.158 | HB | `extra/arabic` | `shaping role-default-und` |
| 1.055 | 1.284 | HB | `NotoSansDuployan-Regular` | `first shaping duployan.txt` |
| 1.010 | 1.148 | HB | `extra/devanagari` | `shaping role-default-und` |
| 0.963 | 1.112 | HB | `extra/balinese` | `first shaping role-default-und` |
| 0.960 | 0.990 | HB | `extra/arabic` | `first shaping role-default-und` |
| 0.933 | 1.005 | HB | `extra/source-han` | `first shaping role-default-und TTB` |
| 0.875 | 1.030 | HB | `extra/amstelvar` | `shaping role-default-und` |
| 0.869 | 0.897 | HB | `extra/myanmar` | `shaping role-default-und` |
| 0.860 | 0.999 | HB | `extra/khmer` | `shaping role-default-und` |
| 0.838 | 0.896 | HB | `extra/hebrew` | `shaping role-default-und` |
| 0.809 | 0.901 | HB | `extra/source-serif` | `shaping role-default-und` |
| 0.785 | 0.845 | HB | `extra/khmer` | `first shaping role-default-und` |
| 0.779 | 0.855 | HB | `NotoSansDevanagari-Regular` | `shaping hi-words.txt` |
| 0.763 | 0.806 | HB | `extra/hebrew` | `first shaping role-default-und` |
| 0.762 | 0.859 | HB | `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` |
| 0.762 | 0.850 | HB | `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` |
| 0.725 | 0.743 | HB | `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` |
| 0.693 | 0.407 | HB | `NotoNastaliqUrdu-Bold` | `subset prepared (2322 characters)` |
| 0.683 | 0.709 | HB | `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` |
| 0.640 | 0.660 | HB | `extra/source-serif` | `first shaping role-default-und` |
| 0.622 | 1.018 | HB | `NotoSansDuployan-Regular` | `shaping duployan.txt` |
| 0.603 | 0.733 | HB | `Mplus1p-Regular` | `shaping ja-runs.txt` |
| 0.602 | 0.404 | HB | `Roboto-Regular` | `subset prepared (2322 characters)` |
| 0.600 | 0.675 | HB | `Roboto-Regular` | `first shaping en-thelittleprince.txt` |
| 0.564 | 1.213 | HB | `extra/source-han` | `shaping role-default-und TTB` |
| 0.550 | 0.561 | HB | `extra/myanmar` | `first shaping role-default-und` |
| 0.535 | 0.532 | FT | `SourceHanSans-Regular_subset` | `cid` |
| 0.528 | 1.025 | HB | `Mplus1p-Regular` | `shaping ja-runs.txt TTB` |
| 0.525 | 0.537 | HB | `Amiri-Regular` | `shaping fa-thelittleprince.txt` |
| 0.523 | 0.574 | HB | `Roboto-Regular` | `shaping en-words.txt` |
| 0.508 | 0.548 | HB | `SourceSerifVariable-Roman` | `shaping react-dom.txt` |
| 0.504 | 0.428 | HB | `Mplus1p-Regular.ttf` | `subset unicode range 10000` |
| 0.503 | 0.426 | HB | `Mplus1p-Regular.ttf` | `subset unicode range 10000, retain-gids` |
