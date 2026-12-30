# root [ADR 0311](../../adr/0311-experiment-prepared-font-fresh-plans.md): 同じ face で新規 ShapePlan を作る試行

## 対象と実装

`docs/adr/0311-experiment-prepared-font-fresh-plans.md` の診断を、固定 `675e3109` と root [ADR 0292](../../adr/0292-experiment-cold-plan-profile-entry.md) の bench 入口から作った隔離コピーで実施した。U は未準備 Font、T は `with_shaping_tables` 済み Font、B は `ShapePlanBuilder` を保持して毎回新規 plan を作る。HB も同じ face を保持して `hb_shape_plan_create` で毎回新規 plan を作る。追加系列は元のテキストを保ち、script を Latn/Dupl の別側へ変え、`kern=0` を追加した。変更した入口と測定範囲は `bench/src/shape.rs:98-210`、HB の新規構築口は `bench/src/ffi.rs` と `bench/c/shim.c` にある。[固定基準から再適用できる差分](prepared-fresh-plans-trial.patch)と[0292 の計測コピーとの差分](raw/prepared-fresh-plans-vs-0292.diff)を保存した。基準コミットへ前者を適用して、計測コピーの 6 ファイルとバイト一致することを確認した。製品コードは変更していない。

## 計測と照合

計時時の `target/fresh-plan/release/sofel-bench` の SHA-256 は `1235ed4572d28c08d259809fd9b452ea2f73ba52cdbce96ef4881f888b83b2b5`。cold profile 入口のみを加えた最終実行体は `7aa84195a07297b4a4f63202bc97862c64f93f6943fe7b561aa9aec8488b2b0c` で、既存の計時経路は同一である。同じ 0292 参照の `libharfbuzz.a` は `9dbd48d76d6e8a83ccfdccf2b26ff0369b4fe2e36320169d6aa09eff384800c3`、`libfreetype.a` は `da91384ae5bbcbeaf29d7549189bc747df9e84739a2b0f4c0d2c8e0fb328e6b8`。OS は macOS 27.0。ファイル I/O、manifest 照合、properties 解決、出力照合は plan 計時の外に置いた。cold は毎回新しい Font または HB face と最初の plan を3回測る。warm は同じ face で毎回新規 plan を50回作り、構築と破棄を別計時する。U/T/B/HB を交互にした paired 計時は50回を3プロセスで採り、第2プロセスでは順序を反転した。cycles と instructions は macOS `proc_pid_rusage` の差分を使った。保持 heap は計時後に Darwin malloc 全 zone の `size_in_use` 前後差を別に測った。

`target/fresh-plan/release/sofel-bench --prepared-plan-preflight --case CASE --manifest /private/tmp/sofel-0311-CASE.manifest` を4ケースに実行し、U/T/B は Roboto 3786、Devanagari 20000、Gulzar 1846、Duployan 54 件で glyph ID、cluster、flags、全位置が一致した。HB は Gulzar alternate の行1045だけ差があり、当該系列の HB 比は同等性能の判定から除外する。[preflight 生ログ](raw/prepared-fresh-plans-preflight.txt) は exit 0。エラー状態はこの正常 corpus では発生していない。

`--prepared-plan-measure --case CASE --manifest /private/tmp/sofel-0311-CASE.manifest --route U|T|B|HB|ALL --variant base|alternate --iterations 50` を3反復実行し、192行、exit 0。全数値は [生ログ](raw/prepared-fresh-plans-measure.txt) と [中央値表](raw/prepared-fresh-plans-summary.tsv) に保存した。表の `paired_ns` は同一プロセス内で交互に測った構築と破棄の合計で、以下は各3反復の中央値である。

| case | 系列 | U ns | T ns | B ns | HB ns | B/HB | B cold 準備 ns |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto | base | 22175 | 4657 | 5172 | 4148 | 1.247 | 18805 |
| Devanagari | base | 39404 | 17950 | 10416 | 8132 | 1.281 | 58347 |
| Gulzar | base | 1198320 | 12587 | 14746 | 17919 | 0.823 | 1459778 |
| Duployan | base | 829410 | 10605 | 11714 | 14488 | 0.809 | 566486 |
| Roboto | alternate | 33255 | 6086 | 6298 | 6231 | 1.011 | 18986 |
| Devanagari | alternate | 40050 | 3441 | 4038 | 5175 | 0.780 | 26430 |
| Gulzar | alternate、HB 1行差 | 1715307 | 6209 | 7581 | 13074 | 対象外 | 1350763 |
| Duployan | alternate | 899168 | 9894 | 9359 | 13559 | 0.690 | 546000 |

U と T/B の cold 合計差を、U と T/B の paired warm 差で割って切り上げる償却計算は[中央値表](raw/prepared-fresh-plans-summary.tsv)の `break_even_calls_vs_U` にある。0 は最初の cold 合計自体が U より小さかった中央値を表す。保持対象の Rust stack 値は U/T が1032 B、B が1840 B、HB が8 B、追加 heap の観測差は U/T/B が0 B、HB が960 B だった。malloc zone の全体差であり、個別オブジェクトの確保容量を厳密に分離した値ではない。

## 限界と後続確認

paired の時間と cycles はプロセス間で揺れたため、小差を改善と断定しない。基準・追加系列を切り替えるのは preflight であり、通常計時は系列ごとに採取した。正常入力の照合でエラーは発生しなかった。Gulzar alternate は出力差があるため比率判定から外す。warm の CPU profile は `--prepared-plan-profile --case gulzar --manifest /private/tmp/sofel-0311-gulzar.manifest --route U|T|B|HB --variant base --seconds 45`、cold は同じ CLI に `--cold` を追加して採る。cold の1秒 smoke は U/T/B/HB の順で689/569/625/1309回、exit 0。[smoke 生ログ](raw/prepared-fresh-plans-cold-profile-smoke.txt)。個別オブジェクトの保持 heap 容量は未検証である。ビルドは `CARGO_TARGET_DIR=target/fresh-plan cargo build --manifest-path bench/Cargo.toml --release -j2` が exit 0、増分11.96秒と13.09秒。[計時版ビルドログ](raw/prepared-fresh-plans-build.txt)、[profile 追加版ビルドログ](raw/prepared-fresh-plans-build-profile.txt)。

## Gulzar 基準系列の CPU プロファイル

各経路を 4 秒、1 ms 間隔で採取した。warm の T/B では `MapBuilder::compile` がトップスタックで最多となり、U はレイアウト検証の `ChainRule::new` が最多だった。cold では sofel 三経路はいずれも `ChainRule::new`、HB は `ChainRule::sanitize` が最多だった。

| 経路 | warm 最多標本 / 主スレッド標本 | cold 最多標本 / 主スレッド標本 |
| --- | ---: | ---: |
| U | 1,294 / 3,034 | 1,289 / 3,021 |
| T | 310 / 2,003 | 1,341 / 3,183 |
| B | 281 / 1,943 | 1,154 / 2,922 |
| HB | 443 / 2,156 | 1,129 / 3,211 |

- warm の [U](raw/prepared-fresh-plans-gulzar-base-U-profile.txt)、[T](raw/prepared-fresh-plans-gulzar-base-T-profile.txt)、[B](raw/prepared-fresh-plans-gulzar-base-B-profile.txt)、[HB](raw/prepared-fresh-plans-gulzar-base-HB-profile.txt)
- cold の [U](raw/prepared-fresh-plans-gulzar-base-cold-U-profile.txt)、[T](raw/prepared-fresh-plans-gulzar-base-cold-T-profile.txt)、[B](raw/prepared-fresh-plans-gulzar-base-cold-B-profile.txt)、[HB](raw/prepared-fresh-plans-gulzar-base-cold-HB-profile.txt)

## 同じ face の新規 plan が共有できる準備情報

tier1 の大域分析では、同じ face で共通の script・language の feature 索引、required feature、静的な feature lookup 列を保持し、新規 plan ごとに stage、mask、ユーザー指定を組み立てる候補を挙げた。固定版の `ShapePlanBuilder` は検証済み table と layout header を保持するが、`layout/map.rs:278` からの経路は lookup 列を build ごとに作る。さらに `layout/map.rs:469` からの経路は stage ごとに feature 配列を走査する。後者を短くするため、stage ごとの連続範囲を 1 回だけ作る案がある。

Gulzar 基準系列の B は 14,746 ns、HB は 17,919 ns で、同じ時間指標で HB の半分に達するには B を約 39% 短縮する必要がある。warm B の採取では `compile` から `add_lookups` に進む枝が 486/1,943 標本だった。標本比は削減率を示さない。cold では両側でレイアウト検証が上位で、共有情報の準備は別の費用となる。

次の設計では、feature の値・範囲と順序、required feature、stage 内の安定順、joiner flag の集約、空 stage の pause を維持する。variable face では `VariationSelection.index` と `lookup_conditions` を各 instance で評価する。準備を遅延する単位と保持サイズは未検証である。コード変更と新規計測はまだ行っていない。

## 参照

- root [ADR 0311](../../adr/0311-experiment-prepared-font-fresh-plans.md): `docs/adr/0311-experiment-prepared-font-fresh-plans.md`
- root [ADR 0292](../../adr/0292-experiment-cold-plan-profile-entry.md): `docs/adr/0292-experiment-cold-plan-profile-entry.md`
- 入力 manifest は [Roboto](raw/prepared-fresh-plans-roboto.manifest)、[Devanagari](raw/prepared-fresh-plans-devanagari.manifest)、[Gulzar](raw/prepared-fresh-plans-gulzar.manifest)、[Duployan](raw/prepared-fresh-plans-duployan.manifest) を保存した。
