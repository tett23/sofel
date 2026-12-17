# ADR 0244: 非圧縮コンテナのゼロコピー参照、shaping_table の判定再利用、テキスト描画ワークの引き渡し

Status: accepted-pending

## 文脈

`ktav` 統合ベンチマークおよび `sofel-validate`、`sofel-glyph-render` のプロファイル調査（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度3）により、呼び出し境界における不要なデータ複製、レイアウト表の再検証、および作業領域の再生成が突出した遅延を生んでいることが明らかになった。

第一に、コンテナ解除関数 `sofel_container::unwrap`（[crates/sofel-container/src/lib.rs](../../crates/sofel-container/src/lib.rs#L46-L80)）は、外装圧縮（gzip、bzip2、LZW）や WOFF/WOFF2 が一切ない生 SFNT や TTC 入力でも `L66` で常に `data.to_vec()` を実行してフォント全体をヒープへ複製する。
このため、`sofel_validate::validate_with_limit`（[crates/sofel-validate/src/lib.rs](../../crates/sofel-validate/src/lib.rs#L27-L49)）は読み取り専用の検査にもかかわらず、`ktav/validate/colrv1_noto` で `4.81 MB`、`sourcehansans` で `2.71 MB`、`gulzar` で `990 KB` を毎回複製している。

第二に、`Font::shaping_table`（[crates/sofel-font/src/lib.rs](../../crates/sofel-font/src/lib.rs#L834-L838)）が呼び出しのたびに `sofel_read::layout::sanitize::assess` を全ルックアップ走査で実行するにもかかわらず、結果を再利用できる仕組みがない。
そのため、一行単位で `ShapePlan::new` を呼ぶ `ktav/shape_probe/gulzar_line` では CPU の `28.5%` が `sanitize::assess` に費やされ、同様に `render_text_gray_sfnt`（[text.rs](../../crates/sofel-glyph-render/src/text.rs#L368-L399)）や `render_text_color`（[text.rs](../../crates/sofel-glyph-render/src/text.rs#L665-L714)）も内部で毎回 `ShapePlan::new`、`Scratch::default()`、`ColorScratch::default()` を作り直している。

第三に、`render_glyph_color`（[text.rs](../../crates/sofel-glyph-render/src/text.rs#L143-L161)）が毎回 `ColorScratch::default()` を生成するため、`Colr::v1_fits` が全 `39,793` グリフを再検査して `render_glyph_color_with` より `17.3` 倍遅くなる（`433.97 ms` 対 `25.09 ms`）。
さらに `render_text_color`（`L688-L702`）は文字列内の各グリフごとに `render_glyph_color_with` から新しい `BgraImage` を受け取って合成し即座に破棄しており、グリフ数のぶんピクセルバッファの確保と解放を繰り返している。

本 ADR は、`sofel` の公開境界において非圧縮コンテナのゼロコピー参照、サニタイズ済みレイアウト表の受け渡し、`ShapePlan` と `ColorScratch` と `BgraImage` の再利用経路を追加する方針を定める。

## 調査した事項

各クレートの設計制約と現実装は次のとおりである。

- `crates/sofel-container/src/lib.rs`: `unwrap(data: &[u8], limit: usize) -> Result<Vec<u8>, Error>`（`L46`）は非圧縮生入力に対してサイズ上限を適用せず `data.to_vec()` を返す契約を持つ（[tests/container.rs](../../crates/sofel-container/tests/container.rs) の `adr0108_i4`）。
  `#![no_std]` かつ `extern crate alloc` であるため `alloc::borrow::Cow` を使用できる。
- `crates/sofel-validate/src/lib.rs`: `validate_with_limit`（`L28`）は `unwrap` の戻り値を `validate_unwrapped(&bytes)` へ参照渡しして即座に破棄しており、所有 `Vec<u8>` を必要としない。
- `crates/sofel-font/src/lib.rs`: `Font<'a>` は `#[derive(Clone, Copy, Debug)]`（`L288`）を導出し `#![forbid(unsafe_code)]`（`L43`）であるため、内部に `AtomicU8` や可変キャッシュを埋め込むと `Copy` を壊すか `Font::new`（`1.8 µs`）を遅くする。
  一方、`GDEF`/`GSUB`/`GPOS` の3テーブル判定結果をまとめた不変で `Copy` な値型であれば [ADR 0003](0003-crate-layers.md) と `Font: Copy` の両方を守れる。
- `crates/sofel-shape/src/layout/mod.rs`: `Layout::new`（`L551-L569`）が `GSUB`/`GPOS` だけでなく `Gdef::new`（`L155`）経由でも `font.shaping_table` を呼ぶ。
- `crates/sofel-glyph-render/src/text.rs`: `render_text_gray_sfnt`（`L368`）と `render_text_color`（`L665`）は `ShapePlan`、アウトライン `Scratch`、`ColorScratch` を外部から受け取る版を持たず、`render_text_color` 内のグリフ合成は `BgraImage` を毎回使い捨てにしている。

## 実装すること

### 1. `sofel_container::unwrap_cow` の追加と `sofel-validate` での利用

`crates/sofel-container/src/lib.rs` に借用可能なゼロコピー版関数 `pub fn unwrap_cow<'a>(data: &'a [u8], limit: usize) -> Result<Cow<'a, [u8]>, Error>` を追加する。
gzip、bzip2、LZW、WOFF、WOFF2 のいずれも検出されない生の SFNT/TTC 入力に対しては、`data.to_vec()` を行わず `Cow::Borrowed(data)` をそのまま返す（従来のサイズ制限免除 `adr0108_i4` も維持する）。
既存の `sofel_container::unwrap` は `unwrap_cow(data, limit).map(Cow::into_owned)` 相当として従来どおり `Vec<u8>` を返し、C ABI `sofel_container_unwrap` の互換性を完全に維持する。

`sofel_validate::validate_with_limit`（[lib.rs](../../crates/sofel-validate/src/lib.rs#L28)）は `sofel_container::unwrap` から `sofel_container::unwrap_cow` へ切り替え、非圧縮フォントの検証時におけるフォント全体コピーをゼロにする。

### 2. `ShapingTables` による `shaping_table` 判定結果の保持と受け渡し

`Font<'a>: Copy` と `Font::new` の無コスト特性を保ったまま、サニタイズ結果を再利用するための小さな `Copy` 値型 `ShapingTables<'a>` を `sofel_font` に追加する。
`Font::shaping_tables(&self) -> ShapingTables<'a>` は `GDEF`、`GSUB`、`GPOS` の各 `Admission` を一度だけ評価し、`Gdef`/`Gsub`/`Gpos` の確定スライス（`Option<&'a [u8]>`）を保持する。
`sofel_shape::layout::Layout::from_shaping_tables` と `ShapePlan::new_with_tables`（または既存の計画生成における重複判定回避として、`Layout::new` 内でも `GDEF` を二重判定しない整理）を提供し、同じフォントで複数のスクリプトや機能の `ShapePlan` を作る際や利用側が `ShapePlan` 自体を使い回せない境界でも `sanitize::assess` の再実行を防ぐ。

あわせて、`sofel-read::layout::sanitize::assess` 自体の走査で重複して行う境界読み取り（同じ `Coverage` や拡張サブテーブルのヘッダ再検査）を見直し、1 回の計画作成の検証コストも下げる。

### 3. `render_text_*_with` と `ColorScratch` 内の `BgraImage` バッファ再利用

`crates/sofel-glyph-render/src/text.rs` に、呼び出し側が保持する作業領域と計画を受け取る次の関数群を追加する。

- `render_text_gray_sfnt_with`: `&Font`、シェーピング計画 `&ShapePlan<'_>`、`Location`、フォントサイズ、テキスト、`&mut Scratch` 等を受け取り、内部で `ShapePlan::new` や `Scratch::default()` を作り直さない。
- `render_text_color_with`: `&Font`、`&ShapePlan<'_>`、`Location`、テキスト、`&mut Scratch`、`&mut ColorScratch` を受け取り、シェーピング計画と輪郭やカラー作業領域をすべて呼び出し間で使い回す。

さらに `ColorScratch` に予備のピクセルバッファ（または `BgraImage` 再利用枠）を持たせ、`render_text_color` および `render_text_color_with` の内部ループでは、各グリフをキャンバスへ合成し終えた `BgraImage` の `pixels` ベクタを即座に `ColorScratch` へ返却して次グリフで再利用する。
同様に、単体グリフ描画側にも再利用可能な `BgraImage` へ出力または返却する手順（`render_glyph_color_into` もしくは `ColorScratch` へのリサイクル API）を整え、連続カラー描画時の毎グリフ数 KB から数十 KB の確保を省く。
既存の `render_text_gray_sfnt`、`render_text_color`、`render_glyph_color` は、内部で新規作業領域を作ってこれら `_with` 版へ委譲する形で互換性を維持し、文書と rustdoc に反復利用時は `_with` 版と `ColorScratch` を使うよう案内を追記する。

## 実装しないこと

- 外部リポジトリ `ktav`（`ktav/src/probe.rs`）自体のソースコード編集。
  `ktav` 側のプローブ（`shape()` での `ShapePlan` 保持、`render_glyph_color_with` への切替、`FontInspection` 保持）は、本 ADR の API を `sofel` に実装した後で `ktav` リポジトリ側で追従する。
- `Font<'a>` から `Copy` トレイトを外して `AtomicU8` を内蔵させる変更（既存の値渡し呼び出し互換性を優先する）。
- `ColorScratch` 内部の `Recording` と `PaintMask` のバッファ再利用（[ADR 0245](0245-reuse-recording-and-paint-mask-in-colr-raster.md) で扱う）。

## 不変条件

- I1: `sofel_container::unwrap_cow` は、非圧縮の SFNT/TTC/壊れた任意バイト列を `limit` 値に関係なく `Cow::Borrowed(data)` として返し、gzip、bzip2、LZW、WOFF、WOFF2 入力に対しては元の `unwrap` と完全に同一のバイト列または同一の `Error`（`offset` と `reason`）を返す。
- I2: `sofel_validate::validate_with_limit` の返す `FileValidation`（全診断項目と順序および `layout_damage`）が、変更前と全入力で一致する。
- I3: `ShapingTables::from(&font)` 経由で取得したレイアウト表は `font.shaping_table(tag)` と一致し、`ShapePlan::new_with_tables` は `ShapePlan::new` と同一のシェーピング計画を生成する。
- I4: `render_text_gray_sfnt_with` と `render_text_color_with`、および `BgraImage` バッファ再利用後の `render_text_color` の描画画像（寸法と全ピクセル値）および合成位置が、再利用なしの呼び出しとビット単位で一致する。
- I5: 前のグリフの `BgraImage` 容量を次回以降へ引き継いだ際も、古いグリフの残像ピクセルが次の小さなグリフや透明領域に混入しない（使用範囲のゼロクリアとサイズ更新が保証される）。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 非圧縮 SFNT/TTC（`limit = 10` など小さな上限指定含む）を `unwrap_cow` へ渡す | 複製せず `Cow::Borrowed` を返し、ヒープ確保が 0 回になる | I1 |
| gzip、bzip2、LZW、WOFF、WOFF2 形式の正常や不正バイト列を `unwrap_cow` へ渡す | `Cow::Owned` で元の `unwrap` と同一の出力またはエラーを返す | I1 |
| 非圧縮 4.8 MB フォントを `sofel_validate::validate_with_limit` で検査 | フォント全体コピーの 4.8 MB 確保がなくなり、診断が一致する | I1, I2 |
| `ShapingTables` を使って同一フォントから複数スクリプトの計画を作成 | `assess` の再実行なしに通常の `ShapePlan::new` と同一の計画になる | I3 |
| 大きなカラーグリフ描画直後に小さなカラーグリフ（幅と高さが小さい）を同一 `ColorScratch` で `render_text_color_with` | 残像や寸法ズレなく 100% 一致した描画出力になり、2 グリフ目以降の `BgraImage` 確保が消える | I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-container -p sofel-validate -p sofel-font -p sofel-shape -p sofel-glyph-render` および `sofel-conformance` が全件通過すること。
- A2: 計数アロケータテストにより、非圧縮フォントの `validate_with_limit` で入力バイト長のコピー確保が発生しないこと、および `render_text_color_with` の連続文字描画で `ShapePlan` 再確保と定常 `BgraImage` 再確保が消えることを確認すること。
- A3: `scripts/bench-compare.sh` の関連項目（`COLRv1`、`color`、`shape` 系）で退行がなく、`render_text_color_with` による実行時間の改善が実測されること。
- A4: `scripts/check-deps.sh` および C ABI テスト（`sofel-capi`）が通過すること。

## テスト設計

- `adr0244_i1_unwrap_cow_borrows_uncompressed_and_matches_owned`: 非圧縮 SFNT/TTC（極小 `limit` 指定を含む）で `Cow::Borrowed` かつヒープ確保 0 を確認し、WOFF/WOFF2/gzip/bzip2/LZW の正常や破損バイト列で `unwrap` との結果とエラー一致を検証する（`crates/sofel-container/tests/container.rs`）。
- `adr0244_i2_validate_avoids_full_font_copy`: `sofel_validate::validate_with_limit` 実行時に計数アロケータで最大ライブバイトがフォント全体サイズに達しないことと出力一致を検証する（`crates/sofel-validate/tests/validate.rs`）。
- `adr0244_i3_shaping_tables_reuse_avoids_reassess`: `ShapingTables` で同一フォントの複数 `ShapePlan` を作り、`ShapePlan::new` との全フィールドと結果一致を確認する（`crates/sofel-shape/tests/plan.rs`）。
- `adr0244_i4_i5_render_text_with_reuses_plan_and_bgra_pixels`: 大グリフの後に小グリフおよび空グリフを含む複数文字テキストを `render_text_color_with` と `render_text_gray_sfnt_with` で連続描画し、既存のワンショット版とビット完全一致しつつ計画再構築とピクセル配列再確保が起きないことを検証する（`crates/sofel-glyph-render/tests/text_image.rs`）。

## トレードオフ

`ShapingTables` や `render_text_*_with` を追加する方式では、既存の簡便な 1 回用関数（`ShapePlan::new` や `render_text_color`）の呼び出し方を変えなければ高速化の恩恵を受けられない側面がある。
しかし `Font<'a>` から `Copy` トレイトを外したり `ADR 0003` に反して `Font` 内へ可変キャッシュを持ち込んだりすると、既存の軽量な呼び出しとAPI 互換性が損なわれる。
また `render_glyph_color` 側には既存の doc に `render_glyph_color_with` の案内があるように、明示的な受け渡し API とゼロコピーの `unwrap_cow` を整えておくほうが、呼び出し階層ごとにコストを可視化しつつ `ktav` 等の利用側を段階的に最適化できる。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-container/src/lib.rs](../../crates/sofel-container/src/lib.rs)
- [crates/sofel-validate/src/lib.rs](../../crates/sofel-validate/src/lib.rs)
- [crates/sofel-font/src/lib.rs](../../crates/sofel-font/src/lib.rs)
- [crates/sofel-glyph-render/src/text.rs](../../crates/sofel-glyph-render/src/text.rs)
- [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)
- [ADR 0157: フォント検証とレイアウト損傷サマリの公開](0157-expose-font-validation-and-damage-summary.md)
- [ADR 0165: カラー描画の作業領域を再利用する](0165-reuse-color-rendering-work-area.md)
