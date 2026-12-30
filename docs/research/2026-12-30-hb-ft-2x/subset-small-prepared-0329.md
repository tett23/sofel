# 小さいサブセットの prepared 経路診断

## 概要

[root ADR 0322 の長さモード](subset-output-scope-0322.md)では全バイト一致を確認した72項目のうち、SourceSansPro-Regular.otf の10文字 retain-gids は HB 比1.824012、SourceHanSans-Regular_subset.otf の同項目は1.497845、Roboto-Regular の42 glyph retain-gids は1.250277だった。
提案中の root [ADR 0329](../../adr/0329-experiment-small-prepared-subset-profile.md) は `docs/adr/0329-experiment-small-prepared-subset-profile.md` にある。
3組の対比較と試行版3ケースの CPU sample を採取した。

## 範囲と方法

固定 `675e3109` と root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) の共通 helper を含む root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) の両実行体を再利用する。
小さい prepared の CFF 2件と unprepared の glyf 1件を分け、既存の font filter と shard で各1項目を選ぶ。
計測入口は[準備したスクリプト](raw/subset-small-0329-one.zsh)に固定した。短い1行選択 smoke の後、root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の全件計測と併走して3組の対比較と sample を採った。

## 先行差分と到達性

`git diff d8ed17aa^ d8ed17aa -- crates/sofel-subset/src/cmap_accel.rs crates/sofel-subset/src/tables/cmap.rs` では、`collect_unicodes_of` と `Near` の走査条件、および `unicodes_of` の呼び出し変更を確認した。
しかし、root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) の試行ソースの `tables/cmap.rs:40-48` は cache hit なら `collect_unicodes` を呼ばず、`prepared.rs:395-399` は通常 cmap の retained subtable set を前もって保存する。
`tables/cmap.rs:136-142` は DMAP ではこの cache を使わない。
したがって、先行差分の小さい切り出しは可能だが、今回の prepared 2件の主要経路には届かない見込みである。
この到達性の判断はソース上の条件からの推論であり、CPU profile による裏付けはまだない。

## 診断対象

固定フォントの SFNT table directory を Python の `struct.unpack_from` で読むと、SourceSansPro-Regular.otf と SourceHanSans-Regular_subset.otf は各14 tableで `CFF ` があり `glyf` がなかった。
Roboto-Regular.ttf は18 tableで `glyf` があり `CFF ` はなかった。
試行ソースの `tables/cff/mod.rs:1251-1285` は `cff::prepare` で全 glyph の charstring を解析するが、`bench/src/subset.rs:380-386` は準備を `b.item` の前に終える。
一方、計時に含む `cff::subset` は `tables/cff/mod.rs:2177-2191` で `create` と `serialize` を呼ぶ。
Roboto の42 glyph retain-gids は `bench/src/subset.rs:178-207` の unprepared `subset` 経路である。

| case | filter | shard | 期待する1行 | 先行 HB 比 |
| --- | --- | --- | --- | ---: |
| SourceSans | `SourceSansPro-Regular.otf` | `2/8` | `subset unicode range 10, retain-gids` | 1.824012 |
| SourceHan | `SourceHanSans-Regular_subset.otf` | `2/10` | `subset unicode range 10, retain-gids` | 1.497845 |
| Roboto | `subset (42 glyphs, retain-gids)` | `0/1` | 同左 | 1.250277 |

## 再現と残る問い

`zsh -n /private/tmp/sofel-0329-one.zsh` は exit 0 だった。`zsh /private/tmp/sofel-0329-one.zsh {control,trial} {sans10,han10,roboto42} smoke` を6回実行し、各 TSV は期待した font と item の1行、Rust/HB 両方の cycles は正だった。次の cycles/instructions は短い150 msの選択確認値であり、性能判定に使わない。

| case | 対照 Rust cycles / instructions | 試行 Rust cycles / instructions | 対照 HB cycles | 試行 HB cycles |
| --- | ---: | ---: | ---: | ---: |
| SourceSans | 670550 / 2272374 | 510186 / 1912072 | 274178 | 276869 |
| SourceHan | 641663 / 2760147 | 511140 / 1997295 | 353726 | 359072 |
| Roboto | 615634 / 1933814 | 388612 / 1397705 | 343928 | 312839 |

生 TSV は `raw/subset-small-0329-{control,trial}-{sans10,han10,roboto42}-smoke-1.tsv`、実行出力は同名の `.out` と `.err` に保存した。
`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-small-0329-measure.zsh` は exit 0 で、全18 TSVが期待した1行だった。実行 UTC は2026-12-30 09:51:22–09:52:02、組1/3は対照→試行、組2は試行→対照である。時刻と順序は[manifest](raw/subset-small-0329-measure-manifest.tsv)、各測定値は `raw/subset-small-0329-{control,trial}-{sans10,han10,roboto42}-measure-{1,2,3}.tsv` に保存した。root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の全件計測と併走し、システム負荷は同一ではない。

`python3 docs/research/2026-12-30-hb-ft-2x/raw/subset-small-0329-aggregate.py` は exit 0、9行を[集計 TSV](raw/subset-small-0329-summary.tsv)へ出力した。以下は各組の「試行÷対照」を3組で中央値にした値と、各版の「Rust÷HB」比の3組中央値である。

| case | cycles 試行/対照 | instructions 試行/対照 | Rust/HB cycles 対照→試行 |
| --- | ---: | ---: | ---: |
| SourceSans | 0.930688 | 0.843718 | 2.123670→1.821646 |
| SourceHan | 0.848308 | 0.731202 | 1.834174→1.497908 |
| Roboto | 0.738301 | 0.725296 | 1.608662→1.244173 |

SourceSans の elapsed は試行/対照1.895382と cycles の0.930688から大きく乖離した。試行の組1/2で elapsed 692692.8/1230143.2 ns、cycles 583093/540619 だったため、併走条件下の wall time を速度判定に使わない。

## CPU sample とソースの対応

親が固定した `SOFEL_0322_NO_HASH=1 SOFEL_ONLY=1 SOFEL_PAIRED_MS=30000`、同じ filter/shard の試行版3プロセスを5秒/1msで採取した。生ログは [SourceSans](raw/subset-small-0329-trial-sans10-profile-1.txt)、[SourceHan](raw/subset-small-0329-trial-han10-profile-1.txt)、[Roboto](raw/subset-small-0329-trial-roboto42-profile-1.txt) である。各 call graph に対象の `Bench::item` と `ours_prepared_len` または `ours_len` が含まれ、別 item や準備だけを採った profile ではない。source の `bench/src/subset.rs:109,145` は出力全体を作って長さだけを返す。

SourceSans は top-of-stack で `SidMap::add` 817標本、`cff::create` 170標本だった。call graph では `ours_prepared_len` 2867、`Plan::execute` 2633、`cff::subset` 1505、`cff::create` 1230 の下に `SidMap::add` がある。試行ソースの `tables/cff/mod.rs:348-358` は非標準 SID ごとに `BTreeMap::entry` と `Vec::push` を行い、`tables/cff/mod.rs:2177-2189` がこの create を計時中に呼ぶ。

SourceHan は top-of-stack で `cff::create` 1264、`cff::subset` 264、`index_header_n` 137標本だった。call graph は `ours_prepared_len` 2937、`Plan::execute` 2572、`cff::subset` 1393 を含む。`SidMap::add` はこのフォントでは top-of-stack 上位に現れず、CFF create 内の別処理が主である。

Roboto は top-of-stack で `populate_unicodes` 799、`Accel::collect_mapping` 581、`Subtable::collect_unicodes` 86標本だった。call graph は `subset_items`→`Bench::item`→`ours_len` 2451→`Plan::build` 1723→`populate_unicodes` 791 を示す。試行ソースの `plan.rs:1462-1472` は unprepared のため cmap 全 mapping を作り、入力42 glyph に対しても各 codepoint を調べる。`cmap_accel.rs:746-749` の収集は `u32::MAX` を上限にする。

`Prepared::new` と `cff::prepare` は3本の sample の call graph に見えなかった。Unicode range bench の `bench/src/subset.rs:376-386` で `Prepared::new` は item 計時の前に終わる。この不在は今回の5秒 sample に限る。先行 `collect_unicodes_of` は prepared CFF 2件の hot path に到達しないというソース推論を支持するが、unprepared Roboto の `populate_unicodes` を改善するかは未検証である。

## 参考文献

- [P1] sofel `d8ed17aa`、`crates/sofel-subset/src/cmap_accel.rs:183-226, 298-370` と `crates/sofel-subset/src/tables/cmap.rs:35-52`。
- [P2] sofel `6b73da8f`、`crates/sofel-subset/src/prepared.rs:395-399`、`crates/sofel-subset/src/tables/cmap.rs:40-49, 136-142`、`crates/sofel-subset/src/tables/cff/mod.rs:1251-1285, 2177-2191`。
- [P3] sofel、[root ADR 0322 の長さモード](raw/subset-output-scope-len-summary.tsv)と `docs/adr/0322-experiment-subset-output-hash-outside-timing.md`。
