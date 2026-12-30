# 新規 ShapePlan 構築の専用プロファイル

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。先に固定入力の全行をシェーピングして出力を照合し、フォント・テキスト・実行ファイルの指紋を記録した。別プロセスで `--profile-fresh-plan --engine paired --seconds 2` を各 3 回実行した。構築と破棄は別区間で測り、下表には各プロセスの構築時間合計を件数で割った値の中央値を示す。比は同一プロセスの比の中央値。

| 入力 | 照合行数 | sofel（µs/個） | HB（µs/個） | sofel/HB | sofel 単独プロファイルの最多トップスタック |
| --- | ---: | ---: | ---: | ---: | --- |
| Roboto | 1,893 | 89.76 | 14.40 | 5.40 | `subtable_body` 407 |
| Noto Sans Devanagari | 10,000 | 137.94 | 35.77 | 3.86 | `subtable_body` 715 |
| Gulzar | 923 | 1,384.71 | 16.59 | 80.42 | `ChainRuleSet::get` 1,490 |
| Noto Sans Duployan | 27 | 1,146.32 | 34.03 | 33.68 | `CoverageArray::get` 1,074 |

4 入力でレイアウト検証が上位で、Gulzar と Duployan ではルール・coverage の読み出しが最多だった。専用入口は経過時間を採取した。構築内部の部分区間はプロファイラのスタックで判別し、個別に計時していない。最初のアタッチは ready 行を stderr で待ったため失敗した。stdout の ready を待って採取し直し、全 4 記録の終了ステータスは 0 だった。

- [Roboto](../research/2026-12-30-hb-ft-2x/raw/fresh-plan-roboto-profile.txt)、[Devanagari](../research/2026-12-30-hb-ft-2x/raw/fresh-plan-devanagari-profile.txt)、[Gulzar](../research/2026-12-30-hb-ft-2x/raw/fresh-plan-gulzar-profile.txt)、[Duployan](../research/2026-12-30-hb-ft-2x/raw/fresh-plan-duployan-profile.txt) のプロファイル
- [フォント・入力の指紋と計測の生ログ](../research/2026-12-30-hb-ft-2x/raw/)
- [計測入口の差分](../research/2026-12-30-hb-ft-2x/cold-plan-profile-trial.patch)
