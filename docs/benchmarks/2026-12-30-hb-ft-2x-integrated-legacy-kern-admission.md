# 横書き kern を含む結合描画の対象を広げる試行

[root ADR 0358](../adr/0358-experiment-integrated-legacy-kern-admission.md) では、横書きの kern format 0 を持つ候補を追加した。固定 10,000 字のうち位置・全画素が HB+FT と一致する行が、523 行から 543 行に増えた。この 543 行の warm サイクル数比は 0.512～0.529 で、4 MiB の保持条件では 2 倍速に届かなかった。

## 比較対象

固定 corpus とシード、32 ppem、短縮 CFF1 と 4 MiB の輪郭保持を揃えた。同一バイナリで kern の対象判定だけを切り替えた。HarfBuzz の FT 参照は HB 側の x ppem を設定しないため `FT_KERNING_UNFITTED` を使う。sofel は既存の `Face::kerning` の 26.6 値を渡した。

1,000 字の kern 候補 1 行は format 0 条件の外で、既存の 48 行は維持した。10,000 字で kern を持つ候補 39 行のうち 20 行を加えた。残った 19 行は kern テーブル条件 9 行、メトリクスの未対応問い合わせ 6 行、UPEM 条件 4 行で除外した。追加と従来の対象行では glyph、cluster、位置、画像寸法と全画素が一致した。

- [隔離差分](../research/2026-12-30-hb-ft-2x/integrated-legacy-kern-admission-trial.patch)・[対照の照合](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-control-verify.out)・[試行の照合](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-trial-verify.out)

## 性能

対照と試行を標準 QoS で 3 組交互に測った。計時する 10,000 字の行集合が前後で異なるため、下表で比較する値は各版が対応する同じ行集合の HB+FT に対する比である。warm 12 ラウンドの中央値をプロセスごとに取り、表には 3 プロセスの中央値を示した。ホストの 1 分負荷平均は計測開始時約 447～514。

| 元の文字数 | 対照の行 | 試行の行 | warm 対 HB+FT | 試行の 3 回の範囲 | cold 対 HB+FT |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 5 | 5 | 0.351 → 0.348 | 0.326～0.375 | 0.896 → 0.906 |
| 1,000 | 48 | 48 | 0.439 → 0.440 | 0.439～0.467 | 0.832 → 0.725 |
| 10,000 | 523 | 543 | 0.505 → 0.519 | 0.512～0.529 | 0.810 → 0.762 |

- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-summary-100.tsv)・[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-summary-10000.tsv)
- [実行スクリプト](../research/2026-12-30-hb-ft-2x/run-integrated-legacy-kern-admission.zsh)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-host.log)・[バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-binary.sha256)

## CPU プロファイル

10,000 字の両版を各 4 秒採取した。sofel のトップスタックでは `render_points` が対照 1,027/2,777 標本、試行 1,219/3,319 標本で最大だった。試行では `Points::next` が 96 標本。描画対象の追加を含むプロファイルで、kerning 単独の費用は分離していない。

- [対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-control-profile-10000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/integrated-legacy-kern-admission-trial-profile-10000.txt)
