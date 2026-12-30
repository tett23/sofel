# 直接ラスタの方向別 walk を関数へ分ける試行

> 後続のビルド条件照合で、対照と試行の Cargo release profile が異なることが分かった。以下は当時の実行値で、コード変更の採否は同じ設定での再計測まで保留する。[条件照合](../research/2026-12-30-hb-ft-2x/release-profile-audit.md)

## 比較条件と正しさ

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0338](../adr/0338-experiment-direct-raster-walk-outlining.md) では[root ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md) の固定対照 binary（SHA-256 `c9ef21817e9b5cff6374315f0737a21a5d758cb76bb1249986ee4051f612d252`）を再利用し、`direct.rs` の方向別 `Canvas::walk` だけを `#[inline(always)]` から `#[inline(never)]` へ変えた。試行 binary の SHA-256 は `339fff7b49c9d52822c68d686389348f00e5a68d41662942cf7b0e1d1cfd402c`。C参照と入力は共通で、試行の `-j2 --offline` fat LTO build は1分02秒だった。[11行の単独差分](../research/2026-12-30-hb-ft-2x/raster-walk-outline-trial.patch)と[ビルドログ](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-build.log)を保存した。

`cargo test --offline -j2 -p sofel-raster --lib` は29/29、`--test points` は60,000乱数輪郭を含む2/2が通った。固定100、1,000、10,000字の試行preflightは各5/40/440行で位置と画像がHB+FTに一致し、対照の `FT_INTEGRATED_INPUT/VERIFY` 9行とbyte一致した。その後の6組12プロセスも各78項目を出し、同じ9行が一致した。[preflight](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-preflight.out)、[輪郭テスト](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-points.log)、[unit](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-unit.log)を保存した。

## 機械語サイズ

同じ `nm -nm` の各text symbolから次のtext symbolまでの長さを採り、`size -m` の `__text` 全体も比較した。対照の `render_points` は15,388 Bで、試行では独立したsymbolが消えた。試行の4方向 `walk` は各320 B、計1,280 B。呼出元の `sofel_glyph_render::render_loaded` は4,944→16,368 Bに増えたため、`render_points` の15,388 Bがそのまま削れたとはいえない。LTOが `render_points` を呼出元へ展開したという解釈は**推測**であり、symbolの消失と呼出元の増加を観測事実として分ける。

| text symbol 群 | 対照 B | 試行 B | 差 B |
| --- | ---: | ---: | ---: |
| `render_points` | 15,388 | 0（symbolなし） | −15,388 |
| `Canvas::walk` 4方向 | 0（個別symbolなし） | 1,280 | +1,280 |
| `Canvas::cubic` | 1,856 | 1,280 | −576 |
| `sofel_glyph_render::render_loaded` | 4,944 | 16,368 | +11,424 |
| `Rasterizer::render` | 5,156 | 5,156 | 0 |
| 上記の計 | 27,344 | 24,084 | −3,260 |
| 実行体の `__text` 全体 | 3,475,320 | 3,472,120 | −3,200 |

選んだsymbol群以外の差は合わせて+60 Bで、配置・アラインメントも含む。各群の境界は[対照](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-control-nm.txt)、[試行](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-trial-nm.txt)の `nm` から求めた。[集計表](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-symbol-sizes.tsv)を保存した。

## 性能と CPU sample

`SOFEL_ROOT=.worktrees/hb-ft-2x-string-workspace` と `--paired-ft-integrated-batched` で対照→試行、試行→対照、対照→試行を3組採り、同じbinaryで追加3組を再測した。各プロセスのwarm12ラウンドの中央値から組内の試行/対照比を作り、6組の中央値を報告する。coldは各プロセス1回。計測中の1分 load averageは277.98～304.47で、特にcoldと壁時計は大きく振れた。[6組の集計](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-six-pair-summary.tsv)、[最初の3組の負荷](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-paired-load.log)と[追加3組の負荷](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-repeat-load.log)を保存した。

| 固定文字数 | warm cycles 試行/対照 | warm instructions 試行/対照 | 対照/HB+FT cycles | 試行/HB+FT cycles | cold cycles 試行/対照 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.9650 | 1.0786 | 0.5253 | 0.5228 | 1.0190 |
| 1,000 | 1.0001 | 1.0989 | 0.5666 | 0.5840 | 1.0351 |
| 10,000 | 1.0242 | 1.0908 | 0.6060 | 0.6267 | 0.9534 |

100字のwarm cyclesは3.5%減ったが、6組の比は1.2563から0.7122まで振れた。1,000字は同等、10,000字は2.4%増えた。warm instructions は全サイズの各6組で7～10%増え、対HB+FT比は長い2サイズで後退した。2倍速の0.50は固定3サイズとも未達で、この単独変更は採用を見送る。

標準QoSの1,000字warmの描画側を、対照・試行それぞれ4秒 `sample` した。主スレッドは対照2,819、試行2,498標本。対照では `render_points` のstackがあり、試行では独立した4方向 `walk` のsymbolが採取された。sampleは関数境界の変化を示すが、標本数から速度比を求めない。[対照sample](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-control-profile.txt)と[試行sample](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-trial-profile.txt)を保存した。

## 試行中の失敗

最初のbuildコマンドは作業ディレクトリからのpathを誤ってCライブラリのsymlinkを作れずexit 1だった。[失敗したpathと修正](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-build-initial-failure.txt)を保存した。pathを直して同じ共通ライブラリにlinkし、次のbuildはexit 0になった。失敗は試行隔離フォルダの操作で、本計時のbinaryは成功したbuildだけを使った。
