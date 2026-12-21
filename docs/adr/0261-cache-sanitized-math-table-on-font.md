# ADR 0261: サニタイズ済みの `MATH` 表を `Font<'a>` に保持する（[ADR 0091](0091-math-extended-shape.md)の修正）

Status: accepted-pending

## 文脈

`tett23/golem` の組版プロファイル（`tett23/golem root ADR 0758`）において、OpenType の `MATH` 表を問い合わせるたびに実行されるサニタイズ処理が支配的なホットスポットになった。
同 ADR によると、数学書 3 冊（`samples/math/category`、`types`、`stats`）の `sample` プロファイルで `sofel_font::math_sanitize::Ctx::math` がそれぞれ 1,462 件（`18.4%`）、868 件（`17.3%`）、1,306 件（`20.5%`）を占め、`sofel` 全体では `34.7%` から `38.7%` に達していた。

この再計算は、[ADR 0091](0091-math-extended-shape.md) が `MATH` 表の採否判定を `Font` に保持せず問い合わせのたびに実行する方針を選んだことに起因する。
当時、同 ADR は内部可変性を禁じる [ADR 0003](0003-crate-layers.md) を理由に `Font` への保持を見送り、計測で遅いと分かったときに別の ADR で見直すトレードオフを記録していた。

しかし、`Font<'a>` の構築時に `math_sanitize::sane` を 1 回だけ評価して不変フィールド `math: Option<Math<'a>>` として保持すれば、内部可変性を使わずに再計算をなくせる。
実際、`sofel-font` は `BASE` 表について同じ設計を既に採用している（[ADR 0017](0017-base-baselines.md)）。
この ADR は、`tett23/golem root ADR 0758` の A3（中期対策）に対応するため、`Font<'a>` への `math: Option<Math<'a>>` の保持と [ADR 0091](0091-math-extended-shape.md) の該当方針の修正を決める。

## 調査した事項

`sofel` の `main`（`7e9e228f`、タグ `v1.0.0-rc6`）と、`tett23/golem` が固定している `fd98015e`（タグ `v1.0.0-rc4`）を調べ、次の事実を確認した。

### `sofel-font` の制約と先行例

- [`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L41-L43) は `#![no_std]`（`extern crate alloc;`）かつ `#![forbid(unsafe_code)]` であり、`std::sync::OnceLock` は利用できない。
- [ADR 0003](0003-crate-layers.md)（75 行目、79 行目）はライブラリの値を不変とし、内部可変性（`Cell`、`RefCell`、`OnceCell`、原子変数、`Mutex`）を使わないことと、公開の型が `Send + Sync` を満たすことを定める。
- [`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L288-L320) の `Font<'a>` は `#[derive(Clone, Copy, Debug)]` であり、[`crates/sofel-font/tests/font.rs`](../../crates/sofel-font/tests/font.rs#L339-L342) の `fonts_are_plain_shareable_values` が `Send + Sync + Copy` を静的に検証している。
- `Font<'a>` の生成経路は `Font::open`（[`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L701)）だけであり、`Font::new`（682〜684 行目）と `Font::for_shaping`（688〜699 行目）の両方がここを通る。C ABI の `sofel_font_create`（[`crates/sofel-capi/src/lib.rs`](../../crates/sofel-capi/src/lib.rs#L485-L493)）と `sofel_font_create_for_shaping`（500〜508 行目）もこれらを呼ぶ。
- `Font<'a>` は `base: Option<Base<'a>>`（[`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L315)、827〜830 行目）を持ち、`Font::open` で `sfnt.table(base::TAG).filter(|d| base_sanitize::sane(d)).and_then(|d| Base::new(d).ok())` を 1 回だけ評価している。
- `ShapingTables<'a>`（[`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L317)、349〜354 行目、939〜947 行目）は [ADR 0244](0244-zero-copy-container-shaping-table-and-text-work-reuse.md) および [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) で導入された `Copy` な事前評価済みテーブル群であり、`Font::for_shaping` が `with_shaping_tables()` で埋める。

### `MATH` のサニタイズと問い合わせの現状

- [`crates/sofel-font/src/math_sanitize.rs`](../../crates/sofel-font/src/math_sanitize.rs#L28-L46) の `pub(crate) fn sane(data: &[u8]) -> bool` は、`base_sanitize::Ctx` を使って `MATH` 表全体を検査する。`Ctx` の操作予算は `min(max(len * 64, 16384), 0x3FFF_FFFF)` である（[`crates/sofel-font/src/base_sanitize.rs`](../../crates/sofel-font/src/base_sanitize.rs#L23-L25)）。
- [`crates/sofel-read/src/math.rs`](../../crates/sofel-read/src/math.rs#L46-L64) の `Math<'a>` は `data: &'a [u8]` だけを持つ `#[derive(Clone, Copy, Debug)]` のビューであり、`Math::new` は 10 バイトの見出しと `majorVersion == 1` を検証する。
- `sane(data)` の唯一の呼び出し元は [`crates/sofel-font/src/layout_query.rs`](../../crates/sofel-font/src/layout_query.rs#L96-L101) の非公開メソッド `fn math(&self) -> Option<Math<'data>>` である。
- `self.math()` は `layout_query.rs` 内の 8 箇所（`has_math` の 176 行目、`math_constant` の 395 行目、`math_italics_correction` の 430 行目、`math_top_accent_attachment` の 439 行目、`math_is_extended_shape` の 455 行目、`math_kern` の 467 行目、`math_construction` の 539 行目、`math_min_connector_overlap` の 603 行目）から毎回呼ばれる。`math_kern` は `math_kernings` と `math_kerning` から、`math_construction` は `math_variants` と `math_assembly` から呼ばれる。
- C ABI の `sofel_math_*`（[`crates/sofel-capi/src/layout_query.rs`](../../crates/sofel-capi/src/layout_query.rs#L155-L444)）は `SofelFont` が保持する `Font<'static>`（[`crates/sofel-capi/src/lib.rs`](../../crates/sofel-capi/src/lib.rs#L91-L92)）に対して `LayoutQueries` の各メソッドを呼ぶ。

### `fd98015e`（`v1.0.0-rc4`）と `7e9e228f`（`v1.0.0-rc6`）の差分

- `git diff --stat fd98015e..7e9e228f` では `crates/sofel-font/src/math_sanitize.rs` に差分がない。
- `crates/sofel-font/src/lib.rs` は 248 行追加、38 行削除（`hb_head`、`hb_glyf`、`shaping_tables`、`var_tables` などの追加）があり、`struct Font<'a>` は `fd98015e` の 285〜306 行目から `7e9e228f` の 288〜320 行目へ、`base:` の初期化は 689〜692 行目から 827〜830 行目へ移った。
- `crates/sofel-font/src/layout_query.rs` は 136 行追加、14 行削除（`gpos_design_size`、`hb_head`、`optical_bound` など）があり、`fn math(&self)` は `fd98015e` の 98〜103 行目から `7e9e228f` の 96〜101 行目へ、8 箇所の呼び出し行も 178、405、440、449、465、477、549、613 行目から上記の位置へ移った。`math()` の実装自体は両コミットで同一である。
- なお、`tett23/golem root ADR 0758`（25 行目）は `fd98015e` での呼び出し行として 7 箇所（178、405、440、449、465、549、613）を挙げているが、改行をまたぐ `math_kern`（477 行目、`7e9e228f` では 467 行目）も同じく `self.math()` を呼ぶ。

### 既存 ADR との関係

- [ADR 0091](0091-math-extended-shape.md) は `Status: superseded [{"part":"実装しないこと（JSTF）","by":["docs/adr/0114-math-conformance-and-jstf-queries.md"]}]` であり、62 行目で「表の検査の結果を `Font` の中に持つこと」を禁じ、94 行目で「計測で遅いと分かったら、呼び出し側が持つ検査済みの値をADRで足す」と記している。
- `tett23/golem` における `math_sanitize` 比率の実測値は `tett23/golem root ADR 0758` の記述に基づく二次情報であり、本リポジトリ側ではまだ再計測していない。

## 実装すること

1. [`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs) の `Font<'a>` に非公開フィールド `math: Option<Math<'a>>` を追加する。
2. `Font::open`（[`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L827-L833)）で `base` と同じ形により `MATH` 表の採否を 1 回だけ評価し、`math` フィールドに格納する。
   ```rust
   math: sfnt
       .table(math::TAG)
       .filter(|d| math_sanitize::sane(d))
       .and_then(|d| Math::new(d).ok()),
   ```
   `MATH` 表を持たないフォントでは `sfnt.table(math::TAG)` が `None` を返すため、`math_sanitize::sane` は呼ばれない。
3. [`crates/sofel-font/src/layout_query.rs`](../../crates/sofel-font/src/layout_query.rs#L96-L101) の `fn math(&self) -> Option<Math<'data>>` を、`self.font().math` を返すだけの実装に変更する。
4. `math_sanitize::sane` の採否規則（HarfBuzz 15.1.0 `OT::MATH::sanitize` 相当）および `Math::new` の検証条件、全 `MATH` 問い合わせの公開 Rust API、C ABI（`sofel_math_*`）は変更しない。
5. 本 ADR の実装 PR で次の文書を更新する。
   - [ADR 0091](0091-math-extended-shape.md) の `Status` 行の配列に `{"part":"実装しないこと（表の検査の結果を Font の中に持つこと）","by":["docs/adr/0261-cache-sanitized-math-table-on-font.md"]}` を追記する（既存の `ADR 0114` の要素は残す）。
   - [`docs/specifications/verification.md`](../specifications/verification.md)（および必要であれば [`docs/specifications/fonts.md`](../specifications/fonts.md)）に、`Font` の構築時にサニタイズ済みの `MATH` 表を保持することを追記する。

## 実装しないこと

- `MATH` 表のサニタイズ規則そのもの（`math_sanitize.rs`）や Cambria Math 補正などの問い合わせ値の変更。
- `Font` 内での `MATH` 個別値（定数、イタリック補正、カーニング、異体、組み立て）のグリフ単位メモ化。これは呼び出し側（`tett23/golem root ADR 0758` の短期対策など）の責務とする。
- `OnceLock` や原子変数など内部可変性の導入。
- `with_math_table()` のような追加のビルダーメソッドや新しい公開 API の追加。
- `sofel-capi` の公開シグネチャ変更および `tett23/golem` 側のピン更新。
- `docs/budgets.md` への性能予算の追加。

## 型とデータ構造

`Font<'a>` への `MATH` キャッシュの持ち方として 5 案を比較した。

| 案 | `Font<'a>` への影響 | `#![no_std]` と [ADR 0003](0003-crate-layers.md) | `Copy + Send + Sync` | 問い合わせ時の処理 | 採否 |
| --- | --- | --- | --- | --- | --- |
| `math: Option<Math<'a>>`（`Font::open` で評価） | 16 バイト増（64 ビット、ニッチ最適化） | 適合 | 適合 | フィールド参照のみ | 採用 |
| `math_sane: bool`（`Font::open` で評価） | 1〜8 バイト増（パディング次第） | 適合 | 適合 | `sfnt.table` と `Math::new` を毎回再実行 | 不採用 |
| `math: Option<&'a [u8]>`（`Font::open` で評価） | 16 バイト増 | 適合 | 適合 | `Math::new` を毎回再実行 | 不採用 |
| `OnceLock<bool>`（初回問い合わせで評価） | 構造体サイズ増、ヒープ不要だが可変状態 | 不適合（`no_std` 非対応、内部可変性禁止） | `Copy` 不可 | 原子読み取りと `sfnt.table` と `Math::new` | 不採用 |
| `math: Option<Math<'a>>` を `with_math_table()` で任意評価 | 16 バイト増、公開 API 追加 | 適合 | 適合 | 未呼び出し時は毎回サニタイズ | 不採用 |

`math: Option<Math<'a>>` を `Font::open` で評価する案を採用する理由は次の 4 点である。
第 1 に、`base: Option<Base<'a>>`（[`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs#L315)、827〜830 行目）と完全に同じ設計であり、読み手が既存の規約から振る舞いを直ちに理解できる。
第 2 に、`Option<&'a [u8]>` とメモリ表現が同じでありながら、問い合わせ時の `sfnt.table(math::TAG)` 探索と `Math::new(data)` の再実行を両方省ける。
第 3 に、不正な `MATH` 表を保持できない型表現となり、`math_sane: bool` のようにフラグとデータスライスが分離しない。
第 4 に、公開 API を増やさずに `Font::new`、`Font::for_shaping`、`sofel_font_create`、`sofel_font_create_for_shaping` の全経路で効果が得られる。

追加する定義は次のとおりである（`use sofel_read::math::Math;` と `math` モジュールのインポートを追加し、フィールドは非公開とする）。

```rust
// crates/sofel-font/src/lib.rs
#[derive(Clone, Copy, Debug)]
pub struct Font<'a> {
    // ...既存フィールド...
    /// `BASE`, when HarfBuzz's sanitizer keeps it (ADR 0017).
    base: Option<Base<'a>>,
    /// `MATH`, when HarfBuzz's sanitizer keeps it (ADR 0091, ADR 0261).
    math: Option<Math<'a>>,
    // ...既存フィールド...
}
```

## 不変条件

- I1: 任意のフォントおよび任意の `MATH` 問い合わせ（`has_math`、`math_constant`、`math_italics_correction`、`math_top_accent_attachment`、`math_is_extended_shape`、`math_kernings`、`math_kerning`、`math_variants`、`math_assembly`、`math_min_connector_overlap`）と、`sofel_math_*` C ABI の戻り値は、変更前の毎回サニタイズ実装および `hb-dump --math` の結果と一致する。
- I2: `MATH` 表のサニタイズ処理（`math_sanitize::sane`）は、`Font::open`（`Font::new` または `Font::for_shaping`）の呼び出しあたり高々 1 回だけ実行され、`MATH` 表を持たないフォントでは 0 回、以降の `LayoutQueries` 問い合わせと `Font` のコピーでは 0 回となる。
- I3: `Font<'a>` は引き続き `Send + Sync + Copy` を満たし、`#![no_std]` および `#![forbid(unsafe_code)]` の制約を保ち、内部可変性を使わない。
- I4: `Font::new` と `Font::for_shaping` のどちらで開いたフォントでも、同一の `MATH` 表に対する `math` フィールドおよび `has_math()` の判定結果は一致する。
- I5: 同一の `Font<'a>` を複数スレッドへコピーまたは共有参照して `MATH` 問い合わせを同時に実行しても、データ競合なく単一スレッド実行と同じ値を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `MATH` 表を持たないフォント | `math` は `None`、`math_sanitize::sane` は 0 回、`has_math()` は `false` | I1, I2, I4 |
| 9 バイトの見出し、または `majorVersion == 2` の `MATH` 表 | `math` は `None`、`math_sanitize::sane` は 1 回、`has_math()` は `false` | I1, I2, I4 |
| 版 1.0 でオフセットがすべて 0 の 10 バイトの `MATH` 表 | `math` は `Some(_)`、`math_sanitize::sane` は 1 回、`has_math()` は `true`、伸長形はすべて `false` | I1, I2, I4 |
| サニタイズで拒否される壊れた `MATH` 表（例: `MathVariants` オフセットが範囲外） | `math` は `None`、`math_sanitize::sane` は 1 回、すべての `MATH` 問い合わせが表なしと同じ既定値を返す | I1, I2, I4 |
| 正常な `MATH` 表（`MathTestFontFull.otf`、`STIXTwoMath-Regular.ttf`、`math-variations.ttf` など）に対する多数回の問い合わせ | `math_sanitize::sane` は開いたときの 1 回のみ、全問い合わせ値が `hb-dump --math` と一致 | I1, I2, I4 |
| `Font::for_shaping` で開いた正常な `MATH` 表および壊れた `MATH` 表 | `Font::new` で開いた場合と `has_math()` と全問い合わせ値が一致 | I1, I4 |
| `Font` のコピーおよび複数スレッドからの同時問い合わせ | コンパイル時に `Send + Sync + Copy` を満たし、全スレッドで同一結果を得る | I3, I5 |
| `MATH` 表を持つフォントを `sofel_font_create` で開き、`sofel_math_*` を繰り返し呼ぶ | 公開シグネチャ変更なしで Rust 側と同一の値を返す | I1, I2 |

## 受けいれ条件

- A1: `sofel-font`、`sofel-capi`、`sofel-conformance` の関連テスト（[ADR 0091](0091-math-extended-shape.md) の `adr0091_*` および [ADR 0114](0114-math-conformance-and-jstf-queries.md) の `adr0114_*` を含む）がすべて通過する。
- A2: `Font::open` 時の 1 回評価と問い合わせ時の 0 回評価が、単体テストの計測（サニタイズ呼び出し回数カウンタなど、`#[cfg(test)]` 等の最小限の手段）で確認される。
- A3: 本 ADR の実装を含む `sofel` のリリース後、`tett23/golem` でピンを更新したうえで、数学書 3 冊（`samples/math/category`、`types`、`stats`）の `sample` プロファイルにおける `sofel math_sanitize` 比率が `1%` 未満に低下する（`tett23/golem root ADR 0758` A3 と同じ条件）。

## テスト設計

テスト名は `scripts/check-test-names.awk` の形式（`adr0261_i<番号>_...`、`adr0261_a<番号>_...`）に従う。

- `adr0261_i1_i4_cached_math_matches_new_and_for_shaping`: 正常な `MATH`、空の `MATH`（オフセット全 0）、壊れた `MATH`（9 バイト、`majorVersion == 2`、範囲外オフセット）、および `MATH` なしのフォントについて、`Font::new` と `Font::for_shaping` の両方で `has_math()` および全 `MATH` 問い合わせが期待値と一致することを確かめる。既存の `crates/sofel-font/tests/math_acceptance.rs` および `crates/sofel-conformance/tests/harfbuzz_math.rs`（`hb-dump --math` 照合）が I1 を網羅検証する。
- `adr0261_i2_a2_math_sanitize_runs_once_per_open`: `crates/sofel-font` のユニットテスト（`#[cfg(test)]` だけで有効な呼び出しカウンタを設け、ライブラリ本体は `#![no_std]` と `#![forbid(unsafe_code)]` および [ADR 0003](0003-crate-layers.md) の不変性を維持する）で、`MATH` なしなら 0 回、`MATH` あり（正常と破損の両方）なら `Font::new` と `Font::for_shaping` のそれぞれ 1 回につき `math_sanitize::sane` がちょうど 1 回だけ呼ばれ、その後に `LayoutQueries` の全 10 メソッドを複数回呼んでも増えないことを確かめる。並列テストの干渉を避けるため、カウンタはテスト用の `#[cfg(test)]` スレッドローカル変数またはテストの直列化で分離して計測する。
- `adr0261_i3_font_remains_send_sync_copy`: 既存の `crates/sofel-font/tests/font.rs:339-342`（`fonts_are_plain_shareable_values`）に加え、`Font<'a>` が引き続き `Send + Sync + Copy` であることを確かめる。
- `adr0261_i5_concurrent_math_queries_match_single_thread`: 同一の `Font<'static>`（または借用）を複数スレッドから同時に問い合わせ、単一スレッド実行結果と一致することを確かめる。
- `adr0261_a3_golem_math_books_profile`（手動確認）: 本 ADR 実装後のリリースへ `tett23/golem` のピンを更新し、`tett23/golem root ADR 0758` と同じ手順で数学書 3 冊の `sample` プロファイルを採取して、`sofel math_sanitize` の比率が `1%` 未満であることを確認する。結果は `tett23/golem` 側（または本リポジトリの `docs/benchmarks/` の新規記録）に残す。

## トレードオフ

`Font::open` 時に `math_sanitize::sane` を実行すると、`MATH` 表を持つフォントを開いて `MATH` 問い合わせを一度も行わない呼び出し元（検証専用、本文組版のみなど）でも、開いたときに 1 回分のサニタイズ費用を払う。
しかし、大多数のフォントは `MATH` 表を持たないため追加コストはテーブルディレクトリの探索 1 回だけであり、`MATH` 表を持つフォントでも操作予算による上限があるため 1 回あたりの費用は有界である。
実際、`BASE` 表（[ADR 0017](0017-base-baselines.md)）でも同じトレードオフを受け入れている。

また、`Font<'a>` に `Option<Math<'a>>` を足すと 64 ビット環境で構造体サイズが 16 バイト増える。
ただし、`Font<'a>` は 1 フォントにつき 1 つ作られて共有される値であり、`MATH` を持つフォントでも持たないフォントでも追加のヒープ確保は起きない。

さらに、`tett23/golem` 側で `Font` を毎回作り直すような使い方があれば、本 ADR だけでは効果が薄い。
しかし、`tett23/golem root ADR 0758` の調査では `Font` を保持したまま同一フォントへ多数の `sofel_math_*` 呼び出しが行われているため、本 ADR のキャッシュは初回問い合わせおよび上限外問い合わせの再サニタイズを直接解消する。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0017: BASEの表と基準線（`baseline_with_fallback`）](0017-base-baselines.md)
- [ADR 0091: MATH表の採否と伸長形の判定をHarfBuzzに合わせる](0091-math-extended-shape.md)
- [ADR 0114: MATH の問い合わせを HarfBuzz と照合し、JSTF の問い合わせを足す](0114-math-conformance-and-jstf-queries.md)
- [ADR 0244: 非圧縮コンテナのゼロコピー参照、shaping_table の判定再利用、テキスト描画ワークの引き渡し](0244-zero-copy-container-shaping-table-and-text-work-reuse.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `tett23/golem root ADR 0758`（`docs/adr/0758-memoize-math-table-queries-and-sofel-sanitize.md`）
- [`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs)
- [`crates/sofel-font/src/layout_query.rs`](../../crates/sofel-font/src/layout_query.rs)
- [`crates/sofel-font/src/math_sanitize.rs`](../../crates/sofel-font/src/math_sanitize.rs)
- [`crates/sofel-font/src/base_sanitize.rs`](../../crates/sofel-font/src/base_sanitize.rs)
- [`crates/sofel-read/src/math.rs`](../../crates/sofel-read/src/math.rs)
- OpenType specification MATH table: https://learn.microsoft.com/typography/opentype/spec/math
- HarfBuzz 15.1.0 `src/hb-ot-math-table.hh`（`OT::MATH::sanitize`）
