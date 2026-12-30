# Native simple glyf の flag run 復号試行

2026-12-30 に [root ADR 0350](../adr/0350-experiment-native-simple-glyf-bulk-points.md) の隔離試行を測った。対照は [root ADR 0320 の固定版](2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)である。bench の共通5ファイルと固定 FreeType/HarfBuzz/shim ライブラリを `cmp` で一致確認し、試行だけを `CARGO_INCREMENTAL=0 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/adr0350-release` で再ビルドした（5分56秒、exit 0）。この初回試行ビルドには対照のfat LTO・codegen-units=1・debug=1を指定していなかった。以下の数値とprofileは条件不一致の予備測定として保持し、同一条件の再測前には採否へ使わない。[binaryとCライブラリのSHA-256](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-binaries.sha256)、[差分](../research/2026-12-30-hb-ft-2x/native-bulk-glyf-trial.patch)、[ビルドログ](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-release.log)を記録した。

FreeType v40、固定5フォント、16px Normal/Lightの15,498 glyphについて、試行の点座標・生タグ・輪郭終点・advance・成否を確認し、対照の全行と`cmp`でbyte一致した。fresh faceの最初のglyphを3回ずつ検査したcold 30組も、対照の`COLD_VERIFY`行と`diff -u`で一致した。[全件出力](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-trial-verify.out)、[全件結果](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-trial-verify.err)、[cold結果](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-cold-test.log)。

`SOFEL_PAIRED_MS=150`、`--filter 'native hint'`で対照→試行、試行→対照、対照→試行の3組を直列に測った。各プロセス25項目はwarm10、fresh faceのcold10、first load5である。[再実行スクリプト](../research/2026-12-30-hb-ft-2x/run-native-bulk-glyf.sh)と[個別の集計](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-summary.tsv)を保存した。

| 項目 | 対照に対する自前cycles比、3組 | 自前instructions比、3組 | 試行のFT cycles比、3組 |
| --- | --- | --- | --- |
| warm 10 | 1.0160 / 1.0281 / 1.0504 | 1.0394 / 1.0394 / 1.0405 | 1.1585 / 1.1553 / 1.1830 |
| cold 10 | 1.3223 / 1.2959 / 1.2992 | 1.2127 / 1.2115 / 1.2140 | 0.6301 / 0.5976 / 0.6260 |
| first load 5 | 1.2481 / 1.3610 / 1.3682 | 1.2282 / 1.2309 / 1.2331 | 対象外 |

いずれも自前の命令数とcyclesが増えた。warmのFT比も2倍目標の0.5を超える。計時のhost load averageは開始時420前後で高く、elapsed比には揺れがある。cyclesとinstructionsの3組は同方向だが、ビルド条件が一致しないため採否を保留する。[host loadとUTC時刻](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-host-load.log)を保存した。

RobotoとComfortaaのwarm Normalは対照・試行それぞれ4秒ずつ`sample`で採った。Roboto試行の主スレッド3,254標本中、`load_simple`配下に`for_each_point_run` 812標本が現れ、そのうち少なくとも435標本が`delta`へ入った。Comfortaaは両版ともTT VM内の大きなstackが残った。標本数は速度比として使わない。[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-roboto-base-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-roboto-trial-profile.txt)、[Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-comfortaa-base-profile.txt)、[Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-comfortaa-trial-profile.txt)を保存した。対象経路を通ったglyph数は未計測である。

## 同じcodegen条件での再測

旧binaryを隔離内の`target/adr0350-no-lto-sofel-bench`へ退避し、試行を`CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/adr0350-release`で再ビルドした（17分38秒、exit 0）。sofel-bench、sofel-outline、sofel-readのfingerprint `profile` hashは固定対照と3種とも一致した。初回binaryの3種は一致していなかった。[両ビルドのコマンドとprofile hash](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-codegen-manifest.txt)、[3つのbinary SHA-256](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-codegen-binaries.sha256)、[補正ビルドログ](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-release-fat.log)。補正binaryの15,498行も`cmp`で対照とbyte一致した。[補正出力](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-verify.out)。cold30のdebug検査は初回と同じproduction sourceで通過済みである。

[補正計時スクリプト](../research/2026-12-30-hb-ft-2x/run-native-bulk-glyf-fat.sh)は旧TSVを上書きせず、同じ25項目を3交互組で採った。[補正の全数値](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-summary.tsv)を保存した。

| 項目 | 自前cycles 試行/対照、3組 | 自前instructions 試行/対照、3組 | 試行/FT cycles、3組 |
| --- | --- | --- | --- |
| warm 10 | 0.8918 / 0.8964 / 0.8980 | 0.8848 / 0.8845 / 0.8848 | 1.0047 / 1.0191 / 1.0045 |
| cold 10 | 0.9652 / 0.9843 / 0.9834 | 0.9809 / 0.9838 / 0.9816 | 0.4731 / 0.4717 / 0.4687 |
| first load 5 | 0.9741 / 0.9629 / 0.9868 | 0.9682 / 0.9697 / 0.9703 | 対象外 |

同じcodegen条件では3経路とも自前cyclesとinstructionsが改善した。warmの対FT比は約1.00で、単独では2倍目標に届かない。計時はUTC 12:10:48～12:12:13、load averageは約436～452だった。[時刻と負荷](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-host-load.log)。初回の相反する数値はcodegen条件不一致の失敗として保持する。

補正binaryのRoboto/Comfortaa warm Normalを前後各4秒`sample`した。Roboto対照の主スレッド3,299標本には`Points::next`を含む`load_simple`のstackがあり、補正試行の1,715標本には`for_each_point_run`を含むstackが現れた。Comfortaaは対照3,037、試行3,111標本で、TT VMを使う経路が残る。標本数を速度比には使わない。[補正Roboto対照](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-roboto-base-profile.txt)、[補正Roboto試行](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-roboto-trial-profile.txt)、[補正Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-comfortaa-base-profile.txt)、[補正Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/native-bulk-glyf-fat-comfortaa-trial-profile.txt)を保存した。
