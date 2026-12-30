# HarfBuzz、FreeType、HarfBuzz+FreeType に対する 2 倍速の試行

## 概要

sofel の各比較項目について、同等の処理を HarfBuzz、FreeType、HarfBuzz+FreeType の半分以下の時間または CPU サイクル数で完了することを目標とする。
2026-12-29 の個別比較では fat LTO ビルドで 410 比較中 84 比較が 0.50 以下だった。
今回の再計測では `--once` が終了コード 0 で、387 項目に対する 410 比較のうち HB 比 54/253、FT 比 28/157 が 0.50 以下だった。
[再計測の生ログ](raw/baseline.tsv)を保存した。
公開 Object API を保ったサブセットでは、全出力を HB とバイト照合した 72 項目のうち 45 項目で、3 回ともサイクル数比が 0.50 以下だった。全 72 項目の幾何平均も 3 回とも 0.438～0.439 だった。固定 387 項目に複数の差分をまとめた測定では、自前サイクル数が直接ラスタ・autofit 適用済みの対照から 7.6% 減った。参照の半分以下を 3 回とも満たしたのは HB が 65/253、FT が 42/157 だった。

CFF1 の 3 フォントでは、unscaled と 48 ppem の全輪郭コマンド、48 ppem の画像位置・寸法・全画素を FT と照合した。両版で計 78,714 出力が一致し、短縮インタプリタの 9 条件すべてで 3 回とも FT に対してサイクル数比が 0.50 以下だった。ネイティブヒンティングの cold face では FT と一致した 10 項目のうち 8 項目が 3 回とも半分以下だった。保持済み face のネイティブロードは当初 FT 比約 1.13 で、root [ADR 0363](../../adr/0363-experiment-native-geometry-lazy-first-use.md) では 0.579～0.592 に縮まった。root [ADR 0363](../../adr/0363-experiment-native-geometry-lazy-first-use.md) の cold face は幾何平均 0.491～0.492 だった。

結合経路では、静的 glyf の描画前の輪郭を保持する試行で、固定 100、1,000、10,000 字のうち出力が一致した 5、40、440 行の warm 計測がいずれも、3 回とも HB+FT の半分以下のサイクル数だった。10,000 字の比は 0.446～0.470。静的 CFF1 と横書き kern format 0 を含む 5、48、543 行に広げた root [ADR 0360](../../adr/0360-experiment-expanded-mixed-retention-budget.md) でも、warm は全サイズで 3 回とも半分以下だった。10,000 字の比は 0.475～0.486 だった。cold と適用外の行を含む結合経路全体は未達である。

## 測定経路

```mermaid
flowchart LR
  I[同じ入力] --> S[sofel]
  I --> H[HarfBuzz]
  I --> F[FreeType]
  I --> HF[HarfBuzz で整形し FreeType で描画]
  S --> V[出力照合と性能比較]
  H --> V
  F --> V
  HF --> V
```

個別比較は `bench/src/paired.rs` で同じプロセス内の短いバッチを交互に実行し、CPU サイクル数を比較する。
結合比較は多様な文字の計測プログラムを使い、同じ入力で処理の範囲と出力が揃った項目の経過時間を比較する。
各項目の比は sofel の値を相手の値で割って求める。

## 引き継いだ試行

表には先行試行の記録に残る採否と値を示す。
生ログが残っていない値は再計測を要する。
各ブランチの変更は独立しており、組み合わせた効果は未計測である。

| 対象 | 改善が記録された案 | 不採用または未確認の案 |
| --- | --- | --- |
| アウトライン | 単純 glyf の一括復号、gvar の復号と適用、CFF 短縮解釈器 | CFF オペランドの分岐なし復号は Myanmar で HB 比 0.52 から 0.61 に悪化。SIMD 座標復号の元 TSV は空 |
| シェーピング | 無視グリフを飛ばすリンク、lookup の候補索引、ペア位置決めキャッシュ、Unicode プロパティの統合 | 隣接グリフ三つ組のキャッシュは Gulzar words で HB 比 1.03 から 1.63 に悪化。対応する再計測 TSV は空 |
| ラスタライズとヒンティング | 密な差分配列、区間と点の縮小、ネイティブヒンティングの呼び出しフレーム | 区間を i16 の配列にして自動ベクトル化を促す案では `link_segments` の標本が増加 |
| サブセット | 直列化、変更のないデータの一括コピー、少数グリフ向けの対応表 | 一括事前確保は root [ADR 0257](../../adr/0257-zero-alloc-subset-csr-dag-and-arena.md) I3 の 16 回の確保上限を超過。小さな初期確保へ変更 |
| カラー | 形式とレイヤーの索引、固定変換のテープ作成時評価、パレットの再利用を試行 | テープと固定変換の寄与は個別に未計測 |

試行の詳細は[アウトライン](prior/outline.md)、[シェーピング](prior/shape.md)、[ラスタライズ](prior/raster.md)、[サブセット](prior/subset.md)にある。
カラーは `poc/2x-color` の `0055a08e`、`a14d02da`、`9f38098b` と[生ログ](prior/color4.tsv)を参照する。

## 試行 1 — ローカル CPU に特化したコード生成

[root ADR 0368](../../adr/0368-experiment-native-codegen.md)（元の下書き番号は 0262） で、同じソースからビルドする二つのバイナリの間で `-C target-cpu=native` の有無だけを変え、性能と出力を比較する試行を起案した。
sofel と計測プログラムのソースは `poc/hb-ft-2x` の `675e3109` に固定する。
HarfBuzz は `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`、FreeType は `37515cf56ba3349656049edbed89ffc6f6466f2d` を使う。

基準の可変アウトラインの予備プロファイルでは、`gvar::apply_ft` が 612 標本、`GlyphVariationData::from_offsets` が 396 標本でトップに現れた。
この測定には先行試行の fat LTO バイナリを使った。
サンドボックス内の `sample` はプロセスを検査できなかったため、許可されたサンドボックス外実行で 3 秒間採取した。
[予備プロファイル](raw/baseline-outline-profile.txt)と[最初のエラー](raw/baseline-outline-profile.log)を保存した。

[予備ベンチマーク](../../benchmarks/2026-12-30-hb-ft-2x-focused-baseline.md)では、RobotoFlex の可変アウトラインが FT 比 2.14、HB 比 2.67 だった。
個別比較 19 項目の 3 回の計測で、CPU 特化ビルドの対照比はサイクル数の幾何平均で 1.0065、命令数で 1.0001 だった。
0.50 以下の個別比較は、両ビルドとも HB 比 0/8、FT 比 0/14 だった。
[個別比較の計測記録](../../benchmarks/2026-12-30-hb-ft-2x-native-codegen-paired.md)に前後のプロファイルも含む。

結合経路の元のベンチマークは、100,000 種の異なる文字を求めた箇所で停止した。
この環境で読み込めた文字は 72,632 種だった。
[失敗ログ](raw/codegen-diverse-generic.err)を保存し、[計測プログラムの差分](codegen-string-harness.patch)を両ビルドに共通適用して、100、1,000、10,000 字の文字列経路を再計測した。
結合経路の [再計測](../../benchmarks/2026-12-30-hb-ft-2x-string-trials.md) では、100 字の HB+FT 比は汎用ビルドで 0.464、CPU 特化で 1.427 と大きく揺れた。
10,000 字は両ライブラリで画素数が異なった。
CPU 特化は今回の 2 倍速対策として不採用とする。

## 試行 2 — 混在文字列のカラー描画用 scratch の再利用

root [ADR 0263](../../adr/0263-experiment-string-color-scratch.md)（提案用 worktree の `docs/adr/0263-experiment-string-color-scratch.md`） で、グリフごとに作られる `ColorScratch` をフォントごとに再利用する試行を起案した。
既存の混在 1 万字の計測では、sofel と HB+FT の描画成功件数が 10,102 対 9,941、フォールバック件数が 17 対 178、画素数が 7,941,363 対 10,129,703 だった。
この結果を 2 倍速の判定には使わない。
sofel の旧経路と再利用経路は、三つの固定入力で配置画像と行画像の全バイトが一致した。
再利用版の命令数比は 0.9954 から 0.9981 で、HB+FT とは三つの入力で出力の集計が異なった。
前後とも deflate の展開が最多の CPU サンプルを占めた。
今回の入力では、作業領域の再利用による命令数の削減は 0.5% 未満だった。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-string-trials.md#カラー描画の作業領域再利用)を保存した。

## 試行 3 — FreeType 互換の gvar 評価で元点列のコピーを省く

root [ADR 0264](../../adr/0264-experiment-gvar-ft-original-points.md)（提案用 worktree の `docs/adr/0264-experiment-gvar-ft-original-points.md`） を起案した。
両ビルドの CPU プロファイルで上位にあった `gvar::apply_ft` を対象とした。
入力点列は最終合成まで変更されないため、そのまま元点列として読み、疎なタプルが実際に現れたときだけ補間用の領域を初期化する。
gvar 単体テスト 10 件と確保回数のテスト 1 件が通った。
RobotoFlex と SourceSerif の 48 px 可変アウトラインではサイクル数がそれぞれ 1.6% と 4.1% 減った。
[試行の差分](gvar-ft-original-points-trial.patch)と[前後計測](../../benchmarks/2026-12-30-hb-ft-2x-gvar-and-unicode.md#freetype-互換の-gvar-評価)を保存した。

## 試行 4 — Unicode プロパティの表を統合する

root [ADR 0265](../../adr/0265-experiment-unified-unicode-properties.md)（提案用 worktree の `docs/adr/0265-experiment-unified-unicode-properties.md`） を起案した。
先行 PoC の Unicode 4 属性の統合表を単独で移し、U+0000 から U+10FFFF と範囲外 3 点の 1,114,115 入力で、旧版と試行版の値がバイト単位で一致した。
[全点照合ログ](raw/unicode-all-codepoints.txt)を保存した。
生成器のテストは 34 件が通り、ロック済みの入力から再生成した表も一致した。
4 属性を同時に読む項目の HB 比は 0.546 から 0.232 に下がった。
Canonical Combining Class の単独照会は旧版比 1.421 になり、Script の単独照会も 1.115 だった。
統合表による全面置換を保留し、シェーパーで複数属性を参照する場面に絞った案を試す。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-gvar-and-unicode.md#unicode-プロパティ)を保存した。

## 試行 5 — 点列からの直接ラスタライズ

root [ADR 0266](../../adr/0266-experiment-direct-raster-render-path.md)（提案用 worktree の `docs/adr/0266-experiment-direct-raster-render-path.md`） を起案した。
ヒントなし文字列の前後プロファイルで `BandView::line_general` が最多だったため、先行 PoC の点列と密な差分配列を使う描画経路を移植した。
SIMD 7 件、ラスタライズ 2 件、描画 9 件のテストが通った。
ラスタライズのテストには 60,000 件の乱数輪郭の照合が含まれる。
FT 比が 0.50 以下の項目は 31 件中 1 件から 13 件に増えた。
ヒントなし 10,000 字で HB+FT 比は 1.254 から 0.485 になった。
同じ 10,000 字の試行版と HB+FT の画素数には 40 画素の差があり、出力同等の達成判定は保留する。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-direct-raster.md)を保存した。

## 試行 6 — シェーピング時のカテゴリと結合クラスの同時照会

root [ADR 0267](../../adr/0267-experiment-shaping-category-ccc-lookup.md)（提案用 worktree の `docs/adr/0267-experiment-shaping-category-ccc-lookup.md`） を起案した。
Unicode プロパティの単独 API を維持し、正規化でカテゴリと結合クラスを用いる箇所に 28,640 バイトの組の表を追加した。
全点の組と単独 API の照合と、シェーパーの単体テスト 66 件が通った。
シェーピング 29 項目のサイクル数比の幾何平均は 0.9987 で、実行ファイルは 33,040 バイト増えた。
この改善幅では表の追加を採用しない。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-shaping-properties.md)を保存した。

## 試行 7 — HB+FT の行画像の厳密照合

root [ADR 0268](../../adr/0268-experiment-hb-ft-string-pixel-check.md)（提案用 worktree の `docs/adr/0268-experiment-hb-ft-string-pixel-check.md`） を起案した。
sofel と HB+FT を同じ固定入力で実行し、集計値に加えて各行の寸法と全画素を照合する。
先頭シードでの照合では、100 字の 6 run は全画素が一致した。
1,000 字で 1 run、10,000 字で 8 run に相違があり、直接ラスタ版でも件数は同じだった。
直接ラスタ版の HB+FT サイクル比は 100 字で 0.931、1,000 字で 0.755、10,000 字で 0.774 だった。
[照合と交互計測の記録](../../benchmarks/2026-12-30-hb-ft-2x-verified-string-pixels.md)を保存した。

## 試行 8 — 前向き GSUB の後方走査で無視対象を飛ばす

root [ADR 0269](../../adr/0269-experiment-forward-gsub-backward-skip-links.md)（提案用 worktree の `docs/adr/0269-experiment-forward-gsub-backward-skip-links.md`）を起案した。
Duployan の出力比較中に採った [CPU プロファイル](raw/duployan-baseline-profile.txt) では、sofel のシェーピング 1,441 標本中 948 標本が `ApplyContext::iter_prev` にあった。
基準の warm shaping は HB 比 1.579 だった。
後方走査だけを取り除けると仮定した上限の試算では HB 比 0.540 であり、前方走査やほかのホットパスにも改善が必要である。
この試行では後方走査の無視対象を飛ばし、文脈照合と出力の等価性を検証する。
シェーパーの単体テスト 68 件が通り、Duployan、デーヴァナーガリー、追加フォントで双方の `--once` が終了コード 0 だった。
22 項目の 3 反復でサイクル数の幾何平均は 1.182 となった。
Duployan は 1.007、デーヴァナーガリーは 1.513 であり、この案は不採用とした。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-forward-gsub-backward-skip.md)と[試行の差分](shape-skip-trial.patch)を保存した。

## 試行 9 — サブセットの直列化と連続領域の一括コピー

root [ADR 0270](../../adr/0270-experiment-subset-serializer-bulk-copy.md)（提案用 worktree の `docs/adr/0270-experiment-subset-serializer-bulk-copy.md`）を起案した。
先行試行の記録では、直列化と一括コピーを合わせた 75 項目の幾何平均が HB 比 0.904 から 0.592 に改善した。
先行試行の元 TSV がないため、対照から再計測する。
通常のベンチマークに加えて、出力バイト列を計測外に保存し、サブセット API と出力ハッシュの費用を別に計測する。
移植では zsh の特殊変数 `path` を使ったため、最初のコマンドが失敗した。
変数名を直して固定コミットから移植し直し、対象 23 ファイルを元の blob と照合した。
試行版の `Serializer::object` は公開 API の戻り値の型が異なるため、互換性を回復するまで採用は保留する。
sofel-write 69 件、sofel-subset の単体 35 件、関連統合 111 件が通り、ベンチマークの `--once` も双方で終了コード 0 だった。
Mplus1p の 1,625,396 バイトの出力を使った [予備計測](raw/subset-mplus-fnv-baseline.tsv) では、サブセット API が 13.73M サイクル、出力ハッシュ単体が 6.51M サイクルだった。
後者は既存のハーネスの測定範囲に含まれる。
3 反復を集計したサブセット関連 75 件のサイクル数比は幾何平均 0.665 で、HB 比 0.50 以下の項目は 2 件から 17 件に増えた。
初回のフィルタにはフォント名で一致した別項目も入り、集計は項目名で絞った。
512 文字でグリフ ID を維持する 7 項目の予備計測では、サイクル数比の幾何平均が 0.635 だった。
別に 4 件のサブセットを 3 回ずつ作り、全 12 出力が旧版と全バイト一致した。
[予備計測、出力照合、プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-subset-serializer.md)を保存した。

## 試行 10 — 単純 glyf のロード時の一括復号

root [ADR 0271](../../adr/0271-experiment-simple-glyf-bulk-decode.md)（提案用 worktree の `docs/adr/0271-experiment-simple-glyf-bulk-decode.md`）を起案した。
直接ラスタ版のプロファイルでは、`Points::next` と `Glyph::simple` が合計 142 / 1,856 標本だった。
単純なグリフのロードでフラグの展開を共有し、既存の変形、ヒンティング、ラスタライズへ同じ点列を渡す案を試している。
outline の単体 77 件、関連統合 46 件、glyf の読み取り 12 件が通った。
直接ラスタ版にこの変更を加えた 1,000 字と 10,000 字では、サイクル数比が 1.140 と 1.092 だった。
`Points::next` はプロファイルの上位から外れたが、文字列全体は改善しなかったため不採用とする。
[試行の差分](glyf-load-trial.patch)と[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-glyf-load.md)を保存した。

## 試行 11 — 文字列を繰り返し描画するときの ShapePlan 再利用

root [ADR 0272](../../adr/0272-experiment-string-shape-plan-reuse.md)（提案用 worktree の `docs/adr/0272-experiment-string-shape-plan-reuse.md`）を起案した。
準備を含む交互計測では sofel が文字列の描画ごとに ShapePlan を作る。
同じフォントとシェーピング条件で ShapePlan を維持し、初回の構築費と再利用時の費用を分けて測る。
最初の計測では固定フォントのディレクトリが欠けていたため、収集対象を揃えて再計測した。
再計測のプロファイルから、試行用の隔離コピーに直接ラスタ版が入っていないことが分かった。
これらは[システムフォントのみの生ログ](raw/string-plans-system-fonts/)と[従来ラスタ版の生ログ](raw/string-plans-original-raster/)に保存した。
直接ラスタ版を適用してソースを対照と照合し、[再利用の差分](string-plan-reuse-trial.patch)を加えた組み合わせを再計測した。
sofel の前後で 100、1,000、10,000 字の各行の全画素が一致した。
再利用時のサイクル数は旧経路比 0.718、0.764、0.769、HB+FT 比 0.667、0.593、0.621 だった。
HB+FT との全画素一致を確認した 100 字の入力では 2 倍速に届かなかった。
[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-string-shape-plan-reuse.md)を保存した。

## 試行 12 — 公開 API を維持するサブセットの glyf 一括コピー

root [ADR 0273](../../adr/0273-experiment-subset-glyf-bulk-copy.md)（提案用 worktree の `docs/adr/0273-experiment-subset-glyf-bulk-copy.md`）を起案した。
直列化の共有アリーナを適用せず、既存の Serializer と Object で検証済みの glyf データを使う。
最初は一時リストの確保により 17 回となり、既存の上限 16 回のテストに失敗した。
一時リストを除いた後は関連テスト 116 件が通った。
Mplus1p の大きいサブセットで API のサイクル数が 29.6% 減った。
4 入力の 3 反復すべてで旧版と出力の全バイトが一致した。
[試行の差分](subset-glyf-trial.patch)と[計測およびプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-subset-glyf.md)を保存した。
HarfBuzz を含む 75 項目のサイクル数比の幾何平均は 0.970 だった。
Mplus1p の最大入力では改善した一方、Roboto の前処理のサイクル数比は 1.322 だった。
結果を検討し、全グリフの前処理走査を遅らせる別の試行を起案する。

## 試行 13 — DEFLATE の短い符号の表引き

root [ADR 0274](../../adr/0274-experiment-deflate-short-code-table.md)（提案用 worktree の `docs/adr/0274-experiment-deflate-short-code-table.md`）を起案した。
混在描画では作業領域の再利用の前後とも DEFLATE の圧縮ブロックの復号が CPU プロファイルの最多だった。
短い符号の表引きを加え、末尾に 7 bit の終端符号だけが残る場合も含む 12 件のテストが通った。
混在文字列 10,000 字では命令数比が 0.945、サイクル数比が 1.007 だった。
1,000 字でもサイクル数は減らなかったため、採用は保留する。
[試行の差分](inflate-short-codes-trial.patch)と[計測およびプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-deflate-short-codes.md)を保存した。

## 試行 14 — eager GSUB の文脈サブテーブル候補

root [ADR 0275](../../adr/0275-experiment-gsub-context-subtable-candidates.md)（提案用 worktree の `docs/adr/0275-experiment-gsub-context-subtable-candidates.md`）を起案した。
元の順序を保ち、GSUB format 3 の先頭 Coverage の不一致を確定できるサブテーブルだけを省く。
上限付きキャッシュと候補順の単体テストを含め、シェーパーのテストが 69 件通った。
Gulzar のプロファイルでは前後とも lazy lookup の処理が最多だった。
Gulzar の 2 文章の命令数比はどちらも 1.001 で、eager 経路だけの変更による改善は認められなかった。
[計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-gsub-context-subtable-candidates.md)を保存した。

## 試行 15 — 斜辺が一つのセル境界を横切る場合のラスタライズ

root [ADR 0276](../../adr/0276-experiment-raster-single-crossing.md)（提案用 worktree の `docs/adr/0276-experiment-raster-single-crossing.md`）を起案した。
直接ラスタ版の斜辺が一つのセル境界を横切る場合に、現行と同じ境界判定の後で、使う側の逆数だけを求める案を試す。
試作の最初のテストでは整数型が曖昧でコンパイルできなかった。
`i32` を明示した後、12 件の境界ケースと 60,000 件の乱数輪郭を含む 3 テストが通った。
固定入力の命令数は 0.1% の範囲で増減した。
長い文字列でサイクル数が減らなかったため、不採用とした。
[試行の差分](raster-one-crossing-trial.patch)と[前後計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-single-crossing.md)を保存した。

## 試行 16 — lazy GSUB の文脈サブテーブル候補

root [ADR 0277](../../adr/0277-experiment-lazy-gsub-context-candidates.md)（提案用 worktree の `docs/adr/0277-experiment-lazy-gsub-context-candidates.md`）を起案した。
Gulzar のプロファイルで多かった lazy lookup を対象に、先頭 Coverage の不一致を確定できるサブテーブルだけを省く。
キャッシュの上限を超えた場合と未対応のサブテーブルには既存の走査を使う。
Gulzar の通常 shaping で命令数が 15.6% と 17.5% 増えたため、今回の実装は採用しない。6 項目の対照比の幾何平均はサイクル数 1.077、命令数 1.054 だった。
[試行の差分](shape-lazy-candidates-trial.patch)と[計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-lazy-gsub-candidates.md)を保存した。

## 試行 17 — 文字列描画の作業領域の再利用

root [ADR 0278](../../adr/0278-experiment-string-render-workspace-reuse.md)（提案用 worktree の `docs/adr/0278-experiment-string-render-workspace-reuse.md`）を起案した。
sofel と HB+FT の双方で呼出間に作業バッファを再利用し、毎回の整形、描画、行合成と結果を維持する。
各側の初回の準備、再利用の有無、保持容量を測る。
参照側の準備が sofel の時間にも含まれていた従来の経路を保存し、エンジンごとの準備に揃えた対照と区別する。
100 字の全 6 行でピクセルが一致し、双方が作業領域を再利用する条件でウォーム時のサイクル数比は HB+FT 比 0.682 だった。sofel の対照比は 0.992 だったので、この実装は 2 倍速対策としては採用しない。
1,000 字と 10,000 字は同一エンジンの新旧で一致した。エンジン間にそれぞれ 1 行と 8 行の差分があり、性能計測を停止した。
[3 回の計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-string-workspace-reuse.md)を保存した。
[作業領域の差分](string-workspace-trial.patch)は、直接ラスタと行単位ピクセル照合、ShapePlan 再利用を適用した試行 11 に重ねる。
差分の初版に欠けていた FFI 宣言を補った。計測バイナリにはこの宣言が含まれていた。

## 試行 18 — サブセットの glyf トリミングを必要時に行う

root [ADR 0279](../../adr/0279-experiment-subset-lazy-glyf-trimming.md)（提案用 worktree の `docs/adr/0279-experiment-subset-lazy-glyf-trimming.md`）を起案した。
試行 12 で生じた Roboto の前処理費を減らすため、全グリフのトリミング長を先に揃える代わりに、一括コピーの対象になったグリフを検証する。
サブセット出力、異常時の処理、確保回数を照合する。
Roboto 前処理のサイクル数は 23.3% 減ったが、Mplus1p の大規模サブセットでは 20% 以上増えた。今回の実装は採用しない。
[トリミングの差分](subset-trim-trial.patch)は試行 12 の glyf 一括コピーに重ねる。[計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-subset-lazy-trim.md)を保存した。

## 試行 19 — 直接ラスタの複数線分を SIMD で走査する

root [ADR 0280](../../adr/0280-experiment-raster-batched-segment-walk.md)（提案用 worktree の `docs/adr/0280-experiment-raster-batched-segment-walk.md`）を起案した。
試行 11 の 1,000 字のプロファイルでは `render_points` がトップスタックの 787/2,341 標本を占めた。
傾きのある独立した線分を最大 4 本ずつ走査し、固定小数点の丸め、セルへの加算、最終画素をスカラ経路と照合する。
線分のレーンの利用率と同一セルへの加算の扱いを確かめてから、FreeType 単体と HB+FT を測る。
[線分走査の差分](raster-batch-trial.patch)、[文字列計測の差分](raster-batch-string-harness.patch)、[3 経路の計測スクリプト](run-raster-batch.sh)を保存した。
32 本の斜線を主とする輪郭のウォーム 100,000 回のマイクロベンチでは、逐次、バッチスカラ、SIMD の順で 17.47、22.45、17.10 μs/描画だった。3 経路の全画素が一致した。[マイクロベンチの生ログ](raw/raster-batch-micro.txt)を保存した。
[境界テスト、計数および CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-batched-segments.md)を保存した。
SIMD 版の文字列描画では 100 字の全 6 行が一致し、HB+FT 比は 0.664 だった。逐次版に対する命令数比は 100、1,000、10,000 字の順に 1.138、1.180、1.165 だった。
個別描画 37 項目を 3 回ずつ測った結果、逐次版より SIMD 版のサイクル数は幾何平均で 7.5% 増えた。FreeType 比 0.50 以下も 14/31 から 9/31 へ減ったので、この実装は採用しない。

## 試行 20 — 長い入力の HB+FT ピクセル差分を切り分ける

root [ADR 0281](../../adr/0281-experiment-hb-ft-string-difference-localization.md)（提案用 worktree の `docs/adr/0281-experiment-hb-ft-string-difference-localization.md`）を起案した。
試行 11 と同じ入力、サイズ、フォントを使い、行の差が整形後のグリフや位置、グリフ単体のラスタ画像、行の合成のどこから入るかを調べる。
一致しなかった 9 行はすべて、最初に差が出たグリフの ID と個別画像のハッシュが等しく、横方向 advance が sofel で 1/64 px 小さかった。後続グリフの配置で全画素一致が崩れた。
[診断の差分](string-diff-trial.patch)と[診断記録](../../benchmarks/2026-12-30-hb-ft-2x-string-difference-localization.md)を保存した。

## 試行 21 — glyf 座標を固定長バッチで SIMD 復号する

root [ADR 0282](../../adr/0282-experiment-streaming-glyf-simd-decode.md)（提案用 worktree の `docs/adr/0282-experiment-streaming-glyf-simd-decode.md`）を起案した。
FreeType 比が 0.50 を超えた比較のうち、輪郭、ラスタ、autohint の 3 群に 89 項目があった。
シンプルな glyf グリフを対象に、flags の repeat を保持しながら座標差分を最大 4 点ずつ復号する。
全点用の一時配列を使わず、検証境界、座標、tags、描画結果を既存 iterator と照合して効果を測る。
[復号の差分](glyf-simd-stream-trial.patch)は試行 5 の直接ラスタに重ねる。ロードと直接描画の有効化は、それぞれ `sofel-outline/glyf-batch-load` と `sofel-outline/glyf-batch-draw` で切り替える。
[照合ハーネスの差分](glyf-simd-stream-string-harness.patch)で、基準と各試行の行画像の全バイトを比較する。
個別比較 92 項目を各版 3 回測ったところ、ロードのみ、直接描画のみ、両方の順でサイクル数比は 1.074、1.044、1.131 だった。FT 比 0.50 以下の項目は 20/86 から 14/86、16/86、13/86 に減ったため、個別比較の対策としては採用しない。[個別ベンチマーク](../../benchmarks/2026-12-30-hb-ft-2x-glyf-streaming-simd.md)を保存した。
100、1,000、10,000 字の sofel の出力全 655 行は基準と全バイトが一致した。HB+FT と一致する 100 字では、直接描画の復号だけを切り替えた版のサイクル数比 0.639 が 3 設定中で最小だった。

## 試行 22 — HB OT と HB FT のグリフ送りの照合

root [ADR 0283](../../adr/0283-experiment-hb-ft-metrics-contract.md)（提案用 worktree の `docs/adr/0283-experiment-hb-ft-metrics-contract.md`）を起案した。
32 ppem、upem 1,000 では、固定した参照ソースの式から HB OT と FT の整数倍率がそれぞれ 134,217 と 134,218 になり、観測された横送りの差を算術で再現できた。
同じフォントデータ、face、文字列と整形設定で sofel、HB OT、HB FT を実行し、全グリフの位置を照合する。
元の HB+FT 比較は従来の設定で続ける。
画像が異なる 9 行の 191 グリフすべてで sofel と HB OT の全位置が一致した。HB FT と異なった 19 グリフの横送りは、FT の 16.16 値からの丸めで説明できた。
[照合ハーネスの差分](advance-provider-diagnostics.patch)と[三者照合の記録](../../benchmarks/2026-12-30-hb-ft-2x-metrics-provider-diagnostics.md)を保存した。

## 試行 23 — シェーピングの初回と定常時の処理を計測する

root [ADR 0284](../../adr/0284-experiment-shaping-cold-steady-diagnostics.md)（提案用 worktree の `docs/adr/0284-experiment-shaping-cold-steady-diagnostics.md`）を起案した。
基準では HarfBuzz 比 0.50 以下が初回シェーピングで 6/21、定常で 0/22 だった。サイクル数比の幾何平均は初回 0.656、定常 1.438 だった。
Roboto、Devanagari、Gulzar、Duployan の 4 入力で、初回シェーピング全体の時間と ShapePlan 構築の内訳を測る。
定常時は別ビルドで lookup、文脈比較、失敗位置を計数する。
ShapePlan 単独計測の初回スモークテストは終了コード 139 だった。計測用 FFI が `hb_buffer_get_segment_properties` をポインタを返す関数として宣言しており、参照ヘッダの出力引数を取る宣言に合わせて修正した。
Duployan を 1 行に縮めたスモークテストで、修正後の構築・破棄の計測と、診断を有効にした場合の出力照合が通った。[構築と破棄](raw/shape-diagnostics-plan-smoke.tsv)と[ソース別の計数](raw/shape-diagnostics-counts-smoke.tsv)はデバッグビルドで採取した。
[診断の差分](shape-diagnostics-trial.patch)を保存した。現時点の計数は入口、比較回数、失敗位置の集計である。compiled trie と u16 経路の規則候補の全数や、lookup と subtable をキーにした失敗理由別の分布は取得できていない。
固定 4 入力の診断で、診断有無と HB との差はすべて 0 だった。計画構築の CPU サイクル数は HB 比で Roboto 6.12、Devanagari 4.80、Gulzar 122.91、Duployan 62.34 だった。[計画・定常の記録](../../benchmarks/2026-12-30-hb-ft-2x-shaping-diagnostics.md)を保存した。

## 試行 24 — GPOS PairGlyphs の送り候補を連続レコード走査で求める

root [ADR 0285](../../adr/0285-experiment-pairglyph-digest-record-walk.md)（提案用 worktree の `docs/adr/0285-experiment-pairglyph-digest-record-walk.md`）を起案した。
100 字で作業領域を再利用した CPU プロファイルでは `compute_pos_digest_second` がトップスタックの 181/2,420 標本を占めた。
この関数全体を除いても、採取範囲の短縮上限は約 7.5% である。PairGlyphs のレコードを借用スライスで順に読み、走査順と不正入力時の扱いを維持したうえで、その一部を短縮できるか調べる。
同一フォントの定常実行と複数フォントの切替を分けて測り、GPOS テーブル切替時の再構築に掛かる時間を確かめる。
[連続走査の差分](gpos-digest-trial.patch)は試行 17 の作業領域再利用に重ねる。PairSet の 18 条件と shape のライブラリテスト 66 件は通過した。100 字の全グリフ位置の試行前後比較は未実施である。
100 字のウォーム時は対照比で命令数が 2.0% 減り、サイクル数が 7.1% 増えた。HB+FT と全 6 行の画像が一致し、3 プロセスの各サイクル数比は 0.676、0.687、0.744 だった。今回の実装は 2 倍速対策として採用しない。[計測、プロファイル、形式別の計数](../../benchmarks/2026-12-30-hb-ft-2x-gpos-pairglyph-digest.md)を保存した。

## 試行 25 — 訓練と未学習入力を分離した PGO

Rust の PGO に使う `llvm-profdata` をローカルで確認した。計測に使った rustc 1.100.1 は LLVM 23.1.5 だった。rustup、Xcode、Nix で見つかった `llvm-profdata` はそれぞれ 22.1.2、21.0.0、21.1.8 だった。22.1.2 と揃う rustc は 1.97.0-nightly で、リポジトリの最低 Rust バージョン 1.99 を満たさなかった。
Rust 1.100.1 のインストール済みマニフェストが指す公式アーカイブを一時ディレクトリに取得し、SHA-256 が一致することを確認した。展開した `llvm-profdata` のバージョンは 23.1.5-rust-1.100.1-stable だった。
root [ADR 0286](../../adr/0286-experiment-heldout-pgo.md)（提案用 worktree の `docs/adr/0286-experiment-heldout-pgo.md`）を起案した。通常版と同じコンパイラと C 参照で PGO を試し、訓練に使ったフォントとテキストを含む項目を、厳密な未学習入力から分けて評価する。
訓練前の照合で、通常入口が `ja-runs.txt` を cmap などへ共通入力として渡し、厳密な未学習入力に指定した Mplus1p も同じファイルを使うことが分かった。訓練専用入口の共通入力を `en-paragraph.txt` に修正し、選定した 2 フォントだけを開く。
デバッグビルドでの入口確認は、既存ベンチマークの `sum()` の整数オーバーフローで終了コード 101 だった。訓練本番はリポジトリの release 設定で実行する。
release の初回ビルドは、`-C lto=fat` と Cargo が build script へ渡す `-C embed-bitcode=no` が衝突して停止した。全比較で共通の Rust フラグへ `-C embed-bitcode=yes` を追加し、再ビルドした。[初回ビルドの失敗ログ](raw/pgo-combined-normal-initial-build.log)を保存した。
release の訓練は 5 回とも許可した 2 フォントと 3 テキストだけを開き、35 項目を実行した。1 回あたり 3.8～4.9 秒で、列挙した 5 つの生プロファイルを 3,145,392 バイトに統合した。[入力ハッシュ](raw/pgo-heldout-split.json)、[初回の訓練ログ](raw/pgo-train-1.log)、[統合したプロファイルのハッシュ](raw/pgo-merged-profile-sha256.txt)を保存した。
[訓練、計測、集計と照合ハーネスの差分](pgo-heldout-trial.patch)を保存した。文字列描画ハーネスへ同じプロファイルを適用すると、未収集関数の警告が出た。ビルドは通り、sofel の 655 行の出力は通常版と全バイトが一致した。
PGO を適用した文字列描画は 100、1,000、10,000 字のサイクル数がそれぞれ 7.6%、11.8%、5.4% 減った。HB+FT と画素が一致した 100 字のサイクル数比は 1.089 だった。[訓練と文字列描画の計測](../../benchmarks/2026-12-30-hb-ft-2x-heldout-pgo.md)を保存した。

個別比較の全 387 項目を両版 3 回ずつ測った。厳密な未学習 33 項目のサイクル数比は中央値 0.951、最大 2.190、全体の中央値は 1.053 だった。未学習集合の参照比が 0.50 以下の件数は HB 4→4、FT 2→1 で、この一般向け設定は採用を見送った。[個別比較の最終結果](../../benchmarks/2026-12-30-hb-ft-2x-heldout-pgo.md#個別ベンチマークの-3-反復)を保存した。

## 試行 26 — HB FT がシェーピング中に使う問い合わせを計測する

root [ADR 0287](../../adr/0287-experiment-ft-provider-query-boundary.md)（提案用 worktree の `docs/adr/0287-experiment-ft-provider-query-boundary.md`）を起案した。
HB FT の実測スケールは 2,048、HB の ppem は 0、FT の ppem は 32 だった。横送りの丸めに加え、グリフ選択、縦送り、原点、外接矩形などが整形時に照会されるか、参照側の非計時ビルドで確認する。
観測を追加する参照ライブラリは隔離し、元の HB+FT と全位置および全行画像が一致することを確かめる。
観測ビルドの初回は FreeType の再コンパイルを中断し、同じコミットの既存アーカイブを隔離先へコピーした。観測を追加した HarfBuzz の全体再コンパイルは `-O2` で時間がかかったため中断し、非計時診断用に `-O0 -ffp-contract=off` で再実行した。
[ハーネスの差分](ft-provider-trace-harness.patch)と[隔離 HarfBuzz の差分](ft-provider-trace-harfbuzz.patch)を保存した。
観測した 50,154 件は nominal glyph、横送り、横カーニング、グリフ外接矩形の問い合わせだった。横カーニングの返値は 4,238 件すべて 0 で、外接矩形は 10,000 字の 6 件だった。[計数、行画像照合ログとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-ft-provider-queries.md)を保存した。

## 試行 27 — フォント単位でレイアウトの lazy cache を保持する

root [ADR 0288](../../adr/0288-experiment-bounded-face-layout-cache.md)（提案用 worktree の `docs/adr/0288-experiment-bounded-face-layout-cache.md`）を起案した。
100 字と 1,000 字では、作業領域の再利用後も GPOS テーブルキーがそれぞれ 5 回と 39 回切り替わり、構築数と走査レコード数は初回と変わらなかった。
フォントに固有の索引だけを登録世代と face index ごとに最大 8 件、合計 8 MiB まで退避する。Rasterizer やアウトライン用の大きな作業領域は共有する。
再構築数、保持容量とピーク、初回とウォームの性能、全グリフ位置と全行画像を比較する。
[退避の差分](face-layout-cache-trial.patch)は試行 17 の作業領域再利用に重ねる。固定 100 字のウォーム時は命令数が 20.3%、サイクル数が 6.9% 減り、HB+FT と全 6 行が一致してサイクル数比 0.630 だった。1,000 字では 104 回の lookup に hit がなかった。[出力照合、計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-face-layout-cache.md)を保存した。

## 試行 28 — 非ヒント描画用の FT 互換メトリクスを照合する

root [ADR 0289](../../adr/0289-experiment-opt-in-ft-metrics.md)（提案用 worktree の `docs/adr/0289-experiment-opt-in-ft-metrics.md`）を起案した。
既定の HB OT 互換経路に加え、32 ppem、非ヒント、既定の可変軸と変換なしを明示した FT 互換経路を試す。
sofel のフォントデータから glyph 選択、横送り、横カーニング、外接矩形を求め、HB FT の全使用問い合わせと全位置・全行画像を照合する。
適用できる入力の分母を明記し、同一の出力が得られたものだけを元の HB+FT と性能比較する。
最初のデバッグ実行はコーパス読込中に中断し、release に切り替えた。当初は upem 2,048 に限定していたが、FT の固定小数点の送りと HB の丸めを照合して upem 1,000 の対象も追加した。
固定 100、1,000、10,000 字では適用できた 5/6、40/52、440/597 行が全グリフ位置と全画素で一致した。元の出力が異なった行のうち、1,000 字の 1/1 行、10,000 字の 7/8 行は互換経路で一致した。
非計時の比較では参照コールバック 37,833 件で値が一致し、残る 12,321 件は構造上の適用条件を満たさなかった。[試行差分](ft-metrics-trial.patch)、[全行の再確認](raw/ft-metrics-verify.txt)、[コールバックの再確認](raw/ft-metrics-query-verify.txt)を保存した。
同一出力の行に限定しても HB+FT に対するサイクル数比は 100、1,000、10,000 字の順に 1.905、1.815、1.298 だった。[適用行のみの計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-opt-in-ft-metrics.md)を保存した。

## 試行 29 — backtrack 先頭の失敗が繰り返される条件を診断する

root [ADR 0290](../../adr/0290-experiment-backtrack-prefix-diagnostics.md)（提案用 worktree の `docs/adr/0290-experiment-backtrack-prefix-diagnostics.md`）を起案した。
固定 Gulzar 入力では backtrack 比較約 696 万件のうち位置 0 での失敗が約 684 万件あった。Duployan では比較約 3,482 万件に対して位置 0 の失敗は約 173 万件で、失敗位置の分布が異なった。
同じ lookup と subtable、位置とバッファ変異世代、matcher 条件で先頭判定が繰り返される回数を測る。その判定までの input と lookahead の比較数、および失敗が設定する unsafe-to-concat の範囲を記録する。
診断版と通常版を分け、適用順とシェーピングの出力を維持する。
flat/u16 経路に限定した 1 行のスモークテストでは、Gulzar と Duployan ともに診断の有無と HB との出力差は 0 だった。保守的な世代キーで観測できた先頭判定の反復も 0 件だった。先頭失敗位置を残すよう TSV 出力を補ったため、初回 release ビルドを中断し、固定した版をビルドし直した。[縮約入力の計数](raw/backtrack-diagnostics-smoke-counts.tsv)を保存した。
[差分](backtrack-diagnostics-trial.patch)は試行 23 の診断に重ねる。最終版の [Duployan の 1 行](raw/backtrack-diagnostics-final-smoke-counts.tsv)では flat/u16 の 3,831 試行で先頭不一致を 2,207 件、走査終了を 25 件観測し、[境界ログ](raw/backtrack-diagnostics-final-smoke-prefix.tsv.gz)を取得した。
全行実行でも診断有無と HB との差は 0 件だった。Gulzar で保持した 123,198 キーと Duployan の 51,520 キーでは反復が 0 件だった。Duployan では 701,441 観測が表に入らなかったため、この計数だけで再利用の余地全体を評価できない。[全行の記録](../../benchmarks/2026-12-30-hb-ft-2x-backtrack-prefix-diagnostics.md)を保存した。

## 試行 30 — フォント別保持と直接描画の glyf 復号を組み合わせる

root [ADR 0291](../../adr/0291-experiment-combined-face-cache-glyf-draw.md)（提案用 worktree の `docs/adr/0291-experiment-combined-face-cache-glyf-draw.md`）を起案した。
試行 27 のフォント別保持と、試行 21 で直接描画だけに適用した glyf 復号を、同じ作業領域再利用版の上で比較する。
両方が無効、保持のみ、復号のみ、両方が有効の 4 条件を同じ固定入力と参照ライブラリで測る。個別試行から合成効果を見積もらず、ウォーム時のサイクル数と全画素一致を確かめる。
ADR の作成と組み合わせの準備は、並行するサブエージェントが上限に達していたため親エージェントが担当した。
組み合わせた版の 100 字は全 6 行が HB+FT と一致し、3 プロセスのウォームのサイクル数比は中央値 0.611、範囲 0.601～0.639 だった。レイアウト保持だけの場合よりウォーム時のサイクル数は 6.8% 減り、命令数は 1.0% 増えた。[4 条件の記録とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-combined-cache-glyf.md)を保存した。

## 試行 31 — 新規 ShapePlan の構築を専用入口でプロファイルする

root [ADR 0292](../../adr/0292-experiment-cold-plan-profile-entry.md)（提案用 worktree の `docs/adr/0292-experiment-cold-plan-profile-entry.md`）を起案した。
試行 23 の計画構築の CPU サンプルは前段の全行照合を主に捉え、先頭行だけの短い再実行からはスタックを得られなかった。
同じ固定 4 入力で事前の全行照合と反復構築の入口を分け、新規計画を連続して作る区間で CPU プロファイラを接続する。
フォントや先頭行、script、機能、可変軸の設定を記録し、入力準備、計画構築、破棄の区間ごとに比べる。

専用入口の 3 反復では新規計画の構築時間が HB の 3.86～80.42 倍だった。4 入力すべてでレイアウト検証の関数がトップスタックの上位に出た。[初回・反復構築の生ログと CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cold-plan-profile.md)を保存した。

## 試行 32 — 重なりのないグレースケール行をコピーする

root [ADR 0293](../../adr/0293-experiment-disjoint-gray-row-copy.md)（提案用 worktree の `docs/adr/0293-experiment-disjoint-gray-row-copy.md`）を起案した。
試行 30 の 100 字の CPU プロファイルでは、行合成がトップスタックで 174 標本を占めた。
先行グリフの右端より左に入り込まないグレースケールグリフでは、ゼロの canvas への合成を同値の行コピーに置き換える。
重なりが残るグリフは既存の合成式を使い、出力の全バイトとコピー対象の件数を確認する。
この試行もサブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

100 字のウォームは自前のサイクル数が 4.7% 減り、HB+FT に対する比は 0.589 だった。100・1,000・10,000 字に含まれる計 655 行の画像は切り替え前後で全バイト一致した。[サイクル数・命令数・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-gray-row-copy.md)を保存した。

## 試行 33 — 検証済み FT charmap を face 準備時に保持する

root [ADR 0294](../../adr/0294-experiment-prepared-ft-charmap.md)（提案用 worktree の `docs/adr/0294-experiment-prepared-ft-charmap.md`）を起案した。
試行 28 のプロファイルでは charmap の `check_groups` がトップスタック 928 標本中 426 を占めた。
FT 規則に沿った検証済み charmap を face の寿命に結びつけ、1 文字ごとの再構築を省く。
全コールバック・位置・画素の一致を保ち、準備込みとウォームを分けて測る。

3 プロセスの warm で HB+FT に対するサイクル数比は 0.849、0.711、0.738 だった。適用行は全 485 行で前回と変わらず、37,833 コールバックもすべて一致した。1,000 字の CPU プロファイルには前回の `check_groups` が現れず、直接ラスタが最多になった。[比較・確保診断・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-prepared-ft-charmap.md)を保存した。

## 試行 34 — 一回のレイアウト検証内で同じ subtable の再訪を調べる

root [ADR 0295](../../adr/0295-experiment-sanitize-local-memo.md)（提案用 worktree の `docs/adr/0295-experiment-sanitize-local-memo.md`）を起案した。
試行 31 の Gulzar では subtable 検証入口が 437 標本、子の chain 検証が 306 標本だった。
固定 4 入力で同じ subtable の訪問を数え、再訪率が十分な場合に限り成功結果を一回の検証内で再利用する。再利用時も、従来の検証 budget と枠を消費する。

初回の 4,096 枠では 2 フォントで容量を越え、16,384 枠では容量超過 0 件で合計 40/10,945 回の再訪を観測した。Gulzar でも再訪は 38/5,176 回だったため、memo の実装は見送った。[再計数・診断の比較計時・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-sanitize-local-memo.md)を保存した。

## 試行 35 — NEON sweep の右余白を画素変換から外す

root [ADR 0296](../../adr/0296-experiment-raster-visible-vector-sweep.md)（提案用 worktree の `docs/adr/0296-experiment-raster-visible-vector-sweep.md`）を起案した。
試行 32 で `sweep_deltas` はトップスタックに 154 標本現れた。表示画素が入る最後の 8 セルまで prefix sum と画素変換を行い、それ以降の差分セルは直接クリアする。
幅 1～64 と両方の fill rule を scalar と照合し、直接描画の既存 60,000 ケースも含めてテスト 3 件が通った。
サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

全 655 行が自前の対照と一致した。100 字ウォームの HB+FT 比は 3 回中 2 回が 0.50 以下だったが、自前のサイクル数中央値は 12.3% 増えた。HB+FT 側の変動を含むため達成とは数えず、採用を見送る。[画像照合・個別と全体の計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-visible-vector-sweep.md)を保存した。

## 試行 36 — 文字列描画の組み合わせ版へ PGO を適用する

root [ADR 0297](../../adr/0297-experiment-combined-render-pgo.md)（提案用 worktree の `docs/adr/0297-experiment-combined-render-pgo.md`）を起案した。
元の描画経路で PGO のサイクル数減少があったため、試行 32 の同じソースと feature に訓練済みプロファイルを適用し、同一設定の通常ビルドと比較する。
HB+FT に一致する固定 100 字を 3 回ずつ交互に測り、100・1,000・10,000 字の sofel 全画像を通常版と照合する。
サブエージェント枠が使用中のため、親エージェントが ADR と隔離ビルドを担当した。

自前の 100 字ウォームのサイクル数は 6.6% 増えた。未収集関数の警告が 4,593 件あり、この組み合わせには個別ベンチマーク由来のプロファイルの適用を見送る。[全画像照合・計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-combined-render-pgo.md)を保存した。

## 試行 37 — FT メトリクス互換経路に作業領域の保持と直接描画を組み合わせる

root [ADR 0298](../../adr/0298-experiment-ft-metrics-render-integration.md)（提案用 worktree の `docs/adr/0298-experiment-ft-metrics-render-integration.md`）を起案した。
試行 33 では charmap の再検証を除くと、同じ 1,000 字の CPU プロファイルで直接ラスタが最多だった。
固定の適用行 5・40・440 を維持し、双方の作業領域保持、sofel の plan 保持、描画の組み合わせ、行コピーの寄与を条件ごとに確かめる。

全 485 適用行の位置と画素、全 37,833 コールバックが一致した。ウォームの HB+FT 比は 100 字の行コピー追加で 0.556、1,000 字の描画組み合わせ・行コピー追加で 0.590、10,000 字の作業領域・plan 保持で 0.600 だった。[全条件の計測、プロファイル、cold 比較の制約](../../benchmarks/2026-12-30-hb-ft-2x-ft-metrics-render-integration.md)を保存した。

## 試行 38 — 文字列描画の実行ファイルを同じ経路の別入力で PGO 訓練する

root [ADR 0299](../../adr/0299-experiment-render-native-pgo-training.md)（提案用 worktree の `docs/adr/0299-experiment-render-native-pgo-training.md`）を起案した。
試行 36 では個別ベンチマークの訓練データで未収集関数の警告が多かったため、今回は文字列描画そのものを通る別入力で訓練する。評価集合と同一ファイルのフォント・同じ行テキストは訓練候補から除外する。
サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

初回は抽出済みの行から評価フォントを除くと 1,000 字の最低件数を下回り、訓練を停止した。[初回ログ](raw/render-native-pgo-train-initial.err)を保存し、再試行では評価フォントを候補プールから先に除いた。

再試行の訓練と評価は、同じフォントファイルと行テキストを含まない。100 字の warm で対 HB+FT 比の中央値は 0.480 だったが、3 プロセスの範囲は 0.417～0.617、自前のサイクル数中央値は 4.5% 増加した。cold の自前命令数は 16.7% 減った。[訓練の分離・画像照合・計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-render-native-pgo-training.md)を保存した。

## 試行 39 — 既存 Serializer のまま repack の寄与を切り分ける

root [ADR 0300](../../adr/0300-experiment-owned-serializer-repack.md)（提案用 worktree の `docs/adr/0300-experiment-owned-serializer-repack.md`）を起案した。
試行 9 のサブセットの改善には serializer、repack、連続コピーが含まれた。既存の公開 API を維持し、変更を混ぜずに効果を確かめる。
最初に、offset 解決で作成した作業用 Object を graph 構築でコピーし直す代わりに移動する。公開 API が返す参照、リンク、エラーと全出力を照合する。

実出力 72 項目がバイト単位で一致した。到達 4 項目の自前のサイクル数は幾何平均で 2.7% 減り、全 75 項目では 0.05% 減だった。queue と set は未試行として残した。[全出力と到達診断・計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-owned-repack-graph.md)を保存した。

## 試行 40 — autofit の点表現を小さくし、座標コピーを減らす

root [ADR 0301](../../adr/0301-experiment-autofit-compact-points.md)（提案用 worktree の `docs/adr/0301-experiment-autofit-compact-points.md`）を起案した。
基準の autohint 18 項目では FT 比 0.50 以下が 0 件だった。先行試行 H1 の元 TSV が現存しないため、既存の差分を精読した。最初に選んだ固定コミットは H1 に加えて H2 の segment・edge・span 縮小も含んでいたため、H1 単独として計時せず、試行 43 に分けた。

## 試行 41 — 複数のセル境界を一方向だけに越える辺を特化する

root [ADR 0302](../../adr/0302-experiment-raster-single-axis-walk.md)（提案用 worktree の `docs/adr/0302-experiment-raster-single-axis-walk.md`）を起案した。
試行 37 の行コピー後も直接ラスタが最多だった。既存走査の符号判定が全ステップで同じになると確かめられる場合に、一方の逆数とセルの更新だけを使う。
既存の random 60,000 ケースと範囲外検査、固定のセル差分比較が通った。試験用の計時モジュールは最初に `std` の import が不足してコンパイルに失敗し、テスト内に追加した。
サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

100 字のウォームでは自前のサイクル数が 7.0%、命令数が 6.2% 増えた。自前の全 655 行の画像は一致した。固定カーネルだけの時間は振れが大きく、全体で改善しなかったため採用を見送る。[テスト・全体計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-single-axis-walk.md)を保存した。

## 試行 42 — ラスタ差分セルへの連続加算の重複を計数する

root [ADR 0303](../../adr/0303-experiment-raster-cell-update-diagnostics.md)（提案用 worktree の `docs/adr/0303-experiment-raster-cell-update-diagnostics.md`）を起案した。
`Canvas::add` は隣接する二つの差分セルに加算する。連続する X ステップで実際に同じ index が再更新される回数と方向を計数し、負荷が十分大きい場合に限り加算の統合を試す。
試行 41 の変更を含まない描画統合版で診断し、CPU 側の命令位置と全差分セルを確認する。

固定 3 サイズで、重複した加算は元の差分セル更新の約 16% にあたり、すべて X 移動時だった。全 485 適用行の位置と画像は従来と一致した。[3 サイズの計数・診断費・CPU と命令位置](../../benchmarks/2026-12-30-hb-ft-2x-raster-cell-update-diagnostics.md)を保存した。

## 試行 43 — autofit の点と segment・edge・span 縮小をまとめて比較する

root [ADR 0304](../../adr/0304-experiment-compact-autofit-points-and-edges.md)（提案用 worktree の `docs/adr/0304-experiment-compact-autofit-points-and-edges.md`）を起案した。
H1 と H2 を含む既存コミット全体を隔離適用する。9 フォント・normal と light の全 glyph で、点・タグ・advance・エラーを自前の対照と照合し、同じ 18 項目について FreeType 比を取る。

18 項目で自前のサイクル数は幾何平均で 18.3% 減り、FT 比は 1.142 から 0.934 に下がった。FT 比 0.50 以下は両版 0/18。9 フォント×2 モードの全 glyph の点・タグ・advance・エラー出力は一致した。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-compact-autofit-points-and-edges.md)を保存した。

## 試行 44 — 短いウォーム描画をバッチ計測して PGO を再検証する

root [ADR 0305](../../adr/0305-experiment-batched-workspace-measurement.md)（提案用 worktree の `docs/adr/0305-experiment-batched-workspace-measurement.md`）を起案した。
試行 38 の達成判定に使う 100 字のばらつきを切り分ける。通常版と PGO 版で warm の計時単位を 32 回に揃え、QoS の標準条件と既存個別計測と同じ指定を別々に測る。
初回のビルドで計時の内部型が一致せず、累積前に `u128` へ変換して再ビルドした。サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

最初の PGO ビルドは、別の隔離コピーで採ったプロファイルでは `render_points` と `shape_core_entry` のデータを照合できなかったため、同じ隔離コピーで訓練し直した。

同じバイナリで訓練し直すと、100 字 warm の HB+FT 比の中央値は標準・interactive の両 QoS で 0.481 になった。いずれも 3 プロセス中 1 回は 0.50 を上回った。interactive では自前サイクル数が 11.8% 減った。[計測、画像照合、再訓練とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-batched-workspace-measurement.md)を保存した。

## 試行 45 — Coverage の narrow 出力を一括で直列化する

root [ADR 0306](../../adr/0306-experiment-bulk-coverage-words.md)（提案用 worktree の `docs/adr/0306-experiment-bulk-coverage-words.md`）を起案した。
試行 9 では `Sub::coverage` がトップスタックで 199 標本を占めた。既存の公開 Serializer と Object を維持し、narrow の連続値の追記を一括にして保持量更新を 1 回にする。

全 72 実 subset 出力がバイト単位で一致した。75 項目の幾何平均は自前の命令数が 0.5% 減り、サイクル数が 1.4% 増えた。HB 比 0.50 以下は 2→2 件で、この一括化は採用を見送った。[全出力照合・計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-bulk-coverage-words.md)を保存した。

## 試行 46 — X 移動時に隣り合う差分セル更新を統合する

root [ADR 0307](../../adr/0307-experiment-raster-adjacent-cell-merge.md)（提案用 worktree の `docs/adr/0307-experiment-raster-adjacent-cell-merge.md`）を起案した。
試行 42 で観測した重複を、`walk` 内で 1 セル分だけ保留して次の加算とまとめる。Y 移動の後と関数の終端、MASK 境界で従来の差分セルと一致することを確かめ、計数を外した版を固定 3 サイズで比較する。

全 485 適用行の位置と画素は両版の全反復で一致した。命令数は全サイズで 4～5% 増え、1,000・10,000 字では対 HB+FT 比も悪化したため採用を見送った。[出力照合・対比較・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-adjacent-cell-merge.md)を保存した。

## 試行 47 — FT 互換描画の固定三サイズを連続実行で測り直す

root [ADR 0308](../../adr/0308-experiment-batched-ft-integrated-measurement.md)（提案用 worktree の `docs/adr/0308-experiment-batched-ft-integrated-measurement.md`）を起案した。
試行 37 の互換集合と試行 46 の差分セル統合を、固定三サイズで同一のバッチとスレッド QoS を両エンジンに適用して比較する。100、1,000、10,000 字の warm バッチはそれぞれ 32、8、2 反復とし、cold は一回の処理で計る。
サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

標準 QoS で既存の描画統合版は、100 字の全 3 プロセスで HB+FT 比 0.465～0.487 だった。1,000・10,000 字は目標の 0.50 を下回らなかった。差分セル統合版は両 QoS で自前のサイクル数と命令数が増えた。[全条件の照合・計測・プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-batched-ft-integrated.md)を保存した。

## 試行 48 — 点列の直接ラスタと縮小した autofit を組み合わせる

root [ADR 0309](../../adr/0309-experiment-combined-freetype-compatible-render.md)（提案用 worktree の `docs/adr/0309-experiment-combined-freetype-compatible-render.md`）を起案した。
個別 FreeType 比較で改善した直接ラスタと autofit の差分を同じ基準へ適用し、単独試行と同じフォント・glyph・処理条件で出力と全項目のサイクル数を確かめる。

対照・試行の `--once` は 399 行の検査出力がバイト一致した。初回の重点フィルタには `render_color raster` の 18 項目も含まれたため、初報の 57 を計測ログ上の 75 項目に訂正した。固定の全 387 項目の分母は同じ。
重点 3 反復では、対照比のサイクル数が直接ラスタ 39 項目すべてで減り、幾何平均は 0.6802 だった。FT の半分以下に達した直接ラスタは 1 件から 17 件に増えた。autofit 18 項目も対照比の幾何平均 0.8297 だった。FT の半分以下に達した autofit は 0 件だった。[重点集計](raw/combined-ft-individual-focus-summary.txt)を保存した。
固定全 387 項目の 3 反復では、自前サイクル数の対照比は直接ラスタ 39 項目で 0.6811、autofit 18 項目で 0.8200、その他 330 項目で 0.9912、全体で 0.9461 だった。FT 比が半分以下になった直接ラスタは 14/39、全 FT 比較では 41/157 だった。重点ランの 17/39 と全件ランの 14/39 は別の計測である。 [全件の比較と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-combined-ft-individual.md)を保存した。

## 試行 49 — autofit の区間比較をブロック単位で除外できる割合を調べる

root [ADR 0310](../../adr/0310-experiment-autofit-span-block-diagnostics.md)（提案用 worktree の `docs/adr/0310-experiment-autofit-span-block-diagnostics.md`）を起案した。
試行 43 の Roboto の CPU プロファイルで上位だった Latin の link 処理について、順位と同点の扱いを維持したまま、元順序の隣接ブロックを除外できる割合と準備費を測る。

283,740 比較のうち、元順序の 8 span 単位で 5.17%、16 span 単位で 4.21% の除外候補を観測した。診断に使った 9 フォントの点・タグ・advance・エラー出力は一致した。準備とブロック判定に対して除外数が少ないため、本体は実装を見送った。[件数・診断費・CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-autofit-span-block-diagnostics.md)を保存した。

## 試行 50 — 同一 face の検証を保持して新規 ShapePlan を作る

root [ADR 0311](../../adr/0311-experiment-prepared-font-fresh-plans.md)（提案用 worktree の `docs/adr/0311-experiment-prepared-font-fresh-plans.md`）を起案した。
既存の未準備 Font、`Font::with_shaping_tables`、`ShapePlanBuilder` で plan を毎回新規構築する。同じ face の保持条件で HB と比較し、準備費と反復構築費を分ける。
4 フォント、基準・追加系列の合計 25,686 件で未準備、検証済み、builder の出力が一致した。HB との比較で Gulzar の追加系列に 1 行差があり、その系列を達成判定から外した。基準系列の builder の warm 構築・破棄サイクル数比は HB に対し Gulzar 0.696、Duployan 0.853、Roboto 1.121、Devanagari 1.233 だった。[条件、保持量と計測結果](prepared-fresh-plans-0311.md)を保存した。

## 試行 51 — CFF の範囲索引を準備済みの CID 配列と比較する

root [ADR 0312](../../adr/0312-experiment-prepared-dense-cff-cid.md)（提案用 worktree の `docs/adr/0312-experiment-prepared-dense-cff-cid.md`）を起案した。
Source Han Sans では既存の範囲索引を使った CID lookup が FT 比 0.590、索引なしの各 glyph 照会が 854.61 だった。既存の `Cff` の Copy と allocation-free の契約を保ち、caller-owned な配列へ CID を一回だけ展開する経路を追加した。
既存の範囲索引と準備済み配列を全 glyph で同じ値に照合し、準備費、順序・非順序の照会、保持バイト数を測る。サブエージェント枠が使用中のため、親エージェントが ADR と隔離実装を担当した。

Source Han Sans 全 10,452 glyph の CID が既存方式と FreeType で一致した。準備済み配列の warm 比は順次・シャッフルとも約 0.026、face open と準備を含む全 glyph の順次照会でも比 0.320～0.332 だった。[全件照合、準備費、計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-dense-cff-cid.md)を保存した。

## 試行 52 — 直接ラスタの配置倍率を 1 と 4 に特化する

root [ADR 0313](../../adr/0313-experiment-raster-placement-scale.md)（提案用 worktree の `docs/adr/0313-experiment-raster-placement-scale.md`）を起案した。
試行 47 の CPU スタックで直接ラスタが最多だったため、検査済みの非 overlap・overlap の倍率をそのまま定数引数として輪郭分解へ渡す。元の入力検査、補間・wrap は維持する。
既存 random 60,000 ケース、範囲外、倍率不一致の 3 検査が通った。サブエージェント枠が使用中のため、親エージェントが隔離実装と計測を担当した。

標準 QoS の warm 3 プロセスでは、自前サイクルの中央値が 100 / 1,000 / 10,000 字で順に 2.9% / 1.8% / 1.0% 減った。HB+FT に対するサイクル数比の中央値は 0.464 / 0.574 / 0.596 から 0.452 / 0.557 / 0.605 だった。100 字の 3 回目は 0.527 だった。計測の[100 字](raw/raster-placement-scale-summary-100.txt)、[1,000 字](raw/raster-placement-scale-summary-1000.txt)、[10,000 字](raw/raster-placement-scale-summary-10000.txt)の集計を保存した。[ベンチマーク記録](../../benchmarks/2026-12-30-hb-ft-2x-raster-placement-scale.md)に固定条件を記載した。固定 1,000 字の前後プロファイルでは両版とも直接ラスタが最多だった。長い入力での改善幅が小さく、10,000 字で HB+FT 比の中央値が上がったため採用を見送った。

## 試行 53 — 命令のない native hint で縦 phantom の準備を省く

root [ADR 0314](../../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md)（提案用 worktree の `docs/adr/0314-experiment-native-hint-lazy-vertical-phantoms.md`）を起案した。
既存の N5 試作を確認し、基準コミット `675e3109` の default variation で、現在と祖先の glyph 命令が空と確定した場合だけ縦 phantom の準備を省く。合成 glyph の `USE_MY_METRICS`、兄弟間の状態保存、親命令と子のエラー順を比較する。先行試作の FT 比 1.149 から 0.684 は複数差分を含むコピーの最短値で、対応 TSV を確認できなかったため、今回の単独効果は隔離実装で測る。先に記載した normal/light を、既存 10 項目が実行する normal の反復ロードと first load に訂正した。 [差分](native-vertical-phantoms-trial.patch)は固定基準から適用した 2 ファイルを実装とバイト照合した。synthetic 2 件を含む `tt_hint` 全 12 件と、outline ライブラリ 77 件が通った。最初の release ビルドは C 参照のリンク先がなく停止し、共通ライブラリへリンクして再ビルドした。通常ロード5項目の自前サイクル数比の幾何平均は 0.7854、first load 5項目は 0.9447 だった。既存の native hint 項目に FT 参照列がないため、対 FT 比はこの計測から算出できない。[計測、検査と前後の CPU スタック](../../benchmarks/2026-12-30-hb-ft-2x-native-vertical-phantoms.md)を保存した。

## 試行 54 — 公開 Object API を維持したサブセットの一括処理

root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md)（提案用 worktree の `docs/adr/0315-experiment-subset-table-bulk-copy.md`）を起案した。試行 9 の元コミットのうち、公開 Object API を変更した serializer と repacker を除き、後続コミットの[サブセット処理差分](subset-table-bulk-trial.patch)だけを適用する。必要な [16-bit 一括追記](subset-table-bulk-shared-helper.patch)と[計測外の出力保存](subset-table-bulk-bench.patch)は両側に共通で適用する。サブエージェント枠の使用中に親エージェントが提案と隔離コピーを準備した。 共有する補助メソッドに不足があり最初の試行ビルドは停止した。API の型を維持したまま補助メソッドを両版に追加して再ビルドし、生成した 72 件のファイルを全バイト照合した。75 項目の自前サイクル数比は幾何平均 0.7000、HB 比 0.50 以下は 2/75 から 14/75 だった。実出力を作る 72 項目だけでは自前 0.6872、HB 比 0.50 以下は 0/72 から 12/72 だった。Roboto の前処理は自前比 1.3191 だった。[試行の記録](subset-table-bulk-0315.md)に修正と比較範囲を残し、[ベンチマークと CPU プロファイル](../../benchmarks/2026-12-30-adr0315-subset-table-bulk.md)を保存した。

## 試行 55 — 差分配列の折り返しを末尾の追加セルで受ける

root [ADR 0316](../../adr/0316-experiment-raster-delta-guard-cell.md)（提案用 worktree の `docs/adr/0316-experiment-raster-delta-guard-cell.md`）を起案した。試行 42 で見つかったセルごとのマスクとロード・ストアを対象に、走査順を維持して隣接する 2 セルへ連続アクセスする。折り返し分は追加セルで受け、sweep の前に先頭へ wrapping 加算する。[試行差分](raster-delta-guard-trial.patch)を用意した。サブエージェント枠が使用中のため親エージェントが提案と隔離実装を担当した。 差分配列の折り返しと失敗後の再利用を含む、ラスタ単体 30 件と輪郭 3 件が通った。輪郭比較は 60,000 例を含む。[テストログ](raw/raster-delta-guard-tests.log)を保存した。
全 485 適用行の位置と画素は一致した。10,000 字の自前サイクル数は 6.7% 減り、HB+FT に対する比は前後とも 0.587 だった。100 字で自前のサイクル数と命令数が増えたため採用を見送った。[計測・CPU プロファイル・逆アセンブル](../../benchmarks/2026-12-30-hb-ft-2x-raster-delta-guard-cell.md)を保存した。

## 試行 56 — COLRv1 の固定変換とパレットを準備済み経路で再利用する

root [ADR 0317](../../adr/0317-experiment-colrv1-fixed-tape-and-palette.md)（提案用 worktree の `docs/adr/0317-experiment-colrv1-fixed-tape-and-palette.md`）を起案した。先行記録の FT 比は paint tree の走査を含む比較で、同じ出力を生成したと確認できない。固定変換とパレットの再利用だけを[差分](colrv1-fixed-tape-trial.patch)で分け、既存の `ColorTables` から測る。[比較ハーネス](colrv1-fixed-tape-bench.patch)は最初の face と paint の計時、および計時外の命令・画素列の保存を共通に追加する。準備済み索引の検査結果を別のテーブルへ流用できる入口に気づいたため、索引による検査省略は今回の差分から外した。
COLRv1 の命令列と画素を含む 3 ファイル、合計 8,529,108 バイトが対照と試行で一致した。warm paint の自前サイクル数比は 3 項目の幾何平均 0.8097、recording は 0.8744、cold first paint は 1.0070、ラスタ合成の 12 項目は 1.0045 だった。HB の比較はコールバック件数が異なるため達成判定に含めなかった。固定3フォントのテープ保持容量は両版で 37,888 / 44,032 / 114,688 バイトが一致した。追加の容量・境界テスト 2 件と可変変換を含む既存テスト 1 件は両版で通った。[全項目の比較と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-colrv1-fixed-tape.md)を保存した。

## 試行 57 — 新規 ShapePlan の stage で feature 配列を借用する

root [ADR 0318](../../adr/0318-experiment-shape-plan-stage-feature-borrow.md)（提案用 worktree の `docs/adr/0318-experiment-shape-plan-stage-feature-borrow.md`）を起案した。Gulzar の準備済み plan 構築のプロファイルで `MapBuilder::compile` が上位だった。stage ごとの feature 配列の clone を [差分](stage-feature-borrow-trial.patch)で省き、同じ順で生じる lookup と出力を調べる。サブエージェント枠が使用中のため親エージェントが提案と隔離実装を担当した。`sofel-shape --lib` の 66 件が通った。[テストログ](raw/stage-feature-borrow-tests.log)を保存した。
4 フォントの 25,686 件で試行内の 3 経路が一致した。HB と一致した 7 条件では、builder の命令数が幾何平均で 8.7% 減り、HB サイクル数比は 0.745 から 0.744 に変化した。2 倍に達した条件はなかった。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-stage-feature-borrow.md)を保存した。

## 試行 58 — FreeType と同じ出力でネイティブヒンティングを測る

root [ADR 0319](../../adr/0319-experiment-native-hint-freetype-paired.md)（提案用 worktree の `docs/adr/0319-experiment-native-hint-freetype-paired.md`）を起案した。試行 53 の既存ベンチに FT 参照がなかったため、両側を v40 と同じ ppem・ロード条件に揃え、全 glyph の点・タグ・輪郭終点・advance・成否を照合する。差がある場合は一致集合を固定して全 glyph の結果と分ける。normal と light、および face 準備を含む cold と warm を測る。

隔離した対照と root [ADR 0314](../../adr/0314-experiment-native-hint-lazy-vertical-phantoms.md) の production 差分を加えた試行を `675e3109` から準備した。両版の C/Rust 計測ファイルは SHA-256 が一致し、共通の[計測差分](native-ft-reference-harness.patch)を元の基準へ dry-run 適用できた。warm は保持済み face の全 glyph、cold face は事前読込済み bytes から face を毎回開いて size を設定し、最初の glyph を読む。既存 first load の費用には新規 face open を含まないため別に扱う。最初の短い bench テストは variation 呼出しに bytes 引数がなく、既存の bench テスト初期化で `number` が欠けていてコンパイルに失敗した。共通の計測差分で双方を補正し、対照と試行の短いテストは各 1/1 通過した。

最初の計時外照合では Comfortaa の 875/879 glyph が不一致と出た。glyph 0 の72点座標、輪郭終点、advance は双方同じで、タグも双方149だった。比較器が FreeType のタグだけを輪郭種別へ正規化した偽差であり、sofel 側にも `& 3` を適用して双方のテストを再実行し、各 1/1 通過した。最初の[照合ログ](raw/native-ft-reference-base-verify-initial.err)と全 glyph の[値](raw/native-ft-reference-base-verify-initial.out)も残した。修正後の release 実行体では 5 フォントの normal/light 計 15,498 glyph が全て FT と一致し、[対照](raw/native-ft-reference-base-verify.err)と[試行](raw/native-ft-reference-trial-verify.err)の全出力も byte 一致した。実行ファイルの SHA-256 は対照と試行で異なり、試行側で [`sofel-outline` の再コンパイル](raw/native-ft-reference-trial-release-tags.log)を確認した。

対照の初回 release の出力 15,498 件を[再集計](reclassify-native-hint-tags.py)したところ、タグの高位ビットを含む全点・タグ・輪郭終点・送り幅が一致した。[再集計表](raw/native-ft-reference-base-verify-initial-reclassified.tsv)を保存した。修正後の debug の対照・試行でも同じ 7,749 glyph × 2 target の出力が一致した。

固定 25 項目を 3 組測った。保持済み face の反復ロード 10 項目の対 FT サイクル数比は、対照 2.2856、試行 1.7768、0.50 以下は両版とも 0/10 だった。cold face の 10 項目は 0.5594 から 0.5363、0.50 以下は中央値で 4/10 から 6/10 だった。試行で 3 反復すべて 0.50 以下だったのは Roboto と Noto Nastaliq Urdu の Normal・Light の 4 項目。SourceSerif の 2 項目は 3 回目が 0.50 を超えた。cold face の最初の glyph も 5 フォント × 2 target × 3 回の新規 face で点座標・生タグ・輪郭終点・送り幅を検査し、双方 FT と一致した。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-ft-reference.md)に raw データと限界を記録した。

cold face の追加 integration test は初回、C shim の静的 link 指定が test binary に伝わらず exit 101 だった。[失敗ログ](raw/native-ft-reference-base-cold-test.log)を残し、test-only の link 指定を加えた[差分](native-ft-cold-verify-test.patch)で対照・試行・root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) の各 1/1 が通った。最初の sandbox 内 `sample` は観測権限不足で exit 255、`/usr/bin/time -l` も `sysctl kern.clockrate` の権限不足で exit 1 だった。[sample 失敗](raw/native-ft-reference-profile.log)と[time 失敗](raw/native-ft-reference-base-once-sandbox-failed.err)を保存し、権限付きの再実行で成功した。

## 試行 59 — 命令のない単純 glyph で TrueType 作業領域の初期化を省く

root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md)（提案用 worktree の `docs/adr/0320-experiment-native-hint-empty-glyph-zone.md`）を起案した。試行 53 の差分を適用した対照から、空の命令列では未スケーリング点の再復号と作業領域の初期化を省く。既存の丸めとタグは維持する。先行の N1 と N2 のうち、この変更だけを[差分](native-empty-glyph-zone-trial.patch)へ入れた。サブエージェント枠が使用中のため、親エージェントが提案と隔離実装を担当した。空命令の直接経路と従来 VM 経路の結果を比較する v35/v40 の[テスト](raw/native-empty-glyph-zone-targeted-test.log)が通った。[TrueType ヒントの既存テスト](raw/native-empty-glyph-zone-tt-hint-test.log)も 12 件が通った。比較用の bench には試行 58 のタグ正規化修正を取り込み、5 ソースファイルが対照の計測入口と一致することを確認した。5 フォントの 7,749 glyph を Normal・Light で照合した。試行の release の 15,498 件の出力と診断は FT に全件一致した試行 58 の対照版とバイト一致した。[照合結果](raw/native-empty-glyph-zone-verify.err)を保存した。
warm 10 項目の自前サイクル数の幾何平均は対照比 0.6383、対 FT 比は 1.7824 から 1.1339 だった。cold face の 10 項目では対 FT 比が 0.5365 から 0.4851 になり、8 項目が 3 反復とも 0.50 以下だった。cold の同じ first glyph の出力も、新規 face で読み直した 5 フォント × 2 target × 3 回の全 30 組で点座標・生タグ・輪郭終点・送り幅が FT と一致した。[比較とCPUプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-empty-glyph-zone.md)を保存した。

## 試行 60 — simple glyf の検証で展開した flags を復号へ渡す

root [ADR 0321](../../adr/0321-experiment-simple-glyf-validated-flags.md)（提案用 worktree の `docs/adr/0321-experiment-simple-glyf-validated-flags.md`）を起案した。出力が一致する 1,000 字のプロファイルを基に、simple glyph の検証で読む repeat flags を caller-owned な領域へ一度展開し、同じ flags を再読する負荷を減らす。既存の点数制限、エラーと fallback を保ち、固定 3 サイズで比較する。

適用対象の 5、40、440 行で位置と画像が一致した。warm の対 HB+FT サイクル数比は 100 字で 0.505→0.528、1,000 字で 0.576→0.590、10,000 字で 0.606→0.606 だった。自前命令数は全サイズで増えた。前後の CPU プロファイルで新経路を確認したが、処理 glyph の計数、座標飽和と fallback の追加検査は残っている。2 倍速対策としては採用を見送った。[比較記録](../../benchmarks/2026-12-30-hb-ft-2x-glyf-expanded-flags.md)と[初回のビルド・プロファイル失敗を含む研究記録](glyf-checked-expanded-flags-trial.md)を保存した。

## 試行 61 — サブセットの出力ハッシュを計時外へ移す

[root ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) では、root [ADR 0315](../../adr/0315-experiment-subset-table-bulk-copy.md) の対照と試行に同じ計測モードを足す。固定 72 項目の出力生成と解放を計時し、出力全体の FNV-1a は従来モードで計時する。実出力は、旧版・試行それぞれの Rust/HB 間と前後の同じ実装間で全バイトが一致した。長さだけを消費する試行では対 HB サイクル数比の幾何平均が 0.574、3 回とも 0.50 以下が 28/72 だった。FNV-1a 込みの試行は幾何平均 0.663、中央値 0.50 以下が 13/72 だった。[固定条件の比較と CPU プロファイル](../../benchmarks/2026-12-30-adr0322-subset-output-scope.md)を保存した。

## 試行 62 — 公開済み TrueType 関数の CALL/LOOPCALL frame を再利用する

[root ADR 0323](../../adr/0323-experiment-truetype-published-call-frames.md) では、root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) を対照に、公開済み関数の frame 処理を単独で試した。局所関数と IDEF の動作、実効深さ、命令予算を照合し、5 フォントの Normal・Light の全 glyph を FreeType v40 と比較した。

先行 `9a0ecdbc` は N1/N2 以外にも公開関数 lookup、命令 parser、複数 opcode を変更していた。[単独差分](native-call-frame-trial.patch)は測定済み root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) から公開済み関数の CALL/LOOPCALL frame と必要な深さ・jump 検査だけを変更した。最初の合成テストは IDEF の定義数をテスト側で設定せず 2/3 で失敗し、[初回ログ](raw/native-call-frame-targeted-test.log)に残した。テスト条件を修正した[再試行](raw/native-call-frame-targeted-test-retry.log)は 3/3、[outline lib](raw/native-call-frame-lib-test.log)は 81/81、[実フォントの TrueType ヒント](raw/native-call-frame-tt-hint-test.log)は 12/12 通過した。対照と試行の release 全 15,498 件は FT v40 に一致し、[出力](raw/native-call-frame-trial-verify.out)は byte 一致した。新規 face の最初の glyph も[30組](raw/native-call-frame-cold-test.log)で FT と一致し、測定済み root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) の値と byte 一致した。

3組交互の試行 / 対照 cycles は warm 10条件で1.0019、cold face 10条件で1.0293、first load 5条件で1.0371となった。Comfortaa Normal の warm は1.0793だった。cold face のFT比0.50以下は中央値で8/10を維持したが、3反復すべてでは root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) の8/10から7/10になり、warmは0/10のままだった。4秒の前後CPU sampleでは Comfortaa の公開関数による深い再帰 stack が消えた一方、サイクル数は減らなかった。別の `--once` では最大RSSが対照131,825,664 B、試行135,102,464 Bとなり、出力45行は一致した。2倍速のための変更として採用を見送る。[比較とCPUプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-call-frame.md)を保存した。

## 試行 63 — ShapePlan の feature を作業配列内でソート・統合する

[root ADR 0324](../../adr/0324-experiment-shape-plan-feature-sort-in-place.md) では、Gulzar の warm builder で上位の feature ソートと統合時の確保を対象にした。投入順を含む既存のキーで不安定ソートし、隣接項目を同じ配列内で統合する。[試行差分](plan-feature-in-place-trial.patch)の既存 unit test 66 件は通過した。[テスト記録](raw/plan-feature-in-place-tests.log)を保存した。4 フォント 25,686 件の glyph ID・位置・cluster・flags が対照と試行でバイト一致した。HarfBuzz と出力が一致する 7 条件の warm builder は自前サイクル数が 1.6% 増え、命令数は 1.5% 減った。Gulzar は 3 プロセス中 1 回だけ HB の 0.50 以下で、2 倍速対策として採用を見送った。[結果と前後の CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-plan-feature-in-place.md)を保存した。

## 試行 64 — ラスタ・ネイティブヒンティング・サブセットを同一ビルドにまとめる

[root ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) では、root [ADR 0309](../../adr/0309-experiment-combined-freetype-compatible-render.md) のラスタ・autofit 統合版を対照に、公開 Object API を維持したサブセットとネイティブヒンティングの既測定差分を合成する。隔離コピーへの共通差分と試行差分の適用が通った。試行差分を逆適用して対照を準備し、FreeType v40 の比較用 bench 5 ソースが root [ADR 0319](../../adr/0319-experiment-native-hint-freetype-paired.md) の版とバイト一致することを確認した。対照・試行の `--once` 出力は 425 行でバイト一致した。サブセット 72 実出力と空 marker 3 件が前後で一致し、native の 15,498 件は両版とも FreeType v40 に完全一致した。[サブセット照合](raw/stacked-native-subset-output-check.tsv)と [native 照合](raw/stacked-native-subset-trial-native.err)を保存した。固定 387 項目・3 組の自前サイクル数は、直接ラスタと autofit を適用済みの対照から幾何平均で 7.6% 減った。参照の半分以下だった 3 回すべての比較は、HB 53→65/253、FT 41→42/157。別枠の native cold face では FT の半分以下が 4→8/10、warm の FT 比は 2.270→1.130 で 2 倍未達だった。Roboto の前処理は 28.9% 後退した。[固定比較と前後6本の CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-stacked-native-subset.md)を保存した。

## 試行 65 — 直接ラスタで小さい除数の逆数を表引きする

[root ADR 0326](../../adr/0326-experiment-raster-small-divisor-reciprocal.md) では、斜辺のセル走査が各辺で使う二つの逆数のうち、除数が 4,096 未満のものを固定表から得る。[差分](raster-reciprocal-trial.patch)は root [ADR 0308](../../adr/0308-experiment-batched-ft-integrated-measurement.md) の対照版に適用した。逆数の範囲内・範囲外・ゼロの照合を含む [unit test](raw/raster-reciprocal-tests.log) 30 件と、6 万件の乱数輪郭を含む [points test](raw/raster-reciprocal-points-test.log) 2 件が通った。固定三サイズの適用 485 行の配置と画像はすべて一致した。自前の warm サイクル数が 100、1,000、10,000 字で 7.5%、3.6%、1.6% 増えたため、採用を見送った。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-reciprocal.md)を保存した。

## 試行 66 — 保持済み face の静的 feature lookup 列を新規 ShapePlan から借用する

[root ADR 0327](../../adr/0327-experiment-shape-plan-static-feature-lookups.md) では、`ShapePlanBuilder` が保持する同じ face の通常 lookup 列を plan 構築中だけ借用する。可変フォントの実行時の lookup 選択と、公開 API の寿命を保つ。[試行差分](shape-static-feature-lookups-trial.patch)の unit test は 66 件が通過した。固定 25,686 件の全出力が対照と一致した。HB とも出力が一致する 7 条件で、warm builder の自前サイクル数は幾何平均で 12.5%、命令数は 14.4% 減った。Gulzar の対 HB 比は 0.639→0.567 だった。Gulzar で builder の保持 heap が観測上 1,136 B 増え、複製時にはそのデータを複写する。[失敗を含む試行記録](shape-static-feature-lookups-trial.md)と[比較・CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-static-feature-lookups.md)を保存した。

## 試行 67 — chained rule の admission で lookup バイト長だけを求める

[root ADR 0328](../../adr/0328-experiment-chain-rule-admission-length.md) では、Gulzar の cold builder で最も多い `ChainRule::new` を対象とする。admission の budget が使う lookup バイト長を返し、shaping と詳しい診断には既存の view を使う。[試行差分](chain-rule-admission-trial.patch)の最初の unit test ビルドは、`no_std` でテストの `alloc` 参照を解決できず失敗した。固定配列へ置き換えると、切り詰めと両幅の比較を含む 10 件が通った。[初回ログ](raw/chain-rule-admission-tests.log)と[再実行](raw/chain-rule-admission-tests-retry.log)を保存した。

[layout と admission の integration test](raw/chain-rule-admission-layout-tests.log) は 15 件が通った。root [ADR 0318](../../adr/0318-experiment-shape-plan-stage-feature-borrow.md) の対照と 4 フォント 25,686 件の glyph ID・位置・cluster・flags がバイト一致した。Gulzar 追加系列の既知の HB 差は同じ 1 件だった。[全出力照合の記録](raw/chain-rule-admission-exact-preflight.log)を保存した。

Gulzar 基準系列の cold builder は自前サイクル数が 22.0%、命令数が 20.5% 減った。HB のサイクル数も大きく揺れたため、対 HB の改善幅は未確定。出力一致の 7 条件における cold builder の幾何平均では、自前サイクル数は 1.2% 減った。[前後計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-chain-rule-admission.md)を保存した。

## 試行 68 — Source Sans と Source Han の少数文字 prepared サブセットを調べる

[root ADR 0329](../../adr/0329-experiment-small-prepared-subset-profile.md) では、試行 61 のハッシュなし計測で比が高かった Source Sans と Source Han の 10・64 文字の prepared subset を調べる。候補だった cmap の区間走査を確認したところ、通常 cmap では準備済みキャッシュが先に返る。ハッシュを計時外に置いた試行版のサイクル数比は Source Sans の 10 文字で 1.822、Source Han の 10 文字で 1.498、比較用の Roboto 42 glyph で 1.244 だった。CPU プロファイルでは Source Sans の `SidMap::add`、Source Han の `cff::create`、Roboto の `populate_unicodes` が上位だった。[同じ出力範囲での計測と CPU プロファイル](subset-small-prepared-0329.md)を保存した。

## 試行 69 — 二次曲線が同じセルに留まる線分の差分更新をまとめる

[root ADR 0330](../../adr/0330-experiment-conic-same-cell-segment-fold.md) では、直接ラスタの二次曲線について、連続する同一セル線分の集約余地を調べた。[feature付き診断差分](conic-fold-diagnostic.patch)をroot [ADR 0308](../../adr/0308-experiment-batched-ft-integrated-measurement.md)の対照に加え、固定100/1,000/10,000字の5/40/440行で計時外に数えた。conic線分は3,131/53,466/449,813、同一セルの非水平線分は205/6,817/55,757、連続区間は203/6,499/52,981だった。省ける `add` は2/318/2,776回、全 conic 線分比0.064/0.595/0.617%が上限となった。診断版の3組の自前 cycles はfeature無効対照比1.0342、instructionsは1.0368であり、4秒のCPU sampleも採取した。診断は別試行0325の計時と重なり、負荷を伴う。更新削減の候補が小さいためproductionの集約は実装せず、採用を見送った。[診断、比較と失敗の記録](../../benchmarks/2026-12-30-hb-ft-2x-conic-same-cell-diagnostic.md)を保存した。

## 試行 70 — ShapePlan の langsys feature index を builder で保持する

[root ADR 0331](../../adr/0331-experiment-shape-plan-langsys-feature-map.md) では、通常 lookup 列の共有で改善した root [ADR 0327](../../adr/0327-experiment-shape-plan-static-feature-lookups.md) を対照に、langsys の feature tag と index の対応も保持する。掲載順と未発見時の探索を維持し、25,686 件の出力が前後で一致した。HB とも出力が一致した 7 条件では、warm builder の自前サイクル数が幾何平均で 11.8% 減り、対 HB 比は 0.740→0.653 だった。Gulzar の新規 plan の自前サイクル数は中央値比で 1.8% 減り、保持 heap は観測上 1,136→2,800 B だった。Duployan の対 HB 比が 0.50 以下だったのは 3 回のうち 2 回で、自前の改善は安定しなかった。[比較と前後の CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-langsys-feature-map.md)を保存した。

## 試行 71 — Source Sans のサブセットで低位 SID を直接引く

[root ADR 0332](../../adr/0332-experiment-cff-sid-map-dense-low.md) では、少数文字の Source Sans のプロファイルに多かった `SidMap::add` を先行試行から単独で切り出す。低位 SID の対応を配列で引き、挿入順と出力 SID を保つ。Source Sans の 10 文字 retain-gids の自前サイクル数は 46.4% 減り、対 HB 比は 1.843→0.978 だった。固定 72 実出力は対照・試行・HB で一致した。72 項目の幾何平均の対 HB 比は 0.577→0.562 で、試行の 30/72 項目が 3 回とも 0.50 以下だった。[固定 75 項目の比較と CPU プロファイル](../../benchmarks/2026-12-30-adr0332-cff-sid-map.md)を保存した。

## 試行 72 — ネイティブ glyf の flag run の長さを調べる

[root ADR 0333](../../adr/0333-experiment-native-glyf-run-decoder.md) では、ネイティブロードの固定 5 フォントで run の分布を調べた。長さ 2 以上の run に属する点は 6,388/132,346（4.83%）で、Roboto では 0.43% だった。run をまとめる実装は見送った。X・Y の差分が両方 1 バイトの点が 43.1% を占めたため、次は座標の幅を使う場合を検討する。[集計、対照の再測定、CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-glyf-flag-runs.md)を保存した。

## 試行 73 — 両軸が 1 バイトの glyf 差分を専用経路で読む

[root ADR 0334](../../adr/0334-experiment-glyf-both-short-point-decode.md) では、flag run の分布を基に、X・Y が両方 short の点だけをまとめた分岐で読む。追加の配列を使わず、符号と飽和を現経路と照合する。

固定5フォントの57,035/132,346点（43.1%）は両軸が1バイトだったが、この静的集計は合成 glyph のロード時の再訪回数を含まない。[単独差分](glyf-both-short-trial.patch)はroot [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md)の `Points::next` だけを変え、Xの読取・更新を終えてからYへ進む。変更前に追加した短い3件は通過し、変更後は[全256 flagと各座標列長0〜4の逐次比較を含む4件](raw/glyf-both-short-targeted-test.log)、`sofel-read` 全テストが exit 0。固定対照のrelease SHAは `d813f206...`、試行版は `6e8a6b4a...` で、[試行ビルド](raw/glyf-both-short-release.log)は3分27秒だった。後から加えたテストは `#[cfg(test)]` の範囲だけで、計時 binary のproductionコードは同じである。FT/HB/shim の静的ライブラリはSHA一致し、両版のrelease全15,498件はFreeType v40と一致、[出力](raw/glyf-both-short-trial-verify.out)もbyte一致した。新規faceの最初のglyphも[30組](raw/glyf-both-short-cold-test.log)でFTと一致し、root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md)の照合行とbyte一致した。

交互3組の自前 cycles 試行/対照はwarm 10条件で1.0222、cold face 10条件で1.0047、first load 5条件で1.0027となり、両SHORT専用経路は改善しなかった。FT比0.50以下はwarm0/10、cold faceは3反復すべてで8/10のままだった。RobotoとComfortaaの両版で[4秒のCPU sample](../../benchmarks/2026-12-30-hb-ft-2x-glyf-both-short.md)を4本採取した。単発の最大RSSは対照136,904,704 B、試行136,200,192 Bで、出力45行は一致した。別試行0325の計時と重なる高いホスト負荷を記録したうえで、2倍速対策として採用を見送った。

## 試行 74 — CFF の retain-gids の空き区間に ENDCHAR を一括で書く

[root ADR 0335](../../adr/0335-experiment-cff-retained-gid-endchar-fill.md) では、Source Han Sans の少数文字で最も多かった `cff::create` 内の空き glyph ID の出力を対象にした。[試行差分](cff-endchar-fill-trial.patch)は通常の subroutine remap で、空き区間の ENDCHAR と program size をまとめて追加する。空き区間の unit test が通り、固定 72 実出力の 288 比較は対照・試行・HB の間で全バイト一致した。[照合表](raw/cff-endchar-fill-byte-comparison.tsv)を保存した。Source Han Sans の 10 文字 retain-gids で自前サイクル数は 16.1% 減り、同じ条件の HB 比は 1.499→1.288 だった。実出力 72 件全体の対 HB 比の幾何平均は 0.576→0.570、3 回とも半分以下の件数は 29/72 のままだった。[計測と前後の CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cff-endchar-fill.md)を保存した。

## 試行 75 — cold の chained rule 検証と warm の静的 plan 情報を組み合わせる

[root ADR 0336](../../adr/0336-experiment-chain-rule-admission-with-static-langsys.md) では、root [ADR 0331](../../adr/0331-experiment-shape-plan-langsys-feature-map.md) の face metadata の保持版へ、root [ADR 0328](../../adr/0328-experiment-chain-rule-admission-length.md) の chained rule 検証を重ねる。4 フォント 25,686 件の全出力は前後で一致した。HB とも一致する 7 条件の builder の自前サイクル数は、幾何平均で cold が 5.1% 減り warm が 0.6% 増えた。Gulzar の cold builder は 1,669,489→1,368,095 サイクル、同条件の warm は HB 比 0.581→0.774 だった。組み合わせの 2 倍速は未達。[比較と cold/warm の CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-langsys-chain-admission.md)を保存した。

## 試行 76 — 先行の少数文字サブセット改善を公開 Object 互換版へ移植する

[root ADR 0337](../../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) では、先行の cmap・CFF・レイアウトの改善を、出力比較を固定した root [ADR 0322](../../adr/0322-experiment-subset-output-hash-outside-timing.md) の試行版へまとめて移す。[対象 20 ファイルの差分](subset-prepared-replay-trial.patch)がそのまま適用でき、公開 Object 互換の serializer は対照とバイト一致した。既存の確保条件を含む [subset テスト](raw/subset-prepared-replay-tests.log) 404 件と [serializer テスト](raw/subset-prepared-replay-write-tests.log) 14 件が通過した。固定 72 実出力の 288 比較は、対照・試行・HB の間で全バイト一致した。対 HB サイクル数比の幾何平均は 0.5773→0.5012、3 プロセスでは 0.4965／0.5020／0.5007 だった。3 回とも HB の半分以下だった項目は 29→34/72。Roboto の 42 glyph retain-gids は 3 回とも 0.50 以下だった。[計測・出力照合・CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-subset-prepared-replay.md)を保存した。

## 試行 77 — 方向ごとのラスタセル走査を輪郭処理から切り出す

[root ADR 0338](../../adr/0338-experiment-direct-raster-walk-outlining.md) では、[1行の試行差分](raster-walk-outline-trial.patch)で直接ラスタの4方向DDAを `#[inline(never)]` にした。unit 29/29、60,000輪郭を含むpoints 2/2が通り、固定100/1,000/10,000字の5/40/440行は位置・画像とも対照とHB+FTに一致した。`render_points` の15,388 B symbolは試行で消え、4方向 `walk` が各320 Bになったが、呼出元 `render_loaded` は4,944→16,368 Bへ増えた。実行体の `__text` 全体は3,475,320→3,472,120 Bだった。

同じbinaryで各3組を追加して6組のwithin-pair中央値を得た。warm自前cyclesの試行/対照は100字0.9650、1,000字1.0001、10,000字1.0242で、instructionsは各1.0786/1.0989/1.0908と6組すべて後退した。対HB+FT cycles比は0.5253→0.5228、0.5666→0.5840、0.6060→0.6267となり、2倍速は未達。対照・試行の標準QoSで[4秒のCPU sample](../../benchmarks/2026-12-30-hb-ft-2x-raster-walk-outlining.md)を採り、試行の独立した `walk` stackを確認した。100字のcyclesには大きな組間変動があり、長い2サイズの後退と一貫した命令数増を踏まえ採用を見送った。初回のsymlink path失敗も[記録](raw/raster-walk-outline-build-initial-failure.txt)した。

同じ release profile で 3 組を再計測し、warm は 100・1,000・10,000 字で自前サイクル数が順に 6.5%、4.1%、6.8% 増えた。いずれのサイズも 3 回すべてで HB+FT の半分以下にはならず、採用を見送る。[再計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-raster-walk-outlining-matched-profile.md)

## 試行 78 — CFF1 の unhinted outline に短縮インタプリタを使う

[root ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) では、先行 PoC の CFF1 static の unhinted draw/load だけを短縮し、範囲外・失敗時は既存インタプリタへ戻した。固定シード4,000 charstring×2 scaleの点・タグ・終点・命令列、無効入力、SourceSansの32/96 ppem・3,884 bitmapの元インタプリタ比、固定全件 `--once` 425行が一致した。計時外の実フォント診断では3フォント13,119/13,119 glyphが短縮経路を通り、fallback 0だった。3組の試行/対照cycles比はSourceSansのunscaled/48px outlineで0.413/0.442、48px rasterで0.732だった。3フォント×3条件のFT集約比は0.238〜0.389、各組もすべて0.50以下で、後続の試行84でFTの全命令・全画素の直接一致を確認した。HBのoutlineは出力未照合のthroughput値で、比0.536〜0.612のため2倍未達。[計測・CPUプロファイル](../../benchmarks/2026-12-30-adr0339-cff1-plain-unhinted.md)と[失敗・診断](cff1-plain-unhinted-0339.md)を保存した。

## 試行 79 — FreeType 互換 gvar の整数 delta を直接乗算する

[root ADR 0340](../../adr/0340-experiment-gvar-ft-integer-delta-product.md) では、16 ビットの整数 delta に scalar を掛ける場合の既存の固定小数点演算を、飽和する整数積で表す。[差分](gvar-ft-integer-delta-trial.patch)の gvar unit test 13 件は通過した。固定 2 フォントの 3 位置と 2 scale で draw と load を比較した 28,536 行の全出力がバイト一致した。[照合記録](raw/gvar-ft-integer-delta-exact-preflight.log)を保存した。3 組の自前サイクル数比は Roboto Flex の unscaled/48 ppem で 1.004/1.017、Source Serif で 1.014/1.019 だった。確保回数と予算の検査は通過した。4 秒の CPU プロファイルでは、対照と試行のいずれでも `apply_ft` と `GlyphVariationData::from_offsets` が上位だった。命令数も全 4 項目で増えたため、採用を見送った。[計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-gvar-integer-delta.md)を保存した。

## 試行 80 — 改善済みサブセット版の ENDCHAR 一括出力を確認する

[root ADR 0341](../../adr/0341-experiment-prepared-subset-endchar-runs.md) では、root [ADR 0337](../../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) に他の ENDCHAR 一括出力の差分を重ねられるか調べた。root [ADR 0337](../../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) に同じ処理がすでに含まれ、差分の dry-run も該当箇所で適用できなかった。実装と計時は開始しなかった。[重複の記録](prepared-subset-endchar-overlap.md)を保存した。

## 試行 81 — CFF INDEX の offset をデータ幅ごとに直接読む

[root ADR 0342](../../adr/0342-experiment-cff-index-fixed-width-offset-read.md) では、ループで読む CFF INDEX の offset を、既存の 1〜4 バイト幅に合わせた読み方に置き換える。Source Sans の少数文字の String INDEX で残る読み込みを対象とし、検証境界と出力バイト列を維持する。 固定 72 項目の対照、試行、HB の出力が全バイト一致した。最初の 3 組は release 設定の違いがあったため、[予備記録](cff-index-offset-trial.md)として残した。同じ fat LTO 設定で再測定すると、自前サイクル数比は 0.987、命令数比は 0.999。HB 比は 0.494→0.495 で、コード変更による明確な改善が確認できず、単独の採用を見送った。[再計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cff-index-offset-matched-profile.md)を保存した。

## 試行 82 — 公開済み FDEF/IDEF の番号引きを密度で選ぶ

[root ADR 0343](../../adr/0343-experiment-truetype-published-body-index.md) を実装前に起案した。[独立した差分](native-shared-bodies-trial.patch)はroot [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md)の `tt_hint.rs` だけを変更する。公開済み本体が密で最大番号+1が4,096以下かつ定義数の8倍以下なら番号表を作り、疎な場合は従来のBTreeMapを使う。局所再定義の優先、公開済み本体の借用、Arc共有とcopy-on-writeを維持する。合成テストは実装前に未定義型でexit101、実装後は2/2、既存 `tt_hint` unit testは50/50、実フォントのintegration testは12/12、`cargo fmt --check -p sofel-outline` はexit0だった。[redログ](raw/native-shared-bodies-targeted-red.log)、[短いテスト](raw/native-shared-bodies-targeted-test.log)、[既存VMテスト](raw/native-shared-bodies-tt-hint-test.log)を保存した。

固定5フォント、FreeType v40のNormal/Light全15,498件とfresh face cold30組は点座標・生タグ・輪郭終点・advance・成否が一致した。3組の試行/対照cycles幾何平均はwarm 0.9939、cold 1.0292、first load 1.0319で、coldのComfortaa Normal/Lightは1.1131/1.0950へ後退した。計時後に `#[cfg(test)]` の[別診断差分](native-shared-bodies-id-diagnostic.patch)で公開番号を採ると、ComfortaaのFDEF 0～139の140件だけが番号表を使い、他4フォントのFDEFと全IDEFは0件だった。coldの後退と番号表の構築費用の因果は未分離である。`sample`は通常権限で拒否され、権限付きで4本を採った。単発最大RSSは対照135,200,768 B、試行128,565,248 Bであった。初回の `time -l` もsandboxのsysctl権限で失敗し、権限付きで再採取した。warmの改善幅は0.61%で2倍目標への改善は小さく、coldが後退したため採用を見送る。[計測・失敗・プロファイルのsnapshot](../../benchmarks/2026-12-30-hb-ft-2x-native-shared-bodies.md)、[3組の集計](raw/native-shared-bodies-summary.tsv)、[公開IDの診断](raw/native-shared-bodies-ids.log)を保存した。

## 試行 83 — gvar tuple header の検証ループを短くする

[root ADR 0344](../../adr/0344-experiment-gvar-tuple-header-validation.md) では、0340の変更なし対照に対し、tuple headerの4バイト読みとheader sliceの範囲検査を`sofel-read`の検証ループだけへ適用した。旧ループとのOption有無・公開tuple比較、read lib 10件、gvar 6件が通り、固定2フォント・3位置・2 scaleの全出力28,536行もバイト一致した。初回の性能比較は前後のCargo release profileが異なったため[予備記録](../../benchmarks/2026-12-30-hb-ft-2x-gvar-header-scan.md)とした。同じfat LTO設定で再ビルドすると、bench/outline/readのprofile fingerprintとC参照が一致し、全28,536行は再度バイト一致した。3交互組のFT適合4条件で自前cyclesの幾何平均は試行/対照1.001292、instructionsは0.993394で、2倍には届かなかった。[差分](gvar-header-scan-trial.patch)と[再計測・CPUプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-gvar-header-scan-lto.md)を保存した。

## 試行 84 — CFF1 の FreeType 出力を glyph ごとに直接照合する

[root ADR 0345](../../adr/0345-experiment-cff1-ft-exact-output.md) では、試行78の集約値チェックを補い、固定 FreeType v40 の `ft-dump` と対照・試行に同じ診断コードを適用した。SourceSans 1,942、NotoSerifMyanmar 725、SourceHan subset 10,452 glyphについて、unscaled/48px outlineの全命令・CBoxと48px rasterの位置・寸法・全画素を照合し、各版39,357件、合計78,714件の差分は0だった。これで試行78のFT比0.5以下の9条件は出力同等の性能達成へ算入できる。HB outlineは結果未照合である。試行用の production・共通計時コードは変更しなかった。[固定入力・コマンド・参照出力・差分](cff1-ft-exact-0345.md)を保存した。

## 試行 85 — 静的 glyf の描画前の座標と輪郭を保持する

[root ADR 0346](../../adr/0346-experiment-retained-static-glyf-geometry.md) を起案した。固定文字列の各 glyph を毎回ラスタ化しながら、静的 glyf のロードで得た点、タグ、輪郭終点を同じ corpus 世代、face、ppem、glyph ID の条件で保持する。保持上限は 4 MiB と 4,096 スロット。サブエージェント枠はほかの試行で使用中のため親エージェントが担当した。[計測用の差分](retained-glyf-geometry-trial.patch)は固定対照 source へ dry-run 適用できた。最初の変更スクリプトは既存関数名が複数箇所にあり停止した。挿入箇所を限定してやり直した。 固定 5/40/440 行は両版で位置・形状・全画素が HB+FT と一致した。warm のサイクル数の対 HB+FT 比は 100 字で 0.368～0.403、1,000 字で 0.440～0.475、10,000 字で 0.543～0.559。配列で衝突を拒否した 10,000 字は 4 MiB 枠のうち 2.0 MB を保持し、warm で 81,768/171,984 の照会が hit した。[ベンチマークと CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-retained-glyf-geometry.md)を保存した。

## 試行 86 — 先行した少数文字サブセット改善の後半を再生する

[root ADR 0347](../../adr/0347-experiment-subset-second-wave-replay.md) を実装前に起案し、固定root [ADR 0337](../../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md)のsourceへ先行`1731fd61..556f91e7`の`sofel-subset`とCFF readの14ファイルだけを[再生](subset-second-wave-prior.patch)した。差分は739行追加・254行削除で、`patch --dry-run`はexit0だった。先行版が使う`Serializer::object_serial`と`extend_with`は固定`sofel-write`に無く、最初の短いテストは3箇所でcompile errorのexit101となった。14ファイル内の[互換補正](subset-second-wave-compat.patch)で非空coverage memoを安全側に無効化し、PairSetのbulk書込みを`alloc`の2パスへ変えた。補正後のsubsetテストは406/406、serializerテストは14/14で、既存の確保条件も通った。

固定72実項目の対照Rust・HBと試行Rust・HBの四方向288比較は全バイト一致した。3組75項目のうち72実出力について、試行/対照cyclesの幾何平均は0.8903、instructionsは0.9031、対HB cyclesは0.4972→0.4392だった。試行の各組対HB幾何平均は0.4379/0.4378/0.4387で、項目ごとに3回すべて0.50以下は31→45/72へ増えた。一方、Robotoの42 glyph retain-gidsは自前cyclesが1.2247倍に後退し、試行の1回はHB比0.5061だった。Source SansとRobotoの前後4秒CPU sampleを含め、[snapshot](../../benchmarks/2026-12-30-hb-ft-2x-subset-second-wave.md)に成功・後退・適用不能だった先行APIを記録した。この性能は固定APIへ補正した試行版の値である。

## 試行 87 — 保持した静的 glyf 輪郭の番号表で衝突から回復する

[root ADR 0348](../../adr/0348-experiment-probed-static-glyf-geometry.md) では、root [ADR 0346](../../adr/0346-experiment-retained-static-glyf-geometry.md) の保持の割当を、2 バイトの輪郭位置の表と保存領域に分ける。枠を最大 16 個探し、元の 4 MiB 以内で衝突した glyph を保持する。サブエージェント枠がほかの試行と分析で使用中のため親エージェントが担当した。[差分](probed-glyf-geometry-trial.patch)の dry-run は成功。[合成テスト](raw/probed-glyf-geometry-tests.log)は衝突、探索上限、世代、サイズ、保持件数と容量の上限を含む 2/2 が通過した。 固定の 5/40/440 行は位置・形状・全画素が HB+FT と一致した。10,000 字の warm の hit は 47.5% から 98.1% になり、自前サイクル数は 21.1% 減った。10,000 字の対 HB+FT サイクル数比は 3 組すべてで 0.446～0.470。100 字・1,000 字も 3 組すべて 0.50 以下だった。cold と 100 字の自前サイクル数の後退を含めて[性能と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-probed-glyf-geometry.md)に記録した。

## 試行 88 — shaping の lookup で隣接 glyph と適用候補を先に絞る

[root ADR 0349](../../adr/0349-experiment-shape-lookup-neighbor-prefilter-replay.md) では、過去の候補を lookup の隣接探索と適用候補の選別に限定して再生した。固定 4 フォントの自前出力 25,686 行は一致した。Gulzar の HB との差は既知の alternate 1 件だった。warm の自前サイクル数比の幾何平均は 0.584、HB 比は 0.530～1.105 で、4 条件とも 0.50 に達しなかった。[再生の手順と失敗の記録](shape-lookup-neighbor-0349.md)・[ベンチマークとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-shape-lookup-neighbor-0349.md)

## 試行 89 — native simple glyf の flag run 復号

[root ADR 0350](../../adr/0350-experiment-native-simple-glyf-bulk-points.md) を proposed で先に起案し、固定 root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) の隔離版で default location・命令なしの単純 glyf の点を run 単位で復号した。全15,498件とcold30件は対照と完全一致した。初回の3交互組では自前cycles比がwarm10で1.016～1.050、cold10で1.296～1.322、first load5で1.248～1.368だったが、試行binaryに対照のfat LTO・codegen-units=1・debug=1を指定しなかったため、この性能値による採否を保留した。同じfat LTO・1 unit・debug=1で再ビルドすると、warm10の自前cycles比は0.892～0.898、cold10は0.965～0.984、first load5は0.963～0.987に改善した。warmの対FT比は1.005～1.019で2倍未達だが、局所改善は再現した。対象経路を通ったglyph数は未計測である。[差分・失敗を含む調査記録](native-bulk-glyf-trial.md)と[計時・CPUプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-bulk-glyf.md)を保存した。

## 試行 90 — 結合経路の cold だけを同じ条件で反復する

[root ADR 0351](../../adr/0351-experiment-cold-integrated-profile.md) では、固定の描画対象を選ぶ段を維持し、新規 face・plan・描画作業領域を各ラウンドで作る。1 プロセスの初回サイクル数だけでは分からない cold のばらつきと費用の内訳を調べる。[計測の差分](cold-integrated-profile-trial.patch)は root [ADR 0348](../../adr/0348-experiment-probed-static-glyf-geometry.md) の固定 source へ dry-run 適用できた。出力照合済みの 5/40/440 行では、各 36 ラウンドとも cold の対 HB+FT サイクル数比が 0.50 を上回った。中央値は 100 字 0.917、1,000 字 0.715、10,000 字 0.743。4 秒のプロファイルでは、sofel の glyf の復号、AAT の状態表、cmap の検証が上位だった。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cold-integrated-replay.md)を保存した。

## 試行 91 — 静的 CFF1 の文字列を HB+FT と照合する

[root ADR 0352](../../adr/0352-experiment-static-cff1-integrated-admission.md) では、従来は glyf がないため対象外だった行のうち、OpenType CFF1 と水平の SFNT メトリクスを持つ静的 face を調べる。固定位置の glyph・送り・画像がすべて HB+FT と一致した行のマニフェストを作る。[共通計測の差分](cff1-integrated-admission-trial.patch)と、root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) の短縮経路の[適用の事前確認](raw/cff1-integrated-admission-cff-patch.log)を保存した。新たに 1,000 字の 8 行、10,000 字の 83 行が glyph・位置・画像まで一致した。元の glyf 5/40/440 行の一致も維持できた。短縮インタプリタの CFF1 warm の対 HB+FT サイクル数比は 1,000 字が 0.396～0.423、10,000 字が 0.616～0.623 だった。1,000 字は 3 回とも 2 倍速、10,000 字は未達だった。[照合・計測・CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cff1-integrated-admission.md)を保存した。

## 試行 92 — AAT 拡張状態表の行検証をまとめる

[root ADR 0353](../../adr/0353-experiment-aat-extended-state-row-admission.md)の固定0351対照で、拡張`StateTable::from_kind`の検証だけを[変更](aat-state-row-trial.patch)した。新helper未定義で失敗させたunit testは実装後1/1、shape全testは223/223で、旧検証との幅4/6/8、切断、次状態、置換番号、重なりの同値を確認した。初回release buildはprofile hashが固定版と違ったため計時せず、fat LTO・1 codegen unit・同featureの再buildでshapeとbenchのprofile hashを固定版に一致させた。固定5/40/440行の位置・shape・全画素は対照と試行で完全一致した。

freshとwarmを各3交互組で測った。freshの自前cycles試行/対照は100/1,000/10,000字で0.9870/0.8363/0.9126、対HB+FTは1,000字0.7495→0.6567、10,000字0.7331→0.6702で、2倍には届かなかった。warmは自前cyclesが100字1.0649、1,000字0.9959、10,000字1.0060で、短い条件が後退した。前後各4秒のCPU profileでは、1,000字の`from_kind`枝が206→24標本、10,000字が224→80標本だった。標本数は速度比ではないが、対照の枝にあった`entry`呼び出しは試行では消えた。初回計時スクリプトはwarmのbatchを1と誤認してexit1になったが、採取済みの正常な72行を保持し、guard訂正後の残り5processはexit0だった。[計測・失敗のsnapshot](../../benchmarks/2026-12-30-hb-ft-2x-aat-state-row-admission.md)と[全ラウンドの集計](raw/aat-state-row-summary.tsv)を保存した。

## 試行 93 — native の命令なし単純 glyf の復号済み輪郭を保持する

[root ADR 0354](../../adr/0354-experiment-native-prepared-simple-geometry.md) をproposedで先に起案し、固定root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md)に1024 slot・約4 MiB上限の点・tag・輪郭終点cacheを重ねた。全15,498件とcold30件は対照と完全一致した。warm10の自前cycles比は3組で0.507～0.519、対FT比は0.576～0.586だった。一方、cold10は自前cyclesが1.157～1.245、first load5は1.237～1.288へ後退した。Robotoの命令なし単純glyph 1,915件のうち907件はslot衝突で保持されず、Comfortaaは対象0件だった。warmの改善は成功だが、5フォントの2倍目標とcold条件を満たさないため、現形の採用は保留する。[差分と対象分類](native-prepared-geometry-trial.md)、[計時・CPU profile](../../benchmarks/2026-12-30-hb-ft-2x-native-prepared-geometry.md)を保存した。

## 試行 94 — 静的 CFF1 の展開済み輪郭を結合描画で保持する

[root ADR 0355](../../adr/0355-experiment-static-cff1-retained-geometry.md) では、root [ADR 0352](../../adr/0352-experiment-static-cff1-integrated-admission.md) で一致した静的 CFF1 の描画にも輪郭保持を追加する。CFF1 の 8/83 行と glyf を加えた 5/48/523 行を、同じ 4 MiB の保持上限で照合する。[隔離差分](retained-cff1-geometry-trial.patch)の dry-run は通過した。短縮インタプリタを双方で使い、CFF1 の保持の有無だけを切り替えた。CFF1 の 10,000 字では 83 行が全出力一致し、3 回とも対 HB+FT サイクル数比が 0.430～0.460 だった。5/48/523 行の混在も全出力一致した。混在の 10,000 字では 4 MiB で warm の 40,824/206,808 に輪郭がなく、比は 0.494～0.518 だった。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-retained-cff1-geometry.md)を保存した。

## 試行 95 — サブセットと静的 CFF1 の改善を同一ビルドに重ねる

[root ADR 0356](../../adr/0356-experiment-cff1-subset-native-composition.md) では、root [ADR 0325](../../adr/0325-experiment-stacked-native-and-subset.md) の固定版へ root [ADR 0347](../../adr/0347-experiment-subset-second-wave-replay.md) のサブセット差分と root [ADR 0339](../../adr/0339-experiment-cff1-plain-unhinted-outline.md) の CFF1 短縮経路を重ねる。同じ C 参照と測定入口で、単独の変更を組み合わせた場合の性能と全出力を確認する。C 参照の静的ライブラリを固定し、共通の shim を用いて対照・試行を同じ fat LTO 設定でビルドした。root [ADR 0347](../../adr/0347-experiment-subset-second-wave-replay.md) のサブセット差分および CFF1 の短縮経路を加えた試行の 72 サブセット項目は、HB と前後それぞれの全出力が一致した。全項目の `--once` は双方成功し、ネイティブ 15,498 行の出力もバイト一致した。fresh face の 30 組も FT と一致した。静的 CFF1 は 3 フォントの 9 条件、計 39,357 字形出力が FT と一致した。ラスタ・サブセット・ネイティブの双方の CPU sample を保存した。

## 試行 96 — 混在文字列で輪郭を保持する上限を 6 MiB にする

[root ADR 0357](../../adr/0357-experiment-mixed-outline-retention-budget.md) では、CFF1 と glyf が同じ領域を使う 523 行の warm 描画を測る。4 MiB の上限を 6 MiB にし、格納数とスロット数を増やす。[定数の差分](mixed-outline-retention-budget-trial.patch)は dry-run 適用でき、[衝突・予算のテスト](raw/mixed-outline-retention-budget-tests.log)は 2/2 通過した。固定 5/48/523 行が全出力一致した。10,000 字の warm は 206,808 回すべてで保持済み輪郭を選び、容量は 5,430,883 B だった。対 HB+FT サイクル数比は 3 組とも 0.458～0.473。100 字・1,000 字も warm は 3 回とも 0.50 以下だった。cold と経過時間の半減は確認できなかった。[計測と CPU プロファイル](../../benchmarks/2026-12-30-hb-ft-2x-mixed-outline-retention-budget.md)を保存した。

## 試行 97 — 横書き kern を持つ文字列を HB+FT と照合する

[root ADR 0358](../../adr/0358-experiment-integrated-legacy-kern-admission.md) では、従来は kern テーブルで除外していた候補を、横書き format 0 に限って調べる。固定参照の HB FT は `hb_font_t` 側の ppem を設定していないため、FT の `FT_KERNING_UNFITTED` に対応する 26.6 の値を使う。[隔離した照合差分](integrated-legacy-kern-admission-trial.patch)は固定版へ dry-run 適用できた。 10,000 字で位置・全画素が一致した行を 20 行追加し、523→543 行とした。4 MiB の warm は HB+FT 比 0.512～0.529 で、3 回とも 2 倍速に届かなかった。[候補の除外理由と計測](../../benchmarks/2026-12-30-hb-ft-2x-integrated-legacy-kern-admission.md)を保存した。

## 試行 98 — cmap の group record を定幅の列として検証する

[root ADR 0359](../../adr/0359-experiment-cmap-group-record-scan.md) では、固定の cold 描画で上位だった format 8・12・13 の group 検証で、12 バイトのレコード列を一度区切って読む。旧経路との診断差分テストと固定 5/40/440 行の照合が通った。1,000 字の 4 秒 CPU sample では `check_groups` のトップスタックが 203→92。3 組の自前サイクル数比は 1,000 字 1.003、10,000 字 0.963 で、cold の対 HB+FT は 0.725/0.721 だった。[差分](cmap-group-record-scan-trial.patch)・[ベンチマークとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cmap-group-record-scan.md)

## 試行 99 — kern を含む 543 行で 6 MiB の輪郭保持を測る

[root ADR 0360](../../adr/0360-experiment-expanded-mixed-retention-budget.md) では、root [ADR 0358](../../adr/0358-experiment-integrated-legacy-kern-admission.md) の固定混在条件でカーニングの 20 行を追加したまま、root [ADR 0357](../../adr/0357-experiment-mixed-outline-retention-budget.md) の 6 MiB の上限を試す。保持容量・格納数・索引スロット数の同じ差分を dry-run して適用した。 固定の 100、1,000、10,000 字で 5、48、543 行の shaping、描画位置、寸法、全画素が対照と試行で一致した。試行の warm サイクル数比は HB+FT に対して各サイズで順に 0.344～0.401、0.431～0.481、0.475～0.486 で、全 9 回が 0.50 以下だった。10,000 字の cold は 0.796～0.841 だった。[ベンチマークとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-expanded-mixed-retention-budget.md)

## 試行 100 — Native TrueType VM の operand stack に局所 top を置く

[root ADR 0361](../../adr/0361-experiment-native-operand-stack-fixed-slots.md)をproposedで作成し、固定0320版の`tt_hint.rs`だけに[試行差分](native-stack-slots-trial.patch)を当てた。先行`e2fb3230`のstack構造を参照したが、同じ差分にあるCALL frame・命令予算の変更は使わず、`18b62af3`の命令ループ整形も再適用しなかった。初回の短いtestは配列を`ExactSizeIterator`へそのまま渡してexit101、`into_iter()`の修正後48/48、slot再利用とエラー時の長さを加えた最終testは49/49だった。fat LTOのreleaseは15分02秒で成功し、outline・read・benchのprofile hashが固定対照と一致した。FreeType v40の15,498 glyphは10群すべてdifferent=0で、試行と対照の全出力がbyte一致した。fresh faceのcold30行も一致した。

3交互組の自前cycles試行/対照はwarm10件1.0077、cold face10件1.0437、first load5件1.0677で、instructionsも1.0138/1.0425/1.0592へ増えた。cold faceの対FT cycles幾何平均は0.4884→0.5107、Comfortaaのwarm Normal/Lightは1.0749/1.0026だった。coldで3回とも0.50以下の条件は8/10のまま、warmは0/10だった。root [ADR 0356](../../adr/0356-experiment-cff1-subset-native-composition.md)の長い計時と併走し、1分load averageは439.97～459.26だった。標準QoSの4秒CPU profileを前後2フォントで採り、Comfortaaのmain threadは3,137/3,140標本、`execute_frame`上位枝は1,606/1,709標本だった。標本数を速度比とは扱わない。stack単独では2倍目標の新規達成がなく、warm・cold・firstのcyclesを悪化させたため採用を見送る。[計測・失敗のsnapshot](../../benchmarks/2026-12-30-hb-ft-2x-native-stack-slots.md)、[3組集計](raw/native-stack-slots-summary.tsv)を保存した。

## 試行 102 — ネイティブ輪郭の保持を同一 face の 2 回目まで遅らせる

[root ADR 0363](../../adr/0363-experiment-native-geometry-lazy-first-use.md) では、root [ADR 0354](../../adr/0354-experiment-native-prepared-simple-geometry.md) の保持で悪化した初回ロードから、格納判定とキャッシュ割り当てを外す。初回・2 回目・保持済み face の clone を検査する単体テストが通った。Roboto の glyph 70 では初回の保持 0 件、2 回目は 1 件で、点・タグ・輪郭終点・advance は一致した。FT v40 の 15,498 件と fresh face 30 組が一致した。自前サイクル数は cold で 14.7～15.6%、first load で 19.6～21.3% 減り、cold 10 項目の対 FT の幾何平均が全 3 回 0.491～0.492 になった。warm の対 FT 比は 0.579～0.592 だった。[差分](native-geometry-lazy-trial.patch)・[ベンチマークとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-native-geometry-lazy.md)

## 試行 103 — AAT と cmap の検証短縮を同じ cold 経路で測る

[root ADR 0364](../../adr/0364-experiment-cold-aat-cmap-composition.md) では、root [ADR 0351](../../adr/0351-experiment-cold-integrated-profile.md) の新規作業領域からの結合処理に root [ADR 0353](../../adr/0353-experiment-aat-extended-state-row-admission.md) の AAT 行と root [ADR 0359](../../adr/0359-experiment-cmap-group-record-scan.md) の cmap レコードを適用した。2 本とも順に dry-run を通り、適用した。最初は Cargo の `face-layout-cache` feature を指定せず、対照と異なる処理経路のため、照合の件数検査で本計時前に停止した。初回ログを保持し、同じ feature で再ビルドした。5/40/440 行が HB+FT と全出力一致した。自前サイクル数比は 100・1,000・10,000 字で 0.655、0.930、0.914。HB+FT に対する最良のプロセス中央値は 0.592 で、半分には届かなかった。[適用ログ](raw/cold-aat-cmap-composition-patch.log)・[計測とプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cold-aat-cmap-composition.md)

## 試行 104 — cold 描画を輪郭保持なしで測る

[root ADR 0365](../../adr/0365-experiment-cold-without-geometry-retention.md) では、1 回の描画で輪郭を格納する費用を調べる。root [ADR 0351](../../adr/0351-experiment-cold-integrated-profile.md) の同じ実行ファイルで、既存スイッチで保持を有効／無効にする。5/40/440 行は HB+FT と全出力が一致した。10,000 字は自前サイクル数が 5.2%、命令数が 2.0% 減り、対 HB+FT 比は 0.675～0.700 だった。2 倍速には届かず、warm の保持を切り替える変更は保留した。[ベンチマークとプロファイル](../../benchmarks/2026-12-30-hb-ft-2x-cold-without-geometry-retention.md)

## 対照と試行の release 設定を照合する

root [ADR 0338](../../adr/0338-experiment-direct-raster-walk-outlining.md)、[0342](../../adr/0342-experiment-cff-index-fixed-width-offset-read.md)、[0344](../../adr/0344-experiment-gvar-tuple-header-validation.md)、[0350](../../adr/0350-experiment-native-simple-glyf-bulk-points.md) は対照と試行の Cargo release profile が異なったため、元の性能差による採否を保留した。元の計測とプロファイルを保存し、0342と0344は対照と同じ設定で再計測した。ほかの保留対象はそれぞれの補正結果で追う。サブセット、静的 CFF1、保持済み輪郭の warm 計測に使った主な比較は前後の profile が一致した。[照合記録](release-profile-audit.md)。

## 長い文字列の結合処理を次に調べる範囲

tier1 が固定 1,000 字の既存 CPU プロファイルを再集計した。行合成、全 `memmove`・`memset`、ラスタの表示上の resize を合わせたトップスタックの割合は、試行 47、52、55 の対照で順に 11.1%、8.3%、8.2% だった。コピーと無関係な操作も含むため、削減可能な費用はさらに小さい。対して glyf の `Points::next`、`Glyph::simple`、`load_glyph` の合計は 20.4%、22.1%、21.0% だった。

最終 canvas の寸法と混色の有無は全 glyph を見て決まる。途中で gray を BGRA に昇格しても、既存の重なりの丸めと巨大画像のフォールバックをそのまま再現できない。まず glyph の flags 検証と復号で同じ flags を再読する経路を試行 60 で調べた。これらの標本は 10,000 字の削減量を示さない。

フラグの先行展開と逆数表は命令数を増やした。試行 65 の対照プロファイルでは `render_points` が 1,332/3,072 標本（43.4%）を占めた。長い経路の対 HB+FT 比を 0.57 と 0.61 から 0.50 へ下げるには、全体で 12.3% と 18.0% の削減が要る。1,000 字の同じ標本割合を仮定してラスタだけで差を縮めるなら、ラスタ内で約 28% と 42% の削減が必要になる。10,000 字の費用分布はこの標本で測っていない。

tier1 は二次曲線の区分線分が連続して同じセルに入る場合に、その区間の `dy` と `dy * (fx1 + fx2)` の和を左右の差分セルへ一度ずつ書く案を優先した。既存の区分点と丸めを保ち、セルを越えた場合は従来の走査を使う。省ける差分セル書き込みを先に数える。終点セルの index を次の辺へ渡す案もあるが、水平辺と輪郭切替で状態の更新が増えるため、乗算を減らすだけで必要な改善幅を満たす根拠は得られていない。

## ネイティブ TrueType の warm で削減できる範囲

tier1 は root [ADR 0343](../../adr/0343-experiment-truetype-published-body-index.md) の対照と root [ADR 0320](../../adr/0320-experiment-native-hint-empty-glyph-zone.md) のネイティブロードを調べた。保持済み face の FT 比 1.1329 を 0.50 にするには、自前サイクル数を約 55.9% 減らす必要がある。公開済み TrueType 関数の番号検索を変えた試行では warm の減少は 0.61%、cold は 2.92% 増だった。[前後の比較](../../benchmarks/2026-12-30-hb-ft-2x-native-shared-bodies.md)を保存している。

Roboto の主スレッドのトップスタック 3,349 標本では `Points::next` 1,223、`parse_simple` 493、`load_simple` 575 が計 68.4% を占めた。これは 3 箇所を全部なくした場合の上限で、実際に省ける費用はこの一部である。flag run の集約対象は固定 5 フォントで 4.83%、両軸が short の点は 43.1% だった。次は全 flag に対応して座標の復号と点・タグの書き込みを一つのループにまとめる。字形単位の Scratch を再使用し、全 glyph の事前展開は加えない。Roboto の命令なし経路は既に raw 点の再復号がないため、その分の削減は見込まない。[Roboto プロファイル](raw/native-shared-bodies-roboto-base-profile.txt)と[flag 分布](../../benchmarks/2026-12-30-hb-ft-2x-native-glyf-flag-runs.md)。

Comfortaa の主スレッド 3,311 標本では `State::execute_frame` が 2,415 標本、PUSH 系の `Vec::extend` が 188 標本だった。PUSH だけを短縮しても対象は 5.7% に限られる。operand stack の更新が命令全体に占める費用を調べ、CALL/LOOPCALL 間の共有位置、underflow と overflow のエラー順、各命令の予算を維持できる場合に候補とする。フォント間の標本比率は合算しない。どちらの候補も FT v40 の 15,498 件と fresh face の 30 組を同じ出力で照合し、warm・cold face・first load を測る。[Comfortaa プロファイル](raw/native-shared-bodies-comfortaa-base-profile.txt)。

## 新規 ShapePlan で face の情報を共有できる範囲

tier1 が試行 57 の Gulzar の warm builder を調べた。対 HB サイクル数比 0.566 から 0.50 へは、同じ作業で自前サイクルをさらに 11.7% 減らす必要がある。`feature_lookups` の子ツリーは主スレッドの 324/2,661 標本（12.2%）を占めた。準備時の費用を除いても、静的 lookup 列の共有だけでその費用のすべてを消せるとは限らない。[既存プロファイル](raw/stage-feature-borrow-trial-profile.txt)と[比較記録](../../benchmarks/2026-12-30-hb-ft-2x-stage-feature-borrow.md)を参照する。

共有候補は、同じ face と feature index から得る通常 lookup 列と、langsys の掲載順で決まる feature index である。前者の静的な基礎列を先に試す。可変フォントの置換・追加 lookup と `include_base` は location ごとに決まる。後者の同じ tag が複数ある場合は掲載順の先頭を選び、table 全体の探索は GSUB・GPOS の双方で見つからない場合に限る。既存の cold 計測ではレイアウト検証が最も重かったので、準備費と保持メモリを warm の比較から分けて確かめる。

## 再現条件

個別比較と文字列の試行は Apple M1 Max、macOS 27.0、rustc 1.100.1 で行った。
型とアルゴリズムの変更は `675e3109` の隔離コピーへ試行ごとに適用した。
ビルドは以下の設定に揃えた。
CPU 特化の試行だけ `RUSTFLAGS="-C target-cpu=native"` を追加した。

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 \
  cargo build --offline --release --manifest-path bench/Cargo.toml \
  --target-dir target/paired-generic
```

文字列比較は `docs/research/2026-12-06-diverse-char-rendering/Cargo.toml` と `--codegen-string-trial` を使った。
個別比較は `SOFEL_PAIRED_MS=150` で各条件を 3 回実行し、2 回目は対照と試行の順番を逆にした。
[生ログ](raw/)は条件名と反復番号で識別できる。
Unicode の統合表は[差分](unicode-props-trial.patch)を適用し、`7e5f17e1:crates/sofel-unicode/src/tables.rs` を置くか、ロック済み UCD から再生成する。
[Unicode の計測スクリプト](run-unicode-props.sh)に対照、試行、生ログのディレクトリを渡すと、同じ HarfBuzz に対する比較を実行できる。

## 参考文献

- [2026-12-29 の基準計測](prior/2026-12-29-baseline.md)と[LTO 生ログ](prior/2026-12-29-hb-ft-2x-baseline/lto.tsv)
- [混在文字列の既存生ログ](../2026-12-18-post-adr0252-bench/raw/diverse-post-adr0252.txt)
- [既存の 2 倍速設計調査](../2026-12-18-beating-hb-ft-by-2x.md)
- [HarfBuzz+FreeType を含む計測プログラム](../2026-12-06-diverse-char-rendering/src/main.rs)
