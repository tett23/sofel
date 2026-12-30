# gvar tuple header 検証ループ試行

初回の性能値には対照・試行の Cargo release profile 不一致が含まれた。以下の初回記録を残し、採否には後段の「LTO一致再計測」を用いる。

[root ADR 0344](../../adr/0344-experiment-gvar-tuple-header-validation.md) を proposed で先に起案した。root [ADR 0340](../../adr/0340-experiment-gvar-ft-integer-delta-product.md) の変更なし対照と同じ production source `.worktrees/hb-ft-2x-gvar` を隔離し、0340 の bench `gvar_ft_delta_verify.rs` だけを追加した。`diff -qr` で0340試行隔離との crates 差は `sofel-font/src/var/gvar.rs` の0340整数積だけ、`sofel-read/src/gvar.rs` は `cmp` 同一だった。[試行差分](gvar-header-scan-trial.patch)は `sofel-read/src/gvar.rs` の検証ループと旧ループとの差分テストのみで、`patch -p1 --dry-run` は成功した。

短いテストは `cargo test --offline --manifest-path crates/sofel-read/Cargo.toml --lib --test gvar -j2` で lib 10 passed、gvar 6 passed、いずれも0 failedだった。[ログ](raw/gvar-header-scan-read-test.log)へ保存した。差分テストは count 0/1/2/4095、axes 0/1/3/65535、shared points、四種のindex bit、header/data境界・切り詰めの Option 有無と成功時の公開tupleを旧ループと比較した。

試行だけの `cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/gvar --bins` は7分11秒で成功した。[ビルドログ](raw/gvar-header-scan-build.log)と[時刻](raw/gvar-header-scan-build-times.log)を保存した。`target/gvar/release/gvar_ft_delta_verify target/testdata` の出力28,536行を、0340変更なし対照が保存した `/private/tmp/sofel-0340-verify.9owqOS/control.out` と `cmp` し、差0だった。[試行出力](raw/gvar-header-scan-verify.out)を保存した。

[計時入口](run-gvar-header-scan.zsh)で固定6項目を対照・試行交互に各3プロセス測り、各TSVは6行だった。`--once` のstderrも前後一致した。[時刻](raw/gvar-header-scan-measure-times.log)は10:56:47–10:56:59 UTCで、[負荷](raw/gvar-header-scan-load.log)の1分値は368.83→366.22、0346計時との重複可能性がある。[集計](raw/gvar-header-scan-summary.tsv)のFT適合4条件で自前cyclesの試行/対照幾何平均は1.03156、instructionsは1.11758と後退した。Roboto Flex 48pxのFT比は2.2134→2.2882で、2倍の目標には届かない。

親が同じRoboto Flex 48px条件を前後4秒ずつCPU sampleし、[対照](raw/gvar-header-scan-control-profile.txt)、[試行](raw/gvar-header-scan-trial-profile.txt)と各 `.sample.log` を保存した。主スレッドは3,243→2,925標本、flat topの`GlyphVariationData::from_offsets`は712→634標本、割合は約22.0%→21.7%で、標本数から速度比は出さない。検証ループの短縮は出力を保ったが、全体のcyclesと命令数は増えた。[性能スナップショット](../../benchmarks/2026-12-30-hb-ft-2x-gvar-header-scan.md)に成功と後退を記録した。

## LTO一致再計測

初回の対照と試行では Cargo release `profile` fingerprint が一致しなかった。[初回条件監査](release-profile-audit.md)を受けて、production差分も共通bench/C参照も変えず、試行だけ `CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --target-dir target/gvar-lto-matched --bins` で再ビルドした。旧binaryと旧ログは上書きせず、新targetと `-lto-` rawを分けた。[ビルド時刻](raw/gvar-header-scan-lto-build-times.log)は12:01:25–12:14:29 UTC、13分04秒。[ビルドログ](raw/gvar-header-scan-lto-build.log)も保存した。

共通benchの `main.rs`、`paired.rs`、C shim、検証器は前後でSHA256一致。[Cargo fingerprint](raw/gvar-header-scan-lto-profile-fingerprints.tsv)の `profile` は bench `17580341551019179601`、outline `420634221189746966`、read `7251525214677999862` と前後同値で、C archiveのSHA256も `49c667c485bce5bb39da95261e43e3f397bae0a73c2a2f9b8f79e2d4d2c72c98` で一致した。新試行binaryのSHA256は `4020dfbf0df84fbcdaed2d4c323570df51c2c91b14af51a994591835a8409c63`。新検証器の出力28,536行は0340固定対照と旧0344試行の両方に `cmp -s` 終了コード0で、[照合ログ](raw/gvar-header-scan-lto-exact.log)と[新全出力](raw/gvar-header-scan-lto-verify.out)を保存した。

[固定6項目の実行スクリプト](run-gvar-header-scan-lto.zsh)で、対照・試行を3組交互に測った。各TSVは6行、`--once` のstderrは前後一致。12:15:19–12:15:34 UTC、[負荷ログ](raw/gvar-header-scan-lto-load.log)の1分平均は452–453だった。[新集計](raw/gvar-header-scan-lto-summary.tsv)ではFT適合4条件の自前cycles試行/対照幾何平均1.001292、instructions0.993394。Roboto Flex 48pxの対FT cycle比は対照2.186610、試行2.201079で、2倍には届かない。初回のcycles1.03156、instructions1.11758という後退は同じrelease profileでは再現せず、改善も確認できなかった。AdobeVFPrototypeの2条件はFT適合の集約に混ぜず、新集計の6行に残した。[新スナップショット](../../benchmarks/2026-12-30-hb-ft-2x-gvar-header-scan-lto.md)を作成した。

親が[対照](raw/gvar-header-scan-lto-control-profile.txt)と[試行](raw/gvar-header-scan-lto-trial-profile.txt)を各4秒・1 msでCPU sampleした。入口は `SOFEL_ONLY=1 SOFEL_SHARD=1/3 SOFEL_PAIRED_MS=20000 --filter 'outline 48px wght=500'` で、同条件の短い[scope確認TSV](raw/gvar-header-scan-lto-profile-scope.tsv)は RobotoFlex-Variable 48px の1行だけだった。sampleの主スレッドは対照3,186、試行1,520標本。flat top の `GlyphVariationData::from_offsets` は690、356標本で、約21.7%、23.4%。標本総数が異なるため絶対数を速度差とは読まず、3組のcycles/instructionsを採否に使う。旧profileは別設定の参考として保持した。
