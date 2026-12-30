# ADR 0323: 公開済み TrueType 関数の CALL frame を同じ実行ループで処理する

Status: discarded

## 文脈

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の空命令専用経路は、縦 phantom を省いた版から warm の自前サイクル数を幾何平均で 36.2% 減らした。それでも16px native hint の5フォント×Normal/Lightの warm 10項目は、FreeType 比の幾何平均が1.1339で、全項目が2倍の目標に届かない。命令を実行する Comfortaa は特に遅く、次の独立した候補は TrueType VM の公開済み関数を呼ぶ費用である。

先行 `9a0ecdbc` は空命令の直接経路 N1 と CALL/LOOPCALL の frame 処理 N2 を同じコミットへ入れ、公開済み関数の lookup、命令の取り出し、複数の opcode handler も同時に変更した。この混合版の結果は N2 単独の効果を示さない。固定基準から [root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md)、[root ADR 0319](0319-experiment-native-hint-freetype-paired.md) の共通計測入口、[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の production 差分を重ねた測定済み版を、今回の対照にする。

## 調査した事項

現行の `State::execute_frame` は `CALL` と `LOOPCALL` の実行を関数本体ごとに再帰呼出しし、`ENDF` に相当する命令予算を反復ごとに消費する。公開済み関数の本体は借用できる一方、glyph 内の再定義可能な局所関数の本体はコピーしてから実行する。先行 `9a0ecdbc` の `Caller` と同一ループ内の frame 処理は借用できる本体だけを対象とし、局所関数の再帰を残している。これなら現在の BTreeMap による lookup と opcode parser を維持して差分を分離できる見込みである。

## 実装すること

測定済み [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の版を隔離し、`crates/sofel-outline/src/tt_hint.rs` の公開済み関数を呼ぶ経路だけに変更を加える。`Caller` は呼出元の program、残りの code、LOOPCALL の残り回数を固定長の配列へ置く。借用した公開済み関数の `CALL` と `LOOPCALL` は現在の `execute_frame` のループを使って本体を処理し、本体の終わりで `ENDF` の命令予算を消費して反復または復帰する。局所関数のコピーと再帰、IDEF の再帰、関数の定義・lookup、命令 parser と handler は維持する。

呼出し深さは現在の `MAX_CALL_DEPTH` 32 を維持し、固定長 frame 上の呼出し数を再帰深さへ加える。相対 jump の本体境界の検査と IDEF 呼出しでも同じ実効深さを使う。`LOOPCALL` の正の回数の予算判定、負またはゼロ回数の動作、`ENDF` と命令数の予算、局所関数の再定義中の参照は従来の結果を維持する。先行コミットの `SharedBodies`、opcode parser の置換、その他の handler 最適化は含めない。両版に同じ [root ADR 0319](0319-experiment-native-hint-freetype-paired.md) の C/Rust 計測入口と静的ライブラリを置き、production 差分だけを分けて保存する。

## 実装しないこと

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) または[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)の production 動作、公開 API、TrueType 命令の意味は変更しない。FreeType に合わせるための座標やエラーの修正をこの試行に混ぜない。先行 N1/N2 混合版の速度を今回の成果として数えない。

## 不変条件

- I1: 同じ命令列、関数定義、初期状態について、対照と試行は点座標、生タグ、輪郭終点、advance、最終 VM 状態とエラーの優先順位まで一致する。
- I2: 公開済み関数の `CALL` と `LOOPCALL` は、局所関数の再定義、ネストした IDEF、相対 jump、32段の深さ、命令・loop の予算で従来と同じ結果を返す。
- I3: FreeType v40 との同等範囲は5フォント全7,749 glyph×Normal/Lightの15,498件で計時前に全フィールドを照合し、cold face の最初の glyph は別の新規 face で照合する。
- I4: 対照と試行は同じ benchmark 実装と入力、FT/HB/shim の静的ライブラリ、warm/cold 境界、同じ25項目の順序を使う。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 公開済み関数の CALL、LOOPCALL の正・ゼロ・負の回数 | 命令結果と予算、復帰位置が一致 | I1, I2 |
| 局所関数の再定義、公開関数からの局所関数・IDEF 呼出し | 関数参照と有効深さが一致 | I1, I2 |
| 相対 jump が本体の終端を越える場合、32段境界、予算切れ | 同じエラーが同じ順で発生 | I1, I2 |
| 5フォントの全 glyph と新規 face の最初の glyph | 全フィールドの同等範囲を確定 | I3, I4 |

## 受けいれ条件

A1 は上記の CALL/LOOPCALL、IDEF、jump、深さ、予算の合成テストと既存の native v35/v40、TrueType ヒント、outline のテストを通す。A2 は5フォントの全15,498件について、対照・試行・FreeType v40 の全点 xy、生タグ、輪郭終点、advance、成否を計時外に照合し、cold face の `'a'` または fallback glyph も5フォント×2 target×3回の新規 face で照合する。A3 はwarm、cold face、既存 first load を分け、25項目の3組以上の交互ペアから ns、cycles、instructions、最大RSSを記録する。A4 は命令を実行する Comfortaa と対照用 Roboto の warm Normal を両版で4秒ずつ CPU sample し、最初の差が出た stack を調べる。失敗・不適用・2倍未達も research に残す。

## テスト設計

`root_adr0323_i1_i2_*` は公開済み関数を他のプログラムから呼ぶ条件で、1回の CALL、複数回とゼロ・負回数の LOOPCALL、ネスト、局所関数、IDEF、jump と予算の各境界を対照の期待値に固定する。`root_adr0323_i3_i4_*` は [root ADR 0319](0319-experiment-native-hint-freetype-paired.md) の完全照合と input manifest を再利用し、静的ライブラリと共通 benchmark ファイルの SHA-256 を両版で比較する。性能値の2倍判定は同等出力が確かめられた範囲に限る。

## トレードオフ

固定長の `Caller` 配列は再帰呼出しの費用を抑えるが、実行 frame の stack 使用量を増やす。公開済み関数を含まない glyph では改善がなく、分岐費用が増える可能性がある。Comfortaa の改善があっても5フォントの幾何平均や cold face を悪化させる場合は採用しない。先行版の変更のうち frame 処理だけが独立しないと判明したときは、実装不能な理由と検査結果を research に保存して提案を reject に回す。

## 参考文献

- [root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md)、[root ADR 0319](0319-experiment-native-hint-freetype-paired.md)、[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)。対照の production と比較条件。
- `9a0ecdbc:crates/sofel-outline/src/tt_hint.rs:241–246, 1475–1505, 2153–2180, 2305–2333`。先行した混合試行の frame 処理。
- [root ADR 0320 の測定](../benchmarks/2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)。5フォントの出力と速度。
