# 文字列描画で両エンジンのバッファを再利用する試行

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、直接ラスタと ShapePlan 再利用を適用した `675e3109` の実験環境を使った。固定シードの 100 字、6 行を 32 ppem で整形、非ヒント描画、行合成した。HarfBuzz は `3df40d9b`、FreeType は `37515cf5` を使った。

各エンジンで従来経路、エンジン自身の準備だけをする対照、さらに作業領域を保持する試行版を用意した。3 プロセスでそれぞれ初回 1 回とウォーム 5 回を順序を交替させながら計測した。

| エンジンと経路 | 初回サイクル数の中央値 | ウォームの μs の中央値 | ウォームのサイクル数の中央値 | ウォームの命令数の中央値 |
| --- | ---: | ---: | ---: | ---: |
| sofel 従来 | 2,734,626 | 425 | 850,290 | 3,143,603 |
| sofel 対照 | 1,294,703 | 462 | 918,986 | 3,145,604 |
| sofel 再利用 | 1,632,725 | 455 | 911,615 | 3,041,455 |
| HB+FT 従来 | 4,496,841 | 697 | 1,412,715 | 3,642,189 |
| HB+FT 対照 | 2,580,500 | 697 | 1,367,398 | 3,611,593 |
| HB+FT 再利用 | 2,462,414 | 673 | 1,337,415 | 3,604,337 |

両側が再利用したウォーム計測のサイクル数比は 0.682、各プロセスの中央値同士の比では 0.689、0.692、0.639 だった。sofel の対照に対する再利用のサイクル数比は 0.992、命令数比は 0.967 だった。正確性を維持したが、2 倍速のための変更としては採用しない。

100 字は全 6 行でピクセルが一致した。空の run リスト、長い行の後の短い行、空文字列、別の face を 32→48→32 ppem で順に照合した全 12 検査も通った。1,000 字と 10,000 字は同一エンジンの新旧で全行が一致した。エンジン間はそれぞれ 1/52 行と 8/597 行にピクセル差があり、その時点で性能計測を停止した。

100 字では、計測可能なウォーム時の保持容量は sofel の計測対象 4 バッファで計 101,376 バイト、C 側 canvas の 3 バッファで計 33,140 バイトだった。Rasterizer、shape scratch、UnicodeBuffer、HB buffer の内部容量は取得できなかった。両方の sofel プロファイルで `render_points` がトップスタック最多だった。

[1 回目](../research/2026-12-30-hb-ft-2x/raw/string-workspace-paired-100.txt)、[2 回目](../research/2026-12-30-hb-ft-2x/raw/string-workspace-paired-100-session-2.txt)、[3 回目](../research/2026-12-30-hb-ft-2x/raw/string-workspace-paired-100-session-3.txt)、[対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/string-workspace-sofel_control-profile.txt)、[再利用プロファイル](../research/2026-12-30-hb-ft-2x/raw/string-workspace-sofel_reuse-profile.txt)。

[100 字の照合](../research/2026-12-30-hb-ft-2x/raw/string-workspace-verify-100.txt)、[1,000 字の照合](../research/2026-12-30-hb-ft-2x/raw/string-workspace-verify-1000.txt)、[10,000 字の照合](../research/2026-12-30-hb-ft-2x/raw/string-workspace-verify-10000.txt)。
