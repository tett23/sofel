# chained rule の admission で lookup バイト長を直接求める

root [ADR 0328](../adr/0328-experiment-chain-rule-admission-length.md) では、layout admission が使う lookup record のバイト長を、sequence count と終端から計算した。通常の chained rule view とレイアウト診断の処理は維持した。対照は root [ADR 0318](../adr/0318-experiment-shape-plan-stage-feature-borrow.md) の stage 借用版。試行も同じ bench、C 静的ライブラリ、Apple M1 Max と macOS 27.0、rustc 1.100.1 の release 設定を使った。

`sofel-read --lib` の 10 件と `--test layout --test layout_sanitize` の 15 件が通った。unit test は 2 バイト・3 バイトの幅、空の sequence、複数の count と各切り詰め位置で、専用検査と元の parser の成否・結果を照合した。最初の unit test ビルドは `no_std` で `alloc` を参照して失敗したので、テストデータを固定配列にした。4 フォントの 25,686 件で対照と試行の glyph ID、位置、cluster、flags が全バイト一致した。Gulzar 追加系列の HB との差は既知の 1 件だった。

## 性能

各版を 3 プロセスで計測し、第2組は対照・試行と paired 計時の順を反転した。各プロセスで cold を 3 回、warm を 50 回測った。固定 387 項目の別試行が同じ時間帯に進行し、ホストの負荷平均は約 398 だった。Gulzar 基準系列の cold のプロセス中央値を示す。

| 経路 | 対照 cycles | 試行 cycles | 対照 instructions | 試行 instructions |
| --- | ---: | ---: | ---: | ---: |
| 未準備の Font（U） | 1,661,743 | 1,346,111 | 7,922,367 | 6,313,198 |
| 検証済みの Font（T） | 1,634,796 | 1,303,507 | 7,919,692 | 6,305,703 |
| ShapePlanBuilder（B） | 1,708,994 | 1,333,109 | 7,937,714 | 6,310,064 |
| HarfBuzz | 860,113 | 1,759,221 | 5,036,317 | 5,035,572 |

Gulzar の cold B は自前のサイクル数が 22.0%、命令数が 20.5% 減った。HB の命令数は同水準だがサイクル数が 2 倍に揺れたため、この cold 比から HB に対する改善幅は決められない。HB と出力が一致した 7 条件における B の試行／対照サイクル数は、条件ごとの中央値の幾何平均で cold 0.988、warm 1.005 だった。Gulzar の cold を改善する候補として残す。

## CPU プロファイル

Gulzar 基準系列の cold B を各 4 秒、1 ms 間隔で採取した。対照は主スレッド 3,321 標本、試行は 2,094 標本。対照のトップスタックは `ChainRule::new` が 1,385、`ChainRuleSet::get` が 416 だった。試行では `ChainRuleSet::lookup_record_bytes` が 877 で最多となった。実行した回数が異なるため、標本数の差を性能比には使わない。

- [項目別集計](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-summary.tsv)、[計時の負荷](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-measure-load.log)、[計測スクリプト](../research/2026-12-30-hb-ft-2x/run-chain-rule-admission.zsh)
- [全出力照合](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-exact-preflight.log)、[layout テスト](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-layout-tests.log)、[試行差分](../research/2026-12-30-hb-ft-2x/chain-rule-admission-trial.patch)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/chain-rule-admission-trial-profile.txt)
