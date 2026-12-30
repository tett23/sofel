# ADR 0428: キー混成ハッシュと衝突時上書きで自動ヒンティングの完成スロットを保持する

Status: accepted-pending

## 文脈

[ADR 0423](0423-streamline-autofit-contour-walks-and-loops.md) 実装後の自動ヒンティング計測（`adr0423-autohint.tsv`）では、18 項目のすべてで FreeType 比 `0.50` 以下に届かなかった。
FT 比は `0.561` から `0.886`、幾何平均は `0.742` であり、18 項目のすべてと幾何平均で目標（`0.50` 以下）に届いていない。

[ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md) は、ネイティブ TrueType ヒンティングにおいて、`Outlines` へ 1 ワードの遅延参照と 4 MiB 上限の 4-way セットアソシアティブリングアリーナを追加し、同一および切替ターゲットの反復ロードを大幅に高速化した。
そこで本 ADR では、同じ設計を自動ヒンティング経路（`Outlines::load_auto_hinted`、`Outlines::load_auto_hinted_with_properties`、および `HintMode::Auto` の `Outlines::load_with_hint_properties`）へ適用し、位置合わせと送り幅の計算を終えた自動ヒンティング輪郭を `AutoHintSlotCache` として保持する。

この文書では、自動ヒンティング後の輪郭データ（点配列、マスク済みタグ配列、輪郭終端配列、`OutlineInfo`、水平送り幅）を「完成スロット」と呼ぶ。
また、`Outlines` 上の 2 回目以降の自動ヒンティングロード時に確保する共有領域を「スロット表」と呼ぶ。

## 調査した事項

現在のコード（`origin/main` `0fd51b26`）を精査し、次の事実を確認した。

第一に、`autofit::load`（`crates/sofel-outline/src/autofit/mod.rs:1102`）は、`glyph_styles` と `font.num_glyphs()` の範囲検査、`is_glyf_tricky()` 判定、フォーマット判定（`Glyf` または `Cff`）、および `varc_covers(glyph)` 判定の後に `autofit::hint` を呼ぶ。
`is_glyf_tricky()` のときは `outlines.load_truetype_v40` へ分岐するため、自動ヒンティング用スロット表ではなくネイティブ TrueType 側のキャッシュへ流れる。
また、`style_metrics` は対象スタイルに blue zone が見つからない場合、`cache.glyph_styles` 内の該当スタイルを `STYLE_NONE_DFLT` へ書き換える（[ADR 0172](0172-autohint-cache-for-property-loads.md)）。

第二に、`autofit::hint` の結果に影響する設定は、`Outlines` が固定する `(font, location)` のほかに、`glyph`、`ppem`、`target`（`HintTarget` の 5 値）、`properties.increase_x_height`（`autofit/mod.rs:1190`）、`HintTarget::Light` 時の `properties.autofitter`（`autofit/mod.rs:1224`）、`cache.fallback_style()` と `cache.default_style()` の組（`lib.rs:1278-1285`）、および `AutoHintShapingData`（`autofit/mod.rs:429`）の識別子である。
`AutoHintShapingData` は外部から構造体リテラルで構築される公開型であるため、公開フィールドは増やさず、`AutoHintCache::with_shaping_data` の時点で単調増加の `AtomicU64` シリアル番号を付与することで、同一アドレス再利用による ABA 衝突を防げる。

第三に、自動ヒンティング出力は幻の点を持たないため、点配列とタグ配列は実輪郭点数分だけを保持すれば足りる。
また、`AutoHintSlotEntry` に `config_tag: u64`（8 バイト）、`pt_offset: u64`（8 バイト）、`end_offset: u64`（8 バイト）、`cbox: CBox`（16 バイト）、`glyph: u32`（4 バイト）、`advance: i32`（4 バイト）、`ppem: u16`（2 バイト）、`n_points: u16`（2 バイト）、`n_contours: u16`（2 バイト）、`target: u8`（1 バイト）、`overlap: bool`（1 バイト）の順で配置すれば、パディングなしの 56 バイトに収まる。

第四に、`Outlines` の非ヒント経路（`load 12px` や `load 24px`）および `Outlines::new` での悪化を防ぐには、`Outlines` へのサイズ追加を 1 ワード（64 ビット環境で 8 バイト）のタグ付き `AtomicPtr` に抑え、最初のロードでは確保を行わず、2 回目の自動ヒンティングミス時に初めてスロット表を確保する必要がある。

## 実装すること

### 1. キー混成ハッシュ、4-way バケット、衝突時上書き

`AutoHintSlotKey` は `glyph: u32`、`ppem: u16`、`target: HintTarget`、`config_tag: u64` で構成する。
`config_tag` には、`properties.increase_x_height`、`HintTarget::Light` のときのみ `properties.autofitter`（`no_stem_darkening` と `darkening_parameters`）、`(cache.fallback_style, cache.default_style)`、および `cache.shaping_serial` を SplitMix64 由来のミキシング関数で畳み込む。

バケット添字は、`(glyph, ppem, target)` を詰めた 64 ビット値と `config_tag` の排他的論理和を SplitMix64 で拡散して 4,096 バケット（`0..4096`）へ写像する。
検索時は、渡された `AutoHintCache` の当該グリフのスタイルが未初期化（`!style_ready`）であれば先に `style_metrics` を呼んで `glyph_styles` 更新の不変条件（[ADR 0172](0172-autohint-cache-for-property-loads.md)）を保ったうえで（`load_with_hint_properties` の一時 `AutoHintCache` を含む）、対象バケット内の 4-way を走査する。
`pt_offset != u64::MAX` かつ `glyph`、`ppem`、`target`、`config_tag` のすべてが一致し、かつリングアリーナの有効世代範囲内に収まるエントリだけをヒットとする。

格納時は対象バケット内の 4 スロットから、(1) 同一キーの既存スロット、(2) 未使用またはリング上書きで期限切れとなったスロット、(3) 最も古い `pt_offset` を持つ生存スロット（衝突時上書き）の優先順で上書き先を選ぶ。

### 2. 事前確保リングアリーナによる上限 4 MiB と上書き時ゼロ確保

スロット表（`AutoHintedCache`）は、2 回目の自動ヒンティングロード時に、メタデータ配列（4,096 バケット × 4-way = 16,384 スロット）と 3 本の固定長リングアリーナ（点用の `pt_arena` 332,000 点、タグ用の `tag_arena` 332,000 バイト、輪郭終端用の `end_arena` 100,000 個の `u16` 要素）を一括確保する。
以降の検索、格納、および衝突上書きではヒープ確保を行わない。

1 スロットの上限は、`points.len() * (size_of::<Point>() + size_of::<u8>()) + ends.len() * size_of::<u16>() + size_of::<AutoHintSlotEntry>()` が 4,096 バイト（`AUTOHINT_SLOT_MAX_BYTES`）以下とする。
これを超える字形や領域確保の失敗時は、格納せず従来の計算結果をそのまま返す。
なお、`autofit::hint` 終了時の `scratch.tags` は既に `& 3` でマスク済み（`3` は `1` に正規化済み）であり、この値をそのまま `tag_arena` へ格納して復元する。

### 3. `Outlines` への 1 ワード遅延参照とバイパス条件

`Outlines` に `autohint_slots: AutoHintSlotCache`（タグ付き `AtomicPtr` 1 本、8 バイト）を追加する。
状態符号化は [ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md) と同じく、`null` が未ロード、`1`（`ptr::without_provenance_mut(1)`）が 1 回目ロード済み、それ以外が `Arc::into_raw` による所有ポインタとする。

`Outlines::with_location` は新しい空の `AutoHintSlotCache::new()` を設定し、`Outlines::clone` は公開済み（アドレス `> 1`）のスロット表だけを共有する。
次の条件はスロット表への格納およびヒットを行わずバイパスする。

1. `outlines.is_glyf_tricky()` が真であるフォント（`load_truetype_v40` 経路へ分岐）。
2. `outlines.varc_covers(glyph)` が真であるグリフ。
3. `Format::Glyf` および `Format::Cff(_)` 以外の輪郭（非 sfnt の共通フェイス経路を含む）。
4. `autofit::hint` や前段の検証がエラーを返す場合。

### 4. `unsafe` 境界と健全性契約、および文書の更新

`AutoHintSlotCache` と共有リングキャッシュ基盤（`LazySlotCache<T>`、`RingSlotCache<E>`）は既存の `#[allow(unsafe_code)]` モジュールである `crates/sofel-outline/src/tt_prepared.rs` にまとめ、`unsafe` の境界を広げない。
同モジュール内の `unsafe` は、(1) `align_of::<AutoHintedCache>() >= 4` を静的に検証した `AtomicPtr` タグ（`null`、`1`、`Arc::into_raw` ポインタ）の `Acquire` 読出しと `AcqRel` / `Acquire` CAS 発行、(2) `&self` 生存保証下での `Clone` による `Arc::increment_strong_count` と `&mut self` 排他解放の `Drop`（`get_mut` から `drop_cache` 呼び出し）、(3) `AtomicBool` ベースの `SpinGuard`（`Acquire` / `Release`）でのみ `UnsafeCell<CacheInner<E>>` へ排他アクセスする `Sync` 実装、および `Send` な所有領域のみを保持する `Send` 実装、の健全性契約に基づく。
また、`crates/sofel-outline/tests/adr0428_allocation.rs` の `#![allow(unsafe_code)]` は `std::alloc::System` へ委譲して確保回数と確保バイト数のみを計測するテスト専用の計数アロケータ（`GlobalAlloc`）に限られる（[ADR 0185](0185-bound-outline-cache-allocations.md)）。
あわせて `scripts/deps.txt` と `crates/sofel-outline/src/lib.rs` のコメントに本 ADR を追記し、`docs/specifications/rendering.md` に完成スロット保持の仕様を追記する。

## 実装しないこと

- 公開 API（`Outlines`、`AutoHintCache`、`AutoHintShapingData`、`HintProperties`、および C ABI）のシグネチャや公開フィールドの変更。
- 非 sfnt 共通フェイス（Type 1、CID、Type 42、PFR、素の CFF 1）の `load_legacy` 経路のキャッシュ。
- エラー結果（`InvalidGlyphIndex`、`AutoHintUnsupported`、`InvalidOutline`、`InvalidCharString`、`InvalidHintProperties` 等）のキャッシュ。
- 異なる `Location` 間でのキャッシュ共有。

## 型とデータ構造

```rust
// crates/sofel-outline/src/autofit/mod.rs
// AutoHintCache に保持する非公開フィールド:
// shaping_serial: u64 (with_shaping_data ごとに AtomicU64 で 1 以上の単調増加値を付与)

// crates/sofel-outline/src/tt_prepared.rs
pub(super) const AUTOHINT_BUCKETS: usize = 4096;
pub(super) const AUTOHINT_WAYS: usize = 4;
pub(super) const AUTOHINT_SLOTS: usize = AUTOHINT_BUCKETS * AUTOHINT_WAYS; // 16,384
pub(super) const AUTOHINT_PT_ARENA_CAP: usize = 332_000;
pub(super) const AUTOHINT_END_ARENA_CAP: usize = 100_000;
pub(super) const AUTOHINT_SLOT_MAX_BYTES: usize = 4096;
pub(super) const AUTOHINT_CACHE_MAX_BYTES: usize = 4 * 1024 * 1024; // 4,194,304

#[derive(Clone, Copy)]
pub(super) struct AutoHintSlotKey {
    pub(super) glyph: u32,
    pub(super) ppem: u16,
    pub(super) target: HintTarget,
    pub(super) config_tag: u64,
}

#[derive(Clone, Copy)]
pub(super) struct AutoHintSlotEntry {
    config_tag: u64,
    pt_offset: u64,  // u64::MAX = empty
    end_offset: u64,
    cbox: CBox,
    glyph: u32,
    advance: i32,
    ppem: u16,
    n_points: u16,
    n_contours: u16,
    target: u8,
    overlap: bool,
}
```

合計保持容量は `AutoHintedCache`（`CacheInner` を内部に持つ 1 個分の `size_of` であり二重計上しない）が 88 バイト、メタデータ配列 `16,384 * 56 = 917,504` バイト、`pt_arena` `332,000 * 8 = 2,656,000` バイト、`tag_arena` `332,000 * 1 = 332,000` バイト、`end_arena` `100,000 * 2 = 200,000` バイトの合計 `4,105,592` バイトである。
さらに `Arc` の 16 バイト制御ブロック（strong と weak の参照カウンタ）を含めても `4,105,608` バイト（約 3.915 MiB）であり、`AUTOHINT_CACHE_MAX_BYTES`（4,194,304 バイト）より 88,696 バイトの余裕を持つ。
`Outlines` のサイズ増加は `AutoHintSlotCache` の 1 ワード（64 ビット環境で 8 バイト）のみである。

## 不変条件

- I1: 任意の非 tricky `glyf` または `CFF` と `CFF2` のフォント、位置、`glyph`、`ppem`、`HintTarget`、`HintProperties`、および `AutoHintShapingData` で、キャッシュヒット時の `points`、`point_tags`、`contour_ends`、`OutlineInfo`、`advance`、および `AutoHintCache::glyph_styles()` はキャッシュを使わない新規ロードの結果と全ビット一致する。
- I2: 各 `Outlines` における 1 回目の対象自動ヒンティングロードはスロット表を確保せず、2 回目以降のロードで初めて 4,194,304 バイト以下のスロット表を確保し、ウォームアップ後の反復ロードおよび衝突上書き時はヒープ確保を 0 回、0 バイトに保つ。
- I3: 同じ `Outlines` 上で `HintTarget`、`ppem`、`increase_x_height`、`HintTarget::Light` 時の `properties.autofitter`、`(fallback_style, default_style)`、または `AutoHintShapingData` インスタンス（同一 `default_style` でも単調増加シリアル番号による ABA 防止を含む）を変えても誤ヒットせず、同一バケットの衝突時は古いスロットを上書きして後続ロードをヒットさせる。
- I4: スロット数（16,384）、1 スロット当たりのデータ長（4,096 バイト）、および合計保持容量（4,194,304 バイト、`CacheInner` の二重計上なし）は常に上限を超えず、リングアリーナで上書きされた過去エントリは検索時に無効と判定されて返されない。
- I5: `is_glyf_tricky()` フォント、`varc_covers()` 対象グリフ、非 `Glyf`/`Cff` 輪郭、エラー終了、1 スロット上限超過、および領域確保失敗時はスロット表への登録と誤ヒットを起こさず従来経路と同じ結果またはエラーを返し、`Outlines::with_location` は空のスロット表で開始する。
- I6: `Outlines::clone` は公開済みのスロット表を共有し、`Scratch::oblique_slot` と `Scratch::slant_slot` による作業配列の書き換え後も元の保持値を破損しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空グリフ（0 点かつ 0 輪郭） | 初回は未確保、2 回目で保持し 3 回目以降で同一結果を返す | I1, I2 |
| `Normal` ロード後に `Light`、`Mono`、`Lcd`、`VerticalLcd`、`ppem`、`increase_x_height` を切替 | 異なるキーへ誤ヒットせず、各設定の 2 回目以降でヒットする | I1, I3 |
| `Light` と `Normal` で `properties.autofitter` を変更 | `Light` では設定別に分離し、`Normal` では従来結果と一致する | I1, I3 |
| `fallback_script`、`default_script`、および同一 `default_style` で内容の異なる `AutoHintShapingData` を切替 | 前の `AutoHintShapingData` 破棄後の再作成でも誤ヒットしない | I1, I3 |
| 同一バケットへ 5 個目の別キーを格納（4-way 超過） | 最古スロットを上書きし、5 個目が後続ロードでヒットし、ヒープ確保は 0 | I2, I3, I4 |
| リング容量（332,000 点）または 16,384 スロットを超える連続格納（`SourceHanSans` 等） | 過去エントリが無効化され、再参照時に再計算された正しい値を返す | I1, I4 |
| 1 スロット上限 4,096 バイト超過のグリフ、OOM 模擬、tricky、VARC、非 `Glyf`/`Cff`、範囲外エラー | 格納せずフォールバックし、新鮮な `Outlines` と同一結果またはエラーを返す | I1, I4, I5 |
| `Outlines::clone`、`Outlines::with_location`、および `Scratch::oblique_slot` 後の再ロード | `clone` は共有、`with_location` は独立、`oblique_slot` 後も元の輪郭を復元する | I1, I5, I6 |

## 受けいれ条件

- A1: 「テスト設計」の試験と `sofel-outline` を含む既存テストが `SOFEL_REQUIRE_TESTDATA=1` で全件通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-outline --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の 4 検査がすべて通る。
- A3: `poc/hb-ft-2x` の計測構成（fat LTO）で `sofel-bench --once` が終了コード 0 で通り、同値性を満たす。
- A4: `adr0423-autohint.tsv` および `adr0422-native.tsv` と比較した fat LTO 計測（`SOFEL_PAIRED_MS=250`、load average 約 24 環境）で、`autohint` 16/18 項目が FT 比 `0.010`〜`0.072`（幾何平均 `0.742 -> 0.043`）へ改善し、リング周回した `SourceHanSans-Regular_subset` 2 項目が `0.617 -> 0.629` と `0.624 -> 0.653`（サイクル数比較）、非ヒント `load 12px` と `load 24px` の命令数が `0.999x`〜`1.000x`（サイクル数 `0.994x`〜`1.020x`、FT 比 `0.288`〜`0.536`）で退行がないことを確認し記録する。

## テスト設計

- I1, I3, I5, I6: `crates/sofel-outline/tests/adr0428.rs` に `adr0428_i1_i3_i5_i6_parity_key_isolation_clone_location_oblique_and_bypass` を実装し、全ターゲット、`ppem`、`increase_x_height`、`autofitter`、スタイル設定、同一 `default_style` での `AutoHintShapingData` の ABA 防止、`glyph_styles()` 一致、`with_location`、`clone`、`oblique_slot`、tricky バイパス、VARC バイパス、CFF/CFF2 対比、エラー非格納、および `SourceHanSans-Regular_subset` の周回一致を確かめる。
- I2（ゼロ確保）: `crates/sofel-outline/tests/adr0428_allocation.rs` に `std::alloc::System` と `GlobalAlloc` を使う計数アロケータテスト `adr0428_i2_warm_autohint_allocates_zero_bytes` を実装し、ウォームアップ後の反復ロードと衝突上書きで確保回数 0、確保バイト数 0 を確かめる。
- I2, I3, I4: `crates/sofel-outline/src/tt_prepared.rs` に `adr0428_i2_i4_autohint_cache_budget_and_outlines_size_delta`（`<= 4 MiB` と二重計上なし、`Outlines` への 1 ワード追加）、`adr0428_i3_i4_autohint_collision_evicts_oldest_and_ring_wrap_invalidates`（4-way 衝突上書き、0 点グリフ、4 KiB 超過拒否、OOM 模擬、リング周回無効化）、`adr0428_i1_i2_concurrent_autohint_store_and_lookup_stay_consistent` を実装し、`crates/sofel-outline/src/lib.rs` に `adr0428_i2_first_autohint_skips_alloc_and_second_caches` を実装する。

## トレードオフ

- 2 回目の自動ヒンティングロード時点で約 3.915 MiB の固定キャッシュ領域を一括確保するため、2 回しか自動ヒンティングしない場合でも約 3.915 MiB を消費するが、衝突上書き時のヒープ再確保が起きずウォームアップ後のゼロ確保と固定上限 4 MiB 以下を満たす。
- 渡された `AutoHintCache` でスタイルが未初期化の場合（`!style_ready`、および一時 `AutoHintCache` を毎回生成する `load_with_hint_properties`）は、キャッシュ検索の前に `style_metrics` を 1 回だけ実行して `glyph_styles` の更新整合を保つ。
- 共有テーブルの排他制御に `AtomicBool` ベースのスピンロックを用いるため、高並列の同時呼び出しではロック待ちが生じる可能性がある。
- 16,384 スロットまたは 332,000 点を超える巨大な CJK フォント（`SourceHanSans` 等）ではリングが周回して古いスロットがミスし、従来計算へ戻る。

## 参考文献

- [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)
- [ADR 0172](0172-autohint-cache-for-property-loads.md)
- [ADR 0185](0185-bound-outline-cache-allocations.md)
- [ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md)
- [ADR 0423](0423-streamline-autofit-contour-walks-and-loops.md)
