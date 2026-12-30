# 静的 CFF1 の文字列を HB+FT と照合して短縮経路を測る

[root ADR 0352](../adr/0352-experiment-static-cff1-integrated-admission.md) では、固定文字列で静的 CFF1 の 1,000 字 8 行、10,000 字 83 行を新たに HB+FT と完全照合した。[root ADR 0339](../adr/0339-experiment-cff1-plain-unhinted-outline.md) の短縮インタプリタを適用すると、1,000 字の 8 行の warm は 3 回とも HB+FT の半分以下のサイクル数だった。10,000 字の 83 行の warm は 0.616～0.623 だった。

## 対象行と正しさ

固定 corpus、シード、32 ppem を共通にした。既存の 5/40/440 glyf 行の一致を対照で再確認した。CFF1 は既存の UPEM・cmap・kern 条件に加え、OpenType の静的 CFF1 として `hmtx` と正の水平メトリクス件数を持つ face を候補にした。CFF FT ドライバの `cff_get_advances` はこの場合、SFNT の `hmtx` を参照する。各行の glyph、位置、画像の寸法・全画素・成否を比較し、対照と試行の対象 8/83 行と結果が一致した。100 字にこの対象はなく、10,000 字の CFF1 の 1 行は UPEM 1083 のため従来の条件の外だった。

- [計測差分](../research/2026-12-30-hb-ft-2x/cff1-integrated-admission-trial.patch)・[既存 glyf の再照合](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-glyf.out)・[CFF1 対照](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-verify.out)・[CFF1 試行](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-trial-verify.out)

## ベンチマーク

同じ対象を 3 組交互に測った。表の対照に対する自前の比は、組ごとの比の中央値。warm の対 HB+FT 比は各プロセスで 12 ラウンドの比の中央値を求め、さらに 3 プロセスの中央値を取った。

| 元の文字数 | 選んだ行 | 自前 warm サイクル数比 | 自前 warm 命令数比 | warm 対 HB+FT | 試行の 3 回の範囲 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 8 | 0.757 | 0.691 | 0.553 → 0.418 | 0.396～0.423 |
| 10,000 | 83 | 0.852 | 0.777 | 0.746 → 0.622 | 0.616～0.623 |

cold の対 HB+FT サイクル数比は 1,000 字で 0.937→0.830、10,000 字で 0.824→0.767。ホストの 1 分負荷平均は約 394～416。cold の自前壁時計は組ごとの比の中央値で 1,000 字 2.513、10,000 字 1.447 と増えた。

- [1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-summary-10000.tsv)
- [対照 1](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-1.out)・[対照 2](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-2.out)・[対照 3](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-3.out)
- [試行 1](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-trial-1.out)・[試行 2](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-trial-2.out)・[試行 3](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-trial-3.out)
- [再現スクリプト](../research/2026-12-30-hb-ft-2x/run-cff1-integrated-admission.zsh)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-host.log)・[バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-binaries.sha256)

## CPU プロファイル

10,000 字の 83 行で sofel の描画を両版各 4 秒採取した。対照の主スレッド 2,781 標本では `interpret` 365、`next_ft_token_slice` 279、`push_prev_segment` 95 が上位だった。試行の主スレッド 2,836 標本では `load_cff_at_accel` が 690、`Canvas::cubic` が 491 で上位にあった。ラスタ化に加えて、描画するたびに CharString を展開する費用が残る。

- [対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-control-profile-10000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cff1-integrated-admission-trial-profile-10000.txt)
