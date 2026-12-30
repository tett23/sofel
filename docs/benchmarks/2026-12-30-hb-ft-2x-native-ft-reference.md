# native hint の FreeType v40 対照と縦 phantom 単独差分

## 概要

root [ADR 0319](../adr/0319-experiment-native-hint-freetype-paired.md) は固定基準 `675e3109` と、同基準に root [ADR 0314](../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md) の production 差分だけを加えた版を、同じ FreeType 参照入口から測った。16px の5フォント×Normal/Lightの warm 10項目で、sofel/FT の自前サイクル数比の幾何平均は 2.2856 から 1.7768 へ下がった。cold face 10項目は 0.5594 から 0.5363 へ下がった。warm の10項目はどれも FreeType に対する2倍に届かず、cold face の試行版は10項目中6項目で3回の中央値が 0.50 以下、4項目では3回全てが 0.50 以下だった。

## 比較条件と正しさ

計測ホストは macOS 27.0 の arm64、rustc 1.100.1 だった。

両版の `bench/c/shim.c`、`bench/src/{ffi,main,variation,variation_deltas}.rs` は byte 一致した。5フォントの bytes、FreeType、HarfBuzz、bench shim の静的ライブラリも同じで、[入力 manifest](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-manifest.txt)と[追加2ファイル](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-manifest-extra.txt)に SHA-256 を保存した。FreeType は 2.15.0 で、`bft_require_v40` は TrueType interpreter version 40 の設定・読戻しが一致した場合だけ計測を始める。ビルドは `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline -j2 --release --manifest-path bench/Cargo.toml --target-dir target/adr0319-release` を各版で用いた。実行ファイルの SHA-256 は対照 `3eaf646a6d40a9b700a0c03e5f7f7a496e7298a82098c9b80f5b89372258cb70`、試行 `ee42cca52d12d38c0f43ec85395cb241f33fa5c707c3539d53da15eaa311ff7b` で、[試行ビルドログ](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-release-tags.log)は `sofel-outline` の再コンパイルを示す。

計時外の release `--native-verify` は5フォントの全7,749 glyph を Normal と Light で照合し、計15,498件全てで sofel と FreeType のロード成否、全点 xy、輪郭種別タグ、輪郭終点、advance が一致した。[対照](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-verify.err)と[試行](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-verify.err)の全出力は byte 一致した。生タグと他のフィールドも、初回の全件出力を[独立再集計](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-verify-initial-reclassified.tsv)して全件一致を確認した。初回の照合器だけは sofel 側のタグ高位フラグを正規化せず、Comfortaa の875件を偽差とした。初回ログと修正は[research](../research/2026-12-30-hb-ft-2x/README.md)に記録した。

計測した cold face の `'a'` または fallback glyph も、事前に bytes を読んだ後、sofel と FreeType の face を毎回新規作成し、16px を設定して最初の glyph をロードした。5フォント×2 target×3回の30組を対照・試行それぞれで直接照合し、全点 xy、生タグ、輪郭終点、advance が一致した。[対照テスト](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-cold-test-retry.log)と[試行テスト](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-cold-test.log)は各 1/1 通過し、30組の出力行は byte 一致した。同じ test-only 差分を root [ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md) にも適用した[テスト](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-cold-test.log)も 1/1 通過し、出力行が一致した。

root [ADR 0314](../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md) の production 差分と同じ `sofel-outline/src/lib.rs` に対して、[synthetic 2件](../research/2026-12-30-hb-ft-2x/raw/native-vertical-targeted-test.log)、[実フォントの `tt_hint` 12件](../research/2026-12-30-hb-ft-2x/raw/native-vertical-tt-hint-test.log)、[lib 77件](../research/2026-12-30-hb-ft-2x/raw/native-vertical-lib-test.log)も通過している。共通ベンチの比較器テストは[対照](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-test-tags.log)と[試行](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-test-tags.log)で各 1/1 通過した。

## 方法

`SOFEL_PAIRED_MS=150` で対照→試行、試行→対照、対照→試行の3組を採り、各プロセスは25項目を記録した。各項目の sofel/FT 比をプロセス内で求め、その3回の中央値を項目値とし、10項目の幾何平均を集計した。試行/対照の比はそれぞれの自前計測値の3回の中央値を割り、項目間で幾何平均を取った。warm は読み込み済み bytes と保持済み face の全 glyph、cold face は読み込み済み bytes から毎回新規 face・size・最初の glyph を含む。既存の `first load` は保持済み `Font` と instance、新規 `Outlines`、再利用 `Scratch` であり、FT の新規 face とは比較しない。[集計スクリプト](../research/2026-12-30-hb-ft-2x/summarize-native-ft-reference.py)、[集計出力](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-summary.tsv)、[対照第1組](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-1.tsv)、[試行第1組](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-1.tsv)を保存し、同じディレクトリの第2、第3組も対象とした。

| 範囲 | 項目数 | 指標 | 対照/FT | 試行/FT | 試行/対照 |
| --- | ---: | --- | ---: | ---: | ---: |
| warm | 10 | ns | 2.2401 | 1.7784 | 0.7836 |
| warm | 10 | cycles | 2.2856 | 1.7768 | 0.7851 |
| warm | 10 | instructions | 2.4562 | 1.9579 | 0.7991 |
| cold face | 10 | ns | 0.5595 | 0.5361 | 0.9395 |
| cold face | 10 | cycles | 0.5594 | 0.5363 | 0.9577 |
| cold face | 10 | instructions | 0.6180 | 0.5988 | 0.9678 |
| 既存 first load | 5 | cycles | — | — | 0.9475 |

## 項目別の自前サイクル数/FT サイクル数

| フォント | target | warm 対照 | warm 試行 | cold 対照 | cold 試行 | cold 試行の3回範囲 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | normal | 2.2766 | 1.7208 | 0.3736 | 0.3501 | 0.3451～0.3554 |
| Roboto-Regular | light | 2.2793 | 1.7070 | 0.3686 | 0.3503 | 0.3404～0.3541 |
| Comfortaa-Regular-new | normal | 1.6092 | 1.5911 | 1.3239 | 1.3142 | 1.3037～1.3351 |
| Comfortaa-Regular-new | light | 1.5845 | 1.5460 | 1.3179 | 1.3209 | 1.2928～1.3239 |
| NotoNastaliqUrdu-Regular | normal | 2.3438 | 1.9685 | 0.3805 | 0.3761 | 0.3761～0.3781 |
| NotoNastaliqUrdu-Regular | light | 2.3312 | 1.9700 | 0.3775 | 0.3734 | 0.3676～0.3781 |
| RobotoFlex-Variable | normal | 2.5477 | 1.7835 | 0.5355 | 0.5130 | 0.5088～0.5189 |
| RobotoFlex-Variable | light | 2.5273 | 1.7695 | 0.5371 | 0.5141 | 0.5128～0.5148 |
| SourceSerifVariable-Roman | normal | 2.8902 | 1.8838 | 0.5525 | 0.4993 | 0.4965～0.5062 |
| SourceSerifVariable-Roman | light | 2.8916 | 1.8826 | 0.5473 | 0.4995 | 0.4986～0.5054 |

SourceSerifVariable-Roman の cold は Normal/Light とも中央値で 0.50 以下だったが、第3組はそれぞれ 0.5062、0.5054 だった。全3組で 0.50 以下だったのは Roboto と NotoNastaliqUrdu の Normal/Light 計4項目である。warm は全10項目が 0.50 を超えた。

## メモリと CPU プロファイル

権限付き `/usr/bin/time -l` の `--once --filter 'native hint'` は両版 exit 0、標準出力 byte 一致だった。最大RSSは[対照](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-once.err) 135,151,616 B、[試行](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-trial-once.err) 135,397,376 B で、差は +245,760 B だった。これは各1プロセスの観測値である。

macOS `sample` を各4秒、Roboto と Comfortaa の両版で各1回採った。Roboto の対照は2,232標本で、`load_composite` の枝が876標本、そこで `ft_v_advance_before_gvar_cached` の枝が見えた。試行は2,065標本で、`load_composite` の枝は768標本、同関数はこの枝の最初の出現で1標本だった。Comfortaa の対照は2,987標本、試行は3,155標本で、`load_composite` の枝はそれぞれ1,931、1,963標本だった。枝ごとの標本数は処理時間の直接の比ではない。[Roboto 対照](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-roboto-base-profile.txt)、[Roboto 試行](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-roboto-trial-profile.txt)、[Comfortaa 対照](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-comfortaa-base-profile.txt)、[Comfortaa 試行](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-comfortaa-trial-profile.txt)と[profile 実行ログ](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-profile-escalated.log)を保存した。

## 外部負荷と限界

3組の実行直前の `uptime` 1分 load average は 632.93～645.66、権限付き profile の4本は 653.12～671.33 だった。[負荷ログ](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-host-load.log)と[profile 負荷ログ](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-profile-host-load.log)に残した。高負荷は壁時計の ns に影響し得るため、cycles、instructions と各組の範囲を併記した。2倍判定は同等出力を確認した項目だけに限り、今回の warm 全10項目では達成していない。cold の4項目の達成も、この5フォントと1 glyph の準備込み境界での結果である。

## 再現

`sh docs/research/2026-12-30-hb-ft-2x/run-native-ft-reference.sh` は SHA manifest、全 glyph 照合、3交互ペアを順に実行する。`sh docs/research/2026-12-30-hb-ft-2x/run-native-ft-reference-profile.sh` は `SOFEL_ONLY=1` の Roboto/Comfortaa を4秒ずつ `sample` する。最初の sandbox 内 `sample` は権限不足で exit 255、sandbox 内 `/usr/bin/time -l` も `sysctl kern.clockrate` に失敗して exit 1 だった。[sample 失敗](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-profile.log)と[time 失敗](../research/2026-12-30-hb-ft-2x/raw/native-ft-reference-base-once-sandbox-failed.err)を残し、権限付き再実行で成功した。cold の[直接照合差分](../research/2026-12-30-hb-ft-2x/native-ft-cold-verify-test.patch)はベンチ実行体を変えない test-only ファイルである。
