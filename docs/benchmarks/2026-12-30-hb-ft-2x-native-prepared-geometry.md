# Native の命令なし単純 glyf の復号済み輪郭を保持する試行

2026-12-30 に [root ADR 0354](../adr/0354-experiment-native-prepared-simple-geometry.md) の隔離版を固定[root ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md)と比較した。試行だけ `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/adr0354-release` でビルドした（9分59秒、exit 0）。対照と試行のsofel-bench・sofel-outline・sofel-readのfingerprint `profile` hashは3種すべて一致した。[設定とhash](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-codegen-manifest.txt)、[binary SHA-256](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-binaries.sha256)、[差分](../research/2026-12-30-hb-ft-2x/native-prepared-geometry-trial.patch)を保存した。

FreeType v40の固定5フォント、16px Normal/Light、15,498 glyphの点座標・生タグ・輪郭終点・advance・成否が一致し、対照出力とも`cmp`で全行byte一致した。新規faceから最初のglyphを3回読むcold30組も対照の`COLD_VERIFY`と`diff -u`で一致した。[全行結果](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-trial-verify.err)、[cold結果](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-cold-test.log)。cacheの衝突・上限・Clone/Syncの合成テスト3/3と既存outlineの1+12+1検査が成功した。[短い検査](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-short-tests.log)。

`SOFEL_PAIRED_MS=150`、固定25項目を対照→試行、試行→対照、対照→試行の3組で測った。warm10は同じ`Outlines`を反復し、cold face10は読み込み済みbytesからface/sizeを作り直し、first load5は保持済みFont/ScratchからOutlinesを新設する。[実行スクリプト](../research/2026-12-30-hb-ft-2x/run-native-prepared-geometry.sh)、[全組の集計](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-summary.tsv)。

| 経路 | 自前cycles 試行/対照、3組 | 自前instructions 試行/対照、3組 | 試行/FT cycles、3組 |
| --- | --- | --- | --- |
| warm 10 | 0.5122 / 0.5188 / 0.5068 | 0.5146 / 0.5144 / 0.5140 | 0.5762 / 0.5856 / 0.5860 |
| cold face 10 | 1.2079 / 1.2446 / 1.1568 | 1.1444 / 1.1503 / 1.1472 | 0.5805 / 0.5921 / 0.5710 |
| first load 5 | 1.2884 / 1.2876 / 1.2375 | 1.2166 / 1.2200 / 1.2201 | 対象外 |

warmの復号費は大きく減ったが、固定5フォントの対FT幾何平均は0.50に届かない。coldとfirst loadでは自前のcyclesが増えた。計時はUTC 11:54:29～11:56:37に0350のfat LTO再ビルドと重なり、load averageは約458～467だったため、elapsedの揺れを速度判断に使わない。cyclesとinstructionsの3組は各経路で同じ方向を示した。[UTCと負荷](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-host-load.log)。現形をcoldを含む既定経路として採用する判定は保留する。

warm Normal/Light×3のフォント別の試行/FT cycles比はRoboto 0.6499、Comfortaa 1.5962、NotoNastaliqUrdu 0.3855、RobotoFlex 0.4367、SourceSerifVariable 0.3843だった。[フォント別のwarm・cold・first load集計](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-font-summary.tsv)。非計時の2巡目に残ったcacheキーの数は順に1008/3359、0/879、713/1133、421/947、549/1431で、保持量は307,788/0/347,824/128,008/256,411Bだった。[cache診断](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-short-tests.log)。独立したSFNT parserの分類では、Robotoの命令なし単純glyph 1,915件から907件が1024-slotの衝突で拒否され、NotoNastaliqUrduでは4件が4KiB上限、34件が衝突で拒否された。admittedの5フォント値はcache診断と一致した。[分類スクリプト](../research/2026-12-30-hb-ft-2x/native-prepared-geometry-admission.py)、[出力](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-admission.txt)。2巡目のlookup hit見込みは直接の分岐内計数ではない。

RobotoとComfortaaのwarm Normalについて前後を各4秒`sample`で採った。Roboto対照の主スレッド3,372標本では`load_simple`の復号が上位にあり、試行の2,231標本ではその残余とcached点のコピーが見える。Comfortaaはcache対象0件で、両版ともTT VMの費用が支配的だった。標本数を速度比には用いない。[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-roboto-base-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-roboto-trial-profile.txt)、[Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-comfortaa-base-profile.txt)、[Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/native-prepared-geometry-comfortaa-trial-profile.txt)を保存した。
