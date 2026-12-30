# native hint の縦 phantom 計算を省く単独試行

## 概要

固定基準 `675e3109` の TrueType native hint 経路で、命令のない glyph とその祖先の縦 phantom 計算を省いた。既存の 16px native hint 10 項目を交互に3プロセスずつ測り、自前サイクル数の幾何平均は対照比 0.8614 だった。通常ロード5項目は 0.7854、first load5項目は 0.9447 だった。この10項目のベンチマークは FreeType 参照列を持たないため、FreeType に対する倍率は未計測である。

## 測定経路

```mermaid
flowchart LR
  Input["同じ5フォントの全 glyph または1 glyph"] --> Base["675e3109"]
  Input --> Trial["675e3109 + root ADR 0314 の差分"]
  Base --> Log["同じ paired harness の cycles、instructions、ns"]
  Trial --> Log
```

## 環境と方法

Apple M1 Max、macOS 27.0、rustc 1.100.1 を用いた。fat LTO、1 codegen unit、release debug 情報を付け、同一の HarfBuzz と FreeType の C 静的ライブラリをリンクした。計測の対象は5フォントの `native hint 16px normal` と `native hint 16px first load` で、後者は保持済み face から新しい `Outlines` view を作って1 glyph を読む。各項目に `SOFEL_PAIRED_MS=150` を用い、対照→試行、試行→対照、対照→試行の順に3組採った。各プロセス内の最良 batch から項目ごとの3回の中央値を取り、その比の幾何平均を求めた。

測定中の `uptime` の load average は約 370～395 だった。したがって壁時計時間には他の処理の影響があり、解釈にはプロセスのサイクル数と命令数を優先した。C ライブラリの symlink を置き忘れた最初のビルドは exit 101 で終わり、[失敗ログ](../research/2026-12-30-hb-ft-2x/raw/native-vertical-release-build-missing-bench-c.log)に残した。同じ静的ライブラリを参照させた再ビルドは成功した。

## 結果

| フォント | 経路 | 対照サイクル/回 | 試行サイクル/回 | 比 | 命令数比 |
| --- | --- | ---: | ---: | ---: | ---: |
| Comfortaa-Regular-new | normal | 43,684,787 | 43,572,321 | 0.9974 | 0.9882 |
| NotoNastaliqUrdu-Regular | normal | 4,024,552 | 3,421,103 | 0.8501 | 0.8402 |
| Roboto-Regular | normal | 9,083,831 | 6,824,394 | 0.7513 | 0.7498 |
| RobotoFlex-Variable | normal | 2,733,976 | 1,908,333 | 0.6980 | 0.7151 |
| SourceSerifVariable-Roman | normal | 6,360,296 | 4,273,929 | 0.6720 | 0.7318 |
| Comfortaa-Regular-new | first load | 137,764 | 138,412 | 1.0047 | 0.9975 |
| NotoNastaliqUrdu-Regular | first load | 2,907 | 2,921 | 1.0048 | 0.9997 |
| Roboto-Regular | first load | 4,216 | 3,788 | 0.8985 | 0.9106 |
| RobotoFlex-Variable | first load | 9,705 | 9,180 | 0.9459 | 0.9558 |
| SourceSerifVariable-Roman | first load | 7,584 | 6,652 | 0.8771 | 0.9256 |

通常ロード5項目の幾何平均は、対照比で ns 0.7601、サイクル数 0.7854、命令数 0.7991 だった。first load5項目は ns 0.9657、サイクル数 0.9447、命令数 0.9571 だった。全10項目では ns 0.8568、サイクル数 0.8614、命令数 0.8746 だった。`/usr/bin/time -l` の最大RSSは対照 134,348,800 B、試行 134,053,888 B で、差は -294,912 B だった。RSSは1プロセスずつの観測であり、再現性を評価していない。

## 正しさと CPU プロファイル

`root_adr0314_i1_i2_*` と `root_adr0314_i3_i4_*` の synthetic 2件が通った。実データ必須の `tt_hint` は 12/12、sofel-outline の lib は 77/77 だった。5フォントの `native hint` と20件の `load 12px|raster 12px` について、`--once` の両版の標準出力と標準エラーはバイト一致した。後者は既存の FreeType 参照チェックを含む。[実行ログ](../research/2026-12-30-hb-ft-2x/raw/native-vertical-unchanged-base.err)を保存した。

4秒の `sample` を Roboto と Comfortaa の両版で各1回採った。Roboto 対照では `ft_v_advance_before_gvar_cached` が recursive stack 385/3,349、`ft_top_side_bearing` が151/3,349だった。Roboto 試行では前者が上位の5標本以上の一覧に現れず、後者は5/2,228だった。Comfortaa では `ft_v_advance_before_gvar_cached` が対照36/3,308、試行36/3,303だった。各比は時間の直接推定ではなく、個別のプロファイルに含まれる stack 標本数である。[Roboto 対照](../research/2026-12-30-hb-ft-2x/raw/native-vertical-roboto-base-profile.txt)、[Roboto 試行](../research/2026-12-30-hb-ft-2x/raw/native-vertical-roboto-trial-profile.txt)、[Comfortaa 対照](../research/2026-12-30-hb-ft-2x/raw/native-vertical-comfortaa-base-profile.txt)、[Comfortaa 試行](../research/2026-12-30-hb-ft-2x/raw/native-vertical-comfortaa-trial-profile.txt)を参照する。

## 再現と限界

ビルドは `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline -j2 --release --manifest-path bench/Cargo.toml --target-dir target/adr0314-release` で行った。計測は同じ `--filter 'native hint' --testdata /private/tmp/claude/sofel-2x/wt/target/testdata` に `SOFEL_PAIRED_MS=150` と `SOFEL_PAIRED=<TSV>` を付けた。[対照3回](../research/2026-12-30-hb-ft-2x/raw/native-vertical-base-1.tsv)と[試行3回](../research/2026-12-30-hb-ft-2x/raw/native-vertical-trial-1.tsv)の各第1回を起点に、同じディレクトリの `-2.tsv` と `-3.tsv` を使う。プロファイル用に `SOFEL_ONLY=1` と `SOFEL_SHARD=1/10` または `3/10` を付けた。差分は[試行 patch](../research/2026-12-30-hb-ft-2x/native-vertical-phantoms-trial.patch)に保存した。

既存10項目には Light target がなく、FreeType の性能参照もない。native hint の全 glyph の座標・タグ・advance・エラーを対照と1件ずつ照合する仕組みは、この計測に含めていない。synthetic と既存適合テストおよび `--once` が合格した範囲を確認済みとし、直接の FreeType 比較は後続の root [ADR 0319](../adr/0319-experiment-native-hint-freetype-paired.md) で扱う。

## 参考文献

- [P1] sofel、`675e3109`、`bench/src/main.rs:779–835` と `bench/src/paired.rs:94–156`。
- [P2] sofel、`675e3109`、`crates/sofel-outline/src/lib.rs:398–436, 1597–1980`。
- [P3] 本試行の raw TSV、テストログ、macOS `sample` プロファイル。上記のリンク。
