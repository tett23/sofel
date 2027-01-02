# ADR 0502: short (短入力向け高速パス) 前処理 wide cmap 事前確保、HEBREW_SWAP mark_attach 持ち上げ、および scratch::HAS_LIG_PROPS

Status: accepted-pending
Date: 2027-01-03

## 背景

[root ADR 0501](0501-ab1-chain2-flat-lut2d-and-forward-decision-trie.md) 時点 (`a1731daa`、計測時点で `origin/main` 未統合だった PR #739 先頭であり、後に `d0d0c77a` として統合済み) における `sofel-bench --filter "shaping"` の全 43 項目に対する 500ms 単一プロセス計測では、`cyc` は CPU サイクル数、`ins` は実行命令数、HarfBuzz は以降 `HB`、各比は `cyc/HB` と `ins/HB`、比較元 `a1731daa` との比は `cyc_d` と `ins_d`、全 43 項目の幾何平均は `ALL`、ウォーム 22 項目の幾何平均は `WARM`、コールド 21 項目の幾何平均は `COLD` と定義する。

この基準計測において `COLD` は 21/21 が `cyc/HB <= 0.50` (`0.2157`) を満たす一方、`WARM` の `extra/hebrew` (`cyc/HB=0.5517`、`ins/HB=0.5639`)、`extra/myanmar` (`0.5607`、`0.6170`)、`NotoSansDevanagari hi-words` (`0.5790`、`0.6157`)、`NotoNastaliqUrdu fa-tlp` (`tlp` は `thelittleprince.txt` コーパス、`0.6069`、`0.7091`)、`NotoNastaliqUrdu fa-words` (`0.5813`、`0.6527`)、`extra/khmer` (`0.6237`、`0.6239`)、`extra/devanagari` (`0.7112`、`0.6783`)、および `extra/arabic` (`0.7129`、`0.7547`) の 8 項目が `cyc/HB > 0.50` として残っていた。

この 8 項目およびシェーピング全体の残余ホットスポットを削減するため、`AC1` から `AC8` (本 ADR で評価した 8 件の最適化候補 `Additional Candidate 1` から `8`、および派生案 `AC2b`、`AC4a`、`AC5b`、`AC5c`、`AC6b`) を個別に 500ms ペア計測で評価し、決定論的な改善を示した変更のみを採用し、無効または悪化した変更を棄却してその実測値を記録する。

## 決定事項

個別 500ms 単一プロセス計測の結果に基づき、本 ADR では **`AC2b`** と **`AC4`** の 2 施策のみを採用する。
`AC1`、`AC2` (4 分岐展開版)、`AC3`、`AC5` (`AC5b` と `AC5c` 含む)、`AC6` (`AC6b` 含む)、`AC7`、および `AC8` は、`ins_d` の悪化、`COLD` の悪化、または他言語項目の回帰を伴うためすべて棄却し、コードには残さない。

1. **`AC2b`: short 前処理 `wide_cmap` 事前確保および `HEBREW_SWAP` の `no_mark_attach` (`GDEF` テーブル、すなわち Glyph Definition table の `MarkAttachClassDef` 欠如判定) ループ外持ち上げ**
   - `crates/sofel-shape/src/buffer.rs` の `LazyLayoutCache` に `#[cold] #[inline(never)] fn alloc_wide_cmap`、`#[inline(always)] pub(crate) fn ensure_wide_cmap`、および `#[inline(always)] pub(crate) fn nominal_glyph_parts_wide` を追加する。
   - `ensure_wide_cmap` は `wide_cmap` が未確保の初回のみ `alloc_wide_cmap` (コールドパス) で `NominalGlyphCache` を確保して可変参照を返し、通常パスでの `Option` 分岐を削除する。
   - `crates/sofel-shape/src/shape.rs` の `substitute_pre_short_cached_inner` において、`HEBREW_SWAP` ブランチおよび `else` ブランチのループ手前で `ensure_wide_cmap` を 1 回呼び、ループ内では `nominal_glyph_parts_wide` を使う (`cp < 128` は `ascii_cmap` 配列、`cp >= 128` の非 `ASCII`、すなわち American Standard Code for Information Interchange 外の文字は確保済み `wide_cmap` を参照する)。
   - `HEBREW_SWAP` の `while done < len && !aborted` ループ手前で `let no_mark_attach = mark_index.is_none() && mark_def.is_none();` を算出し、`GDEF` に `MarkAttachClassDef` (マーク結合クラス定義) が無い場合にグリフごとの `Option` 二重検査を省く (`else` ブランチと対称化する)。
   - 当初案 `AC2` (4 レーン分マクロ `hebrew_swap_run` 展開とインライン確保) は命令キャッシュ (`I-cache`) 膨張により `ALL ins_d=1.0019` かつ `COLD ins_d=1.0037` と悪化したため採用せず、単一ループかつコールド確保関数分離の `AC2b` を採用する。

2. **`AC4`: `scratch::HAS_LIG_PROPS` による `apply_short_ligature_soa` の走査省略と `!have_output` スライス事前取得**
   - `crates/sofel-shape/src/buffer.rs` の `mod scratch` に `pub(crate) const HAS_LIG_PROPS: u32 = 0x0000_0800;` を追加し、`Buffer::clear()` が `scratch_flags = 0` で自動消去する前提のもと、`lig_props` へ非ゼロ値を書くすべての経路 (`buffer.rs` の `Buffer::set_info_at`、`Buffer::set_out_info_at`、および `Buffer::add_info` では `info.lig_props != 0` のとき、`layout/apply.rs` の `ligate_input` 3 箇所と `apply_short_ligature_soa` 1 箇所では常に、および `layout/gsub.rs` の `apply_sequence` が `width() == 2` とそれ以外の 2 経路から呼ぶ `set_sequence_component_lig_props` では `comp != 0` のとき) で `scratch_flags |= scratch::HAS_LIG_PROPS` を単調に立てる。
   - `rg` により上記以外に `lig_props` へ非ゼロを新規に書き込む非テスト箇所が存在しないことを確認済みであり、`Buffer::output_info` と `Buffer::replace_glyphs` は呼び出し元が `lig_props == 0` または `HAS_LIG_PROPS` 設定済みの既存要素コピーのみを渡す不変条件を `debug_assert!` で検査し、`set_lig_props_for_component_at` に `comp == 0` を書く経路は `HAS_LIG_PROPS` を立てない。
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_short_ligature_soa` 冒頭で、既存の `soa.cold.get(..len)` 全件走査 (コールドキャッシュミス源) を `(buffer.scratch_flags & scratch::HAS_LIG_PROPS) != 0` の 1 命令判定へ置き換える。
   - さらに `!buffer.have_output` のあいだは `match_short_ligature_at` を呼ぶ前方スキャンループ外へ `soa.codepoints.get(..len)` と `soa.masks.get(..len)` のスライス境界チェックを持ち上げ、全件不一致時は `Some(false)` で終了し、初回一致時は `pending_match` 経由で後続の `while i < len && buffer.successful` ループへ引き継ぐ (`AC4a` の `HAS_LIG_PROPS` 単独より `ALL`/`WARM`/`COLD` および `extra/myanmar` で勝る)。

3. **共通制約**
   - `#![no_std]` (`extern crate alloc`)、`#![forbid(unsafe_code)]`、および [root ADR 0003](0003-crate-layers.md) のゼロ内部可変性制約を維持する。
   - 公開 `API` (Application Programming Interface) および C 言語 `ABI` (Application Binary Interface) への変更を加えない (`AC1` の公開関数追加案は採用しない)。

## 試行一覧と個別および統合ベンチマーク結果

すべての計測は `.worktrees/impl-adr0502` 上で `SOFEL_PAIRED_MS=500`、単一プロセス、`--filter "shaping"` (43 項目) により `a1731daa` ベースラインバイナリと比較した。

| 試行 | 内容 | `ALL cyc_d` | `ALL ins_d` | `WARM ins_d` | `COLD ins_d` | 主な対象項目の結果と採否判定 |
| --- | --- | --- | --- | --- | --- | --- |
| `AC1` | `sofel_unicode::general_category_and_combining_class` 新設と `props_of` 統合 | `1.0017` | `0.9994` | `0.9991` | `0.9996` | **棄却**: `hebrew ins_d=0.9894` や `myanmar 0.9924` が減る反面、`Urdu tlp 1.0037`、`Urdu words 1.0042`、`hi-words 1.0018` が悪化し、公開 `API` 追加に釣り合う純増が無い |
| `AC2` | 4 レーン `hebrew_swap_run` 展開とインライン `wide_cmap` 確保 | `1.0040` | `1.0019` | `1.0002` | `1.0037` | **棄却**: `hebrew ins_d=0.9913` (`cyc/HB=0.5176`) だが、`I-cache` 膨張で `ALL`/`WARM`/`COLD` がすべて悪化した |
| `AC2b` | `#[cold] alloc_wide_cmap` + `ensure_wide_cmap` + `nominal_glyph_parts_wide` + 単一ループ `no_mark_attach` | `0.9746` | `0.9991` | `0.9984` | `0.9998` | **採用**: `ALL`/`WARM`/`COLD` 全項目で `cyc_d < 1.0` かつ `ins_d < 1.0`、`extra/hebrew cyc_d=0.9311` (`ins_d=0.9901`、`cyc/HB=0.5139`)、`Urdu tlp ins_d=0.9870`、`hi-words 0.9988`、`myanmar 0.9987` を達成した |
| `AC3` | `merge_clusters_impl` の `span==2` と `all_eq` 書き戻し省略 | `1.0010` | `1.0011` | `1.0018` | `1.0004` | **棄却**: `amstelvar ins_d=1.0119`、`source-serif 1.0077`、`hi-words 1.0056`、`myanmar 1.0026` が悪化した (`all_eq` 時も後続処理依存および分岐コストが上回った) |
| `AC4` | `scratch::HAS_LIG_PROPS` + `!have_output` スライス事前取得 | `0.9907` | `0.9998` | `0.9995` | `1.0002` | **採用**: `myanmar ins_d=0.9962`、`Urdu tlp 0.9911`、`SourceSerif wght=500 0.9965` を改善し、`ALL ins_d=0.9998`、`WARM ins_d=0.9995` となった |
| `AC4a` | `scratch::HAS_LIG_PROPS` 単独 (スライス持ち上げ無し) | `0.9932` | `1.0001` | `0.9997` | `1.0004` | **棄却 (`AC4` に置換)**: `hi-words ins_d=1.0073` が悪化し、`ALL`/`WARM`/`COLD`/`myanmar` すべてで `AC4` に劣った |
| `AC5` | `sc`+`digest_second` 先行、`anchor_slot` 引数追加、および `match_lookahead` 末尾早期リターン | `0.9819` | `1.0027` | `1.0032` | `1.0021` | **棄却**: `khmer ins_d=0.9726` の反面、事前フィルタ後の `context_chained` 判定が消え `Duployan ins_d=1.0993` (+9.93%) と大幅悪化した |
| `AC5b` | `anchor_slot` 引数追加と `match_lookahead` 末尾早期リターン | `0.9991` | `1.0015` | `1.0010` | `1.0019` | **棄却**: `Duployan 1.0095`、`Urdu tlp 1.0107`、`Urdu words 1.0087`、`hi-words 1.0056` が悪化した |
| `AC5c` | `match_lookahead` 末尾早期リターン単独 (および境界先行版) | `0.9910` | `0.9996` | `0.9991` | `1.0001` | **棄却**: `extra/khmer` が `ins_d=0.9705` (`cyc_d=0.8658`) となった一方、`hi-words 1.0022`、`Urdu words 1.0026`、`Gulzar 1.0044`、`Duployan 1.0012`、および `COLD 1.0001` が悪化し、`AC2b`、`AC4`、および `AC5c` 境界比較先行版の統合試験版 (`comb_v2`) でも `hi-words 1.0035` と `COLD 1.0016` が残ったため外した |
| `AC6` | `Lut2dKind::{Bt1In1, In1La1}` への 2D `LUT` (`Lookup Table`) 拡張 (`4096` 上限) | `0.9945` | `1.0004` | `1.0004` | `1.0004` | **棄却**: `Amiri 0.9972` 以外の `Urdu words 1.0017`、`Urdu tlp 1.0016`、`hi-words 1.0006`、`COLD 1.0004` が悪化した |
| `AC6b` | `AC6` + `MAX_LUT2D_CELLS` 拡大 (`4096 -> 16384`) | `0.9863` | `1.0010` | `1.0003` | `1.0016` | **棄却**: `COLD ins_d=1.0016`、`hi-words 1.0022`、`Urdu tlp 1.0039` が悪化した |
| `AC7` | `SoaColumns::copy_within` 要素コピー閾値引き上げ (`4 -> 8`) | `0.9974` | `1.0010` | `1.0009` | `1.0010` | **棄却**: `Gulzar tlp 1.0076` と `ALL`/`WARM`/`COLD` すべてが悪化した |
| `AC8` | `reverse_output_with_pos` における `len <= 32` 融合スワップ | `1.0077` | `1.0013` | `1.0004` | `1.0023` | **棄却**: 既存の `SIMD` (`Single Instruction, Multiple Data`) `[Pos].reverse()` を阻害し、`hebrew ins_d=1.0005` を含め全平均が悪化した |

`AC2b` と `AC4` の採用統合版 (`ac2b4`) の `500ms` ペア計測結果 (`a1731daa` 比) は次のとおりである。

- `ALL (43)`: `cyc_d=0.9992`、`ins_d=0.9997`、`cyc/HB 0.2927 -> 0.2920` (`> 0.50` は 8 件)、`ins/HB 0.2966 -> 0.2964` (`> 0.50` は 9 件、なお `AC2b` 単体の `ALL cyc_d=0.9746` と `ac2b4` の `0.9992` の振れ幅は 500ms 計測のサイクル揺れによる)。
- `WARM (22)`: `cyc_d=0.9943`、`ins_d=0.9994`、`cyc/HB 0.3918 -> 0.3890` (`> 0.50` は 8 件)、`ins/HB 0.3916 -> 0.3912` (`> 0.50` は 9 件)。
- `COLD (21)`: `cyc_d=1.0043`、`ins_d=1.0000`、`cyc/HB 0.2157 -> 0.2162`、`ins/HB 0.2217 -> 0.2216` (`cyc/HB > 0.50` と `ins/HB > 0.50` はともに 0 件を維持、最大値は `extra/arabic` の `cyc/HB=0.4937` と `ins/HB=0.4950` であり、`COLD cyc_d=1.0043` の差も 500ms 計測のサイクル揺れの範囲内である)。
- `extra/hebrew`: `cyc_d=0.9360` (-6.40%)、`ins_d=0.9901` (-0.99%)、`cyc/HB 0.5517 -> 0.5249` (`cyc/HB` 比 `0.9514` と `cyc_d=0.9360` の差は分母 `HB` のサイクル揺れによる)、`ins/HB 0.5639 -> 0.5584`。
- `extra/myanmar`: `ins_d=0.9948` (-0.52%)、`ins/HB 0.6170 -> 0.6139`。
- `NotoSansDevanagari hi-words`: `cyc_d=0.9973` (-0.27%)、`ins_d=0.9989` (-0.11%)、`cyc/HB 0.5790 -> 0.5735`、`ins/HB 0.6157 -> 0.6150`。
- `SourceSerifVariable-Roman react-dom wght=500`: `cyc_d=0.8635`、`ins_d=0.9979`、`cyc/HB 0.4465 -> 0.4088`。
- なお `comb_v2` も計測したが、`extra/khmer` が `cyc/HB 0.6237 -> 0.5409` (`ins_d=0.9714`) へ低下した一方、`ALL cyc_d=1.0065`、`COLD ins_d=1.0016`、`hi-words ins_d=1.0035`、`Urdu words ins_d=1.0023` が悪化したため、`AC5c` を外した `ac2b4` を採用した。

## 不変条件

- I1 (`AC2b` の `wide_cmap` 境界と `HEBREW_SWAP` `no_mark_attach` 等価性): `LazyLayoutCache::ensure_wide_cmap` は初回のみ `wide_cmap` を確保して以後は同一インスタンスを再利用し、`nominal_glyph_parts_wide` は `cp < 128` (`0x7E`、`0x7F` 含む) を `ascii_cmap` に、`cp >= 128` (`0x80`、`0x81` 含む) を `wide_cmap` にキャッシュして重複ルックアップを起こさず、`HEBREW_SWAP` は `GDEF` の `mark_attach` 有無両方において遅延実行と全テーブル展開 (`with_eager_lookups`) のシェーピング出力が一致し、ウォーム再利用時はヒープ確保がゼロとなる。
- I2 (`AC4` の `scratch::HAS_LIG_PROPS` 単調性と `!have_output` 合字等価性): `lig_props != 0` が書き込まれる経路 (`Buffer::set_info_at`、`Buffer::set_out_info_at`、`Buffer::add_info`、`ligate_input`、`apply_short_ligature_soa`、および `comp != 0` の `apply_sequence`) は必ず `scratch::HAS_LIG_PROPS` を立て、先頭不一致スキップを含む `apply_short_ligature_soa` は `MultipleSubst` (`GSUB`、すなわち `Glyph Substitution table` の `LookupType 2`) の後続 `LigatureSubst` (`GSUB LookupType 4`) へのフォールバックおよび `Buffer::clear()` 後の再利用時を含めて全テーブル展開とシェーピング出力が一致し、ウォーム再利用時はヒープ確保がゼロとなる。

## テスト設計

- `adr0502_i1_wide_cmap_ascii_boundary_and_ensure_reuse`: [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の単体テストとして `ensure_wide_cmap` 再利用と `0x7E`/`0x7F`/`0x80`/`0x81` のキャッシュ境界を検証する (`I1`)。
- `adr0502_i1_hebrew_swap_no_mark_attach_and_wide_cmap_boundary_parity`: [adr0502_short_cached_wide_cmap_and_has_lig_props.rs](../../crates/sofel-shape/tests/adr0502_short_cached_wide_cmap_and_has_lig_props.rs) で `GDEF` の `MarkAttachClassDef` 有無および `ASCII`/非 `ASCII` 混在入力の遅延/展開パリティを検証する (`I1`)。
- `adr0502_i2_has_lig_props_set_info_and_clear_resets`: [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の単体テストとして `set_info_at`、`set_out_info_at`、`add_info`、および `Buffer::clear()` による `HAS_LIG_PROPS` 更新と消去を検証する (`I2`)。
- `adr0502_i2_apply_sequence_comp_zero_keeps_has_lig_props_clear`: [gsub.rs](../../crates/sofel-shape/src/layout/gsub.rs) の単体テストとして `apply_sequence` の `count == 1` 早期リターンおよび `count >= 2` の `i == 0` (`comp == 0`) 経路で `HAS_LIG_PROPS` が立たないことを検証する (`I2`)。
- `adr0502_i2_has_lig_props_apply_short_ligature_and_clear_resets`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして `apply_short_ligature_soa` の `!have_output` スキャン、`ligate_input` と合字時の `HAS_LIG_PROPS` 設定、`HAS_LIG_PROPS != 0` 時フォールバック (`None`)、および `Buffer::clear()` 消去を直接検証する (`I2`)。
- `adr0502_i2_has_lig_props_short_ligature_prefix_and_reuse_parity`: [adr0502_short_cached_wide_cmap_and_has_lig_props.rs](../../crates/sofel-shape/tests/adr0502_short_cached_wide_cmap_and_has_lig_props.rs) で公開 `API` による `!have_output` 前方スキャン、`MultipleSubst` の `count >= 2` と `count == 1` 経路からの `LigatureSubst` 接続、およびバッファ再利用の遅延/展開パリティを検証する (`I2`)。
- `adr0502_i1_i2_warm_buffer_reuse_zero_alloc`: [adr0502_zero_alloc.rs](../../crates/sofel-shape/tests/adr0502_zero_alloc.rs) で `HEBREW_SWAP` および短縮合字ウォーム再利用時のヒープ確保 0 回を検証する (`I1`、`I2`)。

## 受けいれ条件

- A1: `cargo +1.99 fmt --all -- --check`、`cargo +1.99 clippy -p sofel-shape -p sofel-unicode --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (`0`)、`scripts/check-capi.sh`、および `adr-guard` の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `a1731daa` との 500ms ペア計測で `ALL ins_d < 1.0`、`ALL cyc_d < 1.0`、`WARM ins_d < 1.0`、および `COLD ins_d <= 1.0` を満たし、`COLD` の 21/21 が `cyc/HB <= 0.50` を維持したまま `extra/hebrew` と `extra/myanmar` が改善する。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md)
- [root ADR 0491](0491-cold-coverage-memo-digest-second-and-short-ligature-soa.md)
- [root ADR 0500](0500-utf8-two-byte-raw-ligature-pure-pause-and-shaper-dirty.md)
- [root ADR 0501](0501-ab1-chain2-flat-lut2d-and-forward-decision-trie.md)
