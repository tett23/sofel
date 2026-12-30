# Native TrueType VM の確保済み operand stack と局所 top

## 固定条件と正しさ

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で[root ADR 0361](../adr/0361-experiment-native-operand-stack-fixed-slots.md)を試した。対照は[root ADR 0320](../adr/0320-experiment-native-hint-empty-glyph-zone.md)の固定binary、試行は`crates/sofel-outline/src/tt_hint.rs`のoperand stackだけを変更した隔離版である。`e2fb3230`の先行試作にあるframe・命令予算の変更は取り込まなかった。[試行差分](../research/2026-12-30-hb-ft-2x/native-stack-slots-trial.patch)は固定0320版への`patch -p1 --dry-run`を通り、targetを除いたsource差分はこの1ファイルだけだった。

`cargo test --offline -j2 -p sofel-outline --lib tt_hint --target-dir target/short`は、初回の`[i64; 2]`と`ExactSizeIterator`の型不一致でexit101、修正後48/48、追加したslot再利用・論理長・underflow/overflowのtestを含め49/49でexit0だった。`cargo fmt --check -p sofel-outline`はexit0、`adr-guard links --ai`はfindings 0。[初回](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-short-initial.log)、[修正後](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-short-retry.log)、[最終](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-short-final.log)を保存した。

試行のみ`CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/adr0361-release`でビルドし、15分02秒、exit0だった。`sofel-outline`、`sofel-read`、`sofel-bench`のCargo profile hashは両版でそれぞれ`420634221189746966`、`7251525214677999862`、`17580341551019179601`と一致した。対照binary SHA-256は`d813f206972e77c5bdd6dc0ab85bc3d73d233f419a24896d9267f7b1a6c3ec4a`、試行は`42b2da48f7067211027718b7d921f7c2a624e4069f482d000681c3b3d9d93634`である。[build](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-release.log)、[fingerprint](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-codegen-manifest.txt)、[binary SHA](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-binaries.sha256)を保存した。

共通bench・C静的ライブラリ・固定5フォントのbytesは`cmp`で一致した。`--native-verify`はFreeType interpreter v40、FreeType 2.15.0を要求し、5フォント×Normal/Lightの10群、計15,498 glyphで点座標、生タグ、輪郭終点、advance、成否がFreeTypeと一致した。対照と試行の15,498行はbyte一致した。別の`SOFEL_REQUIRE_TESTDATA=1 cargo test --offline -j2 --manifest-path bench/Cargo.toml --test native_cold --target-dir target/short -- --nocapture`は1/1通過し、fresh face 5フォント×2 target×3回の30行が固定対照の記録とbyte一致した。[照合コマンド](../research/2026-12-30-hb-ft-2x/verify-native-stack-slots.sh)、[全出力](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-trial-verify.out)、[FT集計](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-trial-verify.err)、[cold30](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-cold-test.log)を保存した。

## 性能

`SOFEL_PAIRED_MS=150`の固定25項目を、対照→試行、試行→対照、対照→試行の3組で直列に測った。warmは保持済みface、cold faceは読込済みbytesから新規faceとsizeを作る経路であり、first loadは保持済みFont・ScratchからOutlinesを作り直す別経路である。対照と試行の各項目について3回の中央値を求め、項目ごとの比を幾何平均した。1分load averageは439.97～459.26で、root [ADR 0356](../adr/0356-experiment-cff1-subset-native-composition.md)の長い全項目計時が併走した。nsには外部負荷の影響がある。[実行コマンド](../research/2026-12-30-hb-ft-2x/paired-native-stack-slots.sh)、[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-host-load.log)、[集計](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-summary.tsv)と6processの生出力を保存した。

| 経路 | 項目数 | 自前cycles 試行/対照 | 自前instructions 試行/対照 | 自前ns 試行/対照 | 対照/FT cycles | 試行/FT cycles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| warm | 10 | 1.0077 | 1.0138 | 0.9928 | 1.1473 | 1.1438 |
| cold face | 10 | 1.0437 | 1.0425 | 1.0648 | 0.4884 | 0.5107 |
| first load | 5 | 1.0677 | 1.0592 | 1.0089 | 対象外 | 対象外 |

Comfortaaのwarm Normal/Lightの自前cycles比は1.0749/1.0026だった。cold faceの対FT cyclesが0.50以下の条件は対照と試行でともに8/10だが、幾何平均は0.4884から0.5107へ後退した。warmは10件中0件が2倍に達した。局所topを使う単独変更はwarm・cold face・first loadの自前cyclesとinstructionsをいずれも増やしたため、採用を見送る。wall-clockのwarm 0.9928倍はcycles・instructionsと向きが異なり、この負荷下では改善の根拠にしない。

## CPU profile

同じ固定binaryでRobotoとComfortaaの対照・試行を標準QoSで各4秒ずつ直列に`sample`した。Comfortaaのmain threadは対照3,137標本、試行3,140標本で、`State::execute_frame`の上位枝は1,606/1,709標本だった。対照の枝には`Vec::extend_trusted`、試行の枝には`Vec::resize`が現れた。Robotoのmain threadは3,195/2,396標本で母数が異なり、主な経路はVM以外にも広がる。これらの標本は再帰スタックと実行量を含むため、標本数から速度差や後退の原因を断定しない。3組のcycles・instructionsを採否の基準にした。[profileコマンド](../research/2026-12-30-hb-ft-2x/profile-native-stack-slots.sh)、[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-profile-host-load.log)、[Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-comfortaa-base-profile.txt)、[Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-comfortaa-trial-profile.txt)、[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-roboto-base-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/native-stack-slots-roboto-trial-profile.txt)を保存した。
