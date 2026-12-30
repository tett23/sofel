# HB OT と HB FT の横送り比較

非ヒント描画の 32 ppem で行画像が異なった 9 行を、対照と同じフォントデータ、face index、固定シード、文字列で診断した。各フォントの FNV-1a 64 ハッシュ、実際のスケール、FT のロードフラグを記録した。診断には Apple M1 Max、macOS 27.0、rustc 1.100.1 の release ビルドと HarfBuzz `3df40d9b`、FreeType `37515cf5` を使った。

9 行の 191 グリフすべてで、sofel と HB OT のグリフ ID、x・y の送り、x・y のオフセットが一致した。HB FT では 19 グリフの横送りが異なった。9 行すべてで、FT の 16.16 の送りを 26.6 に変換した値が観測された差を再現した。例えば Saurashtra のグリフ ID 79 の 26.6 の送りは sofel と HB OT が 917、HB FT が 918 だった。

100 字は 6/6 行、1,000 字は 51/52 行、10,000 字は 589/597 行で元の HB+FT と全画素が一致した。行差分の内容は診断の追加前後で一致した。診断コマンドは既知の画像差を検出し、終了コード 1 を返した。別の HB OT メトリクス系列の性能はここでは評価していない。

release 診断の再実行はコーパス読み込み 19.64 秒を含めて 25 秒かかり、出力は前回と全バイトが一致した。初回の CPU 採取は診断終了までにスタックを得られなかった。読み込み中から採取した再試行では、`load_corpus` がトップスタック最多の 1,161 標本だった。

[三者照合の生ログ](../research/2026-12-30-hb-ft-2x/raw/advance-provider-diagnostic.txt)、[診断の時間](../research/2026-12-30-hb-ft-2x/raw/advance-provider-profile.status)、[release 再試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/advance-provider-diagnostic-repeat-profile.txt)、[コーパス読み込み時のデバッグプロファイル](../research/2026-12-30-hb-ft-2x/raw/advance-provider-debug-corpus-profile.txt)。
