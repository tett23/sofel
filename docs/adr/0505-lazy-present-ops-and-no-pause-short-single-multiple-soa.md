# ADR 0505: 多段階遅延 PresentOp キャッシュと pause なし短列 Single と Multiple の SoA 高速化

Status: accepted-pending
Date: 2027-01-03

## 背景

[root ADR 0504](0504-chain-bounds-known-cursives-and-static-parsed-sub-cache.md) 統合後の出荷候補スタック `w17-0504-ship` (`c43085d1`、および同一コードツリーの `origin/main` コミット `95653d83`) を基準として、`sofel-bench --filter "shaping"` の全 43 項目で 500ms 単一プロセス計測を実施した。
本計測では以降、`CPU` (Central Processing Unit) のサイクル数を `cyc`、実行命令数を `ins`、HarfBuzz を `HB`、対 `HB` 比を `cyc/HB` と `ins/HB`、基準比較との比を `cyc_d` と `ins_d` と表記する。
また、全 43 項目の幾何平均を `ALL`、ウォーム 22 項目の幾何平均を `WARM`、コールド 21 項目の幾何平均を `COLD`、および `cyc/HB > 0.50` として残っていた最終 8 項目を `Final-8` と定義する。

この基準計測 (`w17-0504-ship`) において、`ALL` は `cyc/HB=0.2858` と `ins/HB=0.2948`、`WARM` は `cyc/HB=0.3727` (`>0.50` が 8 件) と `ins/HB=0.3867` (`>0.50` が 9 件)、`COLD` は `cyc/HB=0.2164` と `ins/HB=0.2218` (21 項目すべて `<= 0.50`) であった。
しかし、`Final-8` のうち複数ステージや `pause` (ステージ間の中間コールバック) を伴う対象では、[map.rs](../../crates/sofel-shape/src/layout/map.rs) のステージ走査と [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の短いウォーム列 `GSUB` (Glyph Substitution table) における `Single` (単一置換) と `Multiple` (複置換) の処理が主なホットスポットとして残っていた。

これらを削減するため、[root ADR 0504](0504-chain-bounds-known-cursives-and-static-parsed-sub-cache.md) で合算評価のみに留まっていた `AF1b` (`AF` 系第 1 候補派生、`Map` の操作平坦化) と `AE4` (`AE` 系第 4 候補、短列ウォーム `GSUB` の `Single` と `Multiple` の `SoA` すなわち Structure of Arrays 高速化) を再設計した。
まず、複数の途中バリエーション (`AF1b` 無条件コンパイル版である `b-af1b`、呼び出しごとのキー再計算版 `AF1b-warm-only`、`short_ops` 残存版 `AF1b-sig`、`AE4` 旧版である `b-ae4`、および `pause` 有りでも `Single` と `Multiple` を実行する `AE4-fixed`) を計測して棄却した。
その結果として、`present_ops` のみをウォーム実行時限定で遅延構築する `AF1b-present-only` と `pause` なし時限定で `Single` と `Multiple` を `SoA` 化する `AE4-lean` の 2 施策を選び、`w17` (`Wave 17`、第 17 波の高速化バッチ) の追加スタック `w17-0505-lean` として統合する。

## 決定事項

本 ADR では `AF1b-present-only` と `AE4-lean` の 2 施策のみを採用し、`AF1b` 無条件コンパイル版、`AF1b-warm-only`、`AF1b-sig`、`AE4` 旧版、および `AE4-fixed` の 5 つの途中バリエーションはすべて棄却してコードには残さない。
いずれの施策でも [root ADR 0020](0020-shaping-foundation.md) で定めた `sofel-shape` の設計基盤、`#![no_std]` (`extern crate alloc`)、`#![forbid(unsafe_code)]`、および [root ADR 0003](0003-crate-layers.md) のゼロ内部可変性制約を維持し、公開 `API` (Application Programming Interface) および C 言語 `ABI` (Application Binary Interface) は変更しない。

1. **`AF1b-present-only`: 24 バイト列挙型 `StageOp` を要素に持つ `short_ops` の廃止と、ウォーム実行時限定の遅延 `present_ops` キャッシュ**
   - 24 バイト列挙型 `StageOp` を要素に持つ冗長ストライド配列 `short_ops` はコールド経路と単一ステージ経路で回帰を生んだため廃止し、コードへ導入しない。
   - 代わりに [map.rs](../../crates/sofel-shape/src/layout/map.rs) へ `PresentOp` (`WordMask` と `Pause`)、`OpsKey`、`Map::has_pause: [bool; 2]`、`Map::ops_sig: [u64; 2]`、`compute_ops_sig`、および `compile_present_ops_into` を追加する。
   - `MapBuilder::compile` では `stages.len() > 1 || has_pause` を満たすテーブルに限定して `compute_ops_sig` を計算し、`stages.len() <= 1 && !has_pause` の単純なマップでは `ops_sig` を `0` のまま保つことで計画構築時のコールドコストを抑える。
   - [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の `LazyLayoutCache` (`lc`) へ `present_ops_key: [Option<OpsKey>; 2]` と `present_ops: [Vec<PresentOp>; 2]` を追加し、`LazyLayoutCache::reset_tables` はキーを `[None, None]` へ戻しつつ `present_ops` の確保済み容量を維持して要素のみを消去する。
   - `OpsKey` は `layout_serial`、`table`、`shaper`、`ops_sig`、`stages_len`、`lookups_len` の O(1) 値のみで構成し、ポインタアドレスを持たないことで [root ADR 0003](0003-crate-layers.md) のゼロ内部可変性制約に適合させる。
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `apply_present` は、`stages.len() <= 1 && !has_pause` の場合に `present_ops`、`OpsKey`、および `core::mem::take` をすべてバイパスして直接 `apply_present_inner` を呼び出す。
   - 複数ステージまたは `has_pause == true` の場合のみ `lc.warm` 時限定で `OpsKey` を照合し、不一致時に `compile_present_ops_into` で `pause == None` の単調増加ステージ融合と `bits == 0` ワード除去を行った `PresentOp` 列を構築して `apply_present_ops_inner` を実行する。
   - 一方、`apply_short_warm_gsub_inner` においては `has_pause == true` の場合に `PresentOp` ではなく外側の `ApplyContext` 直接ループを維持し、`pause` を含む短い列での不要な状態切り替えを避ける。

2. **`AE4-lean`: `no_pause` 限定の `try_short_warm_soa` による `Single` と `Multiple` の `SoA` 化、および 1 パス空ステージ省略**
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `apply_short_warm_gsub_inner` は、`plan_has_pause` から導く `no_pause` (`!has_pause`) 経路に限り `#[inline(always)]` を付した `try_short_warm_soa` を呼び、`simple_type == 1` で `apply_short_single_soa`、`simple_type == 2 && sub_len == 1` で `apply_short_multiple_soa`、`simple_type == 3 && sub_len == 1` で `apply_short_ligature_soa` を実行する。
   - 対照的に `has_pause == true` (`extra/myanmar` など) の経路では `apply_short_ligature_soa` のみに限定し、`Single` と `Multiple` の `SoA` 経路を呼ばずに汎用ループへ委譲する。
   - `apply_short_single_soa` では `raw_len == 0` の重複検査を入口の 1 回へ集約して削除し、`lc`、`has_classes` (`GDEF` すなわち Glyph Definition table のクラス有無判定)、および `buffer.ensure` をループ外へ持ち上げる。
   - `apply_short_multiple_soa` は `sub_len == 1` の `GSUB` `Multiple` サブテーブルを `SoA` 上で直接展開し、出力長 `count == 1` のインプレース置換、`count == 0` の削除 (出力未開始かつ未変更時はフォールバック)、`count <= 4` のスタック配列展開、および `lig_id == 0 && comp != 0` 時の `scratch::HAS_LIG_PROPS` 付与を維持する。
   - [map.rs](../../crates/sofel-shape/src/layout/map.rs) の `MapBuilder::compile` では、先頭 32 ステージまでをスタック配列で扱う `stage_remap` を用いて空ステージ省略判定と `FeatureMap::stage` の再マップを 1 パス `O(stages + features)` で行い、インデックスの整合性を維持する。

## ベンチマーク結果

本計測は `w17-0504-ship` (`c43085d1`、`95653d83` と同一コードツリー) と 2 施策統合後の `w17-0505-lean` (`b3ef5ded`、`paired-w17-w17-0505-lean`) をローカル環境で `SOFEL_PAIRED_MS=500`、単一プロセス、`sofel-bench --filter "shaping"` の全 43 項目でペア比較した結果であり、全 43 項目で `HB` とシェーピング出力が一致した。

- `ALL (n=43)`: `cyc_d=0.9949` (`-0.51%`)、`ins_d=0.9986` (`-0.14%`)、`cyc/HB=0.2858 -> 0.2848` (`>0.50` は `8 -> 8`)、`ins/HB=0.2948 -> 0.2944` (`>0.50` は `9 -> 9`)。
- `WARM (n=22)`: `cyc_d=0.9836` (`-1.64%`)、`ins_d=0.9940` (`-0.60%`)、`cyc/HB=0.3727 -> 0.3678` (`>0.50` は `8 -> 8`)、`ins/HB=0.3867 -> 0.3844` (`>0.50` は `9 -> 9`)。
- `COLD (n=21)`: `cyc_d=1.0069` (`+0.69%`)、`ins_d=1.0034` (`+0.34%`)、`cyc/HB=0.2164 -> 0.2178` (`>0.50` は `0 -> 0`)、`ins/HB=0.2218 -> 0.2225` (`>0.50` は `0 -> 0`)。

| 対象 | `cyc_d` | `ins_d` | `cyc/HB` (`w17-0504-ship -> w17-0505-lean`) | `ins/HB` (`w17-0504-ship -> w17-0505-lean`) | `ins` (`w17-0504-ship -> w17-0505-lean`) |
| --- | ---: | ---: | --- | --- | --- |
| `extra/devanagari` | `0.9478` | `0.9586` | `0.6504 -> 0.6130` | `0.6571 -> 0.6299` | `12723 -> 12196` |
| `NotoSansDevanagari-Regular \| hi-words.txt` | `0.9647` | `0.9637` | `0.5367 -> 0.5260` | `0.6124 -> 0.5901` | `124675647 -> 120145161` |
| `extra/arabic` | `0.9144` | `0.9695` | `0.6604 -> 0.6048` | `0.7143 -> 0.6925` | `11955 -> 11590` |
| `NotoNastaliqUrdu-Regular \| fa-words.txt` | `0.9685` | `0.9887` | `0.5941 -> 0.5788` | `0.6324 -> 0.6252` | `423234322 -> 418463593` |
| `extra/khmer` | `0.9766` | `0.9900` | `0.5435 -> 0.5401` | `0.5883 -> 0.5825` | `6324 -> 6261` |
| `extra/myanmar` | `0.9907` | `0.9976` | `0.5841 -> 0.5781` | `0.6137 -> 0.6122` | `11113 -> 11086` |
| `NotoNastaliqUrdu-Regular \| fa-thelittleprince.txt` | `0.9934` | `1.0000` | `0.5523 -> 0.5500` | `0.6869 -> 0.6869` | `413607028 -> 413595828` |
| `extra/hebrew` | `0.9836` | `1.0153` | `0.5201 -> 0.5096` | `0.5447 -> 0.5530` | `7915 -> 8036` |

単体内訳として、`AF1b-present-only` 単体計測 (`w17-0505-pres`、`140a95c0`) は同基準比で `ALL cyc_d=0.9848` と `ALL ins_d=0.9997`、`WARM cyc_d=0.9915` と `WARM ins_d=0.9963`、および `COLD cyc_d=0.9778` と `COLD ins_d=1.0033` を記録した。
一方、`w17-0505-lean` ではトレードオフとして `extra/hebrew` に `ins_d=1.0153` (`+121` 命令、`cyc/HB` は `0.5201 -> 0.5096` へ改善)、および `Gulzar | fa-words` に `ins_d=1.0075` の増加が残った。
また、`COLD` 全体も `cyc_d=1.0069` (`+0.69%`) と `ins_d=1.0034` (`+0.34%`) とわずかに増加したが、`COLD` の 21 項目すべては引き続き `cyc/HB <= 0.50` かつ `ins/HB <= 0.50` の範囲内に収まっている。

本バッチの選定過程では、回帰が生じた次の 5 つの途中バリエーションをすべて棄却した。

| バリエーション | 識別と計測出典 | 変更点と主な回帰 | 判定 |
| --- | --- | --- | --- |
| `AF1b` 無条件コンパイル | `b-af1b` (`paired-w17-b-af1b`、`1cd9a423`) | コールド経路でも無条件にコンパイルを実行し、`COLD cyc_d=1.0185`、`COLD ins_d=1.0191`、`extra/myanmar` `ins_d=1.0364` と悪化 | 棄却 |
| `AF1b-warm-only` | `b75ee3e6` | `apply_present` 呼び出しごとに `compute_ops_key` を再計算し、`WARM cyc_d=1.0546`、`WARM ins_d=1.0421` (`Roboto-Regular \| en-words.txt` `ins_d=1.1802` かつ `cyc_d=1.1891`、`extra/source-serif` `ins_d=1.1425` かつ `cyc_d=1.1511`) と悪化 | 棄却 |
| `AF1b-sig` | `9399ee60` | 24 バイト列挙型 `StageOp` を要素に持つ `short_ops` を残存させ、`Mplus1p ja-runs` `ins_d=1.0792`、`Roboto-Regular \| en-words.txt` `ins_d=1.0146` かつ `cyc_d=0.9886`、`extra/source-serif` `ins_d=1.0143` かつ `cyc_d=1.0097` と悪化 | 棄却 |
| `AE4` 旧版 | `b-ae4` | `ApplyContext` 内側配置により `extra/myanmar` `ins_d=1.0586` と悪化 | 棄却 |
| `AE4-fixed` | `820cdbe8` | `has_pause == true` でも `Single` と `Multiple` の `SoA` 経路を実行し、`extra/myanmar` `ins_d=1.0313` と悪化 | 棄却 |

## 不変条件

- I1: `compile_present_ops_into` は `pause == None` の単調増加ステージ (`prev_max < first.index`) のみを融合して `bits == 0` ワードを除去し、範囲外ステージや未整列ステージでも安全に終了し、`stages.len() <= 1 && !has_pause` では `Map::ops_sig` を `0` に保って `apply_present` が `present_ops` を構築せず、`stages.len() > 1 || has_pause` では `lc.warm == true` 時のみ `OpsKey` でキャッシュして `apply_present_ops_inner` が `with_eager_lookups` と同一のシェーピング出力を生成する。
- I2: `MapBuilder::compile` の 1 パス空 `pause: None` ステージ省略は `stage_remap` により全 `FeatureMap::stage` を対応ステージへ保ち、`try_short_warm_soa` は `no_pause && !TRACK_UNSAFE` 時の `Single` と `sub_len == 1` の `Multiple` のみを実行して `has_pause == true` では `apply_short_ligature_soa` のみを許可し、削除や多展開や `scratch::HAS_LIG_PROPS` 付与を含めて `with_eager_lookups` および `TRACK_UNSAFE == true` 経路と同一のシェーピング出力を生成する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 1 ステージかつ `has_pause == false`、単調増加および非単調な複数ステージ、ワード境界 `64` 越え、範囲外 `last_lookup` | 単純マップは `ops_sig == 0` かつ `present_ops` 空のまま動作し、多段および境界入力は `with_eager_lookups` と同一出力になる | I1 |
| 連続空 `pause: None` ステージ、2 サブテーブル `Single` と `Multiple` (`count` が `0`、`1`、`3`、`4`、`5`)、`max_len` と `max_ops` 境界、`has_pause == true` の `pause` 列 | 空 `pause: None` ステージ省略後も feature 参照先が整合し、境界入力と再利用バッファを含めて `with_eager_lookups` と一致する | I2 |

## テスト設計

- `af1b_compile_present_ops_fusion_and_single_stage_zero_sig`: [map.rs](../../crates/sofel-shape/src/layout/map.rs) の単体テストとして、単調増加な `pause: None` ステージの融合、非単調境界での分離、`count = 64` クリップ、範囲外 `last_lookup` 耐性、`compute_ops_sig` の再現性、および 1 ステージ `pause: None` マップの `ops_sig == 0` を検証する (`I1`)。
- `af1b_present_only_single_stage_bypass_and_multi_stage_cache`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして、`stages.len() == 1 && !has_pause` のウォーム実行が `present_ops_key` と `present_ops` を構築せず、`stages.len() > 1` のウォーム実行が `OpsKey` と `present_ops` を遅延構築して置換結果を一致させることを検証する (`I1`)。
- `adr0493_i3_apply_present_col_dirty_and_zero_mask_parity`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テスト内で、`compile_present_ops` と `apply_present_ops_inner` によるマルチワード `GSUB` 実行が `TRACK_UNSAFE` 両方でパリティを保つことを検証する (`I1`)。
- `ae4_compile_omits_empty_non_pause_stages`: [map.rs](../../crates/sofel-shape/src/layout/map.rs) の単体テストとして、連続空 `pause: None` ステージ省略と `stage_remap` による `calt` と `liga` のステージ索引整合、および合成 `Devanagari` フォントでの `akhn` と空 `nukt` と `rphf` の 1 パスコンパイルと `with_eager_lookups` 一致を検証する (`I2`)。
- `mask_bits_and_lookup_order`: [plan.rs](../../crates/sofel-shape/tests/plan.rs) の結合テストとして、空の `rvrn` (`pause: None`) ステージ 0 が省略された後の残存ステージ数 `1` とルックアップ順序 `[0, 1, 2, 4]` を検証する (`I2`)。
- `ae4_short_single_and_multiple_soa_parity`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして、`Multiple` (`count` が `0`、`1`、`3`、`4`、`5`) と 2 サブテーブル `Single` (`SingleDelta` と `SingleList`) の連結、`lig_id` 付きリガチャー展開、および `max_len` と `max_ops` の境界条件を `TRACK_UNSAFE` 両方および `with_eager_lookups` の再利用バッファで照合する (`I2`)。

## 受けいれ条件

- A1: `cargo +1.99 fmt --all -- --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、`cargo +1.99 test -p sofel-conformance --test harfbuzz_shape_dump shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (スキップ 0 件)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、`scripts/public-api.sh`、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `w17-0504-ship` (`c43085d1`、`origin/main` `95653d83` と同一コードツリー) との 500ms ペア計測で `ALL ins_d < 1.0`、`ALL cyc_d < 1.0`、`WARM ins_d < 1.0`、および `WARM cyc_d < 1.0` を満たし、`COLD` の 21 項目すべてが `cyc/HB <= 0.50` と `ins/HB <= 0.50` を維持したまま `Final-8` の多段階および `pause` 対象を改善し、`>0.50` 超過件数を増やさない。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md)
- [root ADR 0504](0504-chain-bounds-known-cursives-and-static-parsed-sub-cache.md)
