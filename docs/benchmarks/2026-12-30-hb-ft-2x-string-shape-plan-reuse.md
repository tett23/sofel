# 文字列描画の ShapePlan 再利用

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、直接ラスタライズ版の文字列描画に対する ShapePlan の再利用を測った。
同じバイナリ内で、呼び出しごとに ShapePlan を作る sofel、呼び出し間で再利用する sofel、HB+FT を固定入力ごとに 5 回交互に実行した。
最初の再利用経路は空のキャッシュから始め、その後の 4 回の各比の中央値を表に示す。

| 文字数 | 試行対対照のサイクル数比 | 命令数比 | 試行版の HB+FT サイクル比 | 初回の計画構築件数 |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 0.718 | 0.646 | 0.667 | 6 |
| 1,000 | 0.764 | 0.736 | 0.593 | 52 |
| 10,000 | 0.769 | 0.735 | 0.621 | 314 |

sofel の旧経路、初回の計画構築、再利用の間で、各行の寸法、画素、描画結果が一致した。
HB+FT との [先行する全画素照合](2026-12-30-hb-ft-2x-verified-string-pixels.md) では 100 字の入力が一致した。
その入力の試行版は、CPU サイクル数で HB+FT の 0.667 倍だった。
100 字の経過時間比は 0.387 だった。
測定機の負荷が高く、前後の経過時間は大きく変動したため、達成判定にはサイクル数を用いた。

計画の初回構築費は、同じ計測の 100 字で 0.277 ms、1,000 字で 49.2 ms、10,000 字で 23.4 ms だった。
これらは同一プロセスの空の再利用領域に計画を追加した際の実時間である。
前後のプロファイルで `Rasterizer::render_points` が最多だった。

[画素照合](../research/2026-12-30-hb-ft-2x/raw/string-plans-verify.txt)、[100 字](../research/2026-12-30-hb-ft-2x/raw/string-plans-paired-100.txt)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/string-plans-paired-1000.txt)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/string-plans-paired-10000.txt)の生ログを保存した。
[汎用経路](../research/2026-12-30-hb-ft-2x/raw/string-plans-baseline-profile.txt)と[再利用経路](../research/2026-12-30-hb-ft-2x/raw/string-plans-reuse-profile.txt)の CPU プロファイルを保存した。
