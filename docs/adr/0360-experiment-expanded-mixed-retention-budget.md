# ADR 0360: kern を含む混在比較で 6 MiB の輪郭保持を再測定する

Status: proposed

## 文脈

[root ADR 0358](0358-experiment-integrated-legacy-kern-admission.md) は 10,000 字の `kern` を持つ行を 20 件追加で照合し、対象は 543 行になった。4 MiB の保持時の warm サイクル数比は、HB+FT の 0.512～0.529 だった。[root ADR 0357](0357-experiment-mixed-outline-retention-budget.md) では、従来の 523 行で保持上限を 6 MiB にすると、比が 3 回とも 0.458～0.473 だった。

## 決定

[root ADR 0358](0358-experiment-integrated-legacy-kern-admission.md) の対象追加版に、[root ADR 0357](0357-experiment-mixed-outline-retention-budget.md) の保持上限・格納数・索引スロット数だけを適用する。対照・試行とも kern の対象を有効にし、同じ固定入力の 5、48、543 行を測る。輪郭生成、kerning の算術、整形、ラスタ・行合成、参照側の準備は既存のままとする。

## 受けいれ条件

- 5/48/543 行すべてで HB+FT との位置・形状・全画素照合を繰り返す。候補行と除外理由の結果も前後で比較する。
- warm と cold のサイクル数・命令数・時間を 3 組測り、容量、保持件数と hit、拒否を記録する。固定 10,000 字の前後の CPU profile を採る。
