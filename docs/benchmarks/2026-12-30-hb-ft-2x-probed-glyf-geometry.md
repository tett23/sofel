# 短い探索で静的 glyf 輪郭を保持する試行

[root ADR 0348](../adr/0348-experiment-probed-static-glyf-geometry.md) の試行では、root [ADR 0346](../adr/0346-experiment-retained-static-glyf-geometry.md) の輪郭保持の索引を 16,384 個の u16 スロットに分け、最大 16 個を探索した。静的 glyf の座標、タグ、輪郭終点、輪郭情報を 4 MiB 以内で保持する。固定 100、1,000、10,000 字で HB+FT と同じ出力を出し、選択した 5、40、440 行の warm サイクル数はすべて、3 回とも HB+FT の半分以下だった。cold は全サイズで 2 倍速に届かなかった。

## 出力と保持の照合

同じ入力・参照・ハーネスを使い、対照と試行の双方で輪郭保持を有効にした。対照と試行の冷・暖の glyph の位置、形状、画像の全画素は、各サイズの対象の全行で HB+FT と一致した。衝突後の検索、探索上限、異なる face と ppem、世代の切替、バイト数と格納数の上限の合成テストは 2/2 通過した。

- [索引だけの差分](../research/2026-12-30-hb-ft-2x/probed-glyf-geometry-trial.patch)・[テスト](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-tests.log)・[対照の照合](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-verify.out)・[試行の照合](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-verify.out)

## 性能

標準 QoS で三組を交互に測った。各プロセスの同一ラウンドの比で warm 12 回の中央値を取り、表には三組の中央値を示す。試行/対照の列は、三組それぞれの自前測定の比を作ってから中央値を取った。

| 文字数 | warm サイクル数の試行/対照 | warm 命令数の試行/対照 | warm 対 HB+FT | 試行の 3 回の範囲 | cold 対 HB+FT |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 1.017 | 0.992 | 0.360 → 0.389 | 0.328～0.401 | 0.818 → 0.859 |
| 1,000 | 0.976 | 0.972 | 0.466 → 0.430 | 0.416～0.458 | 0.734 → 0.807 |
| 10,000 | 0.789 | 0.845 | 0.548 → 0.469 | 0.446～0.470 | 0.759 → 0.684 |

10,000 字の warm では、三組の中央値で自前サイクル数が 21.1%、命令数が 15.5%、経過時間が 33.9% 減った。100 字の自前サイクル数と経過時間は 1.7%、10.9% 増え、短い入力の追加費用が残った。ホストの 1 分負荷平均は約 328～335。cold の経過時間は組間の振れが大きい。

- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-summary-100.tsv)・[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-summary-10000.tsv)
- [対照 1](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-1.out)・[対照 2](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-2.out)・[対照 3](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-3.out)
- [試行 1](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-1.out)・[試行 2](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-2.out)・[試行 3](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-3.out)
- [実行スクリプト](../research/2026-12-30-hb-ft-2x/run-probed-glyf-geometry.zsh)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-host.log)・[試行バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-binary.sha256)

## 保持容量と CPU プロファイル

10,000 字で 6,955 件を 4,194,294 B に保持した。warm の照会 171,984 回のうち 168,792 回（98.1%）で保持済み輪郭を使えた。対照は 81,768 回（47.5%）。100 字と 1,000 字では 775,356 B と 1,150,750 B となり、対照比で約 0.38 MiB、0.40 MiB 増えた。単発のプロセスあたり RSS とは異なる。保持サイズはタグ・輪郭終点・座標と索引に使う配列のサイズである。

1,000 字の両版を各 4 秒採取した。主スレッドのトップスタックは対照 3,120、試行 2,695 標本で、`render_points` が 1,620 と 1,433 で最大だった。対照では `glyf::Points::next` が 54 標本だった。短縮の判定には組ごとのサイクル数を使い、標本の総数から速度比を求めない。

- [保持の診断](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-diagnostic.err)・[1,000 字対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-profile.txt)・[1,000 字試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-profile.txt)

10,000 字の追加 4 秒プロファイルでは、対照の `Points::next`、`load_glyph`、`Glyph::simple` が合計 352/3,141 標本だった。試行ではこの 3 関数がトップスタックの上位から外れ、`render_points` は 1,311/3,141 から 1,403/3,111 標本になった。描画は両版で引き続き最大の費用だった。追加計測用スクリプトの正規表現に引用符の誤りがあり、実行前の `zsh -n` で検出して修正した。

- [10,000 字対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-control-profile-10000.txt)・[10,000 字試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/probed-glyf-geometry-trial-profile-10000.txt)
