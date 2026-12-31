# ADR 0442: 自動ヒンティング完成スロットの差分圧縮と 8-way 化で 4 MiB 予算内に CJK コーパスを収容する

Status: accepted-pending

## 文脈

Wave 4 の `fat` LTO ペア計測（`origin/main` `faf265cb` の `docs/benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md`）において、`autohint` 18 項目のうち 16 項目は [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) により FreeType 比 `0.010`〜`0.072` へ達した一方、`SourceHanSans-Regular_subset` の `autohint 16px light`（`0.642`）と `autohint 16px normal`（`0.637`）の 2 項目が目標の `0.50` 以下に残った。

この原因は、`SourceHanSans-Regular_subset` の全字形が [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) の `AutoHintSlotCache` から溢れ、反復ロードのたびにキャッシュミスを起こしていることである。
本 ADR は、`AUTOHINT_CACHE_MAX_BYTES`（`4,194,304` バイト、4 MiB）のメモリ予算と `Outlines` の 1 ワード遅延参照を維持し、既存の `unsafe` 境界を広げないまま、自動ヒンティング完成スロットの内部表現を差分圧縮と 8-way バケットへ改め、同コーパスの全字形を 4 MiB 以内に収容して FreeType 比 `0.50` 以下を達成する方針を決める。

## 調査した事項

`origin/main`（`f9e3682d`）上で `SourceHanSans-Regular_subset.otf` の 16 px（`Normal` および `Light`）全字形出力と `AutoHintSlotCache`（`crates/sofel-outline/src/tt_prepared.rs`）を計測し、次の四つの事実を確認した。

第一に、`SourceHanSans-Regular_subset.otf` は `10,452` 字形（空でない字形 `10,448`、エラー `0`）、合計 `952,948` 点、`59,863` 輪郭を持ち、1 字形あたりの最大点数は `276`、最大輪郭数は `20`、単一輪郭の最大長は `188` 点である。
[ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) の `AutoHintedCache` は `Point`（8 バイト）、タグ（1 バイト）、輪郭終端 `u16`（2 バイト）を非圧縮で保持し、`AUTOHINT_PT_ARENA_CAP = 332,000` 点しか持たないため、`952,948` 点の 1 周分で約 2.87 回リングが周回し、次の周回では全字形がミスする。

第二に、スロット配列の容量と衝突率である。
`10,452` 個のキーを `4,096` バケットへ一様写像すると 1 バケットあたりの平均要素数は約 `2.55`（`λ = 10452 / 4096 = 2.5518`）となり、4-way バケットでは約 11.5% のバケットが 5 個以上のキーを受けて毎周回スラッシングを起こす。
同じ `4,096` バケットで 8-way（計 `32,768` スロット）にすれば、5 個以上の衝突をすべて吸収でき、9 個以上が同じバケットに入るポアソン確率 `P(X >= 9)` は約 `0.13%` へ下がる。

第三に、出力点の座標分布とメタデータ削減の余地である。
`autofit::hint`（`crates/sofel-outline/src/autofit/mod.rs:1345-1366`）は出力点列の書戻し時に `cbox` を求め、`scratch.tags` を `0`、`1`、`2` に正規化している。
そのため、ヒット時の点復号ループで `cbox` を同時に計算すれば `AutoHintSlotEntry` から `cbox: CBox`（16 バイト）を省ける。
さらに、輪郭終端を各点のフラグ 1 ビットで表せば `end_arena`（`200,000` バイト）と `end_offset: u64`（8 バイト）を省け、連続する点の座標差分 `(dx, dy)` を軸ごとに `0`（0 バイト）、`i8`（1 バイト）、`i16`（2 バイト）、`i32`（4 バイト）で可変長符号化すると、`SourceHanSans-Regular_subset` の全 `952,948` 点と `59,863` 輪郭終端の総ペイロード長は `Normal` で `2,793,815` バイト、`Light` で `2,794,038` バイトに収まる。

第四に、`AutoHintSlotEntry` の構造サイズである。
`config_tag: u64`（8 バイト）、`payload_offset: u64`（8 バイト）、`glyph: u32`（4 バイト）、`advance: i32`（4 バイト）、`ppem: u16`（2 バイト）、`n_points: u16`（2 バイト）、`n_contours: u16`（2 バイト）、および `payload_len - 1`（12 ビット）、`target`（3 ビット）、`overlap`（1 ビット）を詰めた `packed: u16`（2 バイト）で構成すると、パディングなしの 32 バイトに収まる。
これにより `4,096 × 8 = 32,768` スロット（`1,048,576` バイト）と `3,120,000` バイトのリングアリーナ、`AutoHintedCache` 本体（48 バイト）の合計が `4,168,624` バイトとなり、既存の 4 MiB 上限（`4,194,304` バイト）を超えずに全字形を収容できる。

## 実装すること

### 1. 32 バイトのエントリと 4,096 × 8-way の共有キャッシュ構造

`crates/sofel-outline/src/tt_prepared.rs` にある `AutoHintSlotCache` の実体型 `AutoHintedCache` を、共有 `RingSlotCache<AutoHintSlotEntry>` から専用の `AutoHintRingCache` へ分離する（ネイティブ TrueType 側の `NativeHintedCache` は変更しない）。
`AutoHintedCache` は既存の `SlotCacheTable` トレイトを実装し、`LazySlotCache<AutoHintedCache>` をそのまま使い回すことで `Outlines` への 1 ワード（8 バイト）参照、`null`／`1`／`Arc::into_raw` の状態符号化、および `unsafe` 境界を変えない。

バケット数は `AUTOHINT_BUCKETS = 4096`、ウェイ数は `AUTOHINT_WAYS = 8`（計 `AUTOHINT_SLOTS = 32,768` スロット）、バイトリングアリーナの容量は `AUTOHINT_PAYLOAD_ARENA_CAP = 3,120,000` バイト、`AUTOHINT_SLOT_MAX_BYTES = 4096`、`AUTOHINT_CACHE_MAX_BYTES = 4 * 1024 * 1024`（`4,194,304` バイト）とする。
格納時の上書き優先順は [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) と同じく、(1) 同一キーの既存スロット、(2) 未使用または `payload_head - entry.payload_offset > AUTOHINT_PAYLOAD_ARENA_CAP` で期限切れとなったスロット、(3) 最も古い `payload_offset` を持つ生存スロットとする。

### 2. 差分バイト符号化とヒット時の `cbox` 再計算

格納時は `spinlock` を取得する前に、スタック上の固定配列 `[u8; AUTOHINT_MAX_PAYLOAD]`（`AUTOHINT_MAX_PAYLOAD = AUTOHINT_SLOT_MAX_BYTES - size_of::<AutoHintSlotEntry>() = 4064` バイト）へ点列を符号化する。
`points.len() != tags.len()` の場合、`tag > 3` を含む場合、点数が `0` なのに `ends` が空でない場合、点数が `1` 以上なのに `ends` が空、狭義単調増加でない、または末尾が `points.len() - 1` でない場合、あるいは符号化長が `AUTOHINT_MAX_PAYLOAD` を超える場合は格納せずにそのまま戻る。

各点 `i` は原点 `(0, 0)` からの累積座標に対して `dx = p.x.wrapping_sub(prev_x)` と `dy = p.y.wrapping_sub(prev_y)` を計算し、次の 1 バイトフラグに続けてリトルエンディアンの差分バイト列（0、1、2、または 4 バイト）を出力する。

- ビット `0..=1`: `tag & 3`（2 ビット、`0..=3` を無損失で保持）
- ビット `2`: `is_end`（`i` が `ends` に含まれる輪郭終端点なら `1`、それ以外は `0`）
- ビット `3..=4`: `dx_kind`（`0` = `dx == 0` で 0 バイト、`1` = `i8` で 1 バイト、`2` = `i16` で 2 バイト、`3` = `i32` で 4 バイト）
- ビット `5..=6`: `dy_kind`（`dx_kind` と同じ 4 通り）
- ビット `7`: 予約 `0`

点数が `0` のエントリはリングアリーナを `0` バイト消費し、有効期限判定だけ `payload_offset` で受ける。
ヒット時は `Scratch::restore_autohint_compact` で `scratch.clear()` の後に `points` と `tags` を確保して初期化し、`ends` を予約したうえで差分復号と `cbox`（`x_min`、`y_min`、`x_max`、`y_max`）計算を 1 パスで行い、点数が `0` のときは `CBox::default()` を返す。
あわせて `docs/specifications/rendering.md` の自動ヒンティング完成スロット保持の記述、`crates/sofel-outline/src/lib.rs` の関連コメント、および `scripts/deps.txt` のコメントを更新する。

## 実装しないこと

- `AUTOHINT_CACHE_MAX_BYTES`（`4,194,304` バイト）の引き上げ、および `docs/budgets.md` への新規追加や変更。
- `NativeHintedSlotCache`（[ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md)）のデータ構造や容量の変更。
- `crates/sofel-outline/src/autofit/` のヒント計算ロジック、丸め、または公開 API（`Outlines`、`AutoHintCache`、`HintProperties`、C ABI）の変更。
- `crates/sofel-read/src/glyf/`、`crates/sofel-read/src/gvar/`、`crates/sofel-outline/src/glyf.rs`、`crates/sofel-subset/`、`crates/sofel-shape/`、`crates/sofel-raster/`、`crates/sofel-glyph-render/`、および `crates/sofel-color/` の変更。

## 型とデータ構造

```rust
// crates/sofel-outline/src/tt_prepared.rs

pub(super) const AUTOHINT_BUCKETS: usize = 4096;
pub(super) const AUTOHINT_WAYS: usize = 8;
pub(super) const AUTOHINT_SLOTS: usize = AUTOHINT_BUCKETS * AUTOHINT_WAYS; // 32,768
pub(super) const AUTOHINT_PAYLOAD_ARENA_CAP: usize = 3_120_000;
pub(super) const AUTOHINT_SLOT_MAX_BYTES: usize = 4096;
pub(super) const AUTOHINT_MAX_PAYLOAD: usize =
    AUTOHINT_SLOT_MAX_BYTES - core::mem::size_of::<AutoHintSlotEntry>(); // 4,064
pub(super) const AUTOHINT_CACHE_MAX_BYTES: usize = 4 * 1024 * 1024; // 4,194,304

#[derive(Clone, Copy)]
pub(super) struct AutoHintSlotEntry {
    config_tag: u64,
    payload_offset: u64, // u64::MAX = empty
    glyph: u32,
    advance: i32,
    ppem: u16,
    n_points: u16,
    n_contours: u16,
    // bits 0..12: payload_len - 1 (when n_points > 0), bits 12..15: target (0..=4), bit 15: overlap
    packed: u16,
}

struct AutoHintCacheInner {
    buckets: Box<[[AutoHintSlotEntry; AUTOHINT_WAYS]]>,
    payload_arena: Box<[u8]>,
    payload_head: u64,
}

pub(super) struct AutoHintRingCache {
    locked: AtomicBool,
    inner: UnsafeCell<AutoHintCacheInner>,
}

pub(super) type AutoHintedCache = AutoHintRingCache;
```

合計保持容量は `AutoHintedCache` 本体が 48 バイト（64 ビット環境）、メタデータ配列が `32,768 * 32 = 1,048,576` バイト、および `payload_arena` が `3,120,000` バイトであり、`Arc` の 16 バイト制御ブロックを除いた合計が `4,168,624` バイト、`Arc` 制御ブロックを含めても `4,168,640` バイト（約 3.976 MiB）となって `AUTOHINT_CACHE_MAX_BYTES`（`4,194,304` バイト）より `25,664` バイトの余裕を持つ。

## 不変条件

- I1: 圧縮符号化と `restore_autohint_compact` の復号および `cbox` 再計算は、任意の `i32` 座標（`i32::MIN` と `i32::MAX` を跨ぐ wrapping 差分を含む）、`0..=3` のタグ、および有効な輪郭終端列に対して `points`、`point_tags`、`contour_ends`、`OutlineInfo`（`overlap` と `cbox`）、および `advance` を全ビット一致で復元する。
- I2: `AutoHintedCache` の 1 回あたりの最大確保容量は `4,194,304` バイト以下（`AutoHintSlotEntry` 32 バイト、32,768 スロット、3,120,000 バイトアリーナ）、1 スロット上限は `4,096` バイト以下（エントリ 32 バイト + ペイロード最大 `4,064` バイト）であり、ウォームアップ後のロードおよび 8-way 衝突上書きではヒープ確保を 0 回、0 バイトに保つ。
- I3: 同一バケットへの 9 個目の別キー格納では最古の `payload_offset` を持つスロットを上書きし、`payload_arena` の周回により上書きされた古いエントリ（0 点エントリを含む）は検索時に無効と判定して返さず、`Outlines::clone`、`with_location`、`AutoHintShapingData` シリアル識別、tricky/VARC/非対応形式/エラーのバイパスは [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) と同じ動作を保つ。
- I4: 非正規入力（`points.len() != tags.len()`、`tag > 3`、`points.is_empty() != ends.is_empty()`、非単調または末尾不一致の `ends`、4,064 バイト超過、OOM 模擬）はパニックや破損を起こさず格納を見送り、従来計算へフォールバックする。
- I5: `SourceHanSans-Regular_subset.otf`（10,452 字形、16 px `Normal` および `Light`）の連続全字形ロード後、キャッシュは 4 MiB 上限内で 10,000 件以上の有効エントリを保持し、2 周目のヒット率は 98% 以上であり、全字形の出力が新規 `Outlines` と全ビット一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空グリフ（0 点かつ 0 輪郭） | 0 バイトのペイロードとして登録と復元を行い、3,120,000 バイト周回後は無効化される | I1, I2, I3 |
| 差分が `0`、`±127`、`±128`、`±32767`、`±32768`、`i32::MIN..=i32::MAX` を跨ぐ点列と `tag` `0..=3`、複数輪郭 | 符号化後の復号で全座標、タグ、輪郭終端、および `cbox` が完全一致する | I1 |
| 同一バケットへ 9 個目の別キーを格納（8-way 超過） | 最古エントリを上書きし、9 個目が後続ロードでヒットし、ヒープ確保は 0 | I2, I3 |
| 非単調 `ends`、末尾不一致 `ends`、`tag = 4`、4,064 バイト超過、`try_new(true)`、OOM | 格納せず安全に無視し、次回検索はミスしてフォールバックする | I2, I4 |
| `SourceHanSans-Regular_subset.otf`（16 px `Normal` / `Light` 全 10,452 字形を 2 周） | 4 MiB 予算内で 10,000 件以上を保持し、2 周目ヒット率 >= 98%、全字形が新規ロードと一致する | I1, I2, I5 |

## 受けいれ条件

- A1: 「テスト設計」の試験、既存の `adr0428` と `adr0423` のテスト、および `sofel-outline` の既存テストが `SOFEL_REQUIRE_TESTDATA=1` で全件通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-outline -p sofel-bench --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の 4 検査（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通る。
- A3: `poc/hb-ft-2x` の計測構成（fat LTO）で `sofel-bench --once`（特に全 `autohint` 項目）が終了コード 0 で通り、FreeType 2.15.0 との同値性を満たす。
- A4: `f9e3682d` と比較した `fat` LTO ペア計測（2 パス平均、`SOFEL_PAIRED_MS=250`、`adr0442-autohint.tsv`）で、`autohint` 全 `18/18` 項目が FreeType 比 `0.50` 以下（最大 `0.128`）を満たし、`SourceHanSans-Regular_subset` の `autohint 16px normal` がサイクル比 `0.636 -> 0.036`（命令比 `0.624 -> 0.0381`）、`autohint 16px light` がサイクル比 `0.634 -> 0.037`（命令比 `0.624 -> 0.0373`）へ改善することを確認し記録する。

## テスト設計

- I1, I2, I3, I4: `crates/sofel-outline/src/tt_prepared.rs` に次の単体テストを追加する。
  - `adr0442_i2_compact_autohint_cache_budget`: `AutoHintSlotEntry` が 32 バイト、`AutoHintedCache` 本体が 48 バイト以下、`AUTOHINT_SLOTS == 32_768`、`Arc` 制御ブロックを除く合計確保量 `4,168,624` バイトが `AUTOHINT_CACHE_MAX_BYTES`（`4,194,304` バイト）以下（`Arc` 16 バイトを含めても `4,168,640` バイトで `25,664` バイトの余裕）、および `AutoHintSlotCache` が 1 ワードであることを静的かつ動的に検証する。
  - `adr0442_i1_i4_compact_delta_roundtrip_and_invalid_inputs`: 0 点、`i8`/`i16`/`i32` 境界と `i32::MIN`–`i32::MAX` 間の wrapping 差分、`tag` `0..=3`、複数輪郭の完全往復一致、ならびに非正規 `ends`、`tag > 3`、`points.len() != tags.len()`、4,064 バイト超過、および 0 点非空 `ends` が格納拒否されることを検証する。
  - `adr0442_i2_i3_eight_way_eviction_and_ring_wrap`: 同一バケットの 9 個目格納による最古上書き、0 点エントリのリング周回無効化、および OOM 模擬時の安全フォールバックを検証する。
- I1, I5: `crates/sofel-outline/tests/adr0442.rs:29-86` の `adr0442_i1_i5_source_han_sans_retention_and_parity` が `SourceHanSans-Regular_subset.otf` の 16 px `Normal` および `Light` 全 `10,452` 字形を 2 周させ、新規 `Outlines` に対する全字形の全ビット一致を検証する。あわせて `crates/sofel-outline/src/lib.rs:3207-3259` の `adr0442_i5_source_han_sans_hit_rate_and_retention` が 4 MiB 予算内での有効エントリ保持数（`live_entries >= 10_000`）および 2 周目のキャッシュヒット率（`>= 98%`）を検証する。
- I2: 既存の `crates/sofel-outline/tests/adr0428_allocation.rs`（`adr0428_i2_warm_autohint_allocates_zero_bytes`）、`crates/sofel-outline/tests/adr0428.rs`（`adr0428_i1_i3_i5_i6_...`）、および `crates/sofel-outline/src/lib.rs`（`adr0428_i2_...`）を引き続き実行し、既存のゼロ確保とキー分離およびバイパスの不変条件が保たれることを確かめる。

## トレードオフ

- 1 スロットあたりのペイロード上限は `4,064` バイト（エントリ 32 バイトと合わせて `4,096` バイト）であるため、3 バイト以下の点列では約 1,354〜4,064 点（平均 2 バイトで約 2,032 点）までキャッシュ可能となる一方、座標差分がすべて `i32` となる極端な字形では約 451 点（1 点 9 バイト）で上限に達し従来計算へ戻る。
- ヒット時に固定長 `memcpy` の代わりに差分復号と `cbox` 計算を 1 パスで実行するため、小規模で既に高速な 16 項目では命令数とサイクル数が増え、18 項目の幾何平均はサイクル比 `0.0417 -> 0.0624`（命令比 `0.0398 -> 0.0659`）へ移動する。このトレードオフを受け入れたうえで、`Roboto-Regular`（`light` で `0.128`）、`Comfortaa-Regular-new`（`light` で `0.118`）、および `RobotoFlex-Variable`（`light` で `0.113`）を含む全 18 項目が目標の `0.50` 以下に十分な余裕を持って収まり、巨大 CJK コーパスを 4 MiB 上限内に収容できる。
- `SourceHanSans-Regular_subset` よりもさらに多い数万字形（例: 65,535 字形のフル CJK フォント）を一括で走査する場合は再びリングが周回し従来計算へ戻る。

## 参考文献

- [ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md)
- [ADR 0423](0423-streamline-autofit-contour-walks-and-loops.md)
- [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md)
