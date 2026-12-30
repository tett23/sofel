# 先行 shape の lookup と隣接 glyph 候補除外を再生する試行

[root ADR 0349](../../adr/0349-experiment-shape-lookup-neighbor-prefilter-replay.md) の proposed 範囲で、`675e3109` 対照と `poc/2x-shape` の `b587bfae` から切り出した候補を独立コピーに置いた。共通の [root ADR 0318](../../adr/0318-experiment-shape-plan-stage-feature-borrow.md) bench と固定フォントを使う。先行の差分は shape/font/read/unicode で24ファイルだった。最終の[再生パッチ](shape-lookup-neighbor-0349.patch)は18ファイル、3528挿入・225削除で、shape の lookup/rule list・前後 glyph の候補除外とその依存 API を含む。Unicode 表、AAT、Indic/vowel constraints、`b587bfae` 単独の SoA rotate は含まない。共通の計時外[出力ダンプ差分](shape-lookup-neighbor-0349-timed-bench.patch)を両側へ同一に適用した。後の CPU sample 用には、計時外の照合直後に marker を出す[診断差分](shape-lookup-neighbor-0349-bench.patch)で両側を再リンクした。

最初に基点と24ファイル候補の `cargo check --offline -j2 --manifest-path bench/Cargo.toml --bin sofel-bench` はともに成功し、21.54秒と17.22秒だった。shapeだけを切り出した test compile では `Instance::advances` と `LigatureSet::{width,data}`、`RuleSets::value_width` など7件の欠落で失敗した。font/read の必要4ファイルを追加し、候補の `cargo test --offline -j2 -p sofel-shape --lib` は77件通過・0失敗、実行9.82秒だった。必要な4ファイルを明示せず `cargo check` の古い依存 fingerprint を信用した最初の絞り込みは不適切だったため、依存 crate の `lib.rs` を `touch` して再コンパイルした。[対照初回 build](raw/shape-0349-base-build.log)、[同じ出力ダンプ付き再リンク](raw/shape-0349-base-final-build.log)、[試行 build](raw/shape-0349-trial-build.log)は逐次 offline `-j2` で成功し、それぞれ5分55秒、15.41秒、5分32秒だった。

共通 bench の `main.rs`、`shape.rs`、`paired.rs`、`ffi.rs`、C shim は対照・試行で同じ SHA256 だった。計時した shape.rs は `7e37b373b40501591eaec317fe007c2523ece1828b5975766ad1f705426d30d1`、C shim は `1c70b08020ae4dd9e71682760cb26194b7d44f91427aa9560b7e1841cb7d9e0b`、共有 C archive は `b84ed25205c7e216882f3186c3abaf7ec3426e934c7c87c120e4e5e756c1009c` だった。計時 binary のSHA256は対照 `d0a746a9b08716261837feb283bdfe8d0f3a98778a2a14aebb1e68aa6b4`、試行 `2af9b74e30000337cbeb8495cd035ecb3582b8a2e755bf109c76b5bfe77e941d`。marker 付き再リンク版の shape.rs は `fef2636b0ab3ea884d2e0ac063da3b0db2ca65e58d0d18fe83b1bc5fd6b685c0`、binaryは対照 `4d2a582c9b42827953c4970b447f051ad32ddea1290f6f257cab1382b56fa531`、試行 `51d685a598b45b661a67db5cc472cecbe04e4cf05813e009b80f2b12c9366f41` である。[両版のハッシュ](raw/shape-0349-profile-binary-hashes.txt)を残した。

`--prepared-plan-preflight --case <case> --manifest <path> --output-dump <path>` で、計時外に raw/validated/builder の3経路を同じ入力で照合し、raw の各行出力を保存した。[対照](raw/shape-0349-base-preflight.log)と[試行](raw/shape-0349-trial-preflight.log)はいずれも Roboto 3,786、Devanagari 20,000、Gulzar 1,846、Duployan 54、合計25,686行で全3経路一致。前後の全行出力は4ファイルそれぞれ `cmp -s` 終了コード0で、glyph ID・cluster・flags・全位置がバイト一致した。[照合ログ](raw/shape-0349-exact-compare.log)を保存した。HBとの不一致は既知の Gulzar alternate の1行だけで、その他25,685行は両側とも一致した。したがって性能判定では Gulzar alternate を除く。

計測の最初のコマンドは `--testdata` を渡さず `target/testdata: no texts` で終了したため、[実行スクリプト](shape-lookup-neighbor-0349-paired.zsh)で明示した。通常の `--filter shaping` と `SOFEL_SHAPE_FOUR=1` は固定4フォントの warm shaping と first shaping を測り、計時前に各行のHB出力を照合する。対照と試行を3組で交互順に実行し、各プロセスの経過時間・サイクル・命令数を保存する。冷たい plan 構築と候補 index の保持量は warm shaping と分けて評価する。

3組は対照→試行、試行→対照、対照→試行の順で各8項目を出力した。[集計スクリプト](shape-lookup-neighbor-0349-summarize.py)はプロセスごとの値の中央値を取り、[生TSVと集計](raw/shape-0349-summary.tsv)へ保存した。下表は同じ出力が一致した基準系列の4フォントで、cycle の「前後」は試行/対照、「対HB」は各プロセス内の自前/HB比の中央値である。最初の shaping は別行として記録し、warm の幾何平均へ混ぜない。

| フォント | warm cycle 前後 | warm instructions 前後 | warm cycle 対HB 対照→試行 | first cycle 前後 | first cycle 対HB 試行 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Roboto | 0.3916 | 0.3495 | 1.3141→0.5304 | 0.4151 | 0.8248 |
| Devanagari | 0.5754 | 0.6429 | 1.6928→1.0246 | 0.9402 | 0.5848 |
| Gulzar | 0.7322 | 0.5657 | 1.0789→0.8027 | 0.5633 | 0.9366 |
| Duployan | 0.7038 | 0.5730 | 1.5677→1.1046 | 0.7687 | 1.3487 |

warm cycle の4条件幾何平均は0.5837で、自前処理では全条件を短縮した。ただしHB比0.50以下は4条件のどれも3反復中0回で、今回の範囲で2倍は未達だった。Robotoの試行は中央値0.5304が最も近い。[ホスト負荷](raw/shape-0349-host-load.txt)は計測中に約470〜510であり、経過時間はDuployanで試行/対照1.2296とサイクルの0.7038と方向さえ異なった。経過時間単独の速さは主張しない。外部HB参照との差がある Gulzar alternate は性能表に含めない。

前後の初回 CPU sample は Roboto で `paired::run` の warm shaping を採れたが、Gulzar では両側とも `first_difference` のHB事前照合を採った。[Roboto 対照](raw/shape-0349-roboto-base-profile.txt)と[試行](raw/shape-0349-roboto-trial-profile.txt)では `paired::run` が対照3,192/3,230、試行3,167/3,170の主スレッド標本の祖先にある。一方[Gulzar 対照](raw/shape-0349-gulzar-base-profile.txt)と[試行](raw/shape-0349-gulzar-trial-profile.txt)は `first_difference` が大半の祖先であり、warm shaping の改善分析には使わない。いずれも `sample` 4秒・1 ms のログを同名の `.sample.log` に保存した。

Gulzar は共通 bench の計時前marker後に[対照](raw/shape-0349-gulzar-base-warm-profile.txt)と[試行](raw/shape-0349-gulzar-trial-warm-profile.txt)を再採取した。両方の `.err` には `PROFILE_READY ... scope=warm-shaping` があり、主スレッド標本の `paired::run` 祖先は対照3,271/3,307、試行3,209/3,213。試行では `apply_by_rules`→`apply_lazy_subtables`→`chain_context_apply_lookup` が同じ枝の上位に残った。前後の絶対標本数だけから速度差は出さず、上表の paired counters を速さの根拠にする。初回のスコープ違いと再採取を別々に保存した。

計時外の `--prepared-plan-measure --route B --iterations 20` を4ケースの前後で実行した。[生ログ](raw/shape-0349-plan-memory.log)では、保持中 builder のstackはすべて1,840 B、malloc-zone差はいずれも0 Bだった。これは builder/plan の保持診断であり、`Buffer` が持つ `LazyLayoutCache` の容量は含まない。候補の `glyph_lookups` は2個の `Vec` 群を持ち、各テーブルの bits は最大262,144語、`rules` と `skip_links` も `Vec` を持つ。実行後のこれらの保持容量は測っておらず、0 Bを追加確保なしの証拠とはしない。cold prep と warm B の実測を同じログに分けて記録したが、各条件1プロセスの診断値なので速さの採否には使わない。

候補の独立再生は出力と自前サイクルの短縮に成功した。一方、HBの2倍は固定4条件で未達なので、この18ファイル群を今回の2倍達成版として採用しない。候補indexの実保持量と固定4フォント以外の出力も未確認である。

## 参考文献

- sofel `675e3109`、`b587bfae`、`f2f6f876`、`7e5f17e1`、`d815e9a8`、`ef1f12a9`、`dfdabc43` の `git diff` と `git show`。
- [root ADR 0318](../../adr/0318-experiment-shape-plan-stage-feature-borrow.md) とその[既存計測](../../benchmarks/2026-12-30-hb-ft-2x-stage-feature-borrow.md)。
