# 新規作業領域からの結合経路を反復した計測

[root ADR 0351](../adr/0351-experiment-cold-integrated-profile.md) では、root [ADR 0348](../adr/0348-experiment-probed-static-glyf-geometry.md) の固定文字列で、ラウンドごとに新規 face、ShapePlan、描画作業領域から処理を始めた。warm の 2 倍速に対し、同じ出力が得られる cold のサイクル数比は 100 字 0.917、1,000 字 0.715、10,000 字 0.743 だった。

## 計測の範囲

フォントの bytes と入力は前段で読み込んだ。ラウンドごとに face、plan、FT メトリクス、描画領域を破棄して新規にし、出力に必要な準備と描画を計った。既存の最初の cold ラウンドと揃え、空の cache の作成と前の値の破棄を計時外に置いた。glyph を保持できる設定は root [ADR 0348](../adr/0348-experiment-probed-static-glyf-geometry.md) と同じ。固定 5/40/440 行で glyph・位置・寸法・全画素の一致が再現し、計時中の出力の集約値も対応する全ラウンドで一致した。

- [隔離の差分](../research/2026-12-30-hb-ft-2x/cold-integrated-profile-trial.patch)・[固定出力の照合](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-verification.out)・[実行スクリプト](../research/2026-12-30-hb-ft-2x/run-cold-integrated-profile.zsh)

## ラウンド別の性能

各プロセスで 12 ラウンドを交互に実行し、1 ラウンドの描画は各側 1 回。各プロセス内で 12 回の対応する比を中央値にした。各サイズの 36 ラウンドで 0.50 以下だったものはなく、CPU サイクルでは 2 倍速に届かなかった。1 分のホスト負荷平均は約 400～407。

| 文字数 | CPU サイクル数比 3 プロセス | 全ラウンドのサイクル数比の範囲 | 命令数比の中央値 |
| ---: | --- | --- | ---: |
| 100 | 0.917 / 0.901 / 0.922 | 0.578～1.783 | 1.053 |
| 1,000 | 0.724 / 0.715 / 0.683 | 0.544～1.044 | 1.035 |
| 10,000 | 0.736 / 0.743 / 0.754 | 0.634～0.843 | 0.998 |

- [集計](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-summary.tsv)・[1 回目](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-paired-1.out)・[2 回目](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-paired-2.out)・[3 回目](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-paired-3.out)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-host.log)

## CPU プロファイル

1,000 字と 10,000 字を双方で 4 秒ずつ採取した。CPU sample は反復中の連続採取なので、個別計時の外にある作業領域の破棄も含む。

1,000 字の sofel では主スレッド 2,644 標本のうち、`render_points` 683、cmap の `check_groups` 192、AAT の `StateTable::entry` 174、`Points::next` 140、`StateTable::from_kind` 110 が上位だった。10,000 字の主スレッド 3,072 標本では `render_points` 749、`Points::next` 187、AAT `entry` 176、`from_kind` 119。TT 座標の復号、AAT の状態表の読取り、cmap の検証にそれぞれ費用が残る。HB+FT では `gray_render_line` が 1,000 字 954/3,115、10,000 字 1,155/3,113 標本で最大だった。

- 1,000 字の [sofel](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-1000-sofel.txt)・[HB+FT](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-1000-hb_ft.txt)
- 10,000 字の [sofel](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-10000-sofel.txt)・[HB+FT](../research/2026-12-30-hb-ft-2x/raw/cold-integrated-profile-10000-hb_ft.txt)
