# ADR 0250: tt_hint の作業領域再利用と AutoHintCache の共有経路拡大

Status: accepted-pending {"depends":["docs/adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md"]}

## 文脈

アウトライン読み込み時のヒンティング経路では、TrueType バイトコード実行器（`tt_hint`）と自動ヒンタ（`autofit`）の両方に回避可能な大きな確保コストが残っている（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度8）。

TrueType ネイティブヒンティング（`hint_other/tt_hint_warm_16px/roboto`、サイズ準備キャッシュ済みおよび `3,359` グリフ）では、依然として `29,847` 回、および `16.95 MB`（`robotoflex_wght500` の `947` グリフでも `16,652` 回、および `5.63 MB`）のヒープ確保が発生している。
その `93.2%`（`15.80 MB`）は `tt_hint::hint_outline`（[tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs#L721-L747)）における `Vec<HintPoint>` の毎グリフ確保と成長に由来し、加えて `run_glyph`（`L926`、`L954`）が `self.clone()`（`storage`、`cvt`、`points[0..2]`、`contour_ends` 等を複製）と `contour_ends.to_vec()` および VM 実行スタック `Vec` をグリフごとに再確保し、`lib.rs:1546-1549` も `contour_ends` を `Vec` へ収集している。

一方の自動ヒンティングでは、呼び出し側が `AutoHintCache` を保持する経路（`hint_other/autofit_warm_16px_normal/roboto`）は `3,359` グリフで `291` 回、および `251.7 KB`（`37.74 µs/glyph`）と非常に軽いのに対し、キャッシュを渡さない `Outlines::load_with_hint`（[lib.rs](../../crates/sofel-outline/src/lib.rs#L889-L894)）経由の `autofit_uncached_100g_16px/roboto` はわずか `100` グリフで `6,798` 回、および `6.63 MB`、`198.35 ms`（`1,983.54 µs/glyph` と約 `52.6` 倍差）を消費している。
`AutoHintCache::new` の初期構築コスト（`roboto` で `304 µs`、および `sourcehansans` で `864 µs`）も毎回繰り返されるため、テキスト描画や文字レンダラなどの高水準呼び出し側で `AutoHintCache` を受け渡せる経路やキャッシュ作成自体の冗長な確保の削減が求められている。

本 ADR は、`sofel_outline::Scratch` に `tt_hint` の作業領域を統合してグリフ単位の `clone()` と `Vec` 確保をゼロにし、あわせて `AutoHintCache` の共有経路を `sofel-glyph-render` 側へ広げる方針を定める。

## 調査した事項

対象としたコードの構造は次のとおりである。

- `crates/sofel-outline/src/tt_hint.rs`:
  - `Interpreter`（`L581-L618`）は [ADR 0144](0144-cache-native-truetype-size-preparation.md) により FDEF/IDEF の本体 `Arc<Bodies>` を共有しているものの、`run_glyph`（`L919-L964`）が毎グリフ `self.clone()` を呼ぶため `storage: Vec<i32>`、`cvt: Vec<i32>`、トワイライトゾーン `points[0..2]`、`contour_ends: Vec<u16>`、およびローカル定義マップが毎回新しくヒープ確保される。
  - `hint_outline`（`L721-L747`）と `hint_composite`（`L696-L718`）が毎回 `Vec<HintPoint>` を新規作成している。
  - `execute_glyph`（`L897-L915`）と内部実行ループが毎回 `stack: Vec<i32>` を確保している。
- `crates/sofel-outline/src/lib.rs`:
  - `Scratch`（`L246-L274`）は呼び出し側がグリフ間で使い回す公開の作業領域であり（[ADR 0171](0171-reuse-unscaled-load-work-area.md)）、既に `points`、`gvar` 等を保持する。
  - `load_simple`（`L1546-L1549`）や `load_composite` が輪郭終了点インデックスを `Vec` へ収集して `tt_hint` へ渡している。
  - `load_with_hint_properties`（`L889-L894`）は `HintMode::Auto` のとき毎回 `AutoHintCache::new(self)` を作って破棄している（[ADR 0172](0172-autohint-cache-for-property-loads.md) の契約により呼び出しを跨いで `Outlines` 内に暗黙保存はしない）。
- `crates/sofel-outline/src/autofit/mod.rs` および `crates/sofel-glyph-render/src/text.rs`:
  - [ADR 0172](0172-autohint-cache-for-property-loads.md) に従い `load_with_hint` 自体の無状態契約は維持しつつも、複数の文字を並べて描画する `sofel-glyph-render` のテキストやフェイス描画 API や利用側ループで `AutoHintCache` を明示的に引き継げる設計が必要である。

## 実装すること

### 1. `sofel_outline::Scratch` 内への `tt_hint::Work` 統合

`crates/sofel-outline/src/tt_hint.rs` に、1 グリフのネイティブヒンティング実行に必要な可変状態だけを切り出した構造体 `tt_hint::Work`（`points: Vec<HintPoint>`、`contour_ends: Vec<u16>`、`stack: Vec<i32>`、`storage: Vec<i32>`、`cvt: Vec<i32>`、`twilight`、`local_defs` 等）を導入し、その実体を `sofel_outline::Scratch` 内に保持する。

`Interpreter::execute_glyph_with_work` および `hint_outline_with_work` / `hint_composite_with_work` は不変の共有準備状態 `&Interpreter` を読み取るだけにし、`self.clone()` を完全に廃止する。
グリフごとに `work.storage` と `work.cvt` へ共有準備値からの `copy_from_slice`（要素数が増えていれば `resize` と 通常は上書きコピーのみ）を行い、`points`、`contour_ends`、`stack` は `clear()` で既存容量を再利用する。
また `lib.rs` の `load_simple` / `load_composite` でも一時 `Vec<u16>` を作らず `scratch` 側の作業スライスへ直接書き出す。
準備済みの共有関数定義 `Definitions::shared` は既に `Arc` 経由の不変参照であるため（`tt_hint.rs:19-83`）、グリフプログラムが新しく関数を上書き定義しない通常のフォントでは `BTreeMap` の複製も一切起きない。

### 2. `AutoHintCache::new` の作業削減と高水準 `AutoHintCache` 共有経路

第一に、`AutoHintCache::new`（[autofit/mod.rs](../../crates/sofel-outline/src/autofit/mod.rs)）内の `compute_style_coverage` 構築において、`cmap` 走査および `glyph_styles` と初期メトリクス生成時の一時確保を最小化し、冷起動時の `304〜864 µs` の負担を抑える。

第二に、`crates/sofel-glyph-render/src/text.rs` 等で文字列または複数グリフを `HintMode::Auto` 相当で連続描画する経路（[ADR 0244](0244-zero-copy-container-shaping-table-and-text-work-reuse.md) で追加する `_with` 系テキスト描画関数やフェイス描画補助）で、同一 `Outlines` に対する `AutoHintCache` を構築してその文字列内の全グリフ間で使い回すか、呼び出し側から `&mut AutoHintCache` を受け取れるようにする。
`Outlines::load_with_hint` 単体については [ADR 0172](0172-autohint-cache-for-property-loads.md) の契約（`ADR 0003` に基づき `Outlines` へ隠れた可変状態を残さない）を保ちつつ、既存の推奨案内どおりバッチ処理側が `AutoHintCache` と `load_auto_hinted` を使える出口を整える。

## 実装しないこと

- `Outlines` 構造体の中に `AutoHintCache` を内部可変性（Mutex や AtomicPtr）で隠し持ち、`load_with_hint` 単体呼び出し間で自動共有すること（[ADR 0003](0003-crate-layers.md) および [ADR 0172](0172-autohint-cache-for-property-loads.md) の不変条件と衝突する）。
- TrueType バイトコードの命令仕様（v35 / v40）、丸め規則、丸め補償、および自動ヒンタの輪郭計算結果そのものの変更。

## 不変条件

- I1: 単一の `Scratch` を引き回して異なるグリフ（空グリフ、複合グリフ、`IUP`、ゾーン操作、CVT 書換え、および `FDEF` 局所再定義を含む）を連続でネイティブヒンティングしたときの輪郭点座標、タグ、進行幅、およびエラーが、グリフごとに新しい `Scratch` と `self.clone()` で実行した結果とビット一致する。
- I2: あるグリフのバイトコードが `work.storage`、`work.cvt`、トワイライトゾーン、`local` 関数定義を書き換えた後に別のグリフを実行しても、直前の状態が次のグリフへ漏れ出さない（毎回共有準備値から再初期化される）。
- I3: 同一サイズと同一準備済みの `Interpreter` のもと、一度ピーク容量へ成長した同一 `Scratch` で以降のグリフ（同程度以下の複雑さ）を `load_truetype_v35_with_advance` / `load_truetype_v40` で読み込む際、`tt_hint` 起因のヒープ確保（`points`、`contour_ends`、`stack`、`storage`、`cvt` の再割り当て）が 0 回になる。
- I4: `sofel-glyph-render` で `AutoHintCache` を共有する複数文字や複数グリフの自動ヒンティング描画結果は、文字ごとに `load_with_hint(..., HintMode::Auto, ...)` を呼んだ場合とビット一致する。
- I5: `sofel-outline` は `#![no_std]`、許容範囲を [ADR 0144](0144-cache-native-truetype-size-preparation.md) と [ADR 0169](0169-limited-unsafe-for-explicit-simd.md) 内のまま（`tt_hint::Work` に新たな `unsafe` を増やさない）維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `CVT`/`Storage` を書き換えるグリフやローカル `FDEF` を定義するグリフの直後に別グリフをロード | 前グリフの変更が持ち越されず、単体ロード時と座標が完全一致する | I1, I2 |
| 単純グリフ、深い複合グリフ、最大点数のグリフを同一 `Scratch` で交互にロード | エラー境界を含め結果が一致し、ウォームアップ後の追加確保が 0 になる | I1, I3 |
| TrueType バイトコードで実行エラー（命令数上限や不正スタック）が起きた直後に別グリフをロード | `Work` が残留エラーを持たず、次の正常グリフが正常にロードされる | I1, I2 |
| 同じ文字列内で繰り返し現れる文字を含むテキストを `AutoHintCache` 共有経路で描画 | 各グリフ個別 `Auto` ロードと一致し、`AutoHintCache::new` が文字列当たり高々 1 回で済む | I4 |
| Roboto `3,359` グリフの `tt_hint_warm_16px` を単一 `Scratch` で実行 | `16.95 MB` / `29,847` 回確保のほとんどが消滅する | I1, I3 |

## 受けいれ条件

- A1: `cargo test -p sofel-outline -p sofel-glyph-render -p sofel-conformance` が全件通過すること（`tt_hint`、`tt_limits`、`autohint_cache`、`hint_properties`、`freetype` 輪郭およびヒンティング適合テストを含む）。
- A2: 計数アロケータを用いたテストで、`Scratch` ウォームアップ後の複数グリフ連続 `load_truetype_v35_with_advance` / `v40` 実行中のヒープ確保回数が 0 であることを検証すること。
- A3: `scripts/bench-compare.sh` の `native hint 16px normal` 項目および `autohint` 系で、確保量削減に伴う実行時間の改善が確認され、退行がないこと。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0250_i1_i2_reused_tt_hint_work_isolates_glyph_state`: `Storage`/`CVT`/トワイライト領域/ローカル `FDEF` を変更するバイトコード、複合グリフ、および命令エラーを起こすグリフを連続実行し、グリフ毎の独立実行と輪郭、進行幅、およびエラーが全一致することを検証する（`crates/sofel-outline/tests/tt_hint.rs`）。
- `adr0250_i3_warm_tt_hint_allocates_zero_bytes`: Roboto および RobotoFlex を使い、代表グリフ 1 周で `Scratch` をウォームアップした後に計数アロケータ下で全グリフを `load_truetype_v35_with_advance` / `v40` へ通したとき（グリフ本体にローカル `FDEF` がない限り）ヒープ確保が 0 であることを検証する（`crates/sofel-outline/tests/adr0131_allocation.rs` と同系の計測テスト）。
- `adr0250_i4_text_render_autohint_matches_per_glyph`: 自動ヒンティングを有効にした連続文字描画で、共有 `AutoHintCache` 経路の結果がグリフ毎 `load_with_hint` と一致し、`AutoHintCache::new` の再構築が起きないことを検証する（`crates/sofel-glyph-render/tests/text_image.rs`）。

## トレードオフ

`tt_hint::Work` を `sofel_outline::Scratch` に直接持たせると、`Scratch` の通常サイズおよびヒント済み負荷後の保持メモリが数 KB（フォントの CVT 長、ストレージ長、および最大点数分の配列容量）だけ増加する。
しかし `Scratch` 自体は呼び出し側が 1 本保持して全グリフで使い回す前提（[ADR 0171](0171-reuse-unscaled-load-work-area.md)）であり、数 KB の再利用容量で `16.95 MB` と 約 3 万回のヒープ操作をなくせる利点のほうが圧倒的に大きい。
また `load_with_hint` に暗黙キャッシュを入れない選択は、単発呼出時の明快さ、スレッド安全性、および再現性を守るための意図的な判断である。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-outline/src/tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs)
- [crates/sofel-outline/src/lib.rs](../../crates/sofel-outline/src/lib.rs)
- [crates/sofel-outline/src/autofit/mod.rs](../../crates/sofel-outline/src/autofit/mod.rs)
- [ADR 0144: TrueType のネイティブサイズの準備をキャッシュする](0144-cache-native-truetype-size-preparation.md)
- [ADR 0171: 非拡大輪郭読み込みの作業領域を再利用する](0171-reuse-unscaled-load-work-area.md)
- [ADR 0172: スクリプトの設定の違う自動ヒンティングの読み込みで、作ったキャッシュを使い回す](0172-autohint-cache-for-property-loads.md)
