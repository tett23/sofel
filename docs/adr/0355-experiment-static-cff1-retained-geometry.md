# ADR 0355: 静的 CFF1 の結合描画で展開済みの輪郭を保持する

Status: proposed

## 文脈

[root ADR 0352](0352-experiment-static-cff1-integrated-admission.md) で、従来対象外だった静的 CFF1 の 1,000 字 8 行と 10,000 字 83 行の glyph・位置・画像が HB+FT と一致した。短縮インタプリタの適用後も、ラスタ化の前に各 glyph の CharString を実行する。[root ADR 0348](0348-experiment-probed-static-glyf-geometry.md) の輪郭保持をこの経路にも適用すると、同一 face・ppem の再描画で展開を省ける。

## 決定

[root ADR 0352](0352-experiment-static-cff1-integrated-admission.md) の短縮インタプリタ適用版を対照とし、静的 CFF1 のヒントなしグレースケール描画を既存の輪郭保持対象に加える。キー、4 MiB の合計容量、参照が奪い合う場合の探索限度と fallback は [root ADR 0348](0348-experiment-probed-static-glyf-geometry.md) と揃える。座標、タグ、輪郭終点、制御箱だけを保持し、その後の描画位置やラスタ化は各呼び出しで求める。失敗時と直接ラスタ非対応の経路は既存処理で描画する。

CFF1 だけを選んだ条件で前後を測る。続いて glyf と CFF1 を同じ元の行順で処理する条件を用意し、固定対象数が 5、48、523 行となること、全部の出力が HB+FT と一致することを確認する。混在条件では両フォーマットで同じ保持バイト上限を分け合う。

## 受けいれ条件

- CFF1 だけの 8・83 行と混在の 5・48・523 行で glyph・位置・画像の全出力を照合する。
- 同じ固定入力で対照・試行を 3 組交互に測る。cold と warm のサイクル数、命令数、時間と、計時外の hit、保持容量、拒否を記録する。
- 10,000 字の CFF1 または混在条件を前後で CPU profile し、短縮インタプリタ、輪郭保持、ラスタの経路を確認する。
