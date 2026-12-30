# AAT 拡張状態表の行検証をまとめる試行

## 固定条件と出力

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で[root ADR 0353](../adr/0353-experiment-aat-extended-state-row-admission.md)を測った。対照は[root ADR 0351 の新規作業領域からの結合経路](2026-12-30-hb-ft-2x-cold-integrated-replay.md)の固定binaryである。試行は`crates/sofel-shape/src/aat.rs`の`StateTable::from_kind`における拡張状態表の事前検証だけを変更し、1行の境界を一度検査した後、各セルの定幅エントリ全体と次状態を読む。Contextualの場合だけ置換番号の上限も求める。legacy `mort`、実行時の`entry`、クラスタと`max_ops`は変更していない。[source差分](../research/2026-12-30-hb-ft-2x/aat-state-row-trial.patch)と[manifest](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-manifest.txt)を保存した。

旧cell検証と新row検証を比較するunit testは、実装前に新helper未定義でexit101となり、実装後1/1を通過した。幅4/6/8、切断した行とエントリ、前後の次状態、`0xffff`を含む置換番号、重なった状態・エントリ範囲を検査した。`cargo test --offline -j2 -p sofel-shape`は223/223、`cargo fmt --check -p sofel-shape`はexit0だった。[red](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-targeted-red.log)、[短いtest](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-targeted-test.log)、[shape全test](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-tests.log)を保存した。

試行の初回release buildはexit0だったが、Cargo fingerprintのprofile hashが対照と異なったため、このbinaryは照合・計時に使わなかった。fat LTO、1 codegen unit、debug level 1、`face-layout-cache` featureを明示した再ビルドはexit0となり、`sofel-shape`とresearch benchを再コンパイルした。再ビルド後のshape profile hashは対照・試行とも`420634221189746966`、benchはともに`17580341551019179601`である。対照binary SHA-256は`6bb4905bfa72b6e1b474fb6f0bc984fe02784159b7ed125c5897c763139ee49a`、試行は`2d4ef4a038a30d811b50d6d34fb1cf09a6bd8e8132546ac10c87517c0d5e13e8`。[初回build](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-release-build.log)、[同条件build](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-release-build-fat.log)、[profile hash](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-cargo-profiles.txt)を保存した。

計時外の`SOFEL_0346_VERIFY_ONLY=1`で固定100、1,000、10,000字の5/40/440行を照合した。両版の12件の`equal=true`と全13行の標準出力はbyte一致し、位置・shape・全画素の差は0だった。続く性能計時の各processでも同じ照合行を確認した。[照合コマンド](../research/2026-12-30-hb-ft-2x/verify-aat-state-row.zsh)、[対照](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-base-verify.out)、[試行](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-trial-verify.out)を保存した。

## 性能

`SOFEL_0351_FRESH=1`で毎ラウンド新規face・plan・描画作業領域を作るfreshと、同じprocess内で保持するwarmを分け、両モードとも対照→試行、試行→対照、対照→試行の3組を直列に採った。各サイズ・各processで12ラウンドの自前/HB+FT比と自前のcycles・instructions・nsを集計し、表は3組の中央値である。計時時の1分load averageはfresh 400.31～412.46、warm 408.78～482.88で、別の短い計時が併走し得た。nsはこの負荷の影響を受ける。[計時コマンド](../research/2026-12-30-hb-ft-2x/paired-aat-state-row.zsh)、[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-host-load.log)、[全ラウンド集計](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-summary.tsv)と12processの生出力を保存した。

| モード | 文字数 | 自前cycles 試行/対照 | 自前instructions 試行/対照 | cycles 対照/HB+FT | cycles 試行/HB+FT | 試行で0.50以下のround |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| fresh | 100 | 0.9870 | 0.7807 | 0.8434 | 0.7278 | 0/36 |
| fresh | 1,000 | 0.8363 | 0.8583 | 0.7495 | 0.6567 | 1/36 |
| fresh | 10,000 | 0.9126 | 0.8569 | 0.7331 | 0.6702 | 0/36 |
| warm | 100 | 1.0649 | 1.0020 | 0.3604 | 0.3717 | 34/36 |
| warm | 1,000 | 0.9959 | 1.0008 | 0.4393 | 0.4373 | 30/36 |
| warm | 10,000 | 1.0060 | 1.0009 | 0.4778 | 0.4802 | 31/36 |

freshの自前cyclesは1,000字で16.37%、10,000字で8.74%減ったが、対HB+FT比はどちらも0.50を超える。warmの自前cyclesは1,000字でほぼ同じ、10,000字で0.60%増え、100字では6.49%増えた。したがってこの変更単独ではcoldの2倍目標に達せず、warmの一部を後退させる。freshの命令数低下がcyclesと一致しない100字や、nsとcyclesの向きが違う条件があるため、外部負荷のもとでの細部の寄与を断定しない。

## CPU profile

同じ固定binaryのfresh 1,000字と10,000字について、対照・試行を標準QoSで各4秒ずつ直列に`sample`した。1,000字の対照では`StateTable::from_kind`の枝に206標本があり、その下に`StateTable::entry`の枝があった。試行の同じ枝は24標本で、`entry`を呼ぶ事前検証の枝はなくなった。10,000字でも対照224標本とその下の`entry`に対し、試行80標本だった。全main thread標本数と負荷が異なるため、この標本数を性能比とは扱わない。行検証の局所コスト低下を示す観測として、上のcycles計時と併せて判断する。[profileコマンド](../research/2026-12-30-hb-ft-2x/profile-aat-state-row.zsh)、[時刻・負荷](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-profile-host-load.log)、[1,000字対照](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-1000-base-profile.txt)、[1,000字試行](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-1000-trial-profile.txt)、[10,000字対照](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-10000-base-profile.txt)、[10,000字試行](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-10000-trial-profile.txt)を保存した。

## 計測中の失敗

最初の計時スクリプトはwarmにも`batch=1`を要求し、warm第1組の対照を採った後にexit1で止まった。実際のwarmはサイズごとにbatch=32/8/2で、対照の72行の出力と照合は正常だった。guardを修正し、fresh6processとwarm対照1processの生値を再利用して残るwarm5processを採り、再実行はexit0だった。[初回ログ](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-paired-run-initial.log)と[再実行ログ](../research/2026-12-30-hb-ft-2x/raw/aat-state-row-paired-run-retry.log)を保存した。
