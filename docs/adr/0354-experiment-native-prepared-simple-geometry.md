# ADR 0354: native の命令なし単純 glyf の復号済み輪郭を bounded に保持する試行

Status: proposed

## 文脈

[root ADR 0350](0350-experiment-native-simple-glyf-bulk-points.md) の非保持のrun復号は15,498件とcold30件の出力を維持したが、自前cyclesをwarmで1.016～1.050倍、coldで1.296～1.322倍に増やした。固定[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)の`load_simple`は検証済みの同じfontを反復しても`parse_simple`と点復号を繰り返す。既存`NativeSizeCache`はppem・target・VM versionごとのInterpreter準備を保持し、glyph輪郭の入れ物には適さない。`Outlines`はfontとlocationを所有範囲に持ち、`with_location`ではsize準備を破棄するため、輪郭もその範囲に限定できる。

## 実装すること

固定[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)から隔離した`Outlines`に、命令なし・default location・通常glyfのnative単純glyphだけを対象とする遅延geometry cacheを追加する。`OnceBoxSlot`と`Arc`を使い、同じfontとlocationの`Outlines::clone`ではimmutable値を共有し、`with_location`で空にする。glyph IDとscaleをキーに、検証後に得たscaled点・元のtag・相対contour終点・overlapだけを格納する。1024個の固定slotと各slot約4KiBのサイズ上限で保持量を約4MiBに抑え、衝突・大glyph・準備失敗は従来の走査に戻す。cache hitでは`g.simple()`と点復号を省くが、毎回のcontour/point上限判定、phantomとmetricsの生成、空命令のVM終端処理、合成glyph内の再帰処理は従来どおり行う。描画画像、hint済み点、advance、phantom、VM出力は保持しない。公開APIを変えない。

## 不変条件

入力bytesが`Outlines`の寿命中に不変である既存のborrow契約を前提とする。最初の検証に失敗したglyphはcacheしない。hitでもcontour上限をpoint上限より先に判定し、点数とend index、scale丸め、tag、overlap、エラーとScratchの再利用を保つ。命令あり、非default位置、extended、composite本体、hint無効時は旧経路に残す。複合内の単純glyphは同じ条件なら対象にする。`OnceBoxSlot`の公開済み値は排他的dropまで不変とし、Cloneで巨大な点配列を複製しない。geometryの追加確保に失敗したときとslot予算超過時には旧経路で成功・失敗を維持する。

## 検査と判定

最初に衝突・大glyph・Clone/Sync・location切替・cold確保の短いテストと、hit/miss・保持量の診断を行う。固定5フォントのTrueType v40 Normal/Light全15,498件とfresh face cold30件を対照とbyte一致で確認する。warm10、cold10、first load5を3交互組で測り、RobotoとComfortaaの前後CPU profileを採る。cache対象glyph、hit/miss、保持容量、準備費を計時と別に記録する。成功・失敗を`docs/research/2026-12-30-hb-ft-2x/`へ、計測スナップショットを`docs/benchmarks/`へ保存する。
