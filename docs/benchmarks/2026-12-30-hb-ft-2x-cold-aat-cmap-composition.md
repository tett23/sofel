# 結合経路の cold で AAT と cmap の検証短縮を組み合わせる

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0364](../adr/0364-experiment-cold-aat-cmap-composition.md) の試行は、root [ADR 0351](../adr/0351-experiment-cold-integrated-profile.md) の固定実装へ root [ADR 0353](../adr/0353-experiment-aat-extended-state-row-admission.md) の AAT 拡張状態表の行検証と root [ADR 0359](../adr/0359-experiment-cmap-group-record-scan.md) の cmap group 検証を適用した。クレートの差分は `sofel-shape/src/aat.rs` と `sofel-read/src/cmap/check.rs` の 2 ファイル。固定 5/40/440 行で glyph・位置・画素が HB+FT と一致し、前後の照合結果の差分は 0 バイトだった。

新規の face、plan、描画作業領域で 12 ラウンドを 3 組、2 組目は試行を先に計った。自前の比は各組の中央値同士の比を 3 組で中央値にした。ホストの 1 分負荷平均は約 449～460。比較に使ったビルドは双方 fat LTO、codegen-units 1、debug 1、`face-layout-cache` 有効で、実行体、sofel-read、sofel-shape の設定の fingerprint が一致した。

| 文字数 | 自前サイクル数比 | 自前命令数比 | 対照の対 HB+FT サイクル数比 | 試行の対 HB+FT サイクル数比 |
| ---: | ---: | ---: | --- | --- |
| 100 | 0.655 | 0.692 | 0.842 / 0.882 / 0.835 | 0.637 / 0.659 / 0.651 |
| 1,000 | 0.930 | 0.802 | 0.738 / 0.707 / 0.705 | 0.592 / 0.629 / 0.673 |
| 10,000 | 0.914 | 0.828 | 0.739 / 0.717 / 0.714 | 0.656 / 0.633 / 0.665 |

100 字の組の中央値では自前サイクル数が 34.5%、10,000 字では 8.6% 減った。10,000 字の単独試行を別の計測組で測った結果は、AAT が 0.913、cmap が 0.963 だった。複合時の 0.914 に対して、AAT の単独試行に上乗せできた改善は確認できなかった。いずれの固定文字数も 3 回の対 HB+FT 比が 0.50 を上回った。

1,000 字の cold を各 4 秒採った。主スレッド標本は対照 3,002、試行 2,608。`StateTable::from_kind` のトップスタックは 111 / 28、`check_groups` は 235 / 146、`render_points` は 862 / 731 だった。初回試行は `face-layout-cache` の指定がなく、描画モードの照合件数が違ったため、計時前に停止した。feature を揃え、再ビルドした結果だけを上表に採用した。

- [適用ログ](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-patch.log)、[初回の条件違い](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-no-feature-trial-verify.out)、[release fingerprint](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-fingerprints.tsv)
- [対照集計](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-control-summary.tsv)、[試行集計](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-trial-summary.tsv)、[実行手順](../research/2026-12-30-hb-ft-2x/run-cold-aat-cmap-composition.zsh)
- [対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-control-profile-1000.txt)、[試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/cold-aat-cmap-composition-trial-profile-1000.txt)
