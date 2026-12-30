# glyf の両軸 SHORT 差分を専用経路で読む試行

## 比較条件と出力

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0334](../adr/0334-experiment-glyf-both-short-point-decode.md) に従い、[root ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md) の固定 release binary を対照とし、`sofel-read::glyf::Points::next` の両軸 `SHORT` だけを変えた。対照 SHA-256 `d813f206972e77c5bdd6dc0ab85bc3d73d233f419a24896d9267f7b1a6c3ec4a`、試行 `6e8a6b4a4669aefe1b8c015a7ad8358acb5ed79dd3f5f2f87966e1a4ff204fcd`。試行は fat LTO、1 codegen unit、`-j2 --offline` で3分27秒のビルドだった。5フォント、benchmark 5ファイル、FT/HB/shim の静的ライブラリは両版で一致した。[入力 manifest](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-manifest.txt)と[実装差分](../research/2026-12-30-hb-ft-2x/glyf-both-short-trial.patch)を保存した。

計時外の `--native-verify` で、5フォント7,749 glyph × Normal/Light の全15,498件は対照と試行の双方で FreeType v40 2.15.0 と点座標、生タグ、輪郭終点、advance、成否が一致した。両版の照合出力は byte 一致した。新規 face と size を設定した最初の glyph の5フォント × 2 target × 3回、30組も FreeType と一致し、root [ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md) の照合行と byte 一致した。[全件照合](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-trial-verify.err)と[cold照合](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-cold-test.log)に残した。

`SOFEL_PAIRED_MS=150 --filter 'native hint'` で対照→試行、試行→対照、対照→試行の3組を直列に採り、各プロセス25項目を記録した。warm と、読み込み済み bytes から新規 face と size を設定する cold face は Normal/Light の各10項目。保持済み Font/instance と Scratch から新規 Outlines を作る first load 5項目は別に集計した。各項目の3プロセス中央値から比を作り、条件間を幾何平均した。計時は0325の別試行の第3組と重なり、1分 load average は368.00～379.49だった。[実行時負荷](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-host-load.log)を保存した。

## 結果

| 経路 | 条件数 | 試行 / 対照 cycles | 試行 / 対照 instructions | 対照 / FT cycles | 試行 / FT cycles |
| --- | ---: | ---: | ---: | ---: | ---: |
| warm、Normal・Light | 10 | 1.0222 | 1.0077 | 1.1388 | 1.1530 |
| cold face、Normal・Light | 10 | 1.0047 | 1.0008 | 0.4843 | 0.4878 |
| first load | 5 | 1.0027 | 1.0032 | 対象なし | 対象なし |

warm cycles は2.22%増え、cold face も0.47%増えた。Roboto Normal の warm 試行/対照は1.0083、Comfortaa Normal は0.9992だった。warm の FT 比0.50以下は0/10。cold face の同条件は中央値8/10、3反復すべてでも8/10で対照の達成条件を増やさなかった。壁時計の試行/対照はwarm1.0874、cold face1.0533、first load1.0279で、ホスト負荷の影響を受ける。専用経路は2倍速の改善にならず、採用を見送る。[各条件の3反復と集計](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-summary.tsv)を保存した。

別の `/usr/bin/time -l ... --once --filter 'native hint'` の単発実行では、最大RSSは対照136,904,704 B、試行136,200,192 Bで704,512 B（0.51%）少なかった。両版ともexit 0で、計時表示を除いた標準エラー45行と空の標準出力はbyte一致した。このRSSは3組の中央値ではない。[対照](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-base-once.err)と[試行](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-trial-once.err)のtimeログを保存した。

## CPU sample とテスト

Roboto と Comfortaa の warm Normal を、両版で各4秒ずつ `sample` した。4本とも採取でき、Roboto の対照で `Points::next` は主スレッド3,014標本中少なくとも230標本の上位 stack に、試行では2,241標本中少なくとも123標本の上位 stack に現れた。標本母数が違い、inlining で stack 表示も変わるため、標本差を速度比として扱わない。[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-roboto-base-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-roboto-trial-profile.txt)、[Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-comfortaa-base-profile.txt)、[Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-comfortaa-trial-profile.txt)を保存した。

`cargo test --offline -j2 -p sofel-read` はexit 0。対象の4件は全256 flag、X/Yの各列長0～4、各4回の逐次 `next` の返値と内部状態を旧経路と比較し、Xを更新した後にYが尽きる場合も含めて4/4通過した。最後の1件はrelease binaryの固定後に `#[cfg(test)]` として加えた。productionの関数本体と計時 binary はその後変更していない。[対象テストログ](../research/2026-12-30-hb-ft-2x/raw/glyf-both-short-targeted-test.log)を保存した。
