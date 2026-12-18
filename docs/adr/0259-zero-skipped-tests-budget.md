# ADR 0259: テストの skip 0 件を予算に追加する

Status: proposed

## 文脈

テストの skip は、実装や検証の欠落をテスト成功のまま隠すため、継続的に 0 件へ保つ必要がある。
現在の sofel には予算の一覧（`docs/budgets.md`）が無く、テストの skip 件数を機械的に数えて監視する仕組みも存在しない。

また、既存の CI では、テストデータや外部ツールが欠けた環境でテスト関数が何も検査せず早期リターンして成功扱いになる箇所（以下、無言スキップと呼ぶ）や、ワークフローから一度も呼ばれない `#[ignore]` テストが残っている。
そのため、単なる実行ログの集計ではなく、未実行の `#[ignore]` や CI 未強制の無言スキップを含めて skip 件数を 0 件以下に抑える予算と計測および報告の仕組みを導入する。

この ADR は、`docs/budgets.md` の新設、「テストの skip」の定義と計測スクリプトの仕様、既存の skip 要因の解消、および dotfiles の `bin/budget-check` を動かす分離ワークフローの追加を決める。

## 調査した事項

### 予算の一覧と `bin/budget-check` の仕様

sofel には現在 `docs/budgets.md` が無い（[ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md#L119)）。
一方で、tett23/dotfiles（確認時点の HEAD は `fc39cd029f784c4dfd04776ecd2cf1d7846d3032`）の `bin/budget-check` は、見出し行 `| 名前 | 指標と単位 | 比較 | 値 | 計測のコマンド | ADR |` を持つ表を読み取る（[dotfiles ADR 0128](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0128-budget-check-in-ci.md)）。

`bin/budget-check` は、表の各セルから前後の空白とインラインコード記号（`` ` ``）を除き、`\|` を `|` に戻した上で、リポジトリのルートで計測のコマンドを実行する。
実行時にはトークン用の環境変数（`GH_TOKEN`、`GITHUB_TOKEN`、`GH_ENTERPRISE_TOKEN`、`GITHUB_ENTERPRISE_TOKEN`）を `unset` したサブシェル `sh -c "$cmd" 2>/dev/null` を使い、標準出力の最後の空でない行を数値（正規表現 `^-?[0-9]+(\.[0-9]+)?$`）として解釈する。
コマンドが非 0 の終了コードで終わった場合、または最終行が数値でない場合、`bin/budget-check` は予算違反の issue を立てずエラー（`E` 行、終了コード 1）として扱う。

また、CI で計測コマンドに書き込みトークンを見せないため、`bin/budget-check` は `--measure-to <結果のファイル>` と `--report-from <結果のファイル>` の二段階分離を必須としている（[dotfiles ADR 0132](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0132-budget-check-separate-measure-and-report.md)）。
`--measure-to` は `gh` を呼ばずに結果ファイルを出力し、`--report-from` は対象リポジトリをチェックアウトせず計測コマンドも動かさずに、`budget-violation` ラベルの issue（題は `予算違反: <名前> (<相対パス>)`）を作成または更新する。

### 既存のワークフロー保護と文書のみ変更の判定

sofel の [`.github/workflows/ci-failure.yml`](../../.github/workflows/ci-failure.yml) と [`.github/workflows/bench-compare.yml`](../../.github/workflows/bench-compare.yml) の `report` ジョブは、[ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md#L124-L127) の I1〜I4 によって保護されている。
特に [`scripts/ci/test-ci-failure-workflow.sh`](../../scripts/ci/test-ci-failure-workflow.sh#L105-L117) の `check_i4` は、`.github/workflows/*.yml` 全ファイルから `issues: write` 権限を持つジョブを列挙し、`{bench-compare.yml/report, ci-failure.yml/report}` と完全一致することを検証している。
そのため、`issues: write` を持つ予算報告ジョブと `docs/budgets.md` および `bin/budget-check` を新しく追加するには、[ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md) の「不変条件 (I4)」および「実装しないこと」の予算導入見送り記述（[ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md#L119)）への置換記録と、当該テストの更新が要る。

[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L23-L45) は、`changes` ジョブで [`ci/documentation-only.rules`](../../ci/documentation-only.rules) に基づき文書だけの変更を判定し、`docs_only == 'true'` のときは `rust`、`generators`、`conformance`、`wasm`、`wasm-simd128`、`fuzz`、`bench`、`capi-wasm` の 8 ジョブを省いて `adr` と `ci-result` のみを実行する（[ADR 0032](0032-documentation-only-ci.md)、[ADR 0034](0034-ci-document-input-classification.md)）。
[`ci/documentation-only.rules`](../../ci/documentation-only.rules#L3) の 3 行目は `document	docs/` を指定しているため、`docs/budgets.md` だけの変更は `docs_only=true` と判定される。

### `#[ignore]` テストの実行状況

リポジトリ内の全 `#[ignore]` 属性付き Rust テストは、次の 8 ファイル 12 関数である。

| ファイルと行 | テスト関数 | CI での `--ignored` 実行状況 |
| --- | --- | --- |
| [`crates/sofel-geom/tests/float_math.rs`](../../crates/sofel-geom/tests/float_math.rs#L71) | `adr0095_i1_sqrtf_all_f32` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L64)（`rust` ジョブ）で実行中 |
| [`crates/sofel-inflate/tests/reference.rs`](../../crates/sofel-inflate/tests/reference.rs#L9) | `i1_i3_pinned_reference_streams` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L239)（`conformance` の `matrix.extra`）で実行中 |
| [`crates/sofel-conformance/tests/vector_page.rs`](../../crates/sofel-conformance/tests/vector_page.rs#L37) | `adr0068_i1_vector_page_pdf_quadratics_match_harfbuzz_pixels` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L247)（Linux `conformance` の `matrix.extra`）で実行中 |
| [`crates/sofel-conformance/tests/vector_page.rs`](../../crates/sofel-conformance/tests/vector_page.rs#L99) | `adr0068_i1_vector_page_pdf_paints_translucent_paths_in_order` | 同上で実行中 |
| [`crates/sofel-conformance/tests/freetype_sbit.rs`](../../crates/sofel-conformance/tests/freetype_sbit.rs#L371) | `adr0066_i1_sbit_png_matches_freetype_color_rows` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L255)（Linux `conformance` の `matrix.extra`）で実行中 |
| [`crates/sofel-conformance/tests/freetype_sbit.rs`](../../crates/sofel-conformance/tests/freetype_sbit.rs#L426) | `adr0072_i2_sbix_gallery_strike_origin_and_pixels` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L295)（Linux `conformance` の `matrix.extra`）で実行中 |
| [`crates/sofel-conformance/tests/gallery_colr_pixels.rs`](../../crates/sofel-conformance/tests/gallery_colr_pixels.rs#L175) | `adr0066_i2_all_colrv1_pixel_glyphs_match_harfbuzz_raster` | [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L307)（Linux `conformance` の `matrix.extra`）で実行中 |
| [`tools/font-gallery/tests/color_gallery.rs`](../../tools/font-gallery/tests/color_gallery.rs#L56) | `adr0072_i4_i5_published_color_cards_match_solo_and_shaped_glyphs` | [`scripts/render-font-gallery.sh`](../../scripts/render-font-gallery.sh#L34)（[`ci.yml`](../../.github/workflows/ci.yml#L314) の `matrix.extra`）で実行中 |
| [`tools/font-gallery/tests/color_gallery.rs`](../../tools/font-gallery/tests/color_gallery.rs#L151) | `adr0077_i1_i2_noto_color_emoji_pixels_and_published_cards` | 同上で実行中 |
| [`tools/font-gallery/tests/derived.rs`](../../tools/font-gallery/tests/derived.rs#L630) | `adr0083_a1_cff_random_card_has_four_equal_r` | 同上で実行中 |
| [`tools/font-gallery/tests/derived.rs`](../../tools/font-gallery/tests/derived.rs#L652) | `adr0084_a1_rand_card_mixes_alternates` | 同上で実行中 |
| [`crates/sofel-shape/tests/inhouse_smoke.rs`](../../crates/sofel-shape/tests/inhouse_smoke.rs#L140) | `inhouse_smoke` | 未実行（CI でもどのスクリプトでも呼ばれていない） |

`inhouse_smoke` はファイル冒頭の注釈（[`crates/sofel-shape/tests/inhouse_smoke.rs`](../../crates/sofel-shape/tests/inhouse_smoke.rs#L1-L4)）にも記されているとおり開発時の簡易確認用であり、HarfBuzz `in-house` スイートの実際の網羅検証は [`crates/sofel-conformance/tests/harfbuzz_shape.rs`](../../crates/sofel-conformance/tests/harfbuzz_shape.rs) が実行している。

### 環境変数による条件付きスキップと無言スキップの実態

[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L61) の `rust` ジョブは、テストデータを持たず debug ビルドで [`Cargo.toml`](../../Cargo.toml#L5) の `default-members`（29 クレート）を実行するため、`SOFEL_REQUIRE_TESTDATA` と `SOFEL_REQUIRE_EXTRA_FONTS` のいずれも未設定で走る。
同ジョブの `Test scripts`（[`scripts/run-tests.sh`](../../scripts/run-tests.sh)）は `SOFEL_REQUIRE_GHC_WASM` 未設定のため [`scripts/tests/test-adr0105-i1-i2-ghc-wasm-link.sh`](../../scripts/tests/test-adr0105-i1-i2-ghc-wasm-link.sh#L24-L29) をスキップし（[`.github/workflows/ghc-wasm.yml`](../../.github/workflows/ghc-wasm.yml#L50) が `SOFEL_REQUIRE_GHC_WASM: '1'` 付きで実行している）、[`scripts/test-capi.sh`](../../scripts/test-capi.sh) もテストデータ無しのため [`crates/sofel-capi/tests/c/test.c`](../../crates/sofel-capi/tests/c/test.c#L2812-L3908) の該当検査をスキップする。

一方、テストデータを取得する `conformance` ジョブ（`matrix.extra`）、`wasm` ジョブ、`capi-wasm` ジョブでも、次の問題が残っている。

1. `conformance`（`matrix.extra`）で `SOFEL_REQUIRE_TESTDATA=1` 付きで実行されているのは `sofel-conformance --test common_face`、`sofel-capi --test {common_face, fixture, variation, ft_metrics, adr0104}`、`scripts/test-capi.sh`、`sofel-outline --test cff_hash`、`sofel-shape --test shape_hash` だけである（[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L286-L430)）。
   次のクレートおよびファイルの `SOFEL_REQUIRE_TESTDATA` / `SOFEL_REQUIRE_EXTRA_FONTS` / `cfg!(debug_assertions)` 依存テストは、CI の全ジョブを通じて一度も必須実行されていない。
   - `sofel-outline`: [`tests/adr0250_allocation.rs`](../../crates/sofel-outline/tests/adr0250_allocation.rs#L72)、[`tests/hb_cff_path.rs`](../../crates/sofel-outline/tests/hb_cff_path.rs#L37)、[`tests/autohint_cache.rs`](../../crates/sofel-outline/tests/autohint_cache.rs#L39)、[`tests/tt_hint.rs`](../../crates/sofel-outline/tests/tt_hint.rs#L211)、[`src/tt_policy.rs`](../../crates/sofel-outline/src/tt_policy.rs#L733)、[`src/autofit/tests.rs`](../../crates/sofel-outline/src/autofit/tests.rs#L24)
   - `sofel-shape`: [`tests/adr0127_chain_rules.rs`](../../crates/sofel-shape/tests/adr0127_chain_rules.rs#L467-L468)（`cfg!(debug_assertions)` でもスキップ）、[`src/plan.rs`](../../crates/sofel-shape/src/plan.rs#L837)、[`src/layout/mod.rs`](../../crates/sofel-shape/src/layout/mod.rs#L1074)
   - `sofel-subset`: [`tests/adr0219.rs`](../../crates/sofel-subset/tests/adr0219.rs#L455)、[`tests/adr0225.rs`](../../crates/sofel-subset/tests/adr0225.rs#L54)、[`tests/adr0234.rs`](../../crates/sofel-subset/tests/adr0234.rs#L78)
   - `sofel-font`: [`tests/names.rs`](../../crates/sofel-font/tests/names.rs#L352)、[`tests/adr0220.rs`](../../crates/sofel-font/tests/adr0220.rs#L704)
   - `sofel-read`: [`tests/feature_variations.rs`](../../crates/sofel-read/tests/feature_variations.rs#L263)、[`tests/adr0225.rs`](../../crates/sofel-read/tests/adr0225.rs#L301)、[`tests/cff.rs`](../../crates/sofel-read/tests/cff.rs#L2599)
   - `sofel-cli`: [`tests/shape_cmd.rs`](../../crates/sofel-cli/tests/shape_cmd.rs#L85)（85、737 行）、[`tests/svg_color_raster.rs`](../../crates/sofel-cli/tests/svg_color_raster.rs#L278)
   - `sofel-capi`: [`tests/container.rs`](../../crates/sofel-capi/tests/container.rs#L116)、[`tests/adr0110.rs`](../../crates/sofel-capi/tests/adr0110.rs#L218)（218、265 行）、[`tests/adr0114.rs`](../../crates/sofel-capi/tests/adr0114.rs#L453)
2. 強制用の環境変数すら見ずに、ファイル不在で無言リターンまたはスキップする箇所が次のとおり存在する。
   - [`crates/sofel-cli/tests/subset_args.rs`](../../crates/sofel-cli/tests/subset_args.rs#L57-L68)（`SOFEL_REQUIRE_TESTDATA` を確認せず `skipped:` を出力して戻る）
   - [`crates/sofel-glyph-render/tests/text_image.rs`](../../crates/sofel-glyph-render/tests/text_image.rs#L1068-L1081)（`Roboto-Regular.ttf` 不在を無視）
   - [`crates/sofel-shape/src/layout/context_index_tests.rs`](../../crates/sofel-shape/src/layout/context_index_tests.rs#L623-L647)（実フォント不在で `continue`）
   - [`crates/sofel-conformance/tests/slot_synthetic_reference.rs`](../../crates/sofel-conformance/tests/slot_synthetic_reference.rs#L10-L41)（`Roboto-Regular.ttf` 不在で `Ok(())` を返す）
   - [`crates/sofel-subset/tests/adr0219.rs`](../../crates/sofel-subset/tests/adr0219.rs#L511-L517)、[`crates/sofel-subset/tests/adr0236.rs`](../../crates/sofel-subset/tests/adr0236.rs#L188-L196)、[`crates/sofel-capi/tests/adr0114.rs`](../../crates/sofel-capi/tests/adr0114.rs#L459-L462)、[`crates/sofel-capi/tests/fixture.rs`](../../crates/sofel-capi/tests/fixture.rs#L2264-L2284)（`hb-dump` 不在時に HarfBuzz 比較を飛ばす）
   - [`crates/sofel-conformance/tests/common_face.rs`](../../crates/sofel-conformance/tests/common_face.rs#L34)（34、106、328、581 行）および [`crates/sofel-conformance/tests/legacy_faces.rs`](../../crates/sofel-conformance/tests/legacy_faces.rs#L271)（271、332、440 行）は、`SOFEL_FT_BROTLI_DUMP` または `SOFEL_FT_PNG_DUMP` 未設定時に `.woff2` と `.ttf` の比較を飛ばしている。両テストは macOS `rest`（[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L288-L289) の `common_face`、同 [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L374) から呼ぶ [`scripts/test-conformance.sh`](../../scripts/test-conformance.sh#L123)）および Linux `rest`（[`scripts/test-conformance.sh`](../../scripts/test-conformance.sh#L123)）でこれらの環境変数なしのまま実行されている。
   - [`crates/sofel-conformance/tests/ps_native_corpus.rs`](../../crates/sofel-conformance/tests/ps_native_corpus.rs#L338-L344)、[`crates/sofel-conformance/tests/ps_properties.rs`](../../crates/sofel-conformance/tests/ps_properties.rs#L587-L636)、[`crates/sofel-conformance/tests/ps_properties_bitmap.rs`](../../crates/sofel-conformance/tests/ps_properties_bitmap.rs#L379-L388) は、`SOFEL_PS_NATIVE_CORPUS` 未設定時に `HangingS.cid` 比較を飛ばしており、CI ではこの環境変数が未設定のため常に 0 件比較となる。
     一方で、`HangingS.cid` は `googlefonts/fontations`（コミット `a03c116fc556eee57feabde558aa245a66c4d7f1`、`font-test-data/test_data/type1/HangingS.cid`、3076 バイト、SHA-256 `2cfd05e82523c0a027e6f90780c4bae95c4347248e8aeac1c9f645ce553781ac`）および `freetype/freetype2-testing` に収録されており、作者の Ben Wagner（`bungeman`、Copyright 2015 Google）が [Savannah bug #46486](https://savannah.nongnu.org/bugs/?46486) で SIL Open Font License 1.1 であることを明言している。
     OFL 1.1 本文は `spdx/license-list-data`（コミット `8ef412df51e71cd92dafdf837676973375627222`、`text/OFL-1.1.txt`、4016 バイト、SHA-256 `8eea8287e5876b539670cadb82e99f9a7afddec6f6730811be1daf25d2e9bcfd`）から取得でき、[`scripts/fetch-fonts.sh`](../../scripts/fetch-fonts.sh#L50) が `fonts.lock` 内のハッシュ重複を禁じるため固有のライセンスファイルとして登録できる。
     また、[`crates/sofel-conformance/tests/extra_structure.rs`](../../crates/sofel-conformance/tests/extra_structure.rs#L32) が `fonts.lock` の登録行数を `30` に、[`crates/sofel-conformance/tests/extra_registry.rs`](../../crates/sofel-conformance/tests/extra_registry.rs#L37) が登録フォント総数を `22`、同 44 行目が `legacy` 件数を `9` にアサートしている。
3. `capi-wasm` ジョブ（[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L727-L730)）は `extra-fonts` を取得せず `SOFEL_REQUIRE_EXTRA_FONTS` も設定しないため、[`crates/sofel-capi/tests/c/test.c`](../../crates/sofel-capi/tests/c/test.c#L3771-L3908) の追加フォント試験をスキップしている。

なお、[`fuzz-hb/tests/`](../../fuzz-hb/tests) の `adr0225.rs`、`adr0234.rs`、`adr0235.rs` も `SOFEL_REQUIRE_TESTDATA` を参照するが、`fuzz-hb/Cargo.toml` の単体テストは [適合テストと性能計測の仕様](../specifications/verification.md#L116) で手元実行と定めている。

### `sofel-conformance` 内の既知で意図的な内部ケース除外

次の記述は外部データ欠如や未実行によるテストスキップではなく、実行中の `#[test]` 関数が仕様どおり内部ケースを選別し件数や期待値をアサートしている処理である。

- [`crates/sofel-conformance/tests/harfbuzz_jstf.rs`](../../crates/sofel-conformance/tests/harfbuzz_jstf.rs#L47-L69): HarfBuzz がサニタイズで捨てる `script-out-of-bounds` のみを `skipped` に集め、`assert_eq!` で一致を検査する。
- [`crates/sofel-conformance/tests/harfbuzz_shape.rs`](../../crates/sofel-conformance/tests/harfbuzz_shape.rs#L111-L114): システム絶対パス行と `text-rendering-tests/DISABLED` を除いた上で、期待失敗台帳を含め全件を検査する。
- [`crates/sofel-conformance/tests/harfbuzz_subset.rs`](../../crates/sofel-conformance/tests/harfbuzz_subset.rs#L197-L260): `SubsetError::Unsupported` を返したフォントを数えつつ対応全フォントを検査する。
- [`crates/sofel-conformance/tests/harfbuzz_extents.rs`](../../crates/sofel-conformance/tests/harfbuzz_extents.rs#L91-L138): `header xMin` が最小でないグリフを除く。
- [`crates/sofel-conformance/tests/glyf_geometry_corpus.rs`](../../crates/sofel-conformance/tests/glyf_geometry_corpus.rs#L54-L180): VARC 対象グリフを VARC 専用試験へ委ねて除く。
- [`crates/sofel-conformance/tests/glyph_render_unchanged.rs`](../../crates/sofel-conformance/tests/glyph_render_unchanged.rs#L65-L169): sweep gradient グリフを除き、除外数を含めて期待ハッシュと照合する。

## 実装すること

### 予算の一覧 (`docs/budgets.md`)

リポジトリルートに `docs/budgets.md` を新設し、次の予算表を置く。

```markdown
# 予算の一覧

| 名前 | 指標と単位 | 比較 | 値 | 計測のコマンド | ADR |
| --- | --- | --- | --- | --- | --- |
| テストの skip | 件 | <= | 0 | `sh scripts/ci/count-test-skips.sh` | ADR 0259 A1 |
```

### テストの skip 件数の定義と計測スクリプト (`scripts/ci/count-test-skips.sh`)

「テストの skip 件数」は、次の 3 分類の合計件数（非負整数）として定義する。
検査対象とするリポジトリ内のコードとスクリプトの集合（以下「対象木」と呼ぶ）は、`crates/`（ワークスペース全 30 クレート）、`tools/`（`font-gallery`、`gen-unicode`、`gen-ot-tag`、`gen-machine`）、`fuzz/`、`bench/`、および `scripts/tests/` とする。

1. CI で実行されない `#[ignore]` テスト（1 関数あたり 1 件）:
   対象木内の `.rs` ファイル（`target/` を除く）から、`#[test]` 属性と `#[ignore]`（`#[ignore = "..."]` を含む）属性を持つテスト関数を抽出する。
   コメント行、文字列リテラル、`#[rustfmt::skip]` などの非テスト属性は無視する。
   抽出した各テストについて、`.github/workflows/*.yml` またはそこから呼ばれる `scripts/*.sh`（`scripts/tests/` を除く）に、`--ignored` 付きでそのパッケージとテストターゲットを実行するコマンドが存在しない場合、1 件に数える。
   コマンドが関数名フィルタを引数に持つ場合は、Cargo の libtest と同じ部分文字列一致（[`ci.yml`](../../.github/workflows/ci.yml#L255) の `i1_sbit_png` 等）も一致として認める。
2. 無言スキップと CI 強制漏れの箇所（1 箇所あたり 1 件）:
   次の 2a と 2b をそれぞれ数える。
   - 2a（無言スキップ）: 対象木内のテストファイルおよびテストモジュール（`crates/*/tests/*.rs`、`crates/*/src/`、`tools/*/tests/*.rs`、`tools/*/src/`、`fuzz/tests/*.rs`、`fuzz/src/`、`bench/tests/*.rs`、`bench/src/` 配下の `#[cfg(test)]` ブロックと `#[test]` 関数および `#[path = ...]` や `mod` 経由で取り込まれるテストファイル、`crates/sofel-capi/tests/c/*.c`、`scripts/tests/test-*.sh`）において、外部データや外部ツールの不在（`SOFEL_TESTDATA`、`target/testdata`、`extra-fonts`、`SOFEL_FT_DUMP`、`SOFEL_FT_BROTLI_DUMP`、`SOFEL_FT_PNG_DUMP`、`SOFEL_HB_DUMP`、`SOFEL_PS_NATIVE_CORPUS`、`SOFEL_GHC_WASM`）または肯定形の `cfg!(debug_assertions)` を理由にテストを中断または通過（`return`、`continue`、`None`、`exit 0`）し、かつ対応する `SOFEL_REQUIRE_*` 環境変数による失敗強制を持たない箇所を 1 件に数える。
     否定形の `!cfg!(debug_assertions)` を性能計測アサート条件（[`adr0180_tt_limits.rs`](../../crates/sofel-conformance/tests/adr0180_tt_limits.rs#L215) 等）に使う箇所、イテレータの `.skip(...)` や `.skip_while(...)`、`#[rustfmt::skip]`、テスト名 `*_skips_*`、`scripts/tests/test-ci-result.sh` 内の状態文字列 `skipped`、および「調査した事項」に挙げた `sofel-conformance` 内の既知で意図的な内部ケース除外（外部データや外部ツールの不在を理由に中断する分岐を持たないため構造的に対象外）は、ファイルパスによらず数えない。
   - 2b（`SOFEL_REQUIRE_*` の CI 強制漏れ）: `SOFEL_REQUIRE_TESTDATA`、`SOFEL_REQUIRE_EXTRA_FONTS`、`SOFEL_REQUIRE_HB_DUMP`、`SOFEL_REQUIRE_GHC_WASM` のいずれかを参照する各パッケージ（またはテストスクリプト）について、`.github/workflows/*.yml` に対応するパッケージ（または全ワークスペース実行）と `SOFEL_REQUIRE_*=1`（`'1'` を含む）の組み合わせが存在しない場合、1 箇所につき 1 件に数える。
3. CI ワークフローとテスト実行スクリプトにおける `--skip` 指定（1 箇所あたり 1 件）:
   `.github/workflows/*.yml` およびテスト実行スクリプト（`scripts/run-tests.sh`、`scripts/test-*.sh`、`scripts/render-font-gallery.sh`）の中で、`cargo test` またはテスト実行バイナリの引数に `--skip` を渡している箇所を 1 件に数える。

`scripts/ci/count-test-skips.sh` は POSIX の `sh` と `awk` で実装し、リポジトリルートから引数なしで動かしたとき、検出した各スキップ箇所の内訳（`<種別>\t<file:line>\t<識別子>`）を標準エラーに出力し、合計件数の整数のみを標準出力の最終行に出力して終了コード 0 で終了する。
`--root <ディレクトリ>` で対象木を切り替えられるようにし（境界入力の単体テスト用）、`--help` には使い方と終了コードを出力する。
引数誤りや対象木の欠落など計測自体が不能な場合だけ非 0 で終了する。

### 既存の skip と無言スキップの解消

次の変更を行い、通常時の `sh scripts/ci/count-test-skips.sh` の出力を `0` にする。

1. 未実行 `#[ignore]` の解消:
   [`crates/sofel-shape/tests/inhouse_smoke.rs`](../../crates/sofel-shape/tests/inhouse_smoke.rs) を削除する。
   HarfBuzz `in-house` スイートの実際の適合検査は [`crates/sofel-conformance/tests/harfbuzz_shape.rs`](../../crates/sofel-conformance/tests/harfbuzz_shape.rs) が継続して担う。
2. `HangingS.cid` の正式登録と `SOFEL_PS_NATIVE_CORPUS` スキップの解消:
   - [`fonts.lock`](../../fonts.lock) に `hangings-cid`（`https://raw.githubusercontent.com/googlefonts/fontations/a03c116fc556eee57feabde558aa245a66c4d7f1/font-test-data/test_data/type1/HangingS.cid`、SHA-256 `2cfd05e82523c0a027e6f90780c4bae95c4347248e8aeac1c9f645ce553781ac`、3076 バイト、保存先 `fonts/HangingS.cid`）と `hangings-license`（`https://raw.githubusercontent.com/spdx/license-list-data/8ef412df51e71cd92dafdf837676973375627222/text/OFL-1.1.txt`、SHA-256 `8eea8287e5876b539670cadb82e99f9a7afddec6f6730811be1daf25d2e9bcfd`、4016 バイト、保存先 `licenses/hangings-OFL.txt`）の 2 行を追加する。
   - [`conformance/fonts.tsv`](../../conformance/fonts.tsv) に `hangings-cid`（参照 ID `hangings-cid`、アーカイブ部材 `-`、パス `fonts/HangingS.cid`、上記 SHA-256、ライセンス ID `hangings-license`、機能 `legacy`）の 1 行を追加し、[`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) に著作権表示と SIL OFL 1.1 本文を追記する。
   - [`crates/sofel-conformance/tests/extra_structure.rs`](../../crates/sofel-conformance/tests/extra_structure.rs#L32) の件数アサートを `30` から `32` に更新し、[`crates/sofel-conformance/tests/extra_registry.rs`](../../crates/sofel-conformance/tests/extra_registry.rs#L37) の登録フォント総数アサート（37 行）を `22` から `23` に、同 `legacy` 件数アサート（44 行）を `9` から `10` に更新する。
   - [`crates/sofel-conformance/tests/ps_native_corpus.rs`](../../crates/sofel-conformance/tests/ps_native_corpus.rs#L338-L344)、[`crates/sofel-conformance/tests/ps_properties.rs`](../../crates/sofel-conformance/tests/ps_properties.rs#L587-L636)、[`crates/sofel-conformance/tests/ps_properties_bitmap.rs`](../../crates/sofel-conformance/tests/ps_properties_bitmap.rs#L379-L388) から `SOFEL_PS_NATIVE_CORPUS` 未設定時の早期リターンを外し、`sofel_conformance::paths::testdata().join("extra-fonts/fonts/HangingS.cid")` を直接読み込んで常に実行する。
   - [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L282) の `Compare real legacy fonts with FreeType` ステップから `adr0064_i1_real_type1_corpus_matches_freetype` の関数名フィルタを外し、`--test ps_native_corpus` 全体（Type 1 と CID の両方）を実行する。ステップ名は変えないため [`scripts/tests/test-adr0199-i1-i5-linux-conformance.sh`](../../scripts/tests/test-adr0199-i1-i5-linux-conformance.sh#L282) には干渉しない。
3. 無言スキップの統一:
   - [`crates/sofel-cli/tests/subset_args.rs`](../../crates/sofel-cli/tests/subset_args.rs#L57-L68) は `SOFEL_TESTDATA` を参照し、欠落時は `SOFEL_REQUIRE_TESTDATA` 設定時に `panic!` する。
   - [`crates/sofel-glyph-render/tests/text_image.rs`](../../crates/sofel-glyph-render/tests/text_image.rs#L1068-L1081) と [`crates/sofel-shape/src/layout/context_index_tests.rs`](../../crates/sofel-shape/src/layout/context_index_tests.rs#L623-L647) は、対象フォント欠落時に `SOFEL_REQUIRE_TESTDATA` 設定時なら `panic!` する。
   - [`crates/sofel-conformance/tests/slot_synthetic_reference.rs`](../../crates/sofel-conformance/tests/slot_synthetic_reference.rs#L10-L41) は `Roboto-Regular.ttf` 不在時に `Ok(())` で抜ける分岐を廃し、`sofel_conformance::paths::require` で失敗させる。
   - [`crates/sofel-subset/tests/adr0219.rs`](../../crates/sofel-subset/tests/adr0219.rs#L511-L517)、[`crates/sofel-subset/tests/adr0236.rs`](../../crates/sofel-subset/tests/adr0236.rs#L188-L196)、[`crates/sofel-capi/tests/adr0114.rs`](../../crates/sofel-capi/tests/adr0114.rs#L459-L462)、[`crates/sofel-capi/tests/fixture.rs`](../../crates/sofel-capi/tests/fixture.rs#L2264-L2284) は、`hb-dump` 不在時に `SOFEL_REQUIRE_HB_DUMP` が設定されていれば `panic!` する。
   - [`crates/sofel-conformance/tests/common_face.rs`](../../crates/sofel-conformance/tests/common_face.rs#L34)（34、106、328、581 行）および [`crates/sofel-conformance/tests/legacy_faces.rs`](../../crates/sofel-conformance/tests/legacy_faces.rs#L271)（271、332、440 行）で `SOFEL_FT_BROTLI_DUMP` または `SOFEL_FT_PNG_DUMP` 未設定時に `.woff2` と `.ttf` を飛ばす分岐を廃止し、それらの検査を専用の `#[ignore]` テスト関数へ分離した上で `SOFEL_FT_BROTLI_DUMP` と `SOFEL_FT_PNG_DUMP` を必須化する。
     分離した `#[ignore]` テストは [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) の `conformance` ジョブ（`if: matrix.extra && runner.os == 'Linux'`）で `--ignored` を付けて実行し、macOS `rest` および Linux `rest` の通常実行で無言スキップが起きない構造にする。
4. CI での必須環境変数付き実行の網羅:
   - [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) の `conformance` ジョブ（`if: matrix.extra`）に、[ADR 0199](0199-linux-only-conformance-on-pull-requests.md) の既存ステップ名および [`scripts/tests/test-adr0199-i1-i5-linux-conformance.sh`](../../scripts/tests/test-adr0199-i1-i5-linux-conformance.sh#L272-L325) の検証対象を変えず、`Build reference tools`（[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L356-L357)）および `Test the C ABI's shaping and subsetting`（[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L421)）より後に新しいステップ `Test workspace crates with required test data` を追加する。
     このステップでは `SOFEL_REQUIRE_TESTDATA: '1'`、`SOFEL_REQUIRE_EXTRA_FONTS: '1'`、`SOFEL_REQUIRE_HB_DUMP: '1'`、`SOFEL_FT_DUMP: ${{ github.workspace }}/target/ft-dump/ft-dump`、および `SOFEL_HB_DUMP: ${{ github.workspace }}/target/hb-dump/hb-dump` を設定して `cargo test --release --workspace --exclude sofel-conformance` を実行する。
   - 同ジョブの `Test the C ABI's shaping and subsetting` ステップにも `SOFEL_REQUIRE_HB_DUMP: '1'` と `SOFEL_HB_DUMP: ${{ github.workspace }}/target/hb-dump/hb-dump` を渡す。
   - [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml#L727-L730) の `capi-wasm` ジョブに `extra-fonts` のキャッシュ復元と `scripts/fetch-fonts.sh` 実行および `SOFEL_REQUIRE_EXTRA_FONTS: '1'` を追加し、あわせて [`scripts/test-capi.sh`](../../scripts/test-capi.sh#L101-L108) の `run_wasm` に `SOFEL_REQUIRE_EXTRA_FONTS` が設定されているとき `--env SOFEL_REQUIRE_EXTRA_FONTS=1` を `wasmtime` へ渡す処理を追加して、[`crates/sofel-capi/tests/c/test.c`](../../crates/sofel-capi/tests/c/test.c#L3771-L3908) の追加フォント試験も省略なく実行する。

### 予算計測および報告ワークフロー (`.github/workflows/budget.yml`) と既存検査の更新

1. 新しいワークフロー `.github/workflows/budget.yml` を追加する。
   起動条件は `push`（`branches: [main]`）、`pull_request`、`workflow_dispatch` とし、パスフィルターおよび `docs_only` 条件は付けない。
   これにより、`docs/budgets.md` のみを変更するプルリクエストや push でも `bin/budget-check` の検査は省略されない。
2. `.github/workflows/budget.yml` は [dotfiles ADR 0132](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0132-budget-check-separate-measure-and-report.md) に従い、計測と報告の 2 ジョブに分離する。
   `tett23/dotfiles` のチェックアウト先 `path` は既存の [`.github/workflows/ci-failure.yml`](../../.github/workflows/ci-failure.yml#L31) および [`.github/workflows/bench-compare.yml`](../../.github/workflows/bench-compare.yml#L213) と統一して `.ci-tools` とする。
   - `budget-measure` ジョブ: 権限は `contents: read` のみとする。sofel と `tett23/dotfiles`（40 桁コミット SHA `fc39cd029f784c4dfd04776ecd2cf1d7846d3032` 固定、`path: .ci-tools`）の双方を `persist-credentials: false` でチェックアウトし、`.ci-tools/bin/budget-check --measure-to "$RUNNER_TEMP/budget/results"` を実行して、結果ファイルを `budget-results` アーティファクトとしてアップロードするとともにジョブサマリー（`$GITHUB_STEP_SUMMARY`）へ計測値を出力する。
   - `budget-report` ジョブ（`needs: budget-measure`、`if: ${{ github.event_name != 'pull_request' }}`）: 権限は `contents: read` と `issues: write` のみとし、`concurrency: group: budget-${{ github.repository }}` を設定する。sofel をチェックアウトせず `tett23/dotfiles` のみを同コミット SHA 固定、`path: .ci-tools`、かつ `persist-credentials: false` でチェックアウトし、`budget-results` をダウンロードして `--fail-on-violation` を付けずに `.ci-tools/bin/budget-check --report-from "$RUNNER_TEMP/budget/results"`（`GH_TOKEN` と `GH_REPO` を設定）を実行する。違反時は `budget-violation` ラベルの issue `予算違反: テストの skip (docs/budgets.md)` を作成または更新するだけとし、超過によってジョブや PR を失敗させない。
3. [`ci/documentation-only.rules`](../../ci/documentation-only.rules) は既存の `document	docs/` を維持し、[`ci.yml`](../../.github/workflows/ci.yml) の 8 つのビルドおよびテストジョブは `docs/budgets.md` のみの変更時には引き続き省略する。
   独立した `.github/workflows/budget.yml` が `docs/budgets.md` の変更時にも必ず `bin/budget-check` を実行するため、`docs-ci` の規則（ビルドとテストの省略および独立した予算検査の継続）を満たす。
4. [ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md) との整合のため、実装時に [ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md) のステータスを `superseded [{"part":"不変条件 (I4)","by":["docs/adr/0259-zero-skipped-tests-budget.md"],"kind":"replace"},{"part":"実装しないこと (予算の一覧と bin/budget-check の導入)","by":["docs/adr/0259-zero-skipped-tests-budget.md"],"kind":"replace"}]` に更新する。
   あわせて [`scripts/ci/test-ci-failure-workflow.sh`](../../scripts/ci/test-ci-failure-workflow.sh#L95-L117) を更新し、`check_i3` が `budget.yml` の `budget-report` にも `dotfiles` 固定チェックアウト、`persist-credentials: false`、および `cargo` 非実行を検査し、`check_i4` が `issues: write` を持つジョブ集合を `{bench-compare.yml/report, budget.yml/budget-report, ci-failure.yml/report}` として検査するようにする。

### 仕様書の更新

[`docs/specifications/verification.md`](../../docs/specifications/verification.md) の「正しさの検査」節に、予算の一覧（`docs/budgets.md`）、テストの skip 0 件予算、`scripts/ci/count-test-skips.sh` の定義、`.github/workflows/budget.yml` による計測と報告の 2 ジョブ分離実行（`budget-measure` によるサマリー出力および `budget-report` による `budget-violation` issue 記録のみ）、[`fonts.lock`](../../fonts.lock) への `HangingS.cid` 登録による実 CID フォント照合、および [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) で `SOFEL_REQUIRE_TESTDATA=1`、`SOFEL_REQUIRE_EXTRA_FONTS=1`、`SOFEL_REQUIRE_HB_DUMP=1` を全対象クレートに強制する運用を追記し、この ADR、ならびに [dotfiles ADR 0128](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0128-budget-check-in-ci.md)、[dotfiles ADR 0132](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0132-budget-check-separate-measure-and-report.md)、[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0166-accept-adrs-with-measured-conditions.md) へのリンクを付ける。
また、[`docs/specifications/verification.md`](../../docs/specifications/verification.md#L59) や関連記述において [ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md) の記述と矛盾しないことを確かめる。

## 実装しないこと

- 予算超過時に `--fail-on-violation` を渡してプルリクエストや CI のジョブを失敗させること（違反は `budget-report` による `budget-violation` issue の作成およびコメントだけで追う）。

- `bin/budget-check` の計測ジョブ（`budget-measure`）の中で `cargo test` や適合テスト全体を再実行すること。
  テスト自体の実行と `SOFEL_REQUIRE_*` の強制は [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) および [`.github/workflows/ghc-wasm.yml`](../../.github/workflows/ghc-wasm.yml) が担い、`scripts/ci/count-test-skips.sh` は構造と CI 定義から skip 件数を数える。
- `sofel-conformance` 内の既知で意図的な内部ケース除外（`harfbuzz_jstf.rs`、`harfbuzz_shape.rs`、`harfbuzz_subset.rs`、`harfbuzz_extents.rs`、`glyf_geometry_corpus.rs`、`glyph_render_unchanged.rs`）を skip に数えること、または削除すること。
- [`fuzz-hb/Cargo.toml`](../../fuzz-hb/Cargo.toml) の単体テストを CI 常時実行へ組み込むこと（[仕様書](../specifications/verification.md#L116) のとおり手元実行のままとする）。
- ローカル環境での `cargo test` 実行時に、テストデータ未取得時の早期リターンまで一律に禁止すること（`SOFEL_REQUIRE_*` 未設定時のローカル利便性は維持し、CI での必須化と無言スキップの検出で担保する）。
- 予算回復時に `budget-violation` の issue を自動で閉じること（`bin/budget-check` の仕様どおり閉じる操作は人またはエージェントが行う）。

## CLI の呼び出しとヘルプ

```sh
sh scripts/ci/count-test-skips.sh [--root <DIR>]
sh scripts/ci/count-test-skips.sh --help
```

`--help` の出力例は次のとおりとする。

```text
Usage: scripts/ci/count-test-skips.sh [--root DIR]
       scripts/ci/count-test-skips.sh --help

Count test skips across the repository and CI workflows:
  1. #[ignore] tests not executed with --ignored in CI
  2. Unenforced conditional skips (missing SOFEL_REQUIRE_* guard or CI enforcement)
  3. --skip flags passed to cargo test or test binaries in CI/test scripts

Prints detail lines to stderr and the total integer count on the last line of stdout.
Exits 0 whenever measurement succeeds (including non-zero skip counts), and non-zero on usage or I/O errors.
```

## 不変条件

- I1: `scripts/ci/count-test-skips.sh` は、未実行 `#[ignore]` テスト、無言スキップおよび `SOFEL_REQUIRE_*` の CI 強制漏れ、ならびに CI とテスト実行スクリプトの `--skip` 指定の合計件数を標準出力の最終行に非負整数として出力して計測成功時は件数によらず終了コード 0 で終わり、引数誤りや対象木の欠落など計測不能な場合は 0 でない終了コードで終わる。
- I2: `scripts/ci/count-test-skips.sh` は、対象木内の `#[rustfmt::skip]`、イテレータの `.skip(...)` と `.skip_while(...)`、テスト名 `*_skips_*`、状態文字列 `skipped`、否定形 `!cfg!(debug_assertions)` の性能計測ガード、および外部データや外部ツールの不在による中断分岐を持たない内部ケース除外（`harfbuzz_jstf.rs` 等の既知の除外処理を含む）を、ファイルパスによらず 1 件も skip に数えない。
- I3: sofel リポジトリの対象木に対する `sh scripts/ci/count-test-skips.sh` の出力は `0` であり、`docs/budgets.md` は見出し行 `| 名前 | 指標と単位 | 比較 | 値 | 計測のコマンド | ADR |` と、比較が `<=`、値が `0`、計測のコマンドが `sh scripts/ci/count-test-skips.sh` である 6 セルのデータ行を持つ。
- I4: `.github/workflows/` のうち `issues: write` 権限を持つジョブの集合は `{bench-compare.yml/report, budget.yml/budget-report, ci-failure.yml/report}` に等しく、`budget.yml/budget-report` は `tett23/dotfiles` のみを 40 桁コミット SHA 固定、`path: .ci-tools`、かつ `persist-credentials: false` でチェックアウトし、`cargo` を実行せず、`--fail-on-violation` を使わない。
- I5: `.github/workflows/budget.yml` のジョブ構成は `budget-measure` と `budget-report` の 2 ジョブのみとし、`budget-measure` は `contents: read` 権限のみを持ちすべてのチェックアウトに `persist-credentials: false` を設定して `docs_only` 条件やパスフィルターに依存せず `push`（`main`）・`pull_request`・`workflow_dispatch` で実行され、`budget-report` は `if: ${{ github.event_name != 'pull_request' }}` を持つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| CI 実行されていない `#[ignore]` 関数を 1 つ持つ模擬対象木 | 最終行が `1`、終了コード 0 | I1 |
| CI で `--ignored` 実行される `#[ignore]` 関数のみを持つ模擬対象木 | 最終行が `0`、終了コード 0 | I1 |
| `SOFEL_REQUIRE_*` なしでファイル不在時 `return` する Rust テストを持つ模擬対象木 | 最終行が `1`、終了コード 0 | I1 |
| `SOFEL_REQUIRE_TESTDATA` を参照するが `ci.yml` に同クレートの `SOFEL_REQUIRE_TESTDATA=1` 実行が無い模擬対象木 | 最終行が `1`、終了コード 0 | I1 |
| `ci.yml` に `cargo test -- --skip foo` を含む模擬対象木 | 最終行が `1`、終了コード 0 | I1 |
| `#[rustfmt::skip]`、`.iter().skip(1)`、`fn a_skips_b()`、`RUST_RESULT=skipped`、`!cfg!(debug_assertions)`、および `skipped` ベクタで内部ケースを検証するテストを含む模擬対象木 | 最終行が `0`、終了コード 0 | I2 |
| 存在しない `--root` ディレクトリを指定 | 0 でない終了コード | I1 |
| 実装後の sofel リポジトリの対象木と `docs/budgets.md` | `sh scripts/ci/count-test-skips.sh` の最終行が `0` であり、`docs/budgets.md` が `bin/budget-check --measure-to` 互換の 6 列の表形式を満たす | I3 |
| 実装後の `.github/workflows/` | `scripts/ci/test-ci-failure-workflow.sh` が成功し、`budget-measure` に書き込み権限、資格情報永続化、`docs_only` 制限が無い | I4, I5 |

## 受けいれ条件

- A1: `docs/budgets.md` に ``| テストの skip | 件 | <= | 0 | `sh scripts/ci/count-test-skips.sh` | ADR 0259 A1 |`` の行があり、`.github/workflows/budget.yml` の `budget-measure` と `budget-report` が `.ci-tools/bin/budget-check` でこれを計測、サマリー出力、および `budget-violation` issue への報告まで実行できる。
- A2: I1〜I5 のすべてのテスト（`scripts/tests/test-count-test-skips.sh` および `scripts/ci/test-ci-failure-workflow.sh`）と、`scripts/tests/test-adr0199-i1-i5-linux-conformance.sh` を含む既存のスクリプトテスト群が通常 CI（`rust` ジョブ）で通る。
- A3: [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) の通常 CI（`rust`、`conformance`、`capi-wasm`）および [`.github/workflows/ghc-wasm.yml`](../../.github/workflows/ghc-wasm.yml) がすべて通り、かつ `docs/budgets.md` のみを変更したプルリクエストで `budget.yml` の `budget-measure` が省略されずに実行される。

A1 の `main` マージ後の実環境での `budget-report` 動作は、[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0166-accept-adrs-with-measured-conditions.md) に従い、マージ後に `workflow_dispatch` または `push` 実行の完了で確認する。

## テスト設計

- I1〜I3: `scripts/tests/test-count-test-skips.sh` を追加し、境界の入力の表に従って一時ディレクトリ上に最小の `.rs` / `.c` / `.sh` / `.github/workflows/*.yml` 模擬対象木を作って `sh scripts/ci/count-test-skips.sh --root ...` を実行し、標準出力最終行と終了コードを検証する。
  あわせて sofel リポジトリの対象木での `sh scripts/ci/count-test-skips.sh` が `0` を返すこと、および `docs/budgets.md` が `bin/budget-check --measure-to` が要求する 6 セルの見出しとデータ行を持つことを確かめる。
  テスト名は [`scripts/check-test-names.sh`](../../scripts/check-test-names.sh) の規則に従い、`ADR 0259 I1: ...` の形式で記す。
- I4 と I5: [`scripts/ci/test-ci-failure-workflow.sh`](../../scripts/ci/test-ci-failure-workflow.sh) に `budget.yml` の `budget-report` と `budget-measure` に関する `yq` 検査と、権限改変、SHA 非固定、`persist-credentials` 漏れ、`--fail-on-violation` 混入、および `docs_only` 条件混入時の失敗ケースを `ADR 0259 I4:`、`ADR 0259 I5:` として追加する。
- A1〜A3: 実装の PR で `rust`、`conformance`、`capi-wasm`、`budget`（`budget-measure` での `.ci-tools/bin/budget-check --measure-to` とジョブサマリー出力、およびマージ後の `budget-report` での `--report-from` 実行）がすべて通ることを確認し、A3 については `docs/budgets.md` 単独変更時にも `budget.yml` が起動することを `gh run list` で確かめる（`docs/budgets.md` 導入 PR 自体は実装コードも含むため、単独変更の動作は小規模な確認 PR または `scripts/ci-docs-only.sh` と `.github/workflows/budget.yml` の条件検査で確認する）。

## トレードオフ

- `budget-measure` でテスト全体を再ビルドや再実行せず、構造と CI ワークフロー定義の検査によって skip 件数を計測する設計とした。
  これにより、`docs/budgets.md` 単体変更時や手元の `bin/budget-check --measure-to` でも数秒で計測でき、30 分規模の適合テストを重複実行する負荷を避けられる。
  一方で、新規テストの追加者が `count-test-skips.sh` の対象パターン外の独自機構（たとえばテスト本体を空にして即成功させる等）で意図的に回避した場合までは静的検査だけでは防げないため、CI での `SOFEL_REQUIRE_*=1` 強制とコードレビューで補う。
- `pull_request` で `--fail-on-violation` によりジョブを失敗させる検証ジョブを置かず、違反時は `budget-report` が `budget-violation` の issue を立てるだけにした。
  これにより、PR を予算超過で即座に遮断せず継続的に issue で追う [dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0166-accept-adrs-with-measured-conditions.md) の方針と揃う一方で、PR 上での気付きは `budget-measure` のジョブサマリー確認に依存する。
- [ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md) の I4 を更新し、`issues: write` 権限を持つジョブに `budget.yml/budget-report` を加えた。
  権限集中を保ったまま予算違反報告を追加できるが、将来の同様なワークフロー追加時にも `test-ci-failure-workflow.sh` の許可集合と整合を取る必要がある。

## 参考文献

- [ADR 0032](0032-documentation-only-ci.md)
- [ADR 0034](0034-ci-document-input-classification.md)
- [ADR 0199](0199-linux-only-conformance-on-pull-requests.md)
- [ADR 0233](0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md)
- [Savannah bug #46486（HangingS.cid の SIL OFL 1.1 明言）](https://savannah.nongnu.org/bugs/?46486)
- [dotfiles ADR 0128](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0128-budget-check-in-ci.md)
- [dotfiles ADR 0132](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0132-budget-check-separate-measure-and-report.md)
- [dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0166-accept-adrs-with-measured-conditions.md)
