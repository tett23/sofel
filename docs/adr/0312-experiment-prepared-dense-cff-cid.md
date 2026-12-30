# ADR 0312: CFF の CID を利用側の作業領域へ準備する試行

Status: proposed

## 文脈

固定 Source Han Sans の CID 個別比較では、既存の charset 範囲索引を使う sofel は FreeType 比 0.590、索引を使わない sofel は 854.61 だった。FreeType は face を開くときに charset の値を準備する。
CFF の既存型は alloc を使わず Copy で、索引は利用側が用意する。既存の範囲索引と同じ利用境界で、glyph ID に対応する全 SID を並べた caller-owned の領域を比較する。

## 実装すること

既存 `Cff`、`Cff::cid`、`CharsetIndex` に互換変更を加えず、新しい準備済み CID の借用 view を作る隔離試行とする。
CID-keyed の CFF v1 だけを対象に、利用側の `u16` 配列へ既存 charset の `sids` で一回だけ書き込む。
view は初期化した配列の借用と長さを持ち、別 face や charset の配列を query ごとに渡さない。配列が短い場合は書き込まず、必要な長さを返す。既存の `cid` が 0 にする未定義分も同じ値になるようにする。
glyph ID の境界と非 CID の拒否は既存の成功・エラーと照合する。`Cff` の Copy と非ヒープの性質を維持する。

## 受けいれ条件

- Source Han Sans の全 glyph ID で、既存 scalar、範囲索引、試行 view と固定 FreeType の CID 値が一致する。範囲外、短い作業領域、空・非 CID も照合する。
- 既存の scalar と範囲索引の計測を残す。準備済み view と FreeType を同じ生存中の face で比較し、全 glyph の順序走査と固定の非順序走査を別項目にする。
- face の open、範囲索引作成、dense view の準備、準備後の lookup、保持バイト数を別に測る。各条件のサイクル数・命令数・時間を 3 プロセス以上で採り、CPU プロファイルと生ログへ保存する。
- 目標を満たす比較範囲を明示し、末尾に追加した見出しへ結果を追記する。

## トレードオフ

dense view は glyph 数に比例する作業領域を必要とする。短い単発照会の負荷と、準備費を回収できる照会数を含めて判断する。
