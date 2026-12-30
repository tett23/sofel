# ADR 0422: キー混成ハッシュと衝突時上書きでネイティブ TrueType の完成スロットを保持する

Status: accepted-pending

## 文脈

[root ADR 0366](0366-experiment-native-hinted-slot-retention.md) の試作実装（`trial/adr0366`、`bbf04bd1`）は、`Outlines::load_native_truetype` の成功結果を保持して 2 回目以降のサイズ準備と VM 実行を省略した。しかし、同試作は 1024 スロット固定、`glyph % 1024` の添字計算、衝突時破棄、`Outlines` への 16 バイトの直接追加を採用したため、単一ターゲット以外と非ヒント経路で速度が悪化し却下された。

そこで本 ADR では、`trial/adr0366` の設計を改め、キー混成ハッシュ、4-way セットアソシアティブ、衝突時上書き（evict-on-collision）、事前確保済みリングアリーナ、1 ワードの遅延保持参照を導入する。この文書では、位置合わせと送り幅の計算を終えた輪郭データ（点配列、タグ配列、輪郭終端配列、4 つの幻の点、`OutlineInfo`、水平送り幅）を「完成スロット」と呼ぶ。また、`Outlines` の 1 回のネイティブ TrueType ロードの後に初めて確保する共有領域を「スロット表」と呼ぶ。

## 調査した事項

`origin/main`（`866e33f5`、fat LTO、`SOFEL_PAIRED_MS=250`）を対照とした `trial/adr0366`（`bbf04bd1`）の実測結果から、3 つの事実が判明した。

第一に、完成スロットの保持自体は反復する同一ターゲットのロードを大幅に高速化する。`native hint 16px normal` は、`Comfortaa` で FreeType 比 `0.979x` から `0.004x`、`RobotoFlex` で `0.665x` から `0.090x`、`NotoNastaliqUrdu` で `0.549x` から `0.145x`、`SourceSerif` で `0.614x` から `0.271x`、`Roboto` で `0.601x` から `0.541x` へ短縮された。さらに、2 回目以降に確保を遅らせたため、`first load` は `0.978x〜1.027x`、`outlines new` は `0.987x〜1.009x` にとどまった。

第二に、`glyph % 1024` と衝突時破棄の組合せはターゲット切替を破綻させる。同じ `Outlines` 上で `normal` の後に `native hint 16px light` を実行すると、すべてのグリフ番号が `normal` が占有した `glyph % 1024` のスロットに 100% 衝突して格納を拒否され、毎回キャッシュミスと衝突判定の無駄を負う。その結果、全 5 書体で `light` が `1.10x〜1.13x` に悪化した（`RobotoFlex` `0.669x` → `0.754x`、`Comfortaa` `0.927x`、`Roboto` `0.609x` → `0.687x`、`NotoNastaliqUrdu` `0.547x` → `0.615x`、`SourceSerif` `0.623x` → `0.683x`）。さらに、`Roboto-Regular`（3,359 グリフ）では 1024 スロット上限により 2,335 個以上のグリフが収まらなかった。

第三に、`Outlines` 本体のサイズ増加は非ヒント経路を遅くする。`bbf04bd1` は `Outlines` に `OnceBoxSlot<Arc<NativeHintedCache>>` と `AtomicBool` の計 16 バイトを追加したため、非ヒントの `load 12px / 24px` もキャッシュ局所性とレジスタ圧の影響で `1.017x〜1.039x` に悪化した。

加えて、[root ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md) の不変条件 `I3`（`adr0250_i3_warm_tt_hint_allocates_zero_bytes`）は、ウォームアップ後のネイティブ TrueType ロードにおけるヒープ確保を 0 回・0 バイトに制限している。もしスロットごとに個別の `Vec` や `Box` を動的確保・再確保すると、1 回目のネイティブロードで見送られたキーの遅れた格納や衝突上書き時の容量不足によって測定ループ中にヒープ確保が発生し、`I3` に違反する。

## 実装すること

### 1. キー混成ハッシュ、4-way バケット、衝突時上書き

スロット検索キー `(glyph_id, ppem, target, vm_version)` を 64 ビット整数 `key` に詰め、SplitMix64 由来のミキシングハッシュでバケット添字を決める。これにより、同じグリフ番号でも `HintTarget::Normal` と `HintTarget::Light`、あるいは異なる `ppem` と `vm_version` が別のバケットへ分散する。

スロット表は 4,096 バケット × 4-way の計 16,384 スロットで構成する。検索時は対象バケット内の 4 スロットを走査し、`key` が一致し、かつ後述するリングアリーナの世代範囲内に収まるエントリだけをヒットとする。

格納時は対象バケット内の 4 スロットから上書き先を 1 つ選ぶ。優先順は、(1) 同じ `key` を持つ既存スロット、(2) 未使用またはリングアリーナで上書き済みとなり無効になったスロット、(3) 最も古い書き込みオフセットを持つ生存スロット（衝突時上書き）とする。これにより、`normal` の後に同じ `Outlines` で `light` を実行しても、各 `light` キーが必ず格納され、2 回目以降の `light` ロードがすべてヒットする。

### 2. 事前確保リングアリーナによる上限 4 MiB と上書き時ゼロ確保

スロット表（`NativeHintedCache`）は、スロットメタデータ配列（16,384 エントリ）と 3 本の固定長リングアリーナ（点および幻の点用の `pt_arena`、タグ用の `tag_arena`、輪郭終端用の `end_arena`）を 2 回目のネイティブ TrueType ロード時にまとめて確保する。以降の検索・格納・衝突上書きでは一切ヒープ確保を行わない。

リングアリーナでは単調増加する累積書き込み位置 `pt_head` と `end_head` を保持する。エントリの有効性は `head - entry_offset <= ARENA_CAP` で判定し、リングが一周して上書きされたデータを誤って読まないようにする。スロット表の合計保持容量（メタデータ配列、アリーナ 3 本、制御構造体全体）は常に 4 MiB（4,194,304 バイト）以下に収め、1 スロットの上限（点配列（幻の点 4 個を含む）、タグ配列、輪郭終端配列、および `SlotEntry` 56 バイトの合計）も 4,096 バイトに制限する。これらを超えるグリフおよび領域確保の失敗時は、格納せず従来の `load_glyf` 経路へ戻す。

### 3. `Outlines` への 1 ワード遅延参照とホットパス分離

`Outlines` に追加する `NativeHintedSlotCache` は、タグ付き `AtomicPtr<NativeHintedCache>` 1 本（64 ビット環境で 8 バイト）のみで構成する。値の意味は `0` が未ロード、`1`（`ptr::without_provenance_mut(1)`）が 1 回目のネイティブ TrueType ロード済み・テーブル未確保、それ以外が `Arc::into_raw` による所有ポインタとする。

この構成により、`Outlines` 本体のサイズ増加を最小の 1 ワードに抑え、非ヒントの `load` / `draw` 経路および `Outlines::new` での確保と分岐コストを最小化する。テーブル確保処理とドロップ処理は `#[cold]` な補助関数へ分離し、インライン展開された呼び出し側のコード膨張を防ぐ。

本 ADR は `crates/sofel-outline/src/tt_prepared.rs` における `unsafe` の許可範囲（[root ADR 0003](0003-forbid-unsafe-code.md)、[root ADR 0169](0169-limited-unsafe-for-explicit-simd.md)）を、[root ADR 0144](0144-cache-native-truetype-size-preparation.md) のサイズ準備の公開から、本 ADR の `AtomicPtr` による `Arc<NativeHintedCache>` 所有管理および `UnsafeCell` とスピンロックによる `Send` / `Sync` 実装まで広げる。あわせて `scripts/deps.txt` と `crates/sofel-outline/src/lib.rs` のコメントに本 ADR を追記する。

### 4. 文書の更新

[root ADR 0366](0366-experiment-native-hinted-slot-retention.md) のステータスを `rejected` に更新し、`docs/specifications.md` に不採用理由を記録する。実装時は、`docs/specifications/rendering.md` に本 ADR の完成スロット保持の仕様を追記する。

## 実装しないこと

- 公開 API（`Outlines` および C ABI）のシグネチャ変更。
- VARC、CFF、CFF2、自動ヒンティング、非ヒントロード、`Scratch::oblique_slot` / `slant_slot` の結果のキャッシュ。
- エラー結果（`InvalidGlyphIndex` や `InvalidOutline` 等）のキャッシュ。
- 異なる `Location` 間でのキャッシュ共有（`with_location` は空の `NativeHintedSlotCache` を作る）。

## 型とデータ構造

```rust
// crates/sofel-outline/src/tt_prepared.rs

pub(super) const NATIVE_BUCKETS: usize = 4096;
pub(super) const NATIVE_WAYS: usize = 4;
pub(super) const NATIVE_SLOTS: usize = NATIVE_BUCKETS * NATIVE_WAYS; // 16,384
pub(super) const PT_ARENA_CAP: usize = 332_000;
pub(super) const END_ARENA_CAP: usize = 100_000;
pub(super) const NATIVE_SLOT_MAX_BYTES: usize = 4096;
pub(super) const NATIVE_CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct NativeHintedSlotCache {
    // null = 0 (unseen), 1 = seen first native load, > 1 = Arc::into_raw(Arc<NativeHintedCache>)
    state: AtomicPtr<NativeHintedCache>,
}

#[derive(Clone, Copy)]
struct SlotEntry {
    key: u64,        // glyph (32) | ppem (16) | target (8) | version (8)
    pt_offset: u64,  // u64::MAX = empty
    end_offset: u64,
    cbox: CBox,
    advance: i32,
    n_points: u16,   // excludes the 4 phantom points stored right after
    n_contours: u16,
    overlap: bool,
}

struct CacheInner {
    buckets: Box<[[SlotEntry; NATIVE_WAYS]]>,
    pt_arena: Box<[Point]>, // length PT_ARENA_CAP; stores points + 4 phantoms
    tag_arena: Box<[u8]>,   // length PT_ARENA_CAP
    end_arena: Box<[u16]>,  // length END_ARENA_CAP
    pt_head: u64,
    end_head: u64,
}
```

容量の合計は、`NativeHintedCache` 本体 88 バイト、メタデータ `16,384 * 56 = 917,504` バイト、`pt_arena` `332,000 * 8 = 2,656,000` バイト、`tag_arena` `332,000` バイト、`end_arena` `100,000 * 2 = 200,000` バイトの計 `4,105,592` バイト（約 3.915 MiB）であり、`NATIVE_CACHE_MAX_BYTES`（4,194,304 バイト）より約 86.6 KiB の余裕を持つ。
`Outlines` のサイズ増加は `NativeHintedSlotCache` の 1 ワード（64 ビット環境で 8 バイト）のみである。

## 不変条件

- I1: 任意の `glyf` フォント、位置、`glyph`、`ppem`、`HintTarget`、VM 版で、キャッシュヒット時の `points`、`point_tags`、`contour_ends`、`phantoms`、`OutlineInfo`、`advance` はキャッシュを使わない新規ロードの結果と全ビット一致する。
- I2: 各 `Outlines` における 1 回目のネイティブ TrueType ロード（非ヒントロード、VARC、および CFF/CFF2 を除いた初回）はスロット表を確保せず、2 回目以降のネイティブロードで初めてスロット表を確保し、ウォームアップ後の反復ロードおよび衝突上書き時はヒープ確保を 0 回・0 バイトに保つ。
- I3: 同じ `Outlines` 上で `HintTarget`（例: `Normal` から `Light`）、`ppem`、または VM 版を切り替えても異なるキーのエントリへ誤ヒットせず、異なるターゲット同士の衝突は既存スロットを上書きして後続の 2 回目以降のロードをすべてヒットさせる。
- I4: スロット数（16,384）、1 スロット当たりのデータ長（点配列（幻の点 4 個を含む）、タグ配列、輪郭終端配列、`SlotEntry` 56 バイトの合計が 4,096 バイト以下）、およびキャッシュ全体の合計保持量（4,194,304 バイト）は常に上限を超えず、リングアリーナで上書きされた過去エントリは検索時に無効と判定されて返されない。
- I5: 1 スロット上限超過、領域確保失敗、VARC 対象グリフ、CFF/CFF2 フォント、エラー終了は、キャッシュへの登録や誤ヒットを起こさず従来経路と同じ結果およびエラーを返す。`Outlines::with_location` による位置変更は元のキャッシュを引き継がず空キャッシュで開始し、他位置への登録や誤ヒットを起こさない。
- I6: `Outlines::clone` は公開済みのスロット表を共有し、`Scratch::oblique_slot` / `slant_slot` による作業配列の書き換え後も元の保存値を破損しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空グリフ（0 点・0 輪郭） | 初回は未確保、2 回目で保持し 3 回目以降で同一結果を返す | I1, I2 |
| `Normal` ロード後に同じ `Outlines` で `Light` を 2 回ロード | 1 回目の `Light` は非ヒットかつ格納、2 回目の `Light` は VM 準備・実行を省きヒットする | I1, I3 |
| 同一バケットへ 5 個目の別キーを格納（4-way 超過） | 最古のスロットを上書きし、5 個目が後続ロードでヒットし、ヒープ確保は 0 | I2, I3, I4 |
| リングアリーナ容量（332,000 点）を超える連続格納 | 過去エントリが無効化され、再参照時にミスして再計算された正しい値を返す | I1, I4 |
| 1 スロット上限 4,096 バイトを超えるグリフ（例: 500 点） | 格納せずフォールバックし、新鮮な `Outlines` と同一結果を返す | I1, I4, I5 |
| `Scratch::oblique_slot` 実行後の再ロード | 変形前のヒント済み輪郭をそのまま復元する | I1, I6 |
| `Outlines::clone` と `Outlines::with_location` | `clone` はキャッシュ共有、`with_location` は空キャッシュで独立結果を返す | I1, I5, I6 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-outline` を含む既存テスト（`adr0250_i3`、`adr0403`、`adr0405`、`tt_hint` 等）が `SOFEL_REQUIRE_TESTDATA=1` で全件通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-outline --all-targets -- -D warnings`、`cargo +1.99 check -p sofel-outline --target wasm32-unknown-unknown`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sh scripts/ci/count-test-skips.sh`（出力 `0`）がすべて通る。
- A3: `adr-guard check-status`、`adr-guard check-numbers`、`adr-guard links`、`adr-guard check-range --allow-status origin/main HEAD` が通る。
- A4: `origin/main`（`866e33f5`、fat LTO、`SOFEL_PAIRED_MS=250`）との比較計測で、`native hint 16px normal` の高速化を維持した上で、同一 `Outlines` 上の `native hint 16px light` が悪化せず高速化され、かつ非ヒント `load 12px / 24px` の悪化を抑えていることを確認し記録する。

## テスト設計

- I1, I3, I5, I6: `crates/sofel-outline/tests/adr0422.rs` に、`adr0422_i1_i3_i5_i6_key_isolation_clone_location_oblique_and_fallbacks` および `adr0422_i1_i5_cff_and_varc_do_not_mis_hit` を実装する。特に同一 `Outlines` 上で `Normal` ロード後に `Light` を 2 周ロードし、2 周目の `Light` で VM 準備・実行なしでヒットし結果が一致することを確かめる。
- I2, I3, I4: `crates/sofel-outline/src/lib.rs` および `crates/sofel-outline/src/tt_prepared.rs` の単体テストとして、`adr0422_i2_first_load_skips_alloc_and_normal_to_light_hits`（`NATIVE_PREPARATIONS` と `NATIVE_SLOT_HITS` の計数）、`adr0422_i3_i4_collision_evicts_oldest_and_ring_wrap_invalidates`（4-way 衝突上書き、リング周回無効化、1 スロット上限超過、OOM フォールバック）、`adr0422_i2_i4_cache_budget_and_outlines_size_delta`（合計 `<= 4 MiB` および `NativeHintedSlotCache` が 1 ワードであることの検証）を実装する。
- I2（ゼロ確保）: 既存の `crates/sofel-outline/tests/adr0250_allocation.rs` の `adr0250_i3_warm_tt_hint_allocates_zero_bytes` がそのまま通ることを確かめる。
- 実装前に対象テストを先に追加して失敗（未コンパイル／未実装状態）を確認してから実装する。

## トレードオフ

- 2 回目のネイティブロード時点で約 3.915 MiB の固定キャッシュ領域を一括確保するため、2 回目しか使わない場合でも約 3.915 MiB を確保する。代わりに、衝突上書き時のヒープ再確保が一切起きず、`adr0250_i3` のゼロ確保保証と固定上限 `<= 4 MiB` を簡潔に満たす。
- 共有キャッシュの排他制御に `AtomicBool` ベースのスピンロックを用いる。コピー処理は数百バイトから最大 4 KiB であり、ロック保持中に他ロックや確保を伴うコールバックを呼ばないためデッドロックは起きないが、極めて多数のスレッドから同一テーブルへ高頻度で同時アクセスする場合はロック待ちが生じる。
- `NativeHintedSlotCache` はポインタ 1 本に状態フラグを埋め込むため `tt_prepared.rs` 内の `unsafe` ブロックが増えるが、安全性は同モジュール内の不変条件とユニットテストで局所的に検証できる。

## 参考文献

- [root ADR 0144](0144-cache-native-truetype-size-preparation.md)
- [root ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md)
- [root ADR 0363](0363-experiment-native-geometry-lazy-first-use.md)
- [root ADR 0366](0366-experiment-native-hinted-slot-retention.md)
- [root ADR 0403](0403-skip-hint-setup-and-flatten-truetype-calls.md)
