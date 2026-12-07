# cargo-instruments によるヒープ確保と関数別 CPU プロファイル報告

本報告は、`cargo-instruments v0.4.18` の `Allocations` テンプレート (`-t alloc`) と `Time Profiler` テンプレート (`-t time`)、および Rust 側の `TracingAlloc` により、`sofel`、FreeType、HarfBuzz、および `HB + FT` のヒープ確保量と CPU ホットスポットを関数およびコールサイト単位で特定したものである。
単体描画のレイテンシは [単体描画報告](./report-single-char.md) に、文字列描画のレイテンシは [文字列描画報告](./report-string-rendering.md) に、上流ソースのキャッシュと再利用機構は [HarfBuzz および FreeType の最適化調査報告](./report-hb-ft-optimizations.md) に記した。
最大の知見は、`sofel` の未ヒント輪郭描画は定常状態でほぼゼロアロケーション (`170` 回、`0.56 MB`) であるにもかかわらず、混合ワークロードでは 100,000 文字あたり `1,000.40 MB` (1,383,437 回 = `13.834` 回/文字) の一時ヒープ確保が発生しており、`FreeType` や `HB + FT` と同水準の重い動的確保を引き起こしている点である。

## 計測手順と TracingAlloc の設計

`Allocations` と `Time Profiler` のトレース取得は [run-bench.sh](../run-bench.sh#L50-L89) に統合した。
まず、`sofel` バイナリに `--trace-once <mode>` を実装し、フォント読み込みとコーパス構築が完了した後の 100,000 文字処理 1 回だけを対象に `cargo instruments -t alloc` と `-t time` を実行した。
プロセス全体のベースラインを差し引くため、`baseline_noop` を同一条件で計測し、`xctrace export` で出力した [xctrace_alloc_stats_baseline_noop.xml](./profiles/xctrace_alloc_stats_baseline_noop.xml) (`4,067,429,264 B`、1,767,417 回) からの純増分を [xctrace_alloc_summary.tsv](./profiles/xctrace_alloc_summary.tsv) に集計した。
これとは別に、バイナリへ組み込んだ `#[global_allocator]` ラッパ (`--rust-alloc <mode>`) は、ホットループ直前で `ALLOC_ACTIVE` フラグを有効化して各 `alloc` および `realloc` のバックトレースを収集し、`xcrun atos` によって全クレートの関数名と行番号へシンボル解決した結果を [rust_alloc_sofel_mixed_cached.txt](./profiles/rust_alloc_sofel_mixed_cached.txt) などの 9 ファイルに保存した。

## Allocations による純増ヒープ確保量の比較

![cargo-instruments によるヒープ確保量とコールサイト比較](./chart-instruments-alloc.png)

Instruments `Allocations` の `All Heap Allocations` 集計によると、未ヒント文字列の `sofel_string_unhinted` は純増 `132.93 MB` (`106,561` 回 = `1.066` 回/文字) であり、`HB + FT` 未ヒント文字列 (`254.57 MB`、`401,574` 回 = `4.016` 回/文字) と比べて確保バイト数で約 `1.92` 倍、確保回数で約 `3.77` 倍少ない優れたメモリ効率を示した。
さらに、HarfBuzz 単体は単体混合 `111.64 MB` (`0.291` 回/文字)、文字列混合 `141.96 MB` (`0.673` 回/文字) と極めて少なかった。
対照的に、ヒントとカラーを有効にした混合ワークロードでは、`sofel_mixed_cached` が `1,000.40 MB` (`13.834` 回/文字)、`sofel_string_mixed` が `1,094.09 MB` (`12.261` 回/文字) へ急増し、`FreeType` 単体混合 (`950.64 MB`、`8.945` 回/文字) および `HB + FT` 文字列混合 (`994.23 MB`、`6.751` 回/文字) を上回った。
なお、各モードの永続確保 (`net_persistent_bytes`) は `0` から `544 B` に留まっており、増加分のほぼ全量が過渡的一時確保 (`net_transient_bytes`) である。

| 計測モード (100,000 文字) | 純増確保量 | 純増確保回数 | 1 文字あたり容量 | 1 文字あたり回数 | 生 XML |
| --- | ---: | ---: | ---: | ---: | --- |
| `harfbuzz_mixed` (単体混合) | 111.64 MB | 29,089 | 1,116.36 B/ch | 0.291 回 | [xml](./profiles/xctrace_alloc_stats_harfbuzz_mixed.xml) |
| `sofel_string_unhinted` (未ヒント文字列) | 132.93 MB | 106,561 | 1,329.28 B/ch | 1.066 回 | [xml](./profiles/xctrace_alloc_stats_sofel_string_unhinted.xml) |
| `hb_string_mixed` (文字列混合) | 141.96 MB | 67,342 | 1,419.57 B/ch | 0.673 回 | [xml](./profiles/xctrace_alloc_stats_hb_string_mixed.xml) |
| `hb_ft_string_unhinted` (`HB + FT`) | 254.57 MB | 401,574 | 2,545.75 B/ch | 4.016 回 | [xml](./profiles/xctrace_alloc_stats_hb_ft_string_unhinted.xml) |
| `freetype_mixed` (単体混合) | 950.64 MB | 894,544 | 9,506.36 B/ch | 8.945 回 | [xml](./profiles/xctrace_alloc_stats_freetype_mixed.xml) |
| `hb_ft_string_mixed` (`HB + FT`) | 994.23 MB | 675,118 | 9,942.30 B/ch | 6.751 回 | [xml](./profiles/xctrace_alloc_stats_hb_ft_string_mixed.xml) |
| `sofel_mixed_cached` (単体混合) | 1,000.40 MB | 1,383,437 | 10,004.03 B/ch | 13.834 回 | [xml](./profiles/xctrace_alloc_stats_sofel_mixed_cached.xml) |
| `sofel_string_mixed` (文字列混合) | 1,094.09 MB | 1,226,087 | 10,940.91 B/ch | 12.261 回 | [xml](./profiles/xctrace_alloc_stats_sofel_string_mixed.xml) |

## Rust 側の主要アロケーション発生箇所

`--rust-alloc` が記録した要求ベースのアロケーション合計は、単体 `GrayUnhinted` ([rust_alloc_sofel_outline_cached.txt](./profiles/rust_alloc_sofel_outline_cached.txt)) で 100,000 文字あたりわずか `170` 回 (`561,049 B` = `0.56 MB`)、未ヒント文字列 ([rust_alloc_sofel_string_unhinted.txt](./profiles/rust_alloc_sofel_string_unhinted.txt)) でも `106,560` 回 (`119.08 MB`) に過ぎない。
しかも、未ヒント文字列の `73.9%` (`88.04 MB`) は初回ラン時の [Layout::new](../../../../crates/sofel-shape/src/layout/mod.rs#L516) (`LookupAccel` 構築) に、さらに `5.6%` (`6.67 MB`) は [ShapePlan::new](../../../../crates/sofel-shape/src/plan.rs#L399) に集中しており、計画キャッシュ後は文字列シェイプもほぼゼロアロケーションへ収束する。
これに対し、単体混合 ([rust_alloc_sofel_mixed_cached.txt](./profiles/rust_alloc_sofel_mixed_cached.txt)、`1,383,438` 回、`910.57 MB`) と文字列混合 ([rust_alloc_sofel_string_mixed.txt](./profiles/rust_alloc_sofel_string_mixed.txt)、`1,226,085` 回、`989.55 MB`) の一時確保は、以下の 3 箇所から集中的に発生していた。

### TrueType ネイティブヒントの Vec 再確保と Frame 保存

最大の確保源は `TrueType` ネイティブヒンタであり、`sofel_mixed_cached` 全体 (`910.57 MB`) のうち [tt_hint::hint_outline](../../../../crates/sofel-outline/src/tt_hint.rs#L561) が `210.48 MB` (`23.1%`)、フレーム命令展開を行う [tt_hint::execute_frame](../../../../crates/sofel-outline/src/tt_hint.rs#L949) が `65.85 MB` (`7.2%`) を占めた。
実際、ネイティブヒント専用 (`N = 20,000`、[rust_alloc_sofel_hint_native.txt](./profiles/rust_alloc_sofel_hint_native.txt)、計 `266.96 MB`) でも、`hint_outline` が `53.5%` (`142.70 MB`)、`execute_frame` が `29.2%` (`77.92 MB`)、`Interpreter::native` 本体および `Clone` が `10.5%` (`27.90 MB`) に達した。
原因は、`hint_outline` が呼び出しごとに `Vec<HintPoint>` を `.collect()` で新規確保しているほか、`Interpreter::native` や複合グリフ処理の中で状態を保持するため `BTreeMap` や `Rc`、可変長命令スライスを複製しているためである。

### カラー描画の PaintMask と PNG 展開バッファ

第 2 の確保源はカラー描画であり、`sofel_mixed_cached` の中で [PaintMask::intersect](../../../../crates/sofel-raster/src/paint_mask.rs#L121) (`151.72 MB` = `16.7%`) と [colr_raster::render](../../../../crates/sofel-glyph-render/src/colr_raster.rs#L134) 本体、加えて `CBDT` と `sbix` に使われる [sofel_inflate](../../../../crates/sofel-inflate/src/blocks.rs#L130) (`34.21 MB`) と [sofel_png](../../../../crates/sofel-png/src/lib.rs) (`30.75 MB`) が計 `216 MB` 超を占めた。
カラーグリフ専用 (`6,002` 文字集合、[rust_alloc_sofel_color.txt](./profiles/rust_alloc_sofel_color.txt)、計 `1,076.89 MB`) で確認すると、`PaintMask::intersect` の [paint_mask.rs#L134](../../../../crates/sofel-raster/src/paint_mask.rs#L134) にある `vec![(0i64, 0i64); parent.len()]` の都度確保だけで `571.83 MB` (`53.1%`) に達し、PNG デコードと inflate バッファを含めるとカラー描画全体の大半を一時バッファ再確保が占めていた。
スクラッチ構造体でセルバッファや zlib 展開先、エッジ列を再利用することで、この領域の確保回数は大幅に削減できる。

### AutoHint の毎文字 unicode_subtable 再構築と負荷

第 3 の確保源は自動ヒンタである。
`sofel_mixed_cached` では [autofit::hint](../../../../crates/sofel-outline/src/autofit/mod.rs#L886) が `76.15 MB` (`8.4%`)、[load_unscaled](../../../../crates/sofel-outline/src/autofit/mod.rs#L595) が `58.66 MB` (`6.4%`)、さらに [Face::new](../../../../crates/sofel-outline/src/autofit/mod.rs#L854) 経由で呼ばれる [unicode_subtable](../../../../crates/sofel-outline/src/autofit/mod.rs#L492) が `34.10 MB` (`3.7%`、`54,377` 回) を確保していた。
同様に自動ヒント専用 (`N = 20,000`、[rust_alloc_sofel_hint_auto.txt](./profiles/rust_alloc_sofel_hint_auto.txt)、計 `250.58 MB`) でも `load_unscaled` が `23.9%` (`59.94 MB`)、`load_glyph` が `17.0%` (`42.72 MB`)、`autofit::hint` が `16.1%` (`40.36 MB`)、`unicode_subtable` が `5.9%` (`14.72 MB`) となった。
特に `unicode_subtable` はフェイスから不変の Unicode cmap サブテーブル配列を毎グリフ再構築しており、`AutoHintCache` へ一度だけ保持する構造へ改めれば、`N = 100,000` 混合でも約 `34 MB` と `54,000` 回超の不要確保を即座に解消できる。
また、`sofel_render_face_cached` ([rust_alloc_sofel_render_face_cached.txt](./profiles/rust_alloc_sofel_render_face_cached.txt)) の `77.44 MB` のうち `99.3%` (`76.87 MB`) は出力 `FaceImage` へのピクセルバッファ変換によるものであった。

## Time Profiler による包括時間と自己時間の検証

`cargo instruments -t time` で取得した XML を集計した結果も、上述の CPU およびメモリ知見と完全に整合した。
単体混合 [xctrace_time_sofel_mixed_cached.txt](./profiles/xctrace_time_sofel_mixed_cached.txt) (総ループ CPU 重み `3422.0 ms`) では、自己時間 (Self Time) 上位に `<sofel_read::colr::Colr>::paint` (`7.7%` = `263.0 ms`) と `<sofel_read::colr::Colr>::v1_fits` (`4.9%` = `166.0 ms`)、そして CFF チャーストリング解析 (`2.7%` + `2.5%`) と `Name::string` (`1.4%` = `48.0 ms`) が並んだ。
さらに文字列混合 [xctrace_time_sofel_string_mixed.txt](./profiles/xctrace_time_sofel_string_mixed.txt) (`3264.0 ms`) でも、包括時間で `render_auto_hinted` (`35.0%`) と `colr_raster::render` (`29.2%`)、`paint_any` (`22.2%`)、`tt_policy::tricky` (`10.3%` = `337.0 ms`) が上位を占めた。

`libsystem_malloc` や `xzm_` などアロケータ自体が直接消費した CPU 時間は、ループ全体の中で `sofel_mixed_cached` が `2.1%` (`71.0 ms`)、`sofel_string_mixed` が `2.0%` (`65.0 ms`)、`sofel_string_unhinted` が `1.5%` (`18.0 ms`)、`hb_ft_string_mixed` が `1.8%` (`36.0 ms`) であった。
したがって、アロケータ呼び出し単体の CPU 割合は約 `2%` 前後にとどまるものの、`1,000 MB` を超える `Vec` 再確保とゼロクリアおよびデータ複製が `L1`/`L2` キャッシュ汚染や分岐増加を通じて周辺の処理を間接的に減速させている点が重要である。
一方で、未ヒント文字列の [xctrace_time_sofel_string_unhinted.txt](./profiles/xctrace_time_sofel_string_unhinted.txt) (`1204.0 ms`) では自己時間トップが `line_inside` (`7.1%` = `85.0 ms`) であり、比較対象の `hb_ft_string_mixed` ([xctrace_time_hb_ft_string_mixed.txt](./profiles/xctrace_time_hb_ft_string_mixed.txt)、`1986.0 ms`) では `gray_render_line` (`22.0%` = `437.0 ms`) であり、未ヒント輪郭側では真に本質的な演算だけを実行できていることが裏付けられた。

<details>
<summary>cargo-instruments および TracingAlloc 出力ファイル一覧</summary>

- `xctrace Time Profiler` 解析結果: [sofel_mixed_cached](./profiles/xctrace_time_sofel_mixed_cached.txt)、[freetype_mixed](./profiles/xctrace_time_freetype_mixed.txt)、[harfbuzz_mixed](./profiles/xctrace_time_harfbuzz_mixed.txt)、[sofel_string_unhinted](./profiles/xctrace_time_sofel_string_unhinted.txt)、[sofel_string_mixed](./profiles/xctrace_time_sofel_string_mixed.txt)、[hb_ft_string_unhinted](./profiles/xctrace_time_hb_ft_string_unhinted.txt)、[hb_ft_string_mixed](./profiles/xctrace_time_hb_ft_string_mixed.txt)、[hb_string_mixed](./profiles/xctrace_time_hb_string_mixed.txt)
- `TracingAlloc` スタック解決結果: [sofel_mixed_cached](./profiles/rust_alloc_sofel_mixed_cached.txt)、[sofel_string_mixed](./profiles/rust_alloc_sofel_string_mixed.txt)、[sofel_string_unhinted](./profiles/rust_alloc_sofel_string_unhinted.txt)、[sofel_outline_cached](./profiles/rust_alloc_sofel_outline_cached.txt)、[sofel_render_face_cached](./profiles/rust_alloc_sofel_render_face_cached.txt)、[sofel_shape_unplanned](./profiles/rust_alloc_sofel_shape_unplanned.txt)、[sofel_hint_native](./profiles/rust_alloc_sofel_hint_native.txt)、[sofel_hint_auto](./profiles/rust_alloc_sofel_hint_auto.txt)、[sofel_color](./profiles/rust_alloc_sofel_color.txt)
- `Allocations` 集計表: [xctrace_alloc_summary.tsv](./profiles/xctrace_alloc_summary.tsv) および 9 本の `xctrace_alloc_stats_*.xml`

</details>
