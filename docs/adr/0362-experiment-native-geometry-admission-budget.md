# ADR 0362: native geometry の保持枠を広げ、総容量で admission を制限する試行

Status: proposed

## 文脈

[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md) は命令なし単純glyfの復号済み輪郭を同じ`Outlines`で共有し、warm10の自前cyclesを対照の0.507～0.519倍にした。一方、固定5フォントの対FT比は0.576～0.586で2倍目標に届かず、cold10は1.157～1.245倍に後退した。非計時のadmission分類でRobotoの対象1,915 glyphのうち907 glyphは1024個のdirect slotの衝突で保持できなかった。Comfortaaは対象0件であり、この試行の改善範囲から外れる。4KiBの個別glyph上限による拒否はNotoNastaliqUrduの4件だけだった。

## 実装すること

固定[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md)の隔離版から、glyph IDをdirect moduloで入れるslotを1024から4096へ広げる。個別geometryの約4KiB上限とcacheするscaled点・元のtag・相対contour終点・overlap、命令なし/default location/native simpleだけの対象は維持する。新しい`AtomicUsize`で、slot配列と保持する各immutable値の要求容量の合計を約4MiB以内に制限する。候補の追加確保に失敗した場合と総予算超過ではcacheせず旧経路に戻す。同一slotへの並行publishで負けた候補の予約は必ず戻し、勝者だけを保持容量に算入する。`OnceBoxSlot`の既存の公開・排他drop契約を使い、Cloneは同じArcを共有し、location切替ではcacheを作り直す。公開API、glyphの復号結果、VM、phantom、advanceは変えない。

## 不変条件

保持する値は初回の完全な`g.simple()`検証とpoint/contour上限判定を通ったものに限る。cache hitでも各呼出のcontour→point上限、scaleの一致、合成glyph内での相対end index、空命令のVM終端処理とScratchの再利用を保つ。総容量は勝者の要求byte数と固定slot領域を合計して管理し、負けた候補や追加確保失敗では残高を戻す。容量カウンタの更新は並行時にも上限を超えない。容量に達した後もfallbackで同じ成功・失敗を返す。

## 検査と判定

同時publish、個別glyph超過、総容量超過、Clone/Sync、location切替、合成内の再利用を短いテストで確かめ、非計時診断でhit・衝突・4KiB拒否・総容量拒否と保持byte数を分ける。同一固定対照・C静的ライブラリ・fat LTO/1 unit/debug1で、TrueType v40の全15,498件とcold30件をbyte一致で照合する。warm10、cold10、first load5の3交互組、Roboto/Comfortaaの前後CPU profileを[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md)と同じ入口で測る。warmの改善とcoldの増加を分け、成功・失敗を`docs/research/2026-12-30-hb-ft-2x/`と`docs/benchmarks/`に記録する。
