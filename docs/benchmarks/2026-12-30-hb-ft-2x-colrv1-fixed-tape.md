# COLRv1 の固定変換とパレット再利用

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。固定基準 `675e3109` の対照に、試行側だけ [palette、v1、cpal の差分](../research/2026-12-30-hb-ft-2x/colrv1-fixed-tape-trial.patch)を加えた。両側の計測入口には同じ[比較ハーネス](../research/2026-12-30-hb-ft-2x/colrv1-fixed-tape-bench.patch)を適用し、既存の `ColorTables`、同一の C 参照、fat LTO、1 codegen unit を用いた。対照と試行のビルドはそれぞれ 27分58秒、12分23秒で完了した。

## 出力照合

双方の `--once` は終了コード 0 で、進捗を記す stderr 51 行もバイト一致した。COLRv1 の全対象 glyph について、3 パレットの paint 成否と命令の順序・値、および 32/96 ppem の行画像を計時外に保存した。`extra/color-cff` 489,508 byte、`noto_handwriting-glyf_colr_1` 369,042 byte、`test_glyphs-glyf_colr_1` 7,670,558 byte、計 8,529,108 byte の 3 ファイルは `diff -qr` で相違 0 件、各 SHA-256 も前後一致した。[バイト比較](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-byte-comparison.txt)、[SHA-256](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-sha256.txt)と[両版の `--once` ログ](../research/2026-12-30-hb-ft-2x/raw/)を保存した。

## 3 プロセスの対比較

固定 42 項目を 150 ms/項目の予算で、対照→試行、試行→対照、対照→試行の順に実行した。各項目の 3 プロセス中央値から前後比を求め、項目間の幾何平均を示す。ここで「冷」は font open 後の最初の COLRv1 paint と tape 準備を含み、「paint」と「recording」は `Scratch` を持続する warm 経路である。

| 項目 | 数 | 経過時間の試行/対照 | サイクル数の試行/対照 | 命令数の試行/対照 |
| --- | ---: | ---: | ---: | ---: |
| COLRv1 cold first paint | 3 | 1.4137 | 1.0070 | 0.9951 |
| COLRv1 paint | 3 | 0.9558 | 0.8097 | 0.8454 |
| COLRv1 recording | 3 | 0.8727 | 0.8744 | 0.9081 |
| render_color raster | 12 | 1.0838 | 1.0045 | 1.0001 |
| COLRv0 | 9 | 0.9372 | 0.9966 | 0.9996 |
| bitmap data | 12 | 0.8824 | 0.9541 | 0.9627 |
| 全件 | 42 | 0.9852 | 0.9636 | 0.9703 |

COLRv1 paint の自前サイクル数は、CFF の 2,721→2,422、手書き glyf の 4,185→3,336、検査用 glyf の 37,879→28,341 だった。cold first paint は 3 項目の幾何比 1.0070 で改善を確認できなかった。render_color raster の 12 項目も 1.0045 でほぼ同じだった。[全項目の対比較と参照比](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-summary.txt)を保存した。

COLRv1 paint の FreeType 側は paint tree の走査、HarfBuzz 側は paint callback を数える経路で、自前の出力と同じ命令列・画素を作る比較ではない。試行版の HB サイクル比は 3 フォントで 0.4344、0.3958、0.3266 だったが、出力同等の 2 倍達成には数えない。FreeType 比は 0.9476、0.5608、0.6329 だった。両側の保存した命令・画素が一致したという事実は、自前の前後比較についてのものに限る。

## CPU sample

対比較の終了後、両版を `SOFEL_ONLY=1`、`--filter 'COLRv1 paint'`、20秒/項目で別プロセスに反復させ、各 5 秒を 1 ms 間隔で sample した。対照 3,141、試行 3,266 標本で、両側とも `paint_any_tables`→`execute_tape` と `Colors::solid` が目立った。[対照](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-control-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-trial-profile.txt)を保存した。この sample は warm paint の実行中で、cold 準備や `render_color` の画素合成を直接表さない。

## 保持容量と境界検査

計時外の共通診断差分を対照と試行の `sofel-color` に適用し、固定 3 フォントの全 COLRv1 glyph を 1 回ずつ paint した後の `Vec::capacity() × size_of::<要素>()` を記録した。
両版で容量は同じだった。
テープ用 `slots`、`ops`、`tape_stops` と、従来の walk 用 `glyphs`、`layers`、`stops`、`bounded_groups` を分けた値を示す。

| フォント | paint glyph 数 | テープ slots | テープ ops | テープ stops | テープ計 | walk 計 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `extra/color-cff` | 9 | 32,768 | 4,608 | 512 | 37,888 | 96 |
| `noto_handwriting-glyf_colr_1` | 6 | 32,768 | 9,216 | 2,048 | 44,032 | 160 |
| `test_glyphs-glyf_colr_1` | 200 | 32,768 | 73,728 | 8,192 | 114,688 | 104 |

`Scratch` 自体の inline サイズは両版とも 6,424 byte だった。
表の容量は `Scratch` が保持する Vec の一部であり、outline など他の領域やアロケータの管理費、paint の一時確保を含まない。
[共通の計時外診断差分](../research/2026-12-30-hb-ft-2x/colrv1-fixed-tape-diagnostic.patch)、[対照ログ](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-control-diagnostic.log)と[試行ログ](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-trial-diagnostic.log)に内訳を保存した。

`cargo test --offline -j2 -p sofel-color --lib adr0317 --target-dir target/diag -- --nocapture` は両版とも 2/2 成功した。
合成 COLRv1 テーブルでパレット番号 0 と範囲外番号、空の custom palette の direct/compiled paint を比較し、テーブル欠落と切断では `Painted::None` と命令なしを確認した。
既存の `adr0253_i1_i3_v1_tape_matches_direct_walk_on_cycles_and_vars` も両版 1/1 成功し、固定と可変変換、cycle、depth と budget の経路を検査した。
[対照](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-control-transform-test.log)と[試行](../research/2026-12-30-hb-ft-2x/raw/colrv1-fixed-tape-trial-transform-test.log)のログを保存した。
`--once` と全バイト照合は固定 corpus の結果である。
