# ShapePlan 構築で stage ごとの feature 配列コピーを省く

固定 `675e3109` と 0311 の比較入口を使い、`MapBuilder::add_lookups` に table ごとの lookup 配列を渡した。stage のループは既存の feature 配列を借用する。Apple M1 Max、macOS 27.0、rustc 1.100.1 で、基準と試行を同じ FreeType・HarfBuzz 静的ライブラリにリンクした。`sofel-shape --lib` の 66 件が通った。

4 フォントの基準・追加系列 25,686 件で試行の U/T/B の glyph、位置、cluster、flags が一致した。HarfBuzz とも Gulzar 追加系列の既知の 1 件を除いて一致した。追加系列の HB 比は対象外とし、残る 7 条件で新規 plan の構築と破棄を比較した。保持する face と新規 plan の構築回数を揃え、1 プロセスあたり 50 回、順序を反転した反復を含む 3 組を採った。

| 経路 | warm 自前サイクルの試行 / 対照 | warm 命令数の試行 / 対照 | warm 対照 / HB | warm 試行 / HB | cold 自前サイクルの試行 / 対照 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 検証済み Font の T | 0.929 | 0.920 | 0.783 | 0.753 | 0.998 |
| builder の B | 0.963 | 0.913 | 0.745 | 0.744 | 0.931 |

表は条件ごとのプロセス中央値から求めた幾何平均である。T/B とも試行の HB 比 0.50 以下は 0/7 だった。B の Gulzar 基準系列は 0.541 から 0.566、Duployan 基準系列は 0.555 から 0.572 だった。借用で命令数は減ったが、B の対 HB サイクル比の改善は限定的だった。

先に照合が終わった Roboto と Devanagari を測り、その後に照合が終わった Gulzar と Duployan を別に測った。別の試行のビルドと、残りの系列の照合が並行する時間帯があった。負荷平均が 500 を超えたため、時間を速さの主指標に使わず、同一プロセスの HB に対するサイクル数比と命令数を併記した。

Gulzar 基準系列の warm B を前後 4 秒ずつ採取した。主スレッドの標本数は対照 2,646、試行 2,661。トップスタックの `MapBuilder::compile` は 363 と 395、`memmove` は 205 と 158、`malloc_tiny` は 212 と 157 だった。標本は費用の分布であり、サイクルの削減量は通常計時の結果を使った。

- [全条件の計測](../research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-summary.tsv)、[照合ログの例](../research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-gulzar-preflight.txt)、[単体テスト](../research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-tests.log)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-trial-profile.txt)
- [計測ハーネス](../research/2026-12-30-hb-ft-2x/prepared-fresh-plans-trial.patch)、[試行差分](../research/2026-12-30-hb-ft-2x/stage-feature-borrow-trial.patch)
