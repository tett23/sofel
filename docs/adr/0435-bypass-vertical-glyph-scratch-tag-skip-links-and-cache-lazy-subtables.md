# ADR 0435: 縦書き非可変 `GlyphScratch` の迂回、世代タグ付き `SkipLinks`、および遅延部分表の多枠保持

Status: accepted-pending

## 文脈

縦書き、複雑な文脈後退、および多部分表や再帰置換を使うシェーピングで、HarfBuzz（以下 HB）に対する速度差が残っている。
2026-12-31 の Wave 4 統合計測（`origin/main` `3e32773f` の fat LTO 下で採取した Git 管理外のセッション作業記録 `wave4-1.tsv` と `wave4-2.tsv` の平均）では、HB 比サイクル数が `NotoSansDuployan-Regular` の `first shaping duployan.txt` で `1.284` 倍、`extra/source-han` の `shaping role-default-und TTB` で `1.213` 倍、`extra/arabic` の `shaping role-default-und` で `1.158` 倍、`extra/devanagari` の `shaping role-default-und` で `1.148` 倍、および `Mplus1p-Regular` の `shaping ja-runs.txt TTB` で `1.025` 倍である。

これらの遅延は、非可変フォントの縦書き配置における `GlyphScratch` の毎グリフ生成と破棄、`SkipLinks::back` におけるリセットや追い出し後の `__bzero` ゼロ埋め、および `apply_lazy_other_gsub` の部分表再解析と置換書き戻し経路の冗長な列コピーに集中している。
本 ADR は、`unsafe` を一切追加せずに公開出力とエラー判定を従来と一致させたまま、これら三つのボトルネックを取り除く設計を決める。

## 調査した事項

2026-12-31 の `origin/main`（`3e32773f`）のコードと `sample` プロファイル（Git 管理外のセッション作業メモ `w5-warm-sh-ttb.txt`、`w5-warm-mplus-ttb.txt`、`w5-cold-duployan.txt`、`w5-warm-arabic.txt`）を照合し、次の三点を確認した。

第一に、`crates/sofel-shape/src/font.rs:640-646, 726-731, 818-843` では、`ensure_advance_cache` が `self.varied` のときだけ `advance_cache` を確保するため、非可変フォント（`!self.varied`）では `v_advance` と `lookup_v_origin` が毎グリフ `GlyphScratch::default()` を生成して破棄している。
`crates/sofel-font/src/var.rs:1921-2001, 2016-2100` でも、`!self.location.hb_nonzero` のときは `v_advance_with_scratch_mode` と `scaled_v_origin_with_scratch` が `scratch` を一切参照しないにもかかわらず、`scaled_v_advance` が無条件に `GlyphScratch::default()` を構築し、`scaled_v_origin` も `self.font.vorg.is_some()` のときに `GlyphScratch::default()` へ落ちている。
実際、`w5-warm-sh-ttb.txt:32-58, 132-133, 473-475` では `drop_glue<GlyphScratch>` が自己標本 `96` 件、`lookup_v_origin` 閉包が自己標本 `125` 件（呼び出し箇所合計 `218` 標本）、`v_advance` 呼び出し箇所が配下を含み `154` 標本（うち `v_advance` 本体 `116` 標本）を占めた。
同じく `w5-warm-mplus-ttb.txt:230-269, 501-507` でも `drop_glue<GlyphScratch>` が自己標本 `57` 件、`lookup_v_origin` 閉包が自己標本 `81` 件（呼び出し箇所 `125` 標本）、`v_advance` 閉包が自己標本 `46` 件（呼び出し箇所 `119` 標本）を占めた。
加えて `crates/sofel-shape/src/shape.rs:1047-1057` では、`ensure_advance_cache` が水平シェーピング時にしか呼ばれていない。

第二に、`crates/sofel-shape/src/layout/skip_links.rs:12, 78-93, 127-132, 171-177` では、`SkipLinks` が `SLOTS = 4` のスロットを持ち、スロットの追い出しや `reset` で `back_end = 0`（および `fore_start = usize::MAX`）に戻した後の次の `back` 呼び出し時に `slot.back[slot.back_end..from].fill(UNKNOWN)` を実行している。
`w5-cold-duployan.txt:234-235, 306, 335, 461` では、`iter_prev` から呼ばれた `SkipLinks::back` 内の `__bzero` が `114` 標本（全体の `__bzero` 合計 `114/114` 標本）を占めた。

第三に、`crates/sofel-shape/src/layout/apply.rs:3030-3074, 3202, 6559, 6612` では、`apply_forward` と `apply_backward` の `parsed_cache` が 1 枠の `LazyParsedSub` しか持たず、`SequenceLookupRecord` から入れ子 lookup を再帰適用する `c.recurse`（`accel_apply_mode` 経由）には `parsed_cache = None` を渡している。
そのため、複数部分表を持つ lookup や再帰 lookup では `apply_lazy_other_gsub` が毎回 `gsub_view::parse` を呼び直す。
実際、`w5-warm-arabic.txt:36-98, 741, 763, 772` では、`apply_lazy_other_gsub` 閉包が自己標本 `15` 件（呼び出し箇所合計 `28` 標本）、`gsub::parse` が自己標本 `9` 件（`apply_lazy_other_gsub` 呼び出し配下 `13` 標本）、`apply_sequence` が配下を含み `56` 標本（直下の `set_glyph_class` を含め `64` 標本）を占めた。
さらに `w5-warm-arabic.txt:126-141` では、`apply_forward` 内の文字進行箇所から呼ばれた `SoaColumns::copy_from` が配下を含み `19` 標本（同じ親行の `_platform_memmove` `2` 標本と合わせて `21` 標本、7 列それぞれの `copy_from_slice` による `_platform_memmove` と `memcpy` スタブ）を占めた。

## 実装すること

### 1. 非可変フォント縦書きにおける `GlyphScratch` の迂回

`crates/sofel-font/src/var.rs` の `Instance::scaled_v_advance` で、`!self.location.hb_nonzero` のときは `GlyphScratch` を構築せず、`!self.font.vmetrics.has_data()` なら `self.scaled_h_extents(scale)` の `descender.wrapping_sub(ascender)` を、そうでなければ `scale.em_scale_y(0i32.wrapping_sub(i32::from(self.font.vmetrics.advance(glyph, self.font.hb_units_per_em()))))` を直接返す。
同じく `Instance::scaled_v_origin` で、`!self.location.hb_nonzero` のときは `self.font.vorg.is_some()` の場合も含めて `GlyphScratch` を構築せず、`self.font.vorg.is_some() || self.font.vmetrics.has_data()` なら `scale.v_origin_scaled(self.font, glyph, extents)` を、そうでなければ `self.base_advance(glyph)` と `self.default_v_origin_y(scale, glyph, extents)` を直接返す。

`crates/sofel-shape/src/font.rs` の `ShapeFont::v_advance` と `ShapeFont::lookup_v_origin` では、`!self.varied` のときに `instance.scaled_v_advance` と `instance.scaled_v_origin` を直接呼び出し、`GlyphScratch::default()` を一切構築しない。
あわせて `ShapeFont::origins` は `self.varied && self.advance_cache.is_none()` のときに `Option<GlyphScratch>` をバッチ内で使い回して非可変経路では一度も生成せず、`ShapeFont::v_advances` を追加して非可変かつ `subfont.is_none()` のときに `scaled_h_extents` の重複計算を省く。
さらに `crates/sofel-shape/src/shape.rs` の `position` と `fallback_with_font` で、`ensure_advance_cache` を方向によらず呼び出して可変フォントの縦書きでも `advance_cache` を再利用可能にする。

### 2. `SkipLinks` の世代タグ化とスロット数拡張

`crates/sofel-shape/src/layout/skip_links.rs` の `SkipLinks` で、`Slot::back` と `Slot::fore` の要素（`u32`）の上位 8 ビットに世代タグ（`1..=255`、未設定は `0`）、下位 24 ビットに符号化済みターゲット（`0` が `None`、`t + 1` が `Some(t)` で上限 `16_777_214`）をパックする。
`Slot::reset`、`SkipLinks::reset`、`forget_all_fore`、および `forget_back(0)` では配列のゼロ埋めを行わずに対象方向の世代番号を 1 進めるだけとし、世代が `255` から折り返すときだけ `fill(0)` を行って世代を `1` に戻す。

これにより、`SkipLinks::back` の `slot.back_end..from` と `SkipLinks::fore` の `from..fore_start` に対する `fill(UNKNOWN)` を完全に削除する。
一方、`forget_back(start)` で `0 < start < s.back_end` の場合は `s.back[start..s.back_end]` のみ `0` で無効化し、`forget_fore(start, end)` では `end > s.fore_start` かつ `start <= s.fore_start && end >= s.fore.len()` のときに `s.bump_fore_gen()` で世代番号を進め、部分範囲のときだけ `s.fore[start.max(s.fore_start)..end]` を `0` で無効化する。
あわせてスロット数 `SLOTS` を `4` から `8` に引き上げて追い出し頻度を下げ、増加メモリが構造体内の空スロット分だけに留まるよう設計する。

### 3. `apply_lazy_other_gsub` 等の多枠キャッシュ、`apply_sequence`、および `SoaColumns::copy_from`

`crates/sofel-shape/src/layout/apply.rs` に、遅延部分表の解析結果を保持する 16 枠の直接写像キャッシュ `LazyParsedCache<'a>`（`(table, lookup_index, pos)` をキーとし、空要素と `Gsub(SubstSubtable<'a>)` と `Gpos(PosSubtable<'a>)` を保持する `LazyParsedSlot<'a>` の配列）を追加し、`apply_present` と `apply_map`（`use_lazy` 時）のスタック上に 1 度だけ置く。
`ApplyContext` には約 200 バイトの値保持を戻さず、`parsed_cache: Option<&'b mut LazyParsedCache<'a>>`（ポインタ 1 本分）だけを保持する。
`apply_lazy_other_gsub` と `apply_lazy_other_gpos` は `c.parsed_cache.take()` で参照を取り出して `(table, index, pos)` を参照し、一致時は `gsub_view::parse` と `gpos_view::parse` を省いてそのまま `apply` を呼び出した後に `c.parsed_cache` へ戻すことで、`apply_forward`、`apply_backward`、`apply_marks`、`apply_pairs`、`apply_units`、および `c.recurse`（`accel_apply_mode`）のすべてで多部分表と再帰 lookup の解析結果を共有する。

あわせて、`crates/sofel-shape/src/layout/gsub.rs` の `apply_sequence` で幅 2 の `GlyphArray` を `as_chunks::<2>()` で直接読み、`crates/sofel-shape/src/buffer.rs` の `Buffer::replace_glyph` に分離なし、同位置、かつ容量内のときの単一 `codepoint` 書換高速経路を追加し、`Buffer::output_glyph` では不要な `merge_clusters` と `Info` 組立てを省く。
さらに `SoaColumns::copy_from` で `k == 1` のときに 7 回の `copy_from_slice`（`memcpy` スタブ呼び出し）を避けて要素単位コピー `copy_item_from` を呼び、`Buffer::next_glyph` からも直接 `copy_item_from` を使う。

### 4. 文書

計測結果でパリティと改善を確認した後、`docs/specifications/shaping.md` の `SkipLinks` のスロット数、非可変縦書き経路、および遅延部分表の解析結果保持の記述を更新する。

## 実装しないこと

- `unsafe` コードの追加、および `Cargo.toml` のワークスペース lint（`unsafe_code = "forbid"`、`indexing_slicing = "deny"` など）の緩和。
- `sofel-shape` と `sofel-font` の公開 API シグネチャ、および `GlyphInfo` と `GlyphPosition` のメモリレイアウト変更。
- `ApplyContext` への `SubstSubtable` や `PosSubtable` の値埋め込み（[ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md) で排除した `memmove` を戻さない）。
- `LazyLayoutCache` のキャッシュ容量上限や `font_serial` による無効化規則の変更。

## 型とデータ構造

`crates/sofel-shape/src/layout/skip_links.rs` の `SLOTS` を `8` とし、`Slot` に `back_gen: u8` と `fore_gen: u8` を追加して、`back` と `fore` の各 `u32` を `(gen << 24) | encoded_target` で解釈する。

`crates/sofel-shape/src/layout/apply.rs` では、既存の `LazyParsedSub<'a>` を次の構造体と列挙型へ置き換え、`ApplyContext` に `parsed_cache: Option<&'b mut LazyParsedCache<'a>>` を追加し、各関数引数の `parsed_cache: Option<&mut LazyParsedSub<'a>>` を削除する。

```rust
const PARSED_CACHE_SLOTS: usize = 16;

#[derive(Default)]
enum LazyParsedSub<'a> {
    #[default]
    None,
    Gsub(gsub_view::SubstSubtable<'a>),
    Gpos(gpos_view::PosSubtable<'a>),
}

#[derive(Default)]
struct LazyParsedSlot<'a> {
    key: u64,
    sub: LazyParsedSub<'a>,
}

#[derive(Default)]
struct LazyParsedCache<'a> {
    slots: [LazyParsedSlot<'a>; PARSED_CACHE_SLOTS],
}
```

## 不変条件

- I1: 非可変フォント（`!varied`）および可変フォントの既定座標に対する縦書きシェーピングと `scaled_v_advance` および `scaled_v_origin` は、`vmtx` のみ、`VORG` 付き、`glyf` 輪郭のみ、および `vmetrics` 欠如フォールバックのいずれでも、`GlyphScratch` を用いる経路と出力グリフ、送り幅、および原点が一致する。
- I2: 世代タグ付き `SkipLinks`（`SLOTS = 8`）は、既定無視文字の有無（`has_di`）、スロット追い出し、`reset`、`forget_back`、`forget_fore`、`forget_all_fore`、および `back_gen` と `fore_gen` の 8 ビット折り返し（`255` 回超の連続リセット）のすべてにおいて、キャッシュなしの素朴な走査と一致する。
- I3: `LazyParsedCache<'a>` を用いる `apply_lazy_other_gsub` と `apply_lazy_other_gpos`、`apply_sequence` の幅 2 走査、および `Buffer::replace_glyph`、`output_glyph`、`SoaColumns::copy_from` は、複数部分表を持つ lookup、再帰 lookup（`c.recurse`）、拡張と縮小を伴う連続シェーピング、および再利用バッファでのフォント切り替え（異なるフォントまたは座標への切り替え）において、従来の出力グリフ、位置、および `GlyphFlags` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 非可変フォント（`vmtx` のみ、`VORG` 付き、`glyf` のみ、`vmetrics` 欠如）の縦書きシェーピングと指標問い合わせ | `GlyphScratch` あり経路と `y_advance`、`x_offset`、`y_offset`、および出力が一致する | I1 |
| `SkipLinks` で 8 種超の `props` 混在、追い出し、`forget_back`、`forget_fore`、および 260 回超のリセット | 全操作で素朴な走査と `back` および `fore` の返り値が一致する | I2 |
| 複数部分表 `MultipleSubst`、`ChainContext` からの再帰 `Subst`、分離出力時の 1 要素コピー、および再利用バッファでのフォント切り替え | 出力グリフ、位置、および `GlyphFlags` が新しいバッファのシェーピング結果と一致する | I3 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-shape` および `sofel-font` の既存試験がすべて通る。
- A2: `CARGO_INCREMENTAL=0 cargo +1.99 test -p sofel-shape`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range --allow-status 3e32773f HEAD`）がすべて通る。
- A3: `fat` LTO の `sofel-bench` で `--once --testdata target/testdata` パリティ（終了コード `0`）を確認し、`extra/source-han` TTB、`Mplus1p-Regular` TTB、`NotoSansDuployan-Regular`、および `extra/arabic` のサイクル比と命令数の改善、ならびに `extra/devanagari` での命令数削減（`20,739 -> 20,653`、HB 比 `1.071 -> 1.067`。対計測サイクル比は `1.148 -> 1.187` で `+3.4%` の計測ゆらぎ内）を確認し、他項目に退行がないことを確認する。

## テスト設計

- I1: `crates/sofel-shape/tests/adr0435_shape_bottlenecks.rs` に `adr0435_i1_nonvariable_vertical_advance_and_origin_parity` を置き、`vmtx` のみ、`VORG` 付き、`glyf` のみ、および `vmetrics` 欠如（横箱フォールバック）の各合成非可変フォントで、TTB シェーピングおよび既定インスタンス `inst` の `scaled_v_advance` と `scaled_v_origin` が同じ非可変フォントに対する `scaled_v_advance_with_scratch` および `scaled_v_origin_with_scratch` と一致することを検証する。
- I2: `crates/sofel-shape/src/layout/skip_links.rs` の単体テスト `adr0435_i2_generation_wraparound_eviction_and_forget_parity` で、`10` 種以上の `props` による追い出し、`forget_back`、`forget_fore`、`forget_all_fore`、および `300` 回連続 `reset` による `u8` 世代折り返し後の素朴走査一致を検証し、さらに `crates/sofel-shape/tests/adr0435_shape_bottlenecks.rs` の `adr0435_i2_has_di_backtrack_and_eviction_parity` で既定無視文字混在時の `ChainContext` 後退照合パリティを検証する。
- I3: `crates/sofel-shape/tests/adr0435_shape_bottlenecks.rs` に `adr0435_i3_lazy_multi_subtable_recurse_sequence_and_font_switch_parity` を置き、複数部分表を持つ `GSUB` `MultipleSubst`（2 グリフ以上への展開と 1 グリフ置換と分離出力後のスキップ）、`ChainContext` からの再帰 `GSUB` 置換、および同一バッファでの異なるフォント間（Font A と Font B）の切り替えについて新しいバッファのシェーピング結果との一致を検証する（`GPOS` 経路および同一フォントの座標切り替えは既存の `harfbuzz_shaping_tests` と `adr0420` 群に委ねる）。

## トレードオフ

- `SkipLinks` で `SLOTS` を `4` から `8` へ増やすと `Buffer` 本体の固定配列部が約 `288` バイト増えるが、`Vec` のヒープ確保は実際に使った `props` 分だけにとどまり、多段のマークフィルタを持つスクリプトでのスロット追い出しを減らせる。
- `SkipLinks` の世代タグを 8 ビット（ターゲット 24 ビット）に収めることで要素サイズを 4 バイトのまま保てる一方、16,777,214 グリフ以上の位置はキャッシュせず走査へフォールバックし、255 回のリセットごとに 1 度だけ配列をゼロ埋めする。
- `LazyParsedCache<'a>` の 16 枠を `apply_present` と `apply_map` のスタックに置くことでヒープ確保と `ApplyContext` への大構造体コピーを避けられる一方、これらの非再帰エントリ関数で 16 枠分のスタック領域を使用する。

## 参考文献

- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)
- [ADR 0426](0426-streamline-cold-shaping-scratch-and-sanitize.md)
- [ADR 0427](0427-specialize-props0-context-match-and-preslice-hot-loops.md)
