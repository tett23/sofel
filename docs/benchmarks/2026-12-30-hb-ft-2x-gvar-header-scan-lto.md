# gvar tuple header 検証の LTO 一致再計測

[root ADR 0344](../adr/0344-experiment-gvar-tuple-header-validation.md) の同じ production 差分を、旧対照の release profile に揃えて別 target へ再ビルドした。`CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/gvar-lto-matched --bins` は13分04秒で成功した。Cargo の bench/outline/read `profile` fingerprint とC参照archiveのSHA256は前後一致した。[照合値](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-profile-fingerprints.tsv)を保存した。

2フォント・3位置・2 scale のdraw/load出力28,536行は、固定対照および旧試行の双方と全バイト一致した。[照合ログ](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-exact.log)と[全出力](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-verify.out)を保存した。`--once` の固定6項目のstderrも前後一致した。3組の交互順序は対照→試行、試行→対照、対照→試行で、各プロセスのTSVは6行だった。2026-12-30 12:15:19–12:15:34 UTCのホスト負荷平均1分値は452–453である。

| FT適合条件 | 自前cycles 試行/対照 | instructions 試行/対照 | 対FT cycles 対照→試行 |
| --- | ---: | ---: | ---: |
| Roboto Flex unscaled | 1.003162 | 0.987357 | 2.217172→2.283254 |
| Roboto Flex 48px | 1.001782 | 0.987680 | 2.186610→2.201079 |
| Source Serif unscaled | 1.005033 | 0.999290 | 1.342754→1.347703 |
| Source Serif 48px | 0.995218 | 0.999319 | 1.282684→1.277989 |

4条件の自前cycles試行/対照の幾何平均は1.001292、instructionsは0.993394。旧ビルド条件不一致の[初回計測](2026-12-30-hb-ft-2x-gvar-header-scan.md)が示したcycles1.03156、instructions1.11758の後退は、同じrelease profileで再現しなかった。再計測では改善も確認できず、2倍は未達である。AdobeVFPrototypeの2条件はFT適合4条件の集約から外し、[全6条件の生値と集計](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-summary.tsv)に残した。

Roboto Flex 48px の自前経路を前後各4秒・1 msでCPU sampleした。[対照](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-control-profile.txt)の主スレッド3,186標本と[試行](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-trial-profile.txt)の1,520標本で、`GlyphVariationData::from_offsets` のflat topは690と356標本だった。割合は約21.7%と23.4%で、総標本数が異なるためこの絶対数から速度比は求めない。計時入口と同じfilter/shardの[scope確認](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-lto-profile-scope.tsv)は1行だけを選んだ。

コマンド、途中の不一致、出力、CPU sampleの採取範囲は[研究記録](../research/2026-12-30-hb-ft-2x/gvar-header-scan-trial.md)に残した。旧バイナリと旧ログは保持した。
