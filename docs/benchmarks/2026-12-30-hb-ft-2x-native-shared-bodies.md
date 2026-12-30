# 公開済み TrueType 関数の番号引きを密度で選ぶ試行

## 比較条件と出力

2026-12-30 に Apple M1 Max、macOS 27.0、arm64、rustc 1.100.1 で [root ADR 0343](../adr/0343-experiment-truetype-published-body-index.md) を測った。対照は [root ADR 0320 の固定版](2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)、試行は公開済み FDEF/IDEF の番号引きだけを `SharedBodies` に変えた版である。共通 benchmark 5ファイル、固定5フォント、FreeType/HarfBuzz/shim の静的ライブラリは両版で SHA-256 が一致した。[入力 manifest](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-manifest.txt)、[実装差分](../research/2026-12-30-hb-ft-2x/native-shared-bodies-trial.patch)、[試行版の release ビルドログ](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-release.log)を保存した。対照の binary SHA-256 は `d813f206972e77c5bdd6dc0ab85bc3d73d233f419a24896d9267f7b1a6c3ec4a`、試行は `8002dd840fb372b4205b13bff9369b24e638e14ba9a9dc302a248ece4952e8e6` で、試行では `sofel-outline` を再コンパイルした。

計時外の `--native-verify` は FreeType 2.15.0 の TrueType interpreter v40 で固定5フォントの7,749 glyph × Normal/Light、合計15,498件を両版とも完全照合した。点座標、生タグ、輪郭終点、advance、成否が一致し、両版の照合出力も byte 一致した。新規 face・size から最初の glyph を読む cold face の30組も FreeType と各フィールドが一致し、対照の既存ログと試行ログの `COLD_VERIFY` 31行が同じだった。[対照の全件照合](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-base-verify.err)、[試行の全件照合](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-trial-verify.err)、[cold face照合](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-cold-test.log)を保存した。

## 計測

`SOFEL_PAIRED_MS=150` と `--filter 'native hint'` で対照→試行、試行→対照、対照→試行の3組を直列に採った。各プロセスは25項目で、warm・cold faceのNormal/Light各10項目と、保持した Font/instance・Scratch から新規 Outlines を作る first load 5項目である。cold face は読み込み済みの bytes から新規 face と size を設定する。各項目の3プロセス中央値から自前/FreeType と試行/対照の比を求め、条件間の幾何平均を示す。実行中の1分 load average は323.95～328.00で、別試行の短いビルドとの併走可能性がある。壁時計時間はこの負荷の影響を受けるため、cyclesとinstructionsも記録した。[計時コマンド](../research/2026-12-30-hb-ft-2x/run-native-shared-bodies.sh)、[時刻と負荷](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-host-load.log)、[集計](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-summary.tsv)と各プロセスのTSVを残した。

| 経路 | 条件数 | 試行/対照 cycles | 試行/対照 instructions | 対照/FT cycles | 試行/FT cycles |
| --- | ---: | ---: | ---: | ---: | ---: |
| warm、Normal・Light | 10 | 0.9939 | 0.9942 | 1.1329 | 1.1266 |
| cold face、Normal・Light | 10 | 1.0292 | 1.0152 | 0.4852 | 0.4960 |
| first load | 5 | 1.0319 | 1.0189 | 対象なし | 対象なし |

warm cycles の全体差は0.61%改善に留まり、Comfortaa Normal は1.0092、Light は0.9138だった。cold face は2.92%後退し、Comfortaa Normal/Light はそれぞれ1.1131/1.0950だった。FT比が0.50以下の項目はwarmで0/10、cold faceで対照・試行とも中央値8/10、試行の3回すべてで8/10だった。wall-clock ns の試行/対照はwarm 0.9612、cold 1.0119、first load 0.9916である。coldの後退とwarmの小さい全体差から、この単独変更は採用を見送る。

別の `--once --filter 'native hint'` に `/usr/bin/time -l` を適用した最大RSSは、対照135,200,768 B、試行128,565,248 Bで、単発の試行が6,635,520 B（4.91%）少なかった。これは3組の中央値ではない。初回は sandbox の `sysctl kern.clockrate: Operation not permitted` により両版とも `time` がexit1となり、権限付き再実行で両版exit0になった。成功した実行の標準出力は両版0行、`time` の統計を除く標準エラーはbyte一致した。[対照](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-base-once-retry.err)、[試行](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-trial-once-retry.err)、[初回失敗](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-base-once.err)を保存した。

## 公開番号と CPU プロファイル

release 計時binaryのビルド後、`#[cfg(test)]` のみの[別差分](../research/2026-12-30-hb-ft-2x/native-shared-bodies-id-diagnostic.patch)を加えたdebug unit testで、固定5フォントの16px Normal/Lightを準備して公開済み番号を列挙した。Comfortaa だけが FDEF 0～139の140件を公開し、番号表 `Indexed` を使った。他4フォントの公開 FDEF と全5フォントの公開 IDEF は0件だった。[診断ログ](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-ids.log)に残した。Comfortaa coldの後退は番号表の構築費用と整合するが、因果は未分離である。

RobotoとComfortaaのwarm Normalで、対照・試行をそれぞれ4秒ずつ標準QoSの `sample` で採った。Comfortaaの `State::execute_frame` の主要stackは対照・試行とも1,733標本で、lookupがinline化されるため番号検索の標本だけを抽出できない。Robotoは公開FDEFが0件なので、この変更の直接効果を測る経路ではない。sampleの総標本数はRoboto対照3,349/試行2,437、Comfortaa対照3,311/試行3,358であり、これらを速度比には使わない。通常権限の `sample` は最初のPIDで拒否され、対象プロセスを止めた後に権限付きで4本を採った。[Roboto対照](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-roboto-base-profile.txt)、[Roboto試行](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-roboto-trial-profile.txt)、[Comfortaa対照](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-comfortaa-base-profile.txt)、[Comfortaa試行](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-comfortaa-trial-profile.txt)を保存した。

## 検査中の失敗

合成テストは実装前に未定義の型でexit101、実装後は2/2、既存 `tt_hint` unit testは50/50、実フォントのintegration testは12/12を通過した。診断用のdebug unit testは初回に `no_std` moduleへ `eprintln` をimportせずcompile errorでexit101となり、修正後1/1を通過した。[red](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-targeted-red.log)、[合成テスト](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-targeted-test.log)、[VMテスト](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-tt-hint-test.log)、[実フォント](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-real-font-test.log)、[診断初回](../research/2026-12-30-hb-ft-2x/raw/native-shared-bodies-ids-initial.log)を保存した。
