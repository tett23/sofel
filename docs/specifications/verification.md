# 適合テストと性能計測

[仕様の目次](../specifications.md)

## 正しさの検査

ADR 番号を含む Rust とシェルのテスト名は、`scripts/check-test-names.sh` が条件番号の表記と ADR 内の参照先を検査する（[ADR 0089](../adr/0089-invariant-numbers-and-test-names.md)）。
Rust の名前は `adrNNNN_i1_内容`、シェルの名前は `ADR NNNN I1: 内容` の形とし、受けいれ条件は `a1` と `A1` を使う。
複数の条件は Rust では `_i2`、別の ADR では `_adrMMMM_i1` と続け、シェルでは `, I2`、`, ADR MMMM I1` と続ける。
条件番号を決められない既存テストは [除外一覧](../../scripts/test-name-exceptions.tsv) に記録する（[ADR 0099](../adr/0099-test-name-reference-exceptions.md)）。
パスとテスト名が完全一致する登録だけを名前の検査から除き、テストそのものは実行する。
一覧の重複、空の理由、削除や移動によって見つからなくなったテストは検査を失敗させる。
CI の `adr` ジョブは、文書だけの変更でもこの検査と検査器の回帰テストを実行する。

一回の読み込みや描画の確保の上限は、確保を数えるアロケータを置いたテストで確かめる（[ADR 0185](../adr/0185-unsafe-counting-allocators-in-tests.md)）。
このアロケータは、統合テストのファイル（`crates/<クレート>/tests/*.rs`）にだけ置き、`std::alloc::System` に処理を渡して確保の量を数える `GlobalAlloc` の実装に限って `unsafe` を使う。
置くファイルは、先頭に `#![allow(unsafe_code)]` を書き、`unsafe` のブロックと `unsafe impl` に `// SAFETY:` の注記を付け、確保の上限を確かめるテストのほかを置かない。

上記のテストを置くクレートは、`sofel-outline` と同じく、ワークスペースの lints の `unsafe_code` を `deny` に下げた lints を持ち、ライブラリとバイナリの根の `#![forbid(unsafe_code)]` を残す。
今は `sofel-color`、`sofel-container`、`sofel-font`、`sofel-glyph-render`、`sofel-inflate`、`sofel-outline`、`sofel-png`、`sofel-raster`、`sofel-shape`、`sofel-subset`、`sofel-validate` がこの形である（[ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md)、[ADR 0246](../adr/0246-stack-allocate-inflate-trees-and-png-passes.md)、[ADR 0248](../adr/0248-defer-variation-store-and-gvar-scalars-in-location.md)、[ADR 0249](../adr/0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)）。
また、`scripts/check-deps.sh` は、`#![allow(unsafe_code)]` を含む `crates/*/tests/*.rs` のうち、`GlobalAlloc` と `std::alloc::System` を含まないファイルを誤りにする。

信頼できないフォントが通る経路は、`fuzz/` の cargo-fuzz の対象で、panic しないことと資源の上限を超えないことを確かめる（[ADR 0007](../adr/0007-sfnt-read-foundation.md)、[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](../adr/0184-fuzz-limits-seeds-and-dictionaries.md)）。
対象は、手元でも CI でも `fuzz/run.sh [--seeds] <対象> <秒>` で動かす。
このスクリプトは、`fuzz/` で `cargo +"$(cat nightly.txt)" fuzz run <対象> corpus/<対象> [種のディレクトリ…]` を実行し、libFuzzer に次の上限をすべての対象で同じ値で渡す。

- `-max_total_time=<秒>` と `-max_len=20000`。
- `-timeout=10`：一つの入力に10秒を超えたら失敗にする。
- `-rss_limit_mb=2048`：常駐の大きさのピークが 2048 MB を超えたら失敗にする。libFuzzer の既定の値だが、明示して渡す（[ADR 0186](../adr/0186-fuzz-default-rss-limit-and-per-change-artifacts.md)）。
- `-malloc_limit_mb=256`：一回の確保が 256 MB を超えたら失敗にする。

コーパスの一つめの引数は、いつも `corpus/<対象>` とする。
libFuzzer は新しい入力を一つめのディレクトリに書くので、種のディレクトリには書かない。

辞書は `fuzz/dict/` に三つ置き、`fuzz/run.sh` が対象ごとに一つを `-dict` で渡す。

| 辞書 | 中身 | 渡す対象 |
| --- | --- | --- |
| `bitmap.dict` | BDF の鍵、BDF と PCF の性質の名前、PCF の頭、大きな4バイトの値 | `bitmap_validators`、`bitmap_face` |
| `type1.dict` | Type 1 と CID の鍵と演算子 | `type1_validators`、`type1`、`attach`（[ADR 0203](../adr/0203-fuzz-uncovered-entry-points.md)） |
| なし | | `container`、`deserialize`、`repack`、`png`、`svg`、`pfr`、`text`（[ADR 0203](../adr/0203-fuzz-uncovered-entry-points.md)） |
| `sfnt.dict` | sfnt の表のタグと版の値 | `face` と、ほかのすべての対象 |

`--seeds` を付けると、次の種のディレクトリを二つめ以降のコーパスの引数として、拡張子で絞らずに渡す。
`target/testdata` は `SOFEL_TESTDATA` で置き換えられる。
種のディレクトリが無いときは、スクリプトは誤りで終わる。

| 対象 | 種のディレクトリ |
| --- | --- |
| `font`、`outline`、`hint`、`color`、`bitmap`、`rebuild`（[ADR 0206](../adr/0206-fuzz-round-trip-checks.md)） | `target/testdata/harfbuzz/test` の `fuzzing/fonts`、`api/fonts`、`shape/data/in-house/fonts`、`subset/data/fonts` |
| `bitmap_validators`、`bitmap_face` | `crates/sofel-bitmapfont/tests/data` |
| `face`、`validate`（[ADR 0203](../adr/0203-fuzz-uncovered-entry-points.md)） | 上の二つの行のすべて |

fuzz は、変更ごとの実行と定期の実行の二つで動かす。
どちらの実行も、`fuzz/fuzz_targets/` のすべての対象を動かす。`hint` と `type1` も含む。この二つは、それぞれが通る経路の既知の問題を直す [ADR 0175](../adr/0175-bound-autohint-cmap-mappings.md)、[ADR 0176](../adr/0176-type1-charstring-limits.md)、[ADR 0180](../adr/0180-truetype-loop-and-jump-limits.md) の実装の後に加えた（[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](../adr/0184-fuzz-limits-seeds-and-dictionaries.md)）。
変更ごとの実行は、`ci.yml` の `fuzz` のジョブで、対象ごとに別の runner で `fuzz/run.sh <対象> 60` を動かす。
種の入力は渡さず、コーパスを保存しない。
定期の実行は、`.github/workflows/fuzz-scheduled.yml` で、月曜と木曜の 03:23（UTC）と `workflow_dispatch` で起動し、対象ごとに `fuzz/run.sh --seeds <対象> 600` を動かす。
定期の実行の失敗は、報告のワークフロー `.github/workflows/ci-failure.yml` が issue にする。このワークフローは、`main` の上の `schedule` か `workflow_dispatch` による `Scheduled fuzzing` の実行が `cancelled` 以外の結論で終わるごとに動き、固定したコミットの dotfiles の `bin/report-ci-failure --run <実行の番号> fuzz` で、失敗したジョブごとに `ci-failure` のラベルの issue `定期の fuzz の失敗: <ジョブの名前>`（`fuzz (<対象>)` か `fuzz-hb (<対象>)`）を作るか、同じ題の開いた issue にコメントする。ジョブの権限は `actions: read`、`contents: read`、`issues: write` だけで、sofel を取り出さず、ビルドもテストも動かさない（[ADR 0233](../adr/0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md)、[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md)）。
種の入力のために、`ci.yml` と同じキャッシュのキーで `target/testdata` を取得し、`sh scripts/fetch-testdata.sh` を実行する。
定期の実行は、対象ごとのコーパスを `actions/cache` のキー `fuzz-corpus-<対象>-<run_id>` で保存し、`fuzz-corpus-<対象>-` で始まる前の実行のものを取得して続きから動かす。
週に二度とするのは、7日使われないキャッシュを GitHub が消すためである（GitHub の仕様で、リポジトリの中では確かめていない）。
変更ごとの実行と定期の実行のどちらでも、失敗した入力（`fuzz/artifacts/<対象>`）を、失敗したときだけワークフローの成果物 `fuzz-artifacts-<対象>` に残す（[ADR 0186](../adr/0186-fuzz-default-rss-limit-and-per-change-artifacts.md)）。
見つかった入力は、その入力が通った入口の crate の `tests/` に単体テストの入力として足してから直す。

`subset` と `rebuild` の対象は、panic しないことに加えて、書いて読む往復を比べる（[ADR 0206](../adr/0206-fuzz-round-trip-checks.md)）。
比べる関数は `fuzz/src/lib.rs` の `compare_subset` と `compare_rebuild` で、違いを見つけたら対象が panic する。

- `subset`：元のフォントに検証器の `Error` が無く、`CFF2` が無く、サブセット化が成功したときに、計画の `new_to_old_glyphs` の先頭の256組について、出力のグリフと元のグリフの、既定のインスタンスの拡大縮小なしの輪郭（誤りなら誤りの値）と送り幅を比べる。元のフォントが `glyf` を持ち `NOTDEF_OUTLINE` が無ければ、グリフ0は出力の輪郭が空であることを比べる。`RETAIN_GIDS` では、出力の番号が256未満で `new_to_old_glyphs` に無いグリフの輪郭が空であることを比べる。出力が `head` を持たず `FontError::NoHead` で開けないとき、元のフォントが `glyf` か `GLYF` を持ち出力がどちらも持たないか、元のフォントに `Head::new` の読める `head` が無ければ、HarfBuzz も `head` の無い出力を返す入力なので比べない（[ADR 0213](../adr/0213-skip-round-trip-for-subsets-without-head.md)）。元のフォントの sfnt の版が `OTTO` でなく、`sofel-outline` が選ぶ輪郭の表の組（`GLYF` があれば `GLYF` と `LOCA`、無ければ `glyf` と `loca`）のうち少なくとも一つが無いか長さ0のときは、グリフ0と `RETAIN_GIDS` の空きのグリフを含めて輪郭を比べず、各組の送り幅だけを比べる（[ADR 0214](../adr/0214-compare-only-advances-without-outline-table-pair.md)）。
- `rebuild`：入力の sfnt（コレクションなら先頭の4個）の表の目録から、ファイルに収まる表を `build_sfnt` で書き直し、読み直した表のタグの集合と各表のバイト列が、`head` の8〜11バイト目を除いて等しいことを比べる。54バイト以上の `head` があれば、出力全体の和が `0xB1B0AFBA` になることを、54バイト未満の `head` が無ければ、表の目録に検証器の `Error` が無いことを比べる。dfont と読めない入力は比べない。

比べる関数の単体テストは `fuzz/tests/` にあり、`target/testdata` の HarfBuzz のテストのフォントを読む。
変更ごとの実行の `subset` の行で、`sh scripts/fetch-testdata.sh` の後に `cargo +"$(cat fuzz/nightly.txt)" test --manifest-path fuzz/Cargo.toml` を動かす。

サブセット化とシェーピングは、HarfBuzz 15.1.0 と結果を比べる差分 fuzz でも確かめる（[ADR 0205](../adr/0205-differential-fuzz-against-harfbuzz.md)）。
差分 fuzz は、`fuzz/` と別の cargo-fuzz の crate `fuzz-hb/` に置き、cargo-fuzz にはいつも `--fuzz-dir fuzz-hb` を付ける。
HarfBuzz は、`sh fuzz-hb/build-c.sh` が `target/testdata/harfbuzz` から、`hb-dump` と同じフラグ（`-O2 -DNDEBUG -DHB_EXPERIMENTAL_API -ffp-contract=off`）で、shim の `fuzz-hb/c/shim.c` とともに `target/fuzz-hb-c/<TARGET>/` の静的ライブラリにビルドする。
HarfBuzz はサニタイザとカバレッジの計装なしでビルドするので、libFuzzer は sofel の側の分岐だけを手がかりにする。

| 対象 | 入力の読み方 | 比べるもの |
| --- | --- | --- |
| `diff_subset` | `subset` と同じ先頭の6バイトとフォント。ただし `PDF_REQUIRED_TABLES` は立てない | sofel の `subset` と `hb_subset_or_fail` の成否と、両方が成功したときの出力のバイト列 |
| `diff_shape` | 先頭の2バイトがフォントの長さで、3バイトめは読み飛ばす。続いてフォント、0 のバイトまでの UTF-8 の文字列。その後ろは読まない | 推定した区間の属性、言語なし、機能なしでシェーピングしたときの、グリフごとの番号、クラスタ、x と y の送り幅、x と y のずれ |

比べる関数は `fuzz-hb/src/lib.rs` の `compare_subset` と `compare_shape` で、違いを見つけたら対象が panic し、libFuzzer はその入力を artifact に残す。
入力のフォントが sfnt として読めないか、検証器が `Error` を一つでも報告するときは、比べない（[ADR 0022](../adr/0022-subsetting.md)、[ADR 0027](../adr/0027-variable-fonts.md)）。
コレクションは、先頭のフォントだけを使う。
サブセット化で sofel が失敗し、HarfBuzz の出力に検証器の `Error` があるときも比べない。
sofel は検証器を通らない出力を作らないからである。

認めた違いは、比べる関数の中に理由の名前を付けて置く（`Allowed`）。
今の認めた違いは、次の八つである。

- `upstream:varstore-encoding-order`：すべての軸を既定の値に固定し、元のフォントが `GDEF` を持ち、二つの出力が `GDEF` と `GPOS` だけで違う。サブセット化だけに効く。
- `warning:warned_variation_reference`：元のフォントに、[ADR 0221](../adr/0221-report-missing-variation-rows-and-broken-varc-stores.md) が足した `Warning` の種類か、[ADR 0225](../adr/0225-report-colr-variation-indices-without-a-store.md) が足した `variation_index_without_store` か、[ADR 0231](../adr/0231-report-unsorted-varc-coverage-as-a-warning.md) が足した `varc_coverage_not_sorted` の診断がある。サブセット化とシェーピングの両方に効き、結果が違うときに比べない。これらの壊れでは、sofel のサブセット化は `Malformed` を返しうるが、HarfBuzz は壊れた部分を黙って捨てるか、表を拒むからである。
- `warning:gvar_glyph_count_below_num_glyphs`：元のフォントに検証器の `gvar_glyph_count_below_num_glyphs` があれば、サブセット化を比べない（[ADR 0222](../adr/0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)）。シェーピングは比べる。
- `warning:null_ligature_offset`：元のフォントに検証器の `null_ligature_offset` があれば、サブセット化を比べない（[ADR 0224](../adr/0224-report-null-ligature-offsets-as-a-warning.md)）。シェーピングは比べる。
- `warning:seg_count_odd`：元のフォントに検証器の `seg_count_odd`（cmap の形式 4 の副表の segCountX2 が奇数）があれば、サブセット化を比べず、シェーピングの違いも報告しない（[ADR 0229](../adr/0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md)）。sofel は segCountX2 を 2 で割った切り捨てを区間の数として読むが、HarfBuzz は副表の検査で segCountX2 をそのまま使って配列の長さを求め、表に足りなければ cmap を拒むからである。`allowed_source_difference` は、この種類を、`warning:unsorted_table_directory` の条件の次に、ほかの種類よりも先に調べる（[ADR 0230](../adr/0230-check-unsorted-table-directories-before-odd-segcountx2.md)）。
- `warning:unsorted_table_directory`：元のフォントの表の目録の記録が 16 個以上で、検証器が表のタグ `sfnt` に `records_not_sorted` か `duplicate_table` を報告すれば、サブセット化もシェーピングも、HarfBuzz を呼ぶ前に比べをやめる（[ADR 0218](../adr/0218-skip-unsorted-table-directories-in-differential-fuzz.md)）。HarfBuzz は記録が 16 個以上の目録を二分探索で引き、sofel は線形に引くので、昇順でない目録では違う表を読みうるからである。`allowed_source_difference` は、この条件をどの種類よりも先に調べる（[ADR 0230](../adr/0230-check-unsorted-table-directories-before-odd-segcountx2.md)）。
- `warning:aat_lookup_not_sorted`：元のフォントに検証器の `aat_lookup_not_sorted` があれば、シェーピングの結果が違うときに比べない（[ADR 0228](../adr/0228-report-unsorted-aat-lookup-segments-as-a-warning.md)）。sofel と HarfBuzz は、並びの乱れた AAT の lookup を引く二分探索の中点の取り方が違い、違う行を引きうるからである。サブセット化は比べる。sofel も HarfBuzz も既定で morx を落とすからである。
- `warning:avar_segment_map_invalid`：元のフォントに検証器の `avar_segment_map_invalid` があれば、シェーピングの結果が違うときに比べない（[ADR 0227](../adr/0227-report-invalid-avar-segment-maps-as-a-warning.md)）。HarfBuzz は既定の位置でも軸の既定の値を avar に通して正規化するが、sofel の差分 fuzz は avar を通さない空の `Location` でシェーピングするので、0 を 0 に写さない segment map では二つの座標が違いうるからである。サブセット化は比べる。

名前の `warning:` は、元のフォントに検証器の `Warning` の種類があることで決まる違いを表し、後ろにその種類の識別子か、いくつかの種類にまたがる条件の名前を続ける。
新しい違いは、理由とともに足し、HarfBuzz に合わせる直しか、違いを認める ADR で決める。

`sh fuzz-hb/run.sh [--seeds] <対象> <秒>` は、`fuzz/run.sh` と同じ資源の上限と辞書 `fuzz/dict/sfnt.dict` で対象を動かし、新しい入力を `fuzz-hb/corpus/<対象>` に、失敗した入力を `fuzz-hb/artifacts/<対象>` に書く。
`--seeds` を付けると、`fuzz-hb/build-seeds.sh` が `font` の対象と同じ種のディレクトリのフォントに対象の前置きを付け、20000 バイト以下のものを `fuzz-hb/seeds/<対象>/` に書き、それを種として渡す。
`diff_subset` の前置きは、フラグ 0、軸を固定しない、先頭のグリフ 0、グリフの数 127、文字の数 95 を表す6バイトである。
`diff_shape` の前置きは、フォントの長さの2バイトと読み飛ばす1バイトの 0 で、フォントの後に文字列 `A` と 0 のバイトを付ける。
種、コーパス、失敗した入力のディレクトリは、リポジトリに足さない。

差分 fuzz は、定期の実行だけで動かし、変更ごとの実行には足さない。
`fuzz-scheduled.yml` の `fuzz-hb` のジョブは、`sh scripts/fetch-testdata.sh` と `sh fuzz-hb/build-c.sh` の後に、二つの対象を `fuzz-hb/run.sh --seeds <対象> 600` で動かす。
コーパスは `actions/cache` のキー `fuzz-hb-corpus-<対象>-<run_id>` で保存して続きから動かし、失敗した入力は、失敗したときだけ成果物 `fuzz-hb-artifacts-<対象>` に残す。
比べる関数の単体テストは `fuzz-hb/tests/` にあり、`target/testdata` の HarfBuzz のテストのフォントを読む。
手元で `sh fuzz-hb/build-c.sh` の後に `cargo +"$(cat fuzz/nightly.txt)" test --manifest-path fuzz-hb/Cargo.toml` で動かす。

SVG の検査器は [ADR 0074](../adr/0074-svg-feature-conformance.md) の必須ケースと観測を [台帳](../../conformance/svg-cases.tsv) と照合する。欠落、重複、未知の項目を報告し、ケースごとに期待値の出典と結果を出す。OT-SVG 入力では共有文書、選択したグリフの描画、変換後の輪郭、前景色、グラデーション、参照と制限を調べる。図形の描画境界は同じ輪郭を直接ラスタライザーに渡した結果と比較する。検査器を実装していない観測は未実行として扱う。

SVG ページ出力では、空のページ、単字、半透明の重なり、クリップした画像の寸法と描画順を、[固定版 HarfBuzz で生成した参照](../../conformance/svg-page/reference.cc) と比較する。XML の属性順と要素間の空白は比較から除く。

検査器は必須ケースの集計に続いて、[OpenType 1.9.1 の SVG 要求項目](../../conformance/svg-opentype.tsv)ごとに、対応するケース ID または対象外・未決の理由を表示する。必須ケースがすべて成功すると、画像の寸法・原点・画素列と正規化した出力 XML を、[ローカルで得た実測値](../../conformance/svg-measurements.tsv) と照合する。Linux と macOS の CI はローカルと同じコマンドで一覧 PNG を生成して照合する。

- 追加フォントの集合は [ADR 0031](../adr/0031-diverse-font-corpus.md) の13ファイル、57フェイスと既存の可変COLRフォントで構成する。`fonts.lock` は取得ファイルとライセンスをHTTPS URL、SHA-256、バイト数、保存先で固定し、`conformance/fonts.tsv` はフォントとライセンスと対象機能を結ぶ。`scripts/fetch-fonts.sh` は保存済みのファイルも再検証し、欠落とハッシュ不一致を失敗にする。フォントのバイナリをリポジトリに含めず、著作権表示とライセンス全文を `THIRD_PARTY_NOTICES.md` に記録する。
- 追加フォントの各フェイスでは表の読み取り、検証器、全Unicodeスカラー値の既定座標のnominal glyph ID、最大128グリフの横・縦メトリクスとFreeTypeの非ヒンティング輪郭・advanceを照合する。サンプル集合にはグリフ0と末尾と登録した全座標のシェーピング出力を必ず入れ、[ADR 0031](../adr/0031-diverse-font-corpus.md) の等間隔の式で補う。HarfBuzzのメトリクスとFreeTypeの輪郭・advanceは別々の参照値と比較する。
- 追加フォントのシェーピング入力は `conformance/font-cases.tsv` にコードポイント、script、language、direction、feature、座標を固定する。可変フォントはこのシェーピングのケースで各軸単独の最小・最大と全軸の最小・最大を覆う。HarfBuzzの結果を `conformance/font-case-hb.tsv` に固定し、未実装の機能による失敗を `conformance/expected-failures-extra-fonts.txt` にケースIDと理由で記す。
- 非既定座標のメトリクスと輪郭はArabic、Source Serif、Amstelvarの代表10ケースに実際の位置を渡し、固定版のHarfBuzzとFreeTypeでそれぞれ比べる。期待失敗は `conformance/expected-failures-extra-variation.txt` に各ケースの理由を記す。既定座標の輪郭・メトリクスの一致とは区別する。可変COLRの44軸は、既定座標、各軸の最小・最大、全軸の最小・最大の91ケースを `conformance/extra-color-var-cases.tsv` に固定する。`sofel-paint` の出力を既定および指定した位置で91ケースすべて固定版HarfBuzzの描画命令と照合する。CFFのCOLRv1はpaint列を、sbixはPNGの長さとFNV-1a digestを固定版のHarfBuzzと比較する。予期しない成功も失敗にする。nativeでは固定版のFreeTypeとHarfBuzzを実行して参照テキストを照合し、wasmでは同じケースIDと固定テキストで結果を検査する。
- 既存のテスト集合のフォント本体は同梱せず、`testdata.lock` に書いたコミットのHarfBuzz（15.1.0）とFreeType（2.15.0）を `scripts/fetch-testdata.sh` で取得して使う（[ADR 0002](../adr/0002-license-and-reuse.md)、[0005](../adr/0005-conformance-tests.md)）。
- シェーピング（AATを含む）は、HarfBuzzの `test/shape/data/*/tests/*.tests` の期待値と比べる（[ADR 0020](../adr/0020-shaping-foundation.md)、`tests/harfbuzz_shape.rs`）。
  - `in-house`、`aots`、`text-rendering-tests` のすべての行を、`run-tests.py` と同じく `<フォント> --unicodes <文字> <オプション> --shaper=<シェーパー>` で `sofel_cli::shape` に渡し、期待値が `*` でなければ `--verify --unsafe-to-concat --safe-to-insert-tatweel` を加える。結果が期待値と違い `gid` を含むときは、両方を `--glyphs --no-glyph-names` で読みなおしてグリフIDで比べる。`@shapers=` と行の `--shaper=` の指示でシェーパーを選び（既定は `ot`）、sofelに無いシェーパーの行は走らせずに失敗とする。`@font-funcs=` と `@face-loader=` は無視する。システムのフォントを絶対パスで指す行は飛ばし、HarfBuzz自身が走らせない（失敗する）ファイル（`text-rendering-tests/DISABLED`。`CMAP-3.tests` はMacの非Unicodeのcmapで、HarfBuzzもASCIIしか引かない）は除く。
  - 項目は `<スイート>/<ファイル>:<行>` で、`ot` 以外のシェーパーには `@<シェーパー>` を付ける。期待する失敗は `conformance/expected-failures.txt` に、[ADR 0020](../adr/0020-shaping-foundation.md)の分類をちょうど1つコメントに書く：`shaper:<名前>`（[ADR 0024](../adr/0024-complex-shapers.md) の未実装のシェーパー）、`variations`、`aat`（AATと古い `kern` 表、`--font-ptem` による `trak`）、`synthetic`、`cff`、`color`、`out-of-scope:<名前>`。テストは分類が行に合うこと（`shaper:` は計画のシェーパー、`out-of-scope:` は行のシェーパー、`synthetic` はオプション、`variations` は `--variations` または `--named-instance` か `fvar`（`--font-ptem` 単独は含めない）、`aat`、`cff`、`color` はフォントの表）を確かめる。[ADR 0044](../adr/0044-shaping-conformance-exceptions.md) で認めた2行の分類は `dfont`（Macのリソースの形式のフォント。[ADR 0007](../adr/0007-sfnt-read-foundation.md) で後回し）と `sanitize`（HarfBuzzのsanitizerがGSUB全体を拒むフォント。sofelの検証器が `Error` を報告することを確かめる）とする。
  - 適合テストの現在の期待失敗は [`conformance/expected-failures.txt`](../../conformance/expected-failures.txt) に分類つきで列挙し、件数は `harfbuzz_shaping_tests` の実行結果で確かめる。`aat` の行はAATと `kern` を除いてビルドしたHarfBuzzと、すべて一致することを手元で確かめた。
- `hb-dump` によるシェーピングの突き合わせ（[ADR 0020](../adr/0020-shaping-foundation.md)、`tests/harfbuzz_shape_dump.rs`）。`hb-dump` は `LC_ALL=C` で走らせる。期待する失敗の分類は上と同じで、同じく確かめる。
  - `hb-dump --shape FONT TEXTFILE DIRECTION FEATURES` は、行ごとに `hb_buffer_add_utf8`、`hb_buffer_guess_segment_properties`、`hb_shape` を行い、`hb-shape` の形（グリフID、UTF-8のクラスタ、フラグ）で書く。`perf/benchmark-shape.cc` のすべての組（可変フォントは既定のインスタンス）と、`Mplus1p-Regular.ttf` と `ja-runs.txt`（LTRとTTB、機能なし、`vrt2`、`-vert`、`palt`、`vkrn`）を、`sofel-shape --text-file --utf8-clusters --no-glyph-names --show-flags` と比べる。項目は `<フォント>+<文字列>:<方向>:<機能>` で、1行でも違えば失敗とし、分類は違ったすべての行に合わなければならない。期待する失敗は `conformance/expected-failures-shape-pairs.txt` に書く。52万9399行のうち、デーヴァナーガリーとデュプロワイエの組の5778行が `shaper:*` で違い、ほかはすべて一致する。
  - `hb-dump --shape-random FONT COUNT SEED` は、テストのフォントのフェイスごとに、cmapで引ける文字を文字体系ごとに分け、同じ線形合同法（C標準の例の式、上位15ビット）で長さ1〜16の文字列をCOUNT個作り、`BOT`、`EOT`、`PRODUCE_UNSAFE_TO_CONCAT` で形にする。文字列も書き、テストはsofelのcmapから同じ文字列を作って一致を確かめる。件数は200、種は20。項目は `<フォント>#<フェイス>:<文字体系>` で、期待する失敗は `conformance/expected-failures-shape-random.txt` に書く。sofelが開けないフェイス（headの無いもの。[ADR 0010](../adr/0010-font-foundation.md)）は比べない。2017項目のうち1875が一致し、期待する失敗は `aat` 134、`variations` 5（既定の座標で条件の成り立つFeatureVariations）、`sanitize` 3である。
- 音節の状態機械は、HarfBuzzの機械と突き合わせる（[ADR 0024](../adr/0024-complex-shapers.md)、`tests/harfbuzz_syllables.rs`）。`hb-dump --syllables MACHINE ALPHABET COUNT SEED` は、分類を直接書いたバッファ（ほかの欄は0）にHarfBuzzの `find_syllables_<機械>` を走らせ、音節の値を書く。分類の値の集まりは、HarfBuzzの `.rl` の `export` の値と、`export` に無い最小の値とする。長さ1〜4のすべての列と、`--shape-random` と同じ線形合同法（種1）による長さ5〜32の列100万個について、sofelの結果とすべて一致することを確かめる。期待する失敗の一覧は持たない。4つの機械の合わせて約894万列が一致する。
  - `hb-dump --layout-map FONT` は、全文字体系と、フォントの言語のシステムのタグの言語（と言語なし）について、`hb_ot_tags_from_script_and_language` のタグで `hb_ot_layout_table_select_script` と `hb_ot_layout_script_select_language` が選ぶGSUBとGPOSの文字体系と言語の番号を書く。`layout_selection` と比べ、項目は `<フォント>#<フェイス>`、期待する失敗は `conformance/expected-failures-layout-map.txt` に書く。652項目のうち、HarfBuzzのsanitizerがGSUBを拒む3つのフォント（`sanitize`）を除いてすべて一致する。
  - 決定性：`--shape` の組を `sofel-shape` のライブラリで形にした全行の結果（グリフ、クラスタ、フラグ、位置）のFNV-1aのハッシュを、コミットした値と比べる（`crates/sofel-shape/tests/shape_hash.rs`）。CIは、Linux（x86-64）とmacOS（aarch64）の適合テストと同じ一覧に加えて、このテストをネイティブと `wasm32-wasip1` で走らせる。
- サブセット化は、HarfBuzzの `test/subset/` の期待するフォントと、バイト単位で比べる（[ADR 0022](../adr/0022-subsetting.md)）。`test/subset/data/tests/*.tests` の104ファイルの1123件を `subset_test_suite.py` と同じ規則で解析し、`run-tests.py` と同じ引数（`--drop-tables+=DSIG,BASE --drop-tables-=sbix` とプロファイルとインスタンス）を `sofel_cli::subset` で解析して `sofel-subset` を呼ぶ。バイト列が異なるときは各表の最初の差の位置を示し、片方だけにある表は位置0と欠けている側を示す（[ADR 0005](../adr/0005-conformance-tests.md)）。項目は `<testsのファイル名>/<期待する出力のファイル名>:bytes`（バイト単位の一致）と `:validate`（検証器が `Error` を出さない）で、期待する失敗は `conformance/expected-failures-subset.txt` に理由（`stage:<段階>`、`deferred:instance`、`deferred:iup`）を添えて書く。
  - `test/subset/data/repack_tests/` の7件は、`run-repack-tests.py` と同じ引数（`--unicodes` と `--drop-tables-=GPOS,GSUB,GDEF`）で呼び、成功すること（`repack_tests/<testsのファイル名>:success`）と `:validate` を同じテストで確かめる。このテスト（`tests/harfbuzz_subset.rs`）は `hb-dump` も `ft-dump` も要らないので、CIはLinux（x86-64）とmacOS（aarch64）に加えて `wasm32-wasip1`（wasmtime）でも走らせる。3つの環境で同じ期待する出力と一致することで、出力が環境によらないことを確かめる。
  - 期待する出力の無い組は、`hb-dump --subset` の出力と比べる（`tests/harfbuzz_subset_hb.rs`）。`hb-dump --subset` は `hb-subset` と同じオプションを受け取り、HarfBuzzを実験的なAPI（`HB_EXPERIMENTAL_API`）を有効にしてビルドしたもので `hb_subset_or_fail` の出力を書く。sofelの出力が同じバイト列であるか、両方が失敗すれば一致とする。項目は、`test/subset/data/fonts/` の全フォントでのGolemの使い方（`perf/texts/ja-runs.txt` と `en-paragraph.txt` の文字をcmapで引いたグリフ、グリフID 1、最後のグリフを `--retain-gids` で残す）の `hb-dump/golem/<フォント>:keep` と、fvarを持つフォントですべての軸を既定の値に固定する（`--instance=*=drop`）`hb-dump/golem/<フォント>:pin`（HarfBuzzは軸の無いフォントの固定を拒む）、`repack_tests` の `hb-dump/repack/<testsのファイル名>` である。期待する失敗は `conformance/expected-failures-subset-hb.txt` に理由（`stage:<段階>`）を添えて書く。
  - 可変フォントのインスタンス化の全数の照合（[ADR 0115](../adr/0115-finish-axis-instancing.md)、`adr0115_i1_i2_instancing_sweep_agrees_with_harfbuzz`）は、`target/testdata` の下の `*.ttf` と `*.otf` のうち fvar を持つ単一のフォント（HarfBuzz のサブセット化の期待する出力を除く）を、全グリフ（`--gids=*`）と4つの軸の指定（1つ目の軸を最大に固定、1つ目の軸を最小から既定の範囲、全軸を最大に固定、1つ目の軸を最小に固定して2つ目の軸を既定から最大の範囲。4つ目は軸が2つ以上のフォントだけ）で、`hb-dump --subset` の出力と比べる。軸の値は fvar の値をそのまま10進で書き、同じ組は1つにまとめる。そのため、軸が1つのフォントでは1つ目と3つ目が同じになり、組は2つになる。項目は `hb-dump/instance/<testdataからの相対パス>:<軸の指定>` である。HarfBuzz が失敗する組では、sofel が `Unsupported` か `Malformed` で失敗すれば一致とする。追加のフォント（`scripts/fetch-fonts.sh` とギャラリーのフォント）も対象なので、追加のフォントが無ければテストは失敗する。期待する失敗の理由は、[ADR 0115](../adr/0115-finish-axis-instancing.md) の残りの項目なら `stage:instancing`、HarfBuzz の誤りなら `upstream:` で始める。
- CFFの `random`（[ADR 0082](../adr/0082-cff-random-interval-check.md)、`sofel-conformance` の `tests/cff_random.rs`）は、FreeTypeの値の列、[ADR 0082](../adr/0082-cff-random-interval-check.md) の前の検証の出力、Golemの試験のフォントと比べる。
  - `ft-dump --calc` の `random SEED N` は、状態SEEDから `random` が積むN個の値を1行に書く。FreeTypeの `cff_random` は `psaux.c` の中で静的な関数なので、`tools/ft-dump/psrandom.c` が `psobjs.c` を別の翻訳単位に `#include` して呼ぶ。6つの種で1000個ずつが、sofelの解読器の値と一致する。
  - HarfBuzzのテストのフォントのうち、CFFかCFF2の表を持つ297個の `sofel-validate --json` の出力は、区間の確かめの3つの診断を除き、[ADR 0082](../adr/0082-cff-random-interval-check.md) の前の出力（`conformance/cff-validate-before-adr0082.jsonl`）と等しい。
  - Golemの試験のフォント（`random-audit/out/*-random.otf`）は、テストのデータのフォントにGolemの `src/patch.py` と同じ書き換えをして作りなおす。Golemのファイルとバイト列が同じことは、テストに書いたGolemのファイルのFNV-1aの値と比べて確かめる。これらと、Golem root ADR 0390 の検討で使ったプログラムをSource Sans Proのグリフ44に書いたフォントの診断を、`conformance/cff-random-golem.tsv` の期待の一覧と比べる。一覧には、GolemのG08107、G08108、G08109との対応と、対応しない理由も書く。
- head、hhea、maxp、cmap、hmtxの送り幅は、`tools/ft-dump/` の出力と比べる。FreeTypeが捨てたcmapのサブテーブルは、`sofel-read` の検証器が `Error` を報告しなければならない（[ADR 0008](../adr/0008-validate-command-and-freetype-comparison.md)）。`ft-dump` は自分で書いたCのプログラムで、取得したFreeTypeのソースから `tools/ft-dump/build.sh` でビルドし、FreeTypeの公開のAPIだけを使う。`ft-dump` の正しさは、値の分かっている小さなフォントで自動のテストにより確かめる。
  - 項目は `<フォント>#<フェイス>:<項目>` で識別する。項目は、`open`、`head`、`hhea`、`maxp`、`charmaps`、`cmap:<プラットフォーム>:<エンコーディング>[:<n>]`、`cmap-validate:<プラットフォーム>:<エンコーディング>[:<n>]`、`hmtx`。`charmaps` は、FreeTypeのcharmapのプラットフォーム、エンコーディング、形式の列を、`Font::ft_charmaps` の列と順を含めて比べる（[ADR 0103](../adr/0103-freetype-glyph-metrics-and-charmaps.md)）。`cmap` の項目は、`charmaps` が一致したときに、サブテーブルを読むcharmapの対応を比べる。`cmap-validate` は、FreeTypeが捨てたencoding recordを、cmap表の全recordから求める。
  - [ADR 0016](../adr/0016-font-and-vertical-metrics.md) の項目：`fs_type`、`ps_name`、`face_metrics`、`sfnt_names`、`v_advance`（全グリフ、縦、拡大縮小なし）、`glyph_names`（全グリフの `FT_Get_Glyph_Name`）、`name_index`（その名前の `FT_Get_Name_Index`）。CFFのフォントのグリフ名はCFFのcharsetから来るため、期待する失敗とする（[ADR 0021](../adr/0021-cff-outlines.md)）。
  - `open` は「FreeTypeが開けるフェイスは、sofelも表の目録を読める」の一方向だけを確かめる。FreeTypeは描けるフェイスだけを開く（glyfかCFFが要る）ため、逆向きは比べない。FreeTypeが開けないフェイスは、ほかの項目も比べない。
  - `maxp` は、FreeTypeが読み込みの時点で行う調整（`maxFunctionDefs` を64以上に、`maxTwilightPoints` を0xFFFB以下に。`src/sfnt/ttload.c`）を、sofelの生の値に当ててから比べる。
  - cmapの対応は、FreeTypeの `FT_Get_Next_Char` と同じく、グリフIDがFreeTypeの `num_glyphs` 未満のものだけを比べる。FreeTypeが自分で作るcharmap（グリフ名からの（3、1）とCFFのEncodingからのプラットフォーム7）の対応は、この項目では比べず、下の `tests/ft_charmap_lookup.rs` で比べる。
  - グリフのスロットのメトリクスは、`ft-dump --glyph-metrics`（CFFのドライバーの `random-seed` の設定を0にし、グリフごとにフェイスを開きなおし、`FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` で読んだ `face->glyph->metrics`）の出力と、全グリフ、既定の位置と各名前つきインスタンスで比べる（`tests/ft_glyph_metrics.rs`、[ADR 0103](../adr/0103-freetype-glyph-metrics-and-charmaps.md)）。`random` を使うCFFのグリフは、ほかのグリフの前と後で同じ値になることを `tests/cff_random.rs` で確かめる。CBDT、sbix、EBDTだけのフォントの全グリフで、C ABIの `sofel_font_ft_glyph_metrics` が成功し、`ft-dump --glyph-metrics` と同じ値を返すことを `crates/sofel-capi/tests/ft_metrics.rs` で確かめる（[ADR 0106](../adr/0106-ft-glyph-metrics-corrections-and-ft-dump-seed.md)）。
  - HarfBuzz 15.1.0のテストのフォント654個で9761項目（`charmaps` の648項目を含む）を比べ、すべて一致する。
  - charmapを指定した文字の引き方（[ADR 0104](../adr/0104-upstream-api-features-without-counterpart.md)、`tests/ft_charmap_lookup.rs`）は、各charmapで、`ft-dump` の `map` の行（`FT_Get_First_Char` と `FT_Get_Next_Char` の列）と `Font::ft_charmap_next` でたどった列を比べ、`map` の行の文字と `ft-dump --char-index` の `index` の行の文字（0から0x100、引ける文字の前後、引ける文字の間の中ほど、0xFFFFなどの境の値）の `FT_Get_Char_Index` と `Font::ft_charmap_glyph` の結果を比べる。FreeTypeが作るcharmapも比べる。拠りどころにしたFreeType 2.15.0とHarfBuzz 15.1.0の宣言と処理は、両方のタグの木で確かめる。
  - GDEF、GSUB、GPOSは、`ft-dump --otvalid`（FreeTypeのotvalidのモジュールを入れてビルドし、表ごとに `FT_OpenType_Validate` を呼ぶ。GDEFは、通ったGSUBとGPOSとともに検証する）の結果と比べる（[ADR 0020](../adr/0020-shaping-foundation.md)）。項目は `<フォント>#<フェイス>:otvalid:<表>` で、FreeTypeが拒んだ表について、sofelの検証器が `Error` を報告することを確かめる。期待する失敗は `conformance/expected-failures-otvalid.txt` に書く。653個のフォントの1154の表のうちFreeTypeが拒むのは31で、sofelが `Error` を報告しないのは22である。内訳は、FreeTypeが連鎖文脈の形式2の空のClassDefのオフセットをサブテーブルの先頭のClassDefとして読む誤り（11）、numGlyphs以上のグリフIDをFreeTypeが拒むがsofelは調べないもの（10。HarfBuzzはそのまま読む）、FreeTypeが空の形式1のClassDefを拒むもの（1）である。
  - MATHとJSTFも、`ft-dump --otvalid`（JSTFは、通ったGSUBとGPOSとともに検証する）の結果と比べる（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)、`tests/otvalid.rs`）。JSTFを持つフォントはテストのデータに無いので、[ADR 0007](../adr/0007-sfnt-read-foundation.md) の組み立て方で合成のフォントを作る。比べるフォントは、`math_candidate_fonts` が選ぶ13個のフォント（名前が `MathTestFont*` か `math-variations.ttf` のものと、バイト列に `MATH` を含むもの）、合成のJSTFの6つのフォント、合成のMATHの2つのフォント（すべての部分表を持つ表と、その異体のグリフIDをグリフの数以上にした表）である。FreeTypeが拒む12の表のうち、sofelが `Error` を報告しない8つを期待する失敗に書く。内訳は、FreeTypeがMATHの見出しの0のオフセットを表の先頭の部分表として読む誤り（6）、FreeTypeがJstfMaxを持つJstfPriorityの後のJstfPriorityとJstfLangSysをJstfMaxの関数で調べる誤り（1）、グリフの数以上のMATHの異体のグリフIDをFreeTypeが拒むがsofelは `Warning` にするもの（1。[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)のI3が除く組）である。FreeTypeの誤りによる7つは、[ADR 0116](../adr/0116-otvalid-math-jstf-upstream-exceptions.md)のI1が除く組である。
  - AATの表は、`ft-dump --gxvalid` の結果と両向きに比べる（[ADR 0192](../adr/0192-aat-table-validators-and-gxvalid.md)、`tests/gxvalid.rs`）。
    `ft-dump` はFreeTypeのgxvalidのモジュールを入れてビルドし、`feat`、`bsln`、`trak`、`just`、`mort`、`morx`、`kern`、`opbd`、`prop`、`lcar` のうち長さが0でない表ごとに、その表のフラグだけで `FT_TrueTypeGX_Validate` を呼ぶ。
    古い `kern` では `FT_ClassicKern_Validate` の結果も書くが、記録するだけで比べない。
    gxvalidは止まらない表と落ちる表を持つので、呼び出しごとに子のプロセスで20秒まで動かし、終わらなければ `timeout`、落ちれば `crash` と書く。
    比べるのは、HarfBuzzのテストのフォント、追加のフォント（[ADR 0031](../adr/0031-diverse-font-corpus.md)）、`sofel-read/tests/support/aat_fixture.rs` の境界の28の表である。
    項目は、gxvalidが拒む表（`timeout` と `crash` を含む）では `<フォント>#<フェイス>:gxvalid:<表>` でsofelが `Error` を報告すること、gxvalidが通す表では `<フォント>#<フェイス>:gxvalid-accepts:<表>` でsofelが `Error` を報告しないことを確かめる。
    期待する失敗は `conformance/expected-failures-gxvalid.txt` に理由とともに書く。
    テストのデータの82の表（`kern` 10、`mort` 1、`morx` 68、`prop` 1、`trak` 2）のうちgxvalidが拒むのは36（`kern` 2、`mort` 1、`morx` 32、`trak` 1）である。
    期待する失敗は35である。
    テストのデータの33は、状態表に2つの決まった状態が無いことを拒むもの（19）、`morx` の文脈置換の32ビットの置換表のオフセットを16ビットで読む誤り（11）、鎖の最後の機能が機能を切るかの確かめの誤り（1）、古い `kern` の形式1の状態表を部分表の先頭から読む誤り（1）、終わらないもの（1）である。
    境界の表の2は、排他的な機能の偶数の設定を拒む確かめと、`morx` の版3を拒む確かめを真似ないものである。
- テストのデータは、CIでキャッシュが当たったとき `SOFEL_TESTDATA_OFFLINE=1` で取得のスクリプトを走らせ、キャッシュの中身が欠けていれば失敗させる。シェルのスクリプトのテストは `scripts/run-tests.sh` で走らせる。
- フォント全体と縦書きのメトリクスは、`tools/hb-dump/` の出力と比べる（[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）。`hb-dump` はHarfBuzzの `src/harfbuzz.cc` を取りこむC++の1つの翻訳単位で、`tools/hb-dump/build.sh` でビルドする。FreeTypeとは統合しない。書き出す内容は引数の形（`--metrics` など）で選び、形ごとに関数を1つ足して広げる。
  - 拡大縮小は、(`upem`, `upem`)、(2 `upem`, 2 `upem`)、(`upem` / 2, `upem` / 2)、(768, 768)、(−`upem`, −`upem`)、(768, −1536) の6つ。
  - 項目は `<フォント>#<フェイス>:hb:<項目>` で、`num_glyphs`、`h_extents`、`v_extents`、`metrics`、`metrics-fallback`、`h_advance`、`v_advance`、`v_origin`、`extents`、`nominal`（U+10FFFFまでのすべての符号位置の `hb_font_get_nominal_glyph` と `Font::nominal_glyph_raw`）、`names`、`name_utf`（全名前IDと、記録に現れる全言語と言語なしの、UTF-8、16、32。配列の長さは全体＋1と4）、`glyph_names`、`glyph_from_name`。各項目はすべての拡大縮小とすべてのグリフを含む。期待する失敗は `conformance/expected-failures-harfbuzz.txt` に書く。グリフの箱は `HbExtents`（glyf、CFF2、CFF）で、グリフ名はpostとCFFのcharsetで比べる（[ADR 0021](../adr/0021-cff-outlines.md)）。同じ名前を2つ以上持つフォントでは、HarfBuzzの結果が整列の実装によるため、`glyph_from_name` は返ったグリフの名前が引いた名前と等しいことだけを確かめる。COLR、CBDT、sbixのカラーのグリフの箱（[ADR 0023](../adr/0023-color-glyphs.md)）と、その箱で決まる縦の原点が期待する失敗である。653個のフォントで9128項目を比べ、期待する失敗は33項目である。
  - 基準線（[ADR 0017](../adr/0017-base-baselines.md)、`hb-dump --baselines`）の項目は `baseline`（`hb_ot_layout_get_baseline` の有無と値）、`baseline-fallback`（`hb_ot_layout_get_baseline_with_fallback`）、`layout_font_extents`（`hb_ot_layout_get_font_extents` の有無と値）。6つの拡大縮小、横と縦、9つの基準線、文字体系のタグ（`hani`、`latn`、`deva`、`DFLT` と、代わりの値の文字を持つ文字体系の新旧のタグなど34個と、BASEに現れるすべてのタグ）、言語のタグ（`dflt` とBASEに現れるすべてのタグ）の組を比べる。BASEを持つフォントを足すため、HarfBuzzの `test/api/fonts/base*.ttf` も比べる。`baseline` と `layout_font_extents` はすべて一致し、`baseline-fallback` の期待する失敗は、`math` と `hang` の代わりの値が使うグリフの箱をsofelがまだ持たないカラーのグリフのフォントの1項目である（[ADR 0023](../adr/0023-color-glyphs.md)。CFFとCFF2の箱は [ADR 0021](../adr/0021-cff-outlines.md) の `HbExtents` を使う）。あわせて、653個のフォントとBASEの3個のフォントで11093項目を比べ、期待する失敗は34項目である。
  - 数式（[ADR 0091](../adr/0091-math-extended-shape.md)、[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)、[ADR 0261](../adr/0261-cache-sanitized-math-table-on-font.md)、`hb-dump --math`、`tests/harfbuzz_math.rs`）は、`math_candidate_fonts` が選ぶフォントの各フェイスで、表の有無と伸長形の判定を比べる。MATHを持つフェイスでは、さらに値を比べる。大きさは、フォントの単位（`hb_font_set_scale` をupemにし、ppemを設けない。sofelは拡大縮小なし）と、upemの2倍の倍率とppem 12の2つ、位置は既定の位置と各軸の最小と最大である。比べる値は、56個の定数、全グリフのイタリック補正と上のアクセントの位置、4つの角のカーニングの一覧と、0と一覧の各高さとその前後1単位でのカーニング、縦と横の異体と組み立て（部品とイタリック補正）、縦と横の部品の重なりの最小である。項目は `<フォント>#<フェイス>:hb:math:<大きさと位置>` で、期待する失敗の一覧は持たない。MATHを持つ12のフェイスの32の大きさと位置の組と、補正の高さが昇順に並ばない表などの合成の表で、すべて一致する。C ABIの `sofel_math_*` も、HarfBuzzのMATHのテストのフォントの4つ、`math-variations.ttf`、`STIXTwoMath-Regular.ttf` で、同じ大きさと位置で、Rustの値に等しいことを `sofel-capi` の `tests/adr0114.rs` で確かめる。`hb-dump` があれば `hb-dump --math` の値とも比べる。テストのデータが無ければ、`SOFEL_REQUIRE_TESTDATA` が無いかぎり飛ばす。加えて、`sofel-font` のテスト（`src/math_sanitize.rs`、`tests/font.rs`、`tests/math_acceptance.rs`）で、`MATH` 表がある `Font` 構築時のみ `math_sanitize::sane` が 1 回評価され（無ければ 0 回）問い合わせ時に再評価されないこと、`Font::new` と `Font::for_shaping` の全 `MATH` 問い合わせ結果の一致、および `Send + Sync + Copy` と複数スレッドからの同時問い合わせの一致を確かめる。
  - JSTF（[ADR 0114](../adr/0114-math-conformance-and-jstf-queries.md)、`tests/harfbuzz_jstf.rs`）の照合の基準の `hb-dump --jstf` は、HarfBuzz 15.1.0に公開の関数が無いので、`src/test-jstf.cc` と同じく内部の `OT::JSTF` を読んで書く。内部の構造は版で変わりうるので、HarfBuzz 15.1.0に固定する。合成のJSTFのフォントのうち、HarfBuzzが保つ版1.0の表の4つで、文字体系、伸ばしのグリフ、言語、段の数、段ごとのlookupの番号とJstfMaxのlookupの数がすべて一致する。HarfBuzzの検査は、表の外を指すオフセットを持つ表を丸ごと捨てるが、sofelは読める範囲を読み、検証器がそのオフセットを `Error` にする。この表は比べない。
  - 表の問い合わせ（[ADR 0189](../adr/0189-layout-and-aat-query-apis.md)、[ADR 0196](../adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md)、`hb-dump --layout-queries`、`sofel-conformance` の `tests/adr0189_layout_queries.rs`）は、HarfBuzzのテストのフォントの全フェイスと、`sofel-font/tests/support/table_query_fixture.rs` の合成のフォントで、`meta`、`size`、GDEFのクラスと取り付けの点、`ssXX` と `cvXX`、代わりのグリフ、`feat` の値と列の各ページを、行ごとにHarfBuzzと比べる。代わりのグリフと光学的な境界は、lookupごとに、HarfBuzzの `hb_ot_layout_lookup_collect_glyphs` が入力とするグリフから散らして選んだものと、フェイス全体に散らしたグリフで比べる。選ぶ数は、表のlookupが多いほど少なくし、前者は2048をlookupの数で割った数（8から64）、後者は512をlookupの数で割った数（4から16）とする。表の検査を問い合わせのたびに行うsofelで、テストのフォントの比較をCIの時間に収めるためである。この比較を動かすCIの `conformance` のジョブには `timeout-minutes: 30` を置く。GDEFのクラスと取り付けの点は、すべてのグリフで比べる。`feat` の設定を切る値は、HarfBuzzが設定の値0xFFFFに0x10000を返すので、下位16ビットで比べる。光学的な境界は、拡大縮小なしと、2倍の拡大縮小でppem 12の2つで、4つの方向の値を比べる。期待する失敗は置かない。
  - 手で組んだ小さなCFFとCFF2のフォント（丸め、制御点、移動だけの経路、空の軸、seac、入れ子の10と11、演算子の上限、各曲線とflex、ヒントマスク、CIDキーのFDSelectとローカルのサブルーチン、CFF2の `blend`、`vsindex`、FDSelectのフォーマット4、グリフの数、CFF2が無効なときのCFF、charsetとencodingとTop DICTの有効性、重複する名前）でも、`hb-dump` とすべての項目が一致することを確かめる（`tests/harfbuzz_cff.rs`）。
  - 丸め（[ADR 0026](../adr/0026-harfbuzz-rounding.md)）：`hb-dump --roundf` は標準入力の `float` と `double` の値（ビットの16進）にHarfBuzzの `roundf` を通した値を書き、`hb-dump --mult` は `upem` と拡大縮小の組ごとに `hb_font_t` の `x_mult` を書く。`sofel_geom::float` の `hb_roundf`、`hb_roundf32` は、単体テストの値と決まった種の乱数の値100万個（半分の値とその前後を多く含む）で、`HbScale::x_mult` は `upem` 16、1000、1024、2048、16384と負の値を含む拡大縮小で、完全に一致することを確かめる（`tests/harfbuzz_rounding.rs`）。
- glyfの輪郭は、`ft-dump --outline` の出力と、拡大縮小なし、16画素、48画素で、命令の列、重なりの印、制御の箱が完全に一致することを確かめる（項目 `outline:<SIZE>:<グリフ>`、[ADR 0011](../adr/0011-glyf-outlines.md)）。ラスタライズは、`ft-dump --raster` の出力と、12、24、48画素で画像が完全に一致することを確かめる（項目 `raster:<PPEM>:<グリフ>`、[ADR 0012](../adr/0012-antialiased-rasterizer.md)）。
- モノクロのドロップアウトの制御は、手で組んだ小さな多角形の輪郭を `ft-dump --mono-outline FLAGS` で描いた画像と比べる（`tests/mono_dropouts.rs`、[ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md)）。`--mono-outline` は標準入力から点（26.6 の座標とタグ）と輪郭の終わりを読み、`FLAGS` の `FT_OUTLINE_*` の値を輪郭に付けて、`FT_Glyph_To_Bitmap` で `FT_RENDER_MODE_MONO` の画像を書く。各場合は、x の等しいプロファイルの組、上端の stub の除外と `FT_OUTLINE_INCLUDE_STUBS`、overshoot のある stub、単純と smart のドロップアウト、`FT_OUTLINE_IGNORE_DROPOUTS`、横の走査のドロップアウトと `FT_OUTLINE_SINGLE_PASS`、`FT_OUTLINE_HIGH_PRECISION` を確かめる。
- 固定版 FreeType の参照ツールは OT-SVG renderer module を登録する。`ft-dump --hint-slot` は既定では `FT_LOAD_COLOR` を渡さず輪郭スロットを読む。`Outlines::load_with_hint` も SVG を選ばず輪郭を読む。`--color` を渡すと SVG スロットの形式、送り、文書長、対応グリフ範囲、units per EM を読み、`--no-svg` で SVG を使わないロード結果を確かめる。SVG 描画 hook は登録しないため、このモードで描画の成功は検査しない（[ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md)）。
- ラスタの参照出力はグリフごとに比較する（[ADR 0037](../adr/0037-stream-raster-reference.md)）。参照プロセスが非ゼロで終了した入力は従来どおり除外し、その呼び出しの件数と判定を加えない。終了状態0の空出力、グリフ数や順序の不一致、フェイス末尾の欠落は失敗にする。比較後は件数、問題の詳細、照合した期待する失敗の識別子を保持し、全成功ケースの識別子を蓄積しない。
- 輪郭の参照出力もグリフごとの比較を共用する（[ADR 0040](../adr/0040-stream-outline-reference.md)）。拡大縮小なし、16画素、48画素で全命令、overlap、制御箱を照合する。終了状態が非ゼロの呼び出しを除外し、正常終了した空出力、グリフ番号や個数の不一致、フェイス末尾の欠落を失敗にする。
- 輪郭、ラスタライズ（各形式）、埋め込みビットマップ、sfnt以外の形式は、FreeTypeの出力を書き出す `tools/ft-dump/` と比べる。輪郭は完全一致を求める。sfnt以外の形式のテストのフォントは、その形式を実装するまえに、ADRで `testdata.lock` に加える。
- カラーグリフ、SVGとPDF、GPU、WOFF、検証器、展開器の基準は、それぞれのADRで定める。
- Unicodeの文字の性質は、CIで `scripts/fetch-ucd.sh` と生成の道具を走らせ、生成したファイルがコミットしたものと一致することを `git diff --exit-code` で確かめる（[ADR 0019](../adr/0019-unicode-character-data.md)）。Vertical_Orientationは、`VerticalOrientation.txt` を生成の道具とは別の読み取りで読み、全文字の値の一致を確かめる。
- Unicodeの文字の性質は、`hb-dump` のファイルを取らない形と比べる（[ADR 0019](../adr/0019-unicode-character-data.md)）。期待する失敗の一覧は持たず、1つでも違えば失敗とする。項目は `unicode:<項目>` である。
  - `hb-dump --unicode` は、0〜0x10FFFFと、0x110000、0x7FFFFFFF、0xFFFFFFFFのすべてについて、`hb_unicode_general_category`、`hb_unicode_combining_class`、`hb_unicode_script`、`hb_unicode_mirroring`、`hb_unicode_decompose`、Extended_Pictographic（`_hb_unicode_is_emoji_Extended_Pictographic`）、indicの分類と位置、USEの分類、アラビア文字の結合の型を1文字1行で書く。続けて、2文字の分解の1つ目の文字（と0、ハングルのL、LVの音節）と2つ目の文字（と0、ハングルのV、T）の直積の組について `hb_unicode_compose` を書く。項目は `general_category`、`combining_class`、`script`、`mirroring`、`decompose`、`extended_pictographic`、`compose`、`indic`、`use`、`joining`。
  - `hb-dump --arabic-pua` は、0x0000〜0xFFFFについて `_hb_arabic_pua_simp_map` と `_hb_arabic_pua_trad_map` を書く。`sofel-font` の生成した表のファイルを適合テストのクレートに取りこんで比べる（項目 `arabic_pua_simp`、`arabic_pua_trad`）。
  - `hb-dump --vowel-constraints FILE` は、HarfBuzzの `src/ms-use/IndicShapingInvalidCluster.txt` の列の1つ目の文字の文字体系ごとに、その文字体系の列に現れる文字の長さ1〜3の全列について、`_hb_preprocess_text_vowel_constraints` の後の文字の列を書く。
  - `sofel-shape` の生成した表のファイル（`src/tables/`）を適合テストのクレートに取りこみ、全文字の `indic_categories`、`use_category`、HarfBuzzの `get_joining_type` と同じく補った結合の型（表がXなら、Mn、Me、CfはT、ほかはU）を比べる（項目 `indic`、`use`、`joining`）。`--vowel-constraints` のすべての行は、`vowel_constraint_match` でHarfBuzzの繰り返しをなぞった結果と比べる（項目 `vowel_constraints`）。
  - `hb-dump` が書けないアラビア文字の表示形と合字の表、結合する文字体系の一覧は、HarfBuzzの生成したソース（`src/hb-ot-shaper-arabic-table.hh`、`src/hb-ot-shaper-arabic-joining-list.hh`、文字体系のタグは `src/hb-script-list.h`）を読んで比べる（項目 `arabic_shaping_table`、`arabic_ligature_table`、`arabic_ligature_mark_table`、`arabic_ligature_3_table`、`arabic_joining_scripts`）。
- 文字体系と言語のタグは、`hb-dump --ot-tags`（ファイルを取らない形）と比べる（[ADR 0020](../adr/0020-shaping-foundation.md)、`tests/harfbuzz_ot_tags.rs`）。期待する失敗の一覧は持たず、1つでも違えば失敗とする。
  - 文字体系は、HarfBuzzの全符号位置の `hb_unicode_script` の値（`sofel-unicode` の全文字体系と一致することを確かめる）と、`HB_SCRIPT_INVALID`、`Zmth`、`Hrkt` とする。
  - 言語の集まりは、表のすべての言語、曖昧なタグの言語、生成された関数の分岐の言語と、分岐の主たる言語（と `und`、`en`）× なしか分岐のほかの下位タグ × なしか分岐の地域の下位タグ × 私用の部分（なし、`-x-hant-hk-fonipa`、`-u-hk-x-hbsc-latn`）、`test/api/test-ot-tag.c` の言語と境界の例とする。分岐の文字列は、`hb-ot-tag-table.hh` をもう一度取りこみ、4つの比較を記録して失敗する関数に置きかえて走らせ、HarfBuzzのコンパイルされたコードから読む。`tools/gen-ot-tag/` の読んだ分岐と一致することも確かめる。
  - すべての言語と文字体系の組の `hb_ot_tags_from_script_and_language`（上限は3と3）、境界の例の言語と6つの文字体系の上限0〜4の組、現れたすべての文字体系のタグと言語のタグ（と表のタグ、`DFLT`、`dflt`）の `hb_ot_tag_to_script`、`hb_ot_tag_to_language` と、その組の `hb_ot_tags_to_script_and_language` を比べる。約240万の比較である。
- 機能の文字列と直列化は、`hb-dump` と比べる（[ADR 0020](../adr/0020-shaping-foundation.md)）。
  - `hb-dump --features` は、タグ（4文字、短い、長い、引用符つき）、前置き（なし、`+`、`-`）、範囲（なし、`[]`、`[:]`、`[3]`、`[3:]`、`[:5]`、`[3:5]`、不正）、値（なし、`=0`、`=2`、` on`、` off`、` 2`、不正）、前後の空白の直積と、境目の例を `hb_feature_from_string` で読み、`hb_feature_to_string` で書く。1万900の文字列のすべてで、`Feature::parse` と `Feature::format` が一致することを確かめる（`tests/harfbuzz_features.rs`。期待する失敗の一覧は持たない）。
  - `hb-dump --serialize FONT TEXTFILE` は、`conformance/serialize-text.txt` の各行をHarfBuzzで形にした生の結果（グリフ、クラスタ、マスク、送り幅、ずれ）と、その直列化をテキストとJSONの全64の指定の組で書き、それぞれをHarfBuzzで読みなおした結果（成否、終わりの位置、項目）を書く。続けて `test/api/test-buffer.c` の読み込みの入力とそのすべての接頭辞を読んだ結果を書く。`hb-dump --deserialize FONT CORPUS` は、与えた文字列の集まりを読んだ結果を書く。テストは生の結果を `GlyphInfo` と `GlyphPosition` に読み（sofelのシェーパーに依らない）、sofelで書いてバイトごとに比べ、すべての文字列をsofelで読んで比べる。集まりは、書き出した文字列の接頭辞、1バイトを除いたものと区切りの文字を各位置に挿したもの、手で書いた例である。フォントは、postの名前を持つglyf（adwaita）、名前の無いglyf（Roboto）、CFF（SourceSansPro）、マークの位置を持つglyf（OpenSans、NotoNastaliqUrdu）とする（`tests/harfbuzz_serialize.rs`）。項目は `<フォント>:<種類>` で、期待する失敗は `conformance/expected-failures-serialize.txt` に書く。
- 適合テストは `cargo test -p sofel-conformance` で走らせる。期待する失敗の一覧に無い失敗と、一覧にあるテストの成功は、ともにテストの失敗とする。
- 直列化の適合テストでは、全変異の byte arena と範囲の索引に必要な容量を一度確保し、索引だけを並べ替えて重複を除く（[ADR 0035](../adr/0035-stream-serialization-reference-output.md)）。エスケープした入力を一行ずつファイルへ書き、HarfBuzz の参照出力も再利用する一行のバッファで比較する。入力と出力の全文を重複して保持しない。入力の集合と順序、全5フォントの比較を保つ。読み取りエラー、参照プロセスの失敗、復元結果の順序の違いと比較件数の不足や余分な行はテストの失敗にする。
- `hb-dump --paint` の適合テストは、フェイス内の各塗りの宣言行数だけ本文を読み、グリフごとに比較する。参照プロセスが成功した場合にその呼び出しの比較結果を確定する。既知の24件では参照の成功と選んだグリフのテキスト再現も検査する（[ADR 0043](../adr/0043-stream-harfbuzz-paint-records.md)）。
- `--shape` の行比較は、フォント、文章、方向、機能の組ごとに行数を数え、不一致行の順序、入力、両者の出力をカテゴリ判定と診断に渡す。一回の判定で不一致の各フォントをパスごとに一度読み込む。入力・参照・sofelの行数が食い違うと失敗とする（[ADR 0041](../adr/0041-compact-shape-comparison-results.md)）。
- ネイティブの適合テストのランナーは `scripts/test-conformance.sh [JOBS] [cargo|priority] [all|heavy|heavy-1|heavy-2|rest]` とする（[ADR 0033](../adr/0033-ci-latency-and-ligature-iteration.md)、[ADR 0121](../adr/0121-start-long-conformance-tests-first.md)）。`JOBS` の既定値と CI の値は2で、正の整数以外は終了コード2となる。Cargo がビルドしたすべてのテストの実行ファイルを最大 `JOBS` 本で実行し、各実行ファイルの libtest のスレッド数は1とする。テスト自身が作るスレッドと子プロセスは変えない。doctest は第3引数が `all`（既定値）か `rest` のときだけ実行する。ビルドやテストの失敗は非ゼロの終了コードで伝える。
- 第2引数の既定値 `cargo` では Cargo が返した順で実行ファイルをキューに入れる。`priority` では Cargo のターゲット名が `autohint`、`cff_hint`、`ft_charmap_lookup` に一致するものをこの順に先に入れ、残りは Cargo が返した順に入れる。ほかの値を指定すると終了コード2となる（[ADR 0121](../adr/0121-start-long-conformance-tests-first.md)）。
- 第3引数は実行する組を選ぶ。`heavy` は `autohint`、`cff_hint`、`ft_charmap_lookup` の実行ファイルを、`rest` は残りの実行ファイルと doctest を実行する。`heavy-1` と `heavy-2` は、`heavy` の実行ファイルのテストを `--list --format terse` で並べ、1 つのテストを `--exact` で 1 つのプロセスとして、最大 `JOBS` 本で実行する。テストを振り分ける表は `scripts/conformance-heavy-shards.txt`（`<組> <ターゲット> <テスト>` の行）で、表に無いテストは `heavy-2` で実行し、その名前をログに出す。表の行の形が誤っているか、同じテストが 2 行あると失敗とする。[ADR 0129](../adr/0129-shard-conformance-by-test-binary.md)・[ADR 0199](../adr/0199-linux-only-conformance-on-pull-requests.md)
- 通常CIの適合テストは、プルリクエストでは Linux だけで、`heavy-1`、`heavy-2`、`rest`、`extra` の 4 つのジョブで実行する。main への push では、これに macOS の `heavy` と `rest` の 2 つのジョブを加える。Linux の `rest` は照合とその準備（UCD、描画見本のフォント、VARC の参照、参照ツール）を、`extra` は照合のほかの追加検査（実際の古いフォント、PDF、PNG、WOFF、sbix、色のグリフ、描画見本、自動ヒンティングの表の再生成、HarfBuzz の参照の確かめ、ネイティブのハッシュ、C ABI のテストなど）を実行し、ビルドの成果物と追加のフォントのキャッシュを保存する。macOS の `rest` は照合と追加検査の両方を実行する。照合のジョブは照合の前にランナーの論理 CPU 数を出力する。各ジョブの同時実行数は2とし、macOSは優先順、LinuxはCargoの出力順を使う。最終チェックにはすべてのジョブの結果を反映する。プルリクエストの run は新しい push で取り消すが、main への push の run は取り消さない。[ADR 0129](../adr/0129-shard-conformance-by-test-binary.md)・[ADR 0151](../adr/0151-roll-out-shorter-conformance-shards.md)・[ADR 0199](../adr/0199-linux-only-conformance-on-pull-requests.md)
- CI の `conformance` はRustのrelease成果物を、`generators` は生成ツールのビルド成果物をそれぞれキャッシュし、更新の判定は Cargo に任せる（[ADR 0033](../adr/0033-ci-latency-and-ligature-iteration.md)）。C の参照ツールと計測用ライブラリは、OS、アーキテクチャ、runner image、コンパイラ、固定した外部ソースとビルド入力が一致するキーだけを復元する。キャッシュの有無によってテストや照合を省かない。
- `conformance` が復元する参照実行ファイルは標準・LCD用・HarfBuzz組み込み用の `ft-dump` と `hb-dump` の4本である。キーに用いるビルド入力は専用スクリプトが列挙する。FreeTypeとHarfBuzzの固定値、ビルドスクリプト、ソース、共有ヘッダー、OSとツールチェーンを含む。ワークフローの説明だけを変えた場合、同じキャッシュを使う。参照結果の照合と自動ヒンター表の再生成は、実行ファイルを復元した場合も行う。[ADR 0147](../adr/0147-key-ci-reference-caches-by-build-inputs.md)
- CI の参照ツールのビルド、適合テストと計測用 C ビルドは、`scripts/measure-process-tree.sh` で起動する（[ADR 0033](../adr/0033-ci-latency-and-ligature-iteration.md)）。起動したコマンドと子孫の RSS の合計を採取し、取得の後に0.1秒待って繰り返す。`peak_tree_rss_kib` に最大観測値、`samples` に取得回数を出力する。共有ページも各プロセスで数えるため、物理メモリの使用量や瞬間的な最大値とは限らない。計測に失敗しなければ、起動したコマンドの終了コードをそのまま返す。

生成表の再現検査はLinuxとmacOSで適合テストと並列に実行する（[ADR 0039](../adr/0039-generator-ci-parallelism.md)）。

CI の文書だけの変更は、比較起点の `ci/documentation-only.rules` で判定する（[ADR 0032](../adr/0032-documentation-only-ci.md)、[ADR 0034](../adr/0034-ci-document-input-classification.md)）。
`document` にだけ一致するパスの変更では、Rust、生成器、適合テスト、wasm、wasm（simd128。[ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md)）、fuzz、ベンチマーク、C ABI の八つのビルドとテストのジョブを省く。
`input` に一致するパス、未知のパス、規則の変更では、八つとも実行する。
文書だけでも `adr` は変更禁止の ADR、監査、計測記録と文書を検査する。
`ci-result` は判定と保護の成功、および七つのジョブの結果を確認する。
文書をプログラムの入力にする変更には `input` 規則を追加する。

CI が取り込むツールの版とハッシュは、リポジトリに固定する（[ADR 0178](../adr/0178-pin-ci-tools-and-ignore-agent-files.md)）。
fuzz のジョブは、`fuzz/nightly.txt` の一行に書いた日付の nightly（今は `nightly-2026-11-01`）を入れ、cargo-fuzz を `ci.yml` に書いた版（今は 0.13.2）で `--locked` を付けて入れる。
`bytecodealliance/actions/wasmtime/setup` を使うすべてのステップは、`with:` の `version` に wasmtime のタグ（今は `v48.0.11`）を渡す。
`rust` のジョブで adr-guard のアーカイブを入れる手順は、リリースの `SHA256SUMS` を取得せず、リポジトリの `adr-guard.lock` の行（`<SHA-256>  <アーカイブの名前>`）と `sha256sum -c` で照らす。
`adr` のジョブの `tett23/adr-guard` のアクションは v0.14.0 の SHA に固定する（[ADR 0207](../adr/0207-update-adr-guard-to-v0.14.0.md)）。
アクションの中の手順でアーカイブを照らし、`adr-guard.lock` は参照しない。
版を上げるときは、ADR を書かずに、これらの場所の値を変える変更で上げ、その版で CI の該当のジョブが通ることを確かめてからマージする。
adr-guard の版を上げるときは、`ci.yml` の `version` と `adr-guard.lock` のハッシュとアーカイブの名前を同じ変更で変える。
`fuzz/nightly.txt` と `adr-guard.lock` は `ci/documentation-only.rules` の `document` に一致しないので、これらだけの変更でも八つのジョブを実行する。

## テストの skip 件数と予算の検査

テストの skip 件数は、[`docs/budgets.md`](../budgets.md) で 0 件以下に保つ予算として管理する（[ADR 0259](../adr/0259-zero-skipped-tests-budget.md)）。
計測は `scripts/ci/count-test-skips.sh` が担う。
このスクリプトは、テスト対象の木（`crates/`、`tools/`、`fuzz/`、`bench/`、`scripts/tests/`）と C テスト（`crates/sofel-capi/tests/c/*.c`）、テスト用シェルスクリプト（`scripts/tests/test-*.sh`、`scripts/run-tests.sh`、`scripts/test-*.sh`、`scripts/render-font-gallery.sh`）、および CI ワークフローから skip の要因を数える。
数える対象は、1) CI で `--ignored` 付きで実行されない `#[ignore]` テスト、2) 外部データや外部ツールの不在、または `cfg!(debug_assertions)` を理由に検証せず終了する分岐と `SOFEL_REQUIRE_TESTDATA`、`SOFEL_REQUIRE_EXTRA_FONTS`、`SOFEL_REQUIRE_HB_DUMP`、`SOFEL_REQUIRE_GHC_WASM` の CI 強制漏れ、3) `cargo test` やテスト実行バイナリへの `--skip` 指定である。
結果は内訳を標準エラーへ、合計整数を標準出力の最終行へ出力する。
`#[rustfmt::skip]`、イテレータの `.skip(...)` と `.skip_while(...)`、テスト名 `*_skips_*`、状態文字列 `skipped`、否定形 `!cfg!(debug_assertions)`、および外部不在時の終了分岐を持たない内部テストケースの除外は skip に数えない。

skip を防ぐため、実 CID フォント `HangingS.cid` と SIL OFL 1.1 ライセンスは [`fonts.lock`](../../fonts.lock) と [`conformance/fonts.tsv`](../../conformance/fonts.tsv) に登録し、著作権表示とライセンス全文を [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) に置いている。
これにより `SOFEL_PS_NATIVE_CORPUS` 環境変数への依存を外し、`sofel-conformance` の `ps_native_corpus`（CI の `conformance` ジョブの `matrix.extra` で実行）および `ps_properties` と `ps_properties_bitmap`（同 `rest` シャードの `scripts/test-conformance.sh` で実行）で毎回比較する。

[`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) の `conformance` ジョブでは、`.woff2` と PNG ビットマップの比較を専用の `#[ignore]` テストへ分離し、Linux の `extra` シャードで `--ignored` を付けて実行する。
同ジョブの `matrix.extra` で実行する `Test workspace crates with required test data` ステップは、`SOFEL_REQUIRE_TESTDATA=1`、`SOFEL_REQUIRE_EXTRA_FONTS=1`、`SOFEL_REQUIRE_HB_DUMP=1`、`SOFEL_FT_DUMP`、`SOFEL_HB_DUMP` を設定して `sofel-conformance` を除くワークスペース全クレートのテストを実行する。
さらに、`conformance` ジョブ（`matrix.extra`）の `Test the C ABI's shaping and subsetting` ステップ（`sh scripts/test-capi.sh native`）と、`capi-wasm` ジョブ（`sh scripts/test-capi.sh wasm` による `wasmtime` 実行）でも、`extra-fonts` 取得後に `SOFEL_REQUIRE_EXTRA_FONTS=1` を渡して C ABI テストの skip を許さない。

予算の計測は独立したワークフロー [`.github/workflows/budget.yml`](../../.github/workflows/budget.yml) の `budget-measure` ジョブが `push`（`main`）、`pull_request`、`workflow_dispatch` で毎回実行し、違反の報告は `budget-report` ジョブが `pull_request` 以外のイベントで実行する（[dotfiles ADR 0128](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0128-budget-check-in-ci.md)、[dotfiles ADR 0132](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0132-budget-check-separate-measure-and-report.md)）。
このワークフローには `docs_only` やパスフィルターを置かないため、`docs/budgets.md` だけを変えたときも `ci.yml` のビルドとテストの各ジョブを省いたまま予算の計測は必ず走る。
`budget-measure` ジョブは `contents: read` 権限だけで固定コミット `fc39cd029f784c4dfd04776ecd2cf1d7846d3032` の `tett23/dotfiles`（`.ci-tools`）を使い、`.ci-tools/bin/budget-check --measure-to` で計測結果を結果ファイルへ書き出す。
書き出した結果ファイルは、ジョブ内の `awk` で Markdown 表へ整形して `$GITHUB_STEP_SUMMARY` に追記し、`budget-results` アーティファクトとして保存する。
`budget-report` ジョブは `contents: read` と `issues: write` の権限だけで、sofel をチェックアウトせず `--fail-on-violation` も付けずに `.ci-tools/bin/budget-check --report-from` を実行し、違反時は `budget-violation` ラベルの issue に記録する（[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/fc39cd029f784c4dfd04776ecd2cf1d7846d3032/docs/adr/0166-accept-adrs-with-measured-conditions.md)）。

## 性能の計測

- 比較の相手は、HarfBuzz 15.1.0とFreeType 2.15.0とする（[ADR 0006](../adr/0006-performance-measurement.md)）。シェーピング、サブセット化、COLRv1の描画はHarfBuzzと、輪郭、ラスタライズ、埋め込みビットマップ、WOFF2の展開、sfnt以外の形式はFreeTypeと比べる。
- 計測はワークスペースの外の `bench/` で行い、ネイティブとwasm（wasmtime）の両方で計測する。HarfBuzzとFreeTypeは、取得したソースから `bench/build-c.sh` で静的ライブラリにする。wasmにはwasi-sdk（`bench/wasi-sdk.lock` で版とSHA-256を固定）を使う（[ADR 0013](../adr/0013-benchmark-harness.md)）。
- 1回の標本を10ミリ秒以上にまとめ、ウォームアップを3つ捨てて30個の標本を取り、中央値と中央絶対偏差を出す。計測の前に、相手と同じ結果を出していることを確かめる。
  - ラスタライズの照合は、すべてのグリフで行う（[ADR 0018](../adr/0018-phantom-point-shift.md) で、FreeTypeと同じく輪郭をpp1.xだけずらすようになったため）。Roboto と Comfortaa の[除外なしの照合結果](../benchmarks/2026-11-11-unexcluded-phantom-point-check.md)を記録した。
  - HarfBuzzの輪郭は、glyfを分解する命令の列がFreeTypeと違うため、命令の数を照合せず、時間だけを計る。
- FreeTypeはcmapの検証に `setjmp` を使うため、wasmでは例外処理の提案（`-mllvm -wasm-enable-sjlj`、`wasmtime -W exceptions=y`）でビルドし、走らせる。
- 2段階目の項目：文字からグリフ（FreeType、HarfBuzz）、送り幅（FreeType、HarfBuzz）、輪郭（拡大縮小なしと48画素。FreeType、HarfBuzz）、ラスタライズ（12、24、48、96画素。FreeType）。
- 縦書きの項目：全グリフの縦の送り幅と縦の原点（HarfBuzz。[ADR 0016](../adr/0016-font-and-vertical-metrics.md)）。
- CFFとCFF2の項目（HarfBuzz。[ADR 0021](../adr/0021-cff-outlines.md)）：HarfBuzzの `perf/benchmark-font.cc` のフォント（`SourceSansPro-Regular.otf`、`NotoSerifMyanmar-Regular.otf`、`AdobeVFPrototype.otf` の既定のインスタンス）とCIDキーの `SourceHanSans-Regular_subset.otf` で、全グリフの箱（`HbExtents::glyph_extents` と `hb_font_get_glyph_extents`、拡大縮小なし）、CIDキーでないものの全グリフの名前と名前からグリフ（`GlyphNames` と `hb_font_get_glyph_name`、`hb_font_get_glyph_from_name`）、開くこと（`Font::new` と `HbExtents::new` と箱の1回目の問い合わせ、`hb_face_create` と `hb_font_create` と箱の1回目の問い合わせ）。
- CFFの項目（FreeType。[ADR 0021](../adr/0021-cff-outlines.md)、[ADR 0025](../adr/0025-cff-charset-index.md)）：輪郭とラスタライズ、CIDキーのフォントの全グリフのCID（`cid` はcharsetの索引を使う `Cff::cid_with`、`cid (no index)` は索引の無い `Cff::cid`、相手は `FT_Get_CID_From_Glyph_Index`）、開くこと（`Cff::new` とcharsetの索引の配列の確保と作成、`FT_New_Memory_Face`）。
- Unicodeの性質：`perf/texts/` のすべての文章の全文字について、General_Category、Canonical_Combining_Class、Script、Bidi_Mirroring_Glyphを引く。相手はHarfBuzzの既定のUnicodeの関数（`hb_unicode_general_category` などの呼び出しを含む）とする（[ADR 0019](../adr/0019-unicode-character-data.md)）。
- シェーピングの項目（HarfBuzz。[ADR 0020](../adr/0020-shaping-foundation.md)）：「シェーピング」（`shaping <文章>`）は、HarfBuzzの `perf/benchmark-shape.cc` と同じく、文章を改行で終わる行に区切り、行ごとに区間の性質を推定してシェーピングする。sofelは性質の組ごとに計画を前もって作って使いまわし、HarfBuzzは `hb_shape`（計画のキャッシュと `ot` のフォントの関数）を呼ぶ。区間の性質の言語は、sofelがロケールを読まないため、両者とも無し（`HB_LANGUAGE_INVALID`）とする。「最初のシェーピング」（`first shaping <文章>`）は、フォントのバイト列から、フォント（とグリフの箱）と計画を作って1行目をシェーピングするまでで、HarfBuzzはblob、face、font、bufferを作って捨てる。組は `perf/benchmark-shape.cc` のすべての組と、Mplus1p-Regularと `ja-runs.txt`（LTRとTTB）である。計測の前に、全行でグリフID、クラスタ、フラグ、位置が一致することを確かめる。
- 可変位置のシェーピング項目（[ADR 0027](../adr/0027-variable-fonts.md)）は、SourceSerifVariable-Romanと `react-dom.txt` に `wght=500` を設定する。既定位置の項目と同じく、全行をHarfBuzzと照合してから時間を測る。結果は [nativeとwasmの計測](../benchmarks/2026-11-11-variable-shaping.md) に記録する。
- [ADR 0006](../adr/0006-performance-measurement.md) のサブセット化の文字数別の計測は、HarfBuzz 15.1.0 の `perf/benchmark-subset.cc` の静的フォント7個を使う。各フォントを前処理し、文字コード順の先頭10文字からフォント別の上限までを、既定の設定と `RETAIN_GIDS` でそれぞれ残す。件数は両端と、その間の8の累乗とする。フォントの文字数が指定より少ないときは全ての文字を残す。計測には入力集合の作成と出力のハッシュ計算を含む。
- サブセット化の項目（HarfBuzz。[ADR 0022](../adr/0022-subsetting.md)）：`Roboto-Regular.ttf`（glyf）、`SourceHanSans-Regular_subset.otf`（CIDキーのCFF）、`NotoNastaliqUrdu-Bold.ttf`（大きなGSUBとGPOS）を、グリフIDと `RETAIN_GIDS`（Golemの使い方）、文字と既定のフラグでサブセット化する。グリフと文字は `hb-dump` の突き合わせと同じく `ja-runs.txt` と `en-paragraph.txt` から作る。sofelは `Input` を作って `subset` を呼び、HarfBuzzは `hb_subset_input_t` を作って `hb_subset_or_fail` と `hb_face_reference_blob` を呼ぶ。どちらも出力のFNV-1aのハッシュを求め、計測の前に一致を確かめる。HarfBuzz は、`bench/build-c.sh` が `harfbuzz-subset.cc` の include の内容と順序を保って最大4個の翻訳単位に分割し、同じフラグでコンパイルしてビルドする（[ADR 0038](../adr/0038-partition-benchmark-harfbuzz-units.md)）。native と wasm は並列のまま、ターゲット内のコンパイルは一つずつ実行する。前処理つきの項目は、前処理の段階で足す。
- CIでは、ネイティブとwasmの両方を `--once` で走らせ、落ちないことと結果の照合だけを確かめる。
- `sofel-simd` の関数は、`bench/` とは別のワークスペースの外のクレート `bench/simd/` で、スカラーの実装（A）と命令の実装（B）を同じプロセスで A、B、B、A の順に測る。1組の比は B の2回の和を A の2回の和で割った値で、項目ごとに組の比の中央値と範囲を出す。FreeType と HarfBuzz を使わないので、`wasm32-wasip1` にはそのままビルドし、simd128 の有無の両方で wasmtime で走らせる（[ADR 0169](../adr/0169-limited-unsafe-for-explicit-simd.md)）。
- 記録は、手動で起動するワークフロー `.github/workflows/bench.yml` でも取れる。入力は主題 `subject` と、項目を絞る `filter` である。`ubuntu-latest` と `macos-latest` で、`scripts/bench-record.sh` がネイティブと wasm を計測し、記録を一つずつ書く（[ADR 0080](../adr/0080-ci-benchmark-records.md)）。
- 記録の名前は `<YYYY-MM-DD>-<主題>-ci-<ランナー>.md`（日付は UTC、ランナーは `linux-x64` や `macos-arm64`）で、「環境」「ネイティブ」「wasm」の節を持つ。「環境」の節は、ランナーのイメージ、OS、CPU、論理 CPU の数、メモリ、計測の直前の負荷平均、Rust、C と C++ のコンパイラ、wasmtime、wasi-sdk、FreeType と HarfBuzz の固定コミット、sofel のコミット、実行の URL を書き、取れなかった値は `未取得` と書く。計測が失敗したときは記録を書かない（[ADR 0080](../adr/0080-ci-benchmark-records.md)）。
- ワークフローはリポジトリに書き込まず、記録を artifact（`bench-record-<ランナー>`）とジョブの要約に出す。記録は、`gh run download` で取り、変えずに `docs/benchmarks/` に置くプルリクエストで取り込む（[ADR 0080](../adr/0080-ci-benchmark-records.md)）。
- 変更の前（A）と後（B）の二つの版は、手動で起動するワークフロー `.github/workflows/bench-compare.yml` で、同じジョブの中で交互に測って比べる。ジョブは `ubuntu-24.04-arm`（既定）、`macos-latest`、`ubuntu-24.04` のどれか一つのランナーで動き、`scripts/bench-compare.sh` が記録を一つ書く（[ADR 0187](../adr/0187-compare-benchmarks-on-ci-arm-runner.md)）。
  - 入力は、主題 `subject`、A の版 `base`、B の版 `head` と、省略できる `bench`（B に重ねる枠組みの版、既定は `head`）、`bench_base`（A に重ねる枠組みの版、既定は `bench`）、`harness`（`bench` か `diverse`、既定は `bench`）、`filter`（`bench` の枠組みだけ）、`rounds`（1以上20以下、既定は4）、`runner_label` である。準備は `bench.yml` と同じで、`diverse` のときは多様な文字種の調査の枠組みの `fetch-fonts.sh` と `build-c.sh` も動かす。権限は `contents: read`、時間の上限は360分である。
  - スクリプトは、A と B を `git worktree add --detach` で一時的なディレクトリに取り出し、枠組みのディレクトリ（`bench/` か `docs/research/2026-12-06-diverse-char-rendering/`）を枠組みの版のもので置き換え、`target/testdata`、`target/bench-c`、`target/diverse-bench-c` を動かした木へのシンボリックリンクにしてビルドする。取り出した木は、終わる前に `git worktree remove --force` で消す。
  - 対象（`bench` は `native` と `wasm`、`diverse` は `native`）ごとに、すべての巡を終えてから次の対象に進む。一つの巡は4つの回で、奇数の巡は A、B、B、A、偶数の巡は B、A、A、B の順に枠組みを一度ずつ起動する。Linux ではどの回も `taskset -c 0` で CPU 0 に固定し、ほかの OS では固定しない。
  - 回ごとに、`bench` は「項目」と「フォント」の組を鍵に「sofel (µs)」の中央値を、`diverse` は名前と N の組を鍵に `med=` のミリ秒を取る。一つの回に同じ鍵が二度現れたときは、その回に現れなかったものとして扱う。
  - すべての回に現れた鍵は、A の値の集まりを SA、B の値の集まりを SB として、SB の最大が SA の最小より小さいとき「短い」、SB の最小が SA の最大より大きいとき「長い」、ほかは「揺れの中」と判定する。一部の回にしか現れなかった鍵は判定せず、「欠けた項目」に挙げる。
  - 記録の名前は `<YYYY-MM-DD>-<主題>-compare-<枠組み>-ci-<ランナー>.md` で、「環境」「判定」「回ごとの値」「欠けた項目」の節を持つ。「環境」の節は、`bench-record.sh` の行に、A、B、`--bench`、`--bench-base` のコミット、枠組み、巡の数、CPU の固定を足したものである。「判定」の表は、A と B の中央値（中央の二つの平均を、枠組みの出力より1桁多い小数で書く）、B ÷ A − 1、A の幅（(SA の最大 − SA の最小) ÷ A の中央値）、判定を持つ。
  - 引数が決まりに合わないときは何も起動せずに終了コード 2 で終わり、取り出し、ビルド、回のどれかが失敗したときは記録を書かずにその終了コードで終わる。判定の結果でジョブは失敗しない。入力 `condition` があるときは、判定の結果は次の `report` のジョブが issue にする（[ADR 0233](../adr/0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md)）。記録は artifact（`bench-compare-<枠組み>-<ランナー>`）とジョブの要約に出し、`gh run download` で取り、変えずに `docs/benchmarks/` に置くプルリクエストで取り込む。
  - 省略できる入力 `condition`（比べる受けいれ条件。`ADR 0165 A2` の形）と `expect`（`shorter` か `not-longer`、既定は `not-longer`）を取る。`condition` が空のときは、記録だけを残す。空でないときは、記録を書いた後に `scripts/bench-verdict.sh <記録> <expect>` を動かし、出力が一行以上あれば、先頭に `比較: subject=…, base=…, head=…, filter=…, expect=…` の一行を足したファイルを、出力が無ければ空のファイルを、artifact `bench-verdict` に残す（[ADR 0233](../adr/0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md)）。
  - `scripts/bench-verdict.sh` は、記録の中の、最後の列の見出しが「判定」の表のデータの行を読み、`expect` が `shorter` のときは判定が「短い」でない行を、`not-longer` のときは判定が「長い」の行を、`<一列目> | <二列目>: <判定> (<B ÷ A − 1>)` の形で一行ずつ出す。判定の行が一つも無いときは `判定の行が無い` の一行を出す。記録を読めないときと引数が決まりに合わないときだけ、0 でない終了コードで終わる。
  - ジョブ `report` は、`condition` が空でなく、実行が取り消されていないときに `compare` の後に動く。権限は `contents: read` と `issues: write` だけで、固定したコミットの dotfiles を取り出し、`bench-verdict` を取って `bin/report-ci-failure bench "<condition>" <ファイル>` を動かす。ファイルが空ならば issue を立てず、行があれば `ci-failure` のラベルの issue `ベンチマークの比較の失敗: <condition>` を作るか、同じ題の開いた issue にコメントする。artifact が無いときは、`比較のジョブが結果を残さなかった` の一行のファイルで同じく動かす。sofel のビルドもベンチマークも動かさない（[ADR 0233](../adr/0233-report-fuzz-and-benchmark-comparison-failures-in-issues.md)、[dotfiles ADR 0166](https://github.com/tett23/dotfiles/blob/master/docs/adr/0166-accept-adrs-with-measured-conditions.md)）。
- 性能の ADR の受けいれ条件のうち、`sofel-bench` か多様な文字種の調査の枠組みで変更の前後を交互に測ると決めたものは、`bench-compare.yml` の記録で判定する。「短くなる」は「短い」で、「繰り返しの揺れを超える退行」は「長い」で判定し、ADR が判定の規則を自分で決めているときはその規則で判定する。手元の機械の計測は調べものとして取ってよいが、受けいれ条件の判定には使わない（[ADR 0187](../adr/0187-compare-benchmarks-on-ci-arm-runner.md)）。
- 目標は、各項目でsofelの時間が比較の相手以下であること。
- [ADR 0030](../adr/0030-variation-evaluation-corrections.md) の HVAR の項目は、RobotoFlex-Variable、SourceSerifVariable-Roman、AdobeVFPrototype の全グリフの送り幅に対応する変化量を `HbF32` で評価する。位置の作成時に `wght=500` を指定し、同じフォント、同じ内容の別コピー、別フォントで作った位置の3通りを計る。別フォントの場合は、この3フォントを順に並べて次のフォントで位置を作り、末尾から先頭に戻る。計測前に、同じ正規化座標のキャッシュを使った値と各グリフの差分を照合する。MVAR を持つ後ろの2フォントでは、各レコードの変化量を静的な既定位置で HarfBuzz と照合し、その位置での問い合わせを計る。表のインデックスを集める時間は含めない。 [計測結果](../benchmarks/2026-11-11-item-variation-deltas.md)。
- 追加フォントの代表項目（[ADR 0031](../adr/0031-diverse-font-corpus.md)）は13ファイルのフェイス0・既定座標を使う。10文字のcmapと先頭最大128グリフの横advance・輪郭コマンド数、Source Hanの縦advance、STIXのMATH全56定数、3カラー形式、9フォントの短いシェーピング入力を含む。MATH定数は個別にも照合し、COLRv1は固定HarfBuzzの正規化済みpaint列も照合する。シェーピングはscriptを推定し、言語なし・既定featureとする。具体的な入力と計測値は [役割別計測記録](../benchmarks/2026-11-11-extra-font-roles.md) に記す。
- 結果は `docs/benchmarks/` に記録し、コミット後は変更しない。

## フォント描画見本

[sofel ADR 0069](../adr/0069-font-render-gallery.md) に従い、追加フォント台帳の全フェイスと固定版 HarfBuzz の可変 COLR フォントを描画する。
`sh scripts/render-font-gallery.sh` は各フェイスの単字とシェーピング済みの固定文字列を等倍で一枚の PNG に配置し、入力、ppem、未対応の理由をローカルの HTML から確認できるようにする。
color-svg の単字19と文字列から得たグリフ26は48 ppemで描画する。検査器は、固定した色を確認した CLI の画像と、一覧 PNG の両方の欄を全画素で照合する（[sofel ADR 0072](../adr/0072-color-gallery-acceptance.md)、[sofel ADR 0074](../adr/0074-svg-feature-conformance.md)）。
生成器は [sofel ADR 0073](../adr/0073-rust-font-gallery.md) に従う Rust の開発用バイナリとし、Unicode スカラー値とグリフ ID、26.6 固定小数点の位置と整数画素、描画結果と登録済みの未対応状態を型で区別する。シェルの入口は Rust のテストを実行してから生成器を起動する。
sbix の単字 19 と合字 26 は固定版 FreeType と全画素を照合し、一覧の各欄に等倍で配置する（[sofel ADR 0072](../adr/0072-color-gallery-acceptance.md)）。
CFF の 19・26 と可変 COLRv1 の 92・93 は固定版 HarfBuzz raster と原点・寸法・乗算済み BGRA の全画素を照合する。一覧 PNG の検査では、これらの2書体、sbix、OT-SVG の単字と文字列を個別に比較する。
HarfBuzz raster の参照（`tools/hb-raster-reference/build.sh`）は、HarfBuzzが呼ぶ `atan2f` を `sofel_geom::float::atan2f` に差しかえてビルドする。
`atan2f` を C の関数として出すクレート（`tools/hb-raster-reference/atan2f/`）を、Rust の実行時ライブラリを含まない1つのオブジェクト（fat LTO）にして、C のライブラリより先にリンクするので、扇形のグラデーションの角度は、どのプラットフォームでも sofel と同じになる（[ADR 0095](../adr/0095-glyph-render-math-and-colrv1.md)）。
Linux の CI は、プラットフォームの `atan2f` でビルドした参照とも比べ、画像が変わるグリフを `tools/hb-raster-reference/atan2f-changes.sh` で一覧にする。
[sofel ADR 0077](../adr/0077-noto-color-emoji-gallery.md) に従い、Noto Color Emoji v2.047 の CBDT 版と COLRv1 版で 😀 と 👩‍💻 を 109 ppem で描く。各形式で ZWJ 列が一つのグリフになること、各画像の寸法と RGBA の CRC-32、一覧 PNG に配置した画素を検査する。
文書だけの変更を除き、CI はプルリクエストと main への push で HTML と PNG を生成し、検査したコミット SHA 付きのアーティファクトを14日間保存する。

描画見本には、固定したフォントから描画見本のビルドで作る2つの派生フォントのカードもある（[sofel ADR 0083](../adr/0083-cff-random-gallery-sample.md)、[sofel ADR 0084](../adr/0084-opentype-rand-gallery-sample.md)）。
生成器は、カードを描く前に派生フォントを `target/derived-fonts/` に書き、元のライセンスを隣に写す。
元のフォントの SHA-256 が台帳（`fonts.lock` と `gallery-fonts.lock`）と違うときは、派生フォントを書かずにエラーにする。
派生フォントは OFL 1.1 の改変版なので、描画見本の出力（`target/font-gallery/`）には置かず、CI は出力に `.otf` と `.ttf` が無いことを確かめる。

- `derived-cff-random`: STIX Two Math（`stix-math`）の `R`（グリフ ID 20、139 バイト）の charstring を、`random 1000 mul random 1000 mul rmoveto 500 0 rlineto 0 500 rlineto endchar` の26バイトと `endchar` の埋め草で、同じ長さのまま書き換えた `sofel-random-sample.otf`。charstring が26バイトより短いときはエラーにする。name の ID 1、3、4、6（16、17 があればそれも）は `Sofel Random Sample` と `SofelRandomSample-Regular` にし、ID 0、13、14 は残す。単字 `U+0052` と文字列 `RRRR` を48 ppem で描く。`random` の状態はグリフごとに種から始まるので、4つの `R` は同じ形になる。
- `derived-rand`: Caveat（`caveat`、google/fonts `5571d84c` の `Caveat[wght].ttf`）の GSUB に、型3の lookup 30（a〜z と A〜Z の各文字 `x` の AlternateSet `[x, x.ss01, x.ss02]`）、それだけを参照する機能 13 `rand` を足し、DFLT と latn の既定の LangSys に 13 を加えた `sofel-rand-sample.ttf`。新しいヘッダと一覧を元の GSUB のバイト列の前に置き、変えない項目は元の表を指す。異体字が無いとき、またはオフセットが65535を超えるときはエラーにする。name は `Sofel Rand Sample` と `SofelRandSample-Regular` にする。単字 `U+0061` と文字列 `aaaa eeee oooo tttt` を、既定の機能と既定の軸の位置で48 ppem で描く。`calt` も異体字に切り替えるので、文字列の字形は `rand` と `calt` の両方で決まる。

台帳の全フェイスを描く決まりにより、元の Caveat も同じ入力の `caveat` のカードになる。
