# ADR 0425: 規則マスクのコピー削減と連鎖文脈規則メタデータの保持

Status: accepted-pending

## 文脈

[ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md) までの改善後でも、アラビア文字とナスタアリーク体の温かいシェーピングに規則照合の過負荷が残っている。
2026-12-30 の計測（`origin/main` `11030960`）では、`NotoNastaliqUrdu-Regular` のシェーピングが HB 比 0.94 倍にとどまり、命令数は HB を約 5 から 6 パーセント上回っている。
同じ実行の `Gulzar-Regular` では、`sample` プロファイルの上位を `apply_by_rules`（自己 271 標本）、`_platform_memmove`（167 標本）、`ChainRule::new`（自己 139 標本）、`add_rules_mask`（自己 127 標本）、`rules_subtable`（自己 42 標本）、`ApplyContext::iter_next`（自己 295 標本）、および `match_input`（自己 91 標本）が占めた。

この ADR は、`Rules` と文脈適用経路に残る不要なメモリコピー、繰り返しバイト列解析、およびループ内不変判定を除く方針を決める。

## 調査した事項

2026-12-30 の `origin/main`（`11030960`）のコードと `sample` プロファイルを照合して、次の四点を確認した。

第一に、`crates/sofel-shape/src/layout/apply.rs` の `add_rules` と `add_rules_mask` が、別のフィールドを読むクロージャと借用が競合するのを避けるために `core::mem::take(&mut lc.rules)` と書き戻しを行っている。
さらに `crates/sofel-shape/src/layout/rules.rs` の `Rules::add_mask` は、各単位のループ内で `open` から `Asks<'a>`（`Subtable<'a>` を含む約 256 バイトの構造体）を値渡しで複製している。
`Gulzar-Regular` のプロファイルに現れた `_platform_memmove` 167 標本の大部分が `add_rules_mask` 配下から呼ばれていた。

第二に、`Rules::add_mask` の `Asks::unit` と `apply.rs` の `apply_units` が、試行するたびに `sofel_read::layout::context::ChainRule::new` を生バイト列から呼び直している。
`push_rules` が `ChainRuleSet::get` で規則を検証した時点で各節の長さは確定しているが、`Unit` は開始位置と幅しか保持していない。

第三に、`add_rules_mask` と `read_rule_match` が、マスク未登録や部分表切替のたびに `rules_subtable`（`gsub::parse` または `gpos::parse`、`ChainedSequenceContext::new`、および `ClassDef::new`）を呼び直している。
一方、`ensure_lazy_lookup_accel` はすでに各部分表を一度解析して `LazySubtableCache` と `lc.class_defs`（`ensure_class_def`）および `context_id`（形式 3 と逆向き連鎖の索引）を構築している。

第四に、`match_input`、`match_lookahead`、および `match_backtrack` が、内側ループの各反復で `c.iter_next` または `c.iter_prev` を呼び、`lookup_props == 0` と `HAS_DEFAULT_IGNORABLES` の不在を毎回判定し直している。
加えて `match_input` は、各入力グリフで `lig_id_at`、`lig_comp_at`、および `lig_num_comps_in_ligation_at` を個別に呼び出し、`lig_props` を複数回読み出している。

## 実装すること

### `lc.rules` の分割借用と `Asks` の軽量参照化

`crates/sofel-shape/src/layout/apply.rs` に `&[LazySubtableCache]` を直接受ける `rules_subtable_from_slice` を切り出し、`add_rules` と `add_rules_mask` から `core::mem::take(&mut lc.rules)` と書き戻しを除く。
`add_rules` は `candidates` 取得後に `&lc.candidates` と `&lc.subtables` を借り、`add_rules_mask` は `&lc.subtables`、規則メタデータ、`&lc.class_defs`、および文脈索引配列を `&mut lc.rules` と独立に借りる。

`crates/sofel-shape/src/layout/rules.rs` では、各単位の判定に `Subtable<'a>` を保持せず、`near: Option<u32>` と `ahead: Option<u32>` のみを持つ `Asks`（16 バイト）を部分表ごとに一度だけ構築して `&Asks` として渡す。
`UnitKind::WholeContext` に当たった場合だけ別クロージャで `context_id` または部分表を照会し、既存の単体テスト向けには `add_mask` 互換ラッパを残す。

### `ChainRule` の事前解析長パックと部分表メタデータ保持

`crates/sofel-read/src/layout/context.rs` の `ChainRule` に、検証済みの 4 節の長さ（`backtrack`、`input`、`lookahead`、`lookups`）と幅から各スライスを再構築する安全な関数 `from_raw_counts` を追加する。

`crates/sofel-shape/src/layout/rules.rs` の `Unit::subtable` を `u16` に縮めて `Unit` 全体を 12 バイトに保ったまま、`UnitKind::ChainRulePacked { width, bt, inp, la, rec }` を追加する。
`push_rules` が `ChainRule` を読み取り、4 節（`input` は先頭グリフを除くため `inputGlyphCount <= 256`）の長さがすべて 255 以下（`u8` に収まる範囲）の場合は `ChainRulePacked` に記録し、256 以上の場合は従来の `UnitKind::ChainRule(width)` へ落とす。
`Asks::unit` は `ChainRulePacked` に対して `ChainRule::new` を呼ばず、必要な節の境界判定と 1 回の整数読み取りだけを行う。
`apply_units` は `ChainRulePacked` に対して `ChainRule::from_raw_counts` を用いる。

`crates/sofel-shape/src/buffer.rs` の `LazySubtableCache` に `rule_meta: u32` を追加し、`LazyLayoutCache` に `RuleClassMeta` の配列を追加する。
`ensure_lazy_lookup_accel` は各部分表を一度解析するときに `rule_meta` を記録し、文字クラス版では 3 種の `ClassDef` のバイトオフセットと長さ（`GSUB` または `GPOS` の `raw_bytes` 基準）および `ensure_class_def` の索引を `RuleClassMeta` に保存する。
`add_rules_mask` と `read_rule_match` は `rule_meta` と `context_id` を優先して参照し、未設定の部分表（`rule_meta == 0`）や `context_id` の予算超過時だけ `rules_subtable_from_slice` へ落ちる。
なお、`ensure_class_def` が予算超過などで `None` を返した場合も `push_rule_class_meta` は `RULE_META_CLASSES_BASE + idx` を記録し、`add_rules_mask` と `read_rule_match` は `class_of_meta` と `class_def_from_slice` で該当スライスを直接読む。

### `match_input`、`match_lookahead`、`match_backtrack` の不変判定くくり出し

`crates/sofel-shape/src/layout/apply.rs` の `iter_prev` から `lookup_props == 0 && !has_di` 用の `iter_prev_fast_props0` を切り出す。
`match_input`、`match_lookahead`、および `match_backtrack` のループに入る前に `lookup_props == 0 && !has_di` を一度だけ判定し、成り立つときは `iter_next_fast_props0` または `iter_prev_fast_props0` を直接反復する。
`match_input` では `SoaColumns::lig_props_at` を各位置で一度だけ読み出し、`lp == 0 && (first_lig_id == 0 || first_lig_comp == 0)` のときは合字分岐を飛ばして成分数に 1 を加える。

### 文書

計測結果が改善を示した後に `docs/specifications/shaping.md` の `Rules` と連鎖文脈の説明へ、規則長の保持と部分表メタデータの再利用を追記する。

## 実装しないこと

- すべて安全 Rust（`unsafe` 禁止）で実装し、`unsafe` を一切追加しない。
- `Rule`（単純文脈）と `Ligature` の `UnitKind` 形式や `collect_word0` の構成は変えない。
- `ShapePlan` が持つ事前準備（`with_prepared_chain_rules` や `with_eager_lookups`）の仕様を変えない。
- `Rules` の上限定数（`MAX_LIST`、`MAX_UNITS`、`MAX_LISTS`、`MAX_MASKS`、`MAX_WIDE`）と削除規則を変えない。

## 型とデータ構造

`crates/sofel-shape/src/layout/rules.rs` の `Unit` と `UnitKind` を次のように改める（`Unit` は 12 バイトを維持する）。

```rust
pub(crate) enum UnitKind {
    Single,
    Whole,
    WholeContext,
    Ligature(u8),
    Rule(u8),
    ChainRule(u8),
    ChainRulePacked {
        width: u8,
        bt: u8,
        inp: u8,
        la: u8,
        rec: u8,
    },
}

pub(crate) struct Unit {
    pub(crate) value: u32,
    pub(crate) subtable: u16,
    pub(crate) kind: UnitKind,
}
```

`crates/sofel-shape/src/buffer.rs` の `LazySubtableCache` に `pub(crate) rule_meta: u32`（`0` は未設定、`1` はグリフ表または非文脈、`2` はカバレッジ配列、`3` 以上は `rule_class_metas[rule_meta - 3]` を表す）を加え、`LazyLayoutCache` に `pub(crate) rule_class_metas: Vec<RuleClassMeta>` を加える。
`RuleClassMeta` は対象となる `GSUB` または `GPOS` の `raw_bytes` 先頭からのバイトオフセットと長さである `bt_off`、`bt_len`、`in_off`、`in_len`、`la_off`、`la_len`（各 `u32`）と、`bt_cd_idx`、`in_cd_idx`、`la_cd_idx`（各 `Option<u16>`）を持つ。

## 不変条件

- I1: `ChainRulePacked` が `Asks::unit` と `ChainRule::from_raw_counts` で返す隣字判定および規則スライスは、任意の規則長（0、境界、複数）と幅（2 バイトおよび 3 バイト）について `ChainRule::new` の結果と一致する。
- I2: 4 節（`input` は先頭グリフを除く）のいずれかの長さが 255 を超える `ChainRule` と、任意の `UnitKind::WholeContext` を含む部分表は、`add_mask_with` と `apply_units` で従来の `ChainRule::new` および `rules_subtable` 経路と一致する。
- I3: `rule_meta` と `RuleClassMeta` を経由して `add_rules_mask` と `read_rule_match` を行った温かいバッファの `shape` 出力（グリフ、位置、`GlyphFlags`）は、形式 1 から 6 の文脈規則や `Font` 切替を含めて新しいバッファの結果と一致する。
- I4: `match_input`、`match_lookahead`、および `match_backtrack` の高速化経路と `lig_props == 0` 短絡は、既定無視文字の有無、`lookup_props` の有無、合字成分、および `UNSAFE_TO_BREAK` と `UNSAFE_TO_CONCAT` を含めて従来の結果と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、長さ 1、複数要素、幅 2 と 3 の `ChainRule` | `ChainRulePacked` の判定と各節のスライスが `ChainRule::new` と一致する | I1 |
| 4 節（`input` は先頭グリフを除く）のいずれかが 256 要素以上の `ChainRule` | `UnitKind::ChainRule` へ落ち、従来の `ChainRule::new` と一致する | I2 |
| 形式 1、2、3 の連鎖文脈と逆向き連鎖を含む温かいバッファと `Font` 切替 | 新しいバッファと出力および `GlyphFlags` が一致する | I2, I3 |
| `lookup_props == 0` と非ゼロ、既定無視文字の有無、合字後続マークを含む入力 | `match_input`、`match_lookahead`、`match_backtrack` の成否と境界が従来と一致する | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-read` および `sofel-shape` の既存試験がすべて通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape -p sofel-read --all-targets -- -D warnings`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、および `adr-guard` の検査がすべて通る。
- A3: `fat` LTO の `sofel-bench` で `--once` パリティ（終了コード 0）を確認し、`Gulzar-Regular`、`NotoNastaliqUrdu-Regular`、および全体のシェーピング指標で明確な改善を確認する。

## テスト設計

- I1: `crates/sofel-read/src/layout/context.rs` の単体テスト `adr0425_i1_chain_rule_from_raw_counts_matches_new` で、空、複数要素、幅 2 と 3、および切り詰め入力に対する `ChainRule::from_raw_counts` と `ChainRule::new` の一致を検証する。
- I1、I2: `crates/sofel-shape/src/layout/rules.rs` の単体テスト `adr0425_i1_i2_chain_rule_packed_and_wide_fallback_match` で、通常の `ChainRulePacked`、256 要素以上の `ChainRule` 後退、および `WholeContext`（`Coverages` と `ReverseChainSingle`）のマスク一致を検証する。
- I3、I4: `crates/sofel-shape/tests/adr0425_rules_and_context_fast_path.rs` を新設し、`adr0425_i3_...` と `adr0425_i4_...` のテストで連鎖文脈の形式 1、2、3 と `ReverseChainSingle`、クラス表共有、`Font` 切替、合字 `lig_props` 混在、および既定無視文字と `lookup_props` 切替時の温かいバッファと新しいバッファの完全一致を検証する。

## トレードオフ

- `LazySubtableCache` に `rule_meta: u32`（4 バイト）を追加するため、構造体サイズは 88 バイト（86 バイトと末尾パディング 2 バイト）から 96 バイトへ 8 バイト増える。
- `Unit::subtable` を `u32` から `u16` に縮めるため、単一の lookup が `65535` 個を超える部分表を持つ場合は `Rules::add` が `None` を返して規則一覧の保持を止めるが、OpenType 仕様の `subTableCount` は 16 ビット整数であり実用上の制約はない。
- クラス版の部分表ごとに `RuleClassMeta`（36 バイト）を 1 件ずつ保持するが、部分表数の線形分にとどまり、`layout_serial` が変わったときに `sync_tables` が `reset_layout` を呼んで `clear()` で中身を消去する（`Vec` の確保済み容量は保たれる）。

## 参考文献

- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)
