# 二次曲線の同一セル線分を集約する余地の診断

## 条件

[root ADR 0330](../adr/0330-experiment-conic-same-cell-segment-fold.md) の実装判断前に、[root ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md) の対照へ `conic-diagnostic` feature だけを足した。`direct.rs` の `Canvas::conic` が発行する線分を数え、両端が同じセルで `dy != 0` の線分と、その連続区間を計時外の固定100、1,000、10,000字で採った。feature 無効時は診断処理をコンパイルしない。診断用の[差分](../research/2026-12-30-hb-ft-2x/conic-fold-diagnostic.patch)と[ビルドログ](../research/2026-12-30-hb-ft-2x/raw/conic-fold-diagnostic-build.log)を保存した。

`SOFEL_CONIC_DIAGNOSTIC_ONLY=1` と `--paired-ft-integrated-batched` の非計時実行は exit 0で、適用5/40/440行の検証がいずれも `equal=true` だった。対象は同じ source と C 参照を用いた描画経路であり、診断対象以外の線分やセル更新は計数しない。[生ログ](../research/2026-12-30-hb-ft-2x/raw/conic-fold-diagnostic.out)を保存した。

| 文字数 | 適用行 | conic線分 | 同一セルの非水平線分 | 連続区間 | 省ける `add` の上限 | 全 conic 線分比 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 5 | 3,131 | 205 | 203 | 2 | 0.064% |
| 1,000 | 40 | 53,466 | 6,817 | 6,499 | 318 | 0.595% |
| 10,000 | 440 | 449,813 | 55,757 | 52,981 | 2,776 | 0.617% |

`add` は差分配列の隣接2セルを書き込むので、省けるセル加算の上限は表の `add` 上限の2倍である。多くの同一セル線分は連続せず、集約を導入しても全 conic 線分に対する `add` 削減上限は0.62%に満たない。この規模では目標の2倍速に必要な改善を説明できず、production の集約は実装せず採用を見送った。これは効果の上限を線分数で見積もった判断であり、実装版の速度を測った結果ではない。

## 診断のオーバーヘッドと CPU sample

診断 feature 無効の対照と有効の診断版を、固定1,000字の26項目で対照→診断、診断→対照、対照→診断の3組で実行した。各プロセスの warm 12ラウンドの中央値から組ごとの比を作り、その幾何平均を取った。診断版/対照版は自前 cycles 1.0342、instructions 1.0368、ns 0.7286だった。cycles 比の各組は1.0739、1.0454、0.9852で、外部負荷とコンパイル差を含む診断 feature の費用である。描画の改善値として扱わない。各組の26項目について `N/seed/phase/round/side/mode/batch/ok/fb/err/px/pixel_sum` は一致した。0325の別試行の計時と重なったため、壁時計値は強い負荷の影響を受けた。[対照と診断版の生値](../research/2026-12-30-hb-ft-2x/raw/conic-fold-control-1.out)、[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/conic-fold-paired-load.log)に残した。

診断版の標準 QoS の描画側を `sample` で4秒採った。主スレッド2,607標本のうち `Rasterizer::render_points` が607標本の上位 stack に現れ、計数付きの直接ラスタ経路が実行されていた。標本数は更新削減率の推定には使わない。[CPU sample](../research/2026-12-30-hb-ft-2x/raw/conic-fold-diagnostic-profile.txt)を保存した。

## 検査と失敗

`cargo test --offline -j2 -p sofel-raster --lib --features conic-diagnostic root_adr0330_i2_single_same_cell_segment` は1/1、feature 無効の `cargo test --offline -j2 -p sofel-raster --lib` は29/29に通った。初回の target コピーは作業ディレクトリからの相対パスを誤って失敗し、そのまま短い cargo test は独立 target で成功した。初回の release ビルドもログ出力の相対パスを誤り exit 1となり、修正後の `-j2 --offline` fat LTO build は5分09秒で成功した。診断差分の試行隔離フォルダへの `patch --dry-run -p1` は5ファイルとも適用可能だった。
