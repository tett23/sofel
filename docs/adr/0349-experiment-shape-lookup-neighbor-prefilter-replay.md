# ADR 0349: 先行 shape の lookup と隣接 glyph による候補除外を独立再生する試行

Status: proposed

## 文脈

[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) の固定 corpus は4フォント25,686出力を検証し、同じ入力とHarfBuzz参照で plan と shaping を測る。先行 `poc/2x-shape` の `b587bfae` は `buffer.rs` の短い SoA rotate だけだが、親系列には lookup の候補 index、前後 glyph による rule 除外、共有した rule list と一括 pair 経路がある。単独の rotate ではこの corpus で大きい成果を期待する根拠が薄い。

`675e3109..b587bfae` の許容4 crate差分は24ファイル、shape本体だけでも18ファイルである。`f2f6f876` は `layout/apply.rs` に約832行、lookup候補など複数の新モジュールを導入し、`7e5f17e1` は `layout/rules.rs` のrule indexへ組み替える。[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) は `layout/map.rs` を変えており、先行差分を丸ごと上書きするとbuilder入口・測定条件を失うおそれがある。隔離した24ファイル版と基点版の共通benchmarkはどちらも `cargo check` を通った。shapeだけに狭めた確認では、`sofel-font` の `advances` と `sofel-read` のrule構造のAPIが不足したため、依存4ファイルを明示して限定する。

## 実装すること

先行の lookup/rule 候補除外群を、`f2f6f876` の候補index、`7e5f17e1` のrule index、`d815e9a8` の共有rule list、`ef1f12a9` と `dfdabc43` の前後neighbor除外を含む `b587bfae` 時点の18ファイルに固定する。shape 側は `buffer.rs`、`font.rs`、`normalize.rs`、`shape.rs` と `layout/{apply,glyph_lookups,gpos,gsub,map,mod,pair_cache,rules,skip_links,slots}.rs`、依存 API は font 側 `lib.rs` と `var.rs`、read 側 `gsub.rs` と `layout/context.rs` である。`675e3109` を基点とする別の隔離コピーにこれらだけを適用し、`b587bfae` 単独の rotate commit は逆適用する。Unicode 表と `aat.rs`、`shapers/indic.rs`、`shapers/vowel_constraints.rs`、`utf.rs` は基点のままにする。共通の [root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) benchmark/manifest/参照を基点版と候補版の双方で使い、既存の `ShapePlanBuilder`、paired counter、filter と出力ダンプの入口は共通コードとして残す。

## 実装しないこと

`b587bfae` のSoA rotate単独、CFF/outline/raster/subset、固定worktreeやremoteの編集、共通benchmarkの測定意味の変更はしない。先行ブランチの22〜24ファイルを検証なしに一括上書きしない。

## 不変条件

対照と試行に同じ4フォント・25,686形状入力と同じHarfBuzz参照、出力範囲を適用する。glyph ID、cluster、flags、全位置の出力をバイトで照合し、既知のGulzar alternateのHB差1件は別枠にする。前後の実行体を同じcompiler・C archive・manifest・bench sourceで作る。結果が異なる項目を性能達成へ算入しない。

## 受けいれ条件

- A1: 指定 commit/path と共通 benchmark の適用可能性、ビルドの成否、障壁と切り分けを記録する。
- A2: 関連 `sofel-shape` テストと固定25,686全出力の前後バイト照合を通し、HBとの既知差を別に明記する。
- A3: 同一条件の3組対比較でelapsed/cycles/instructions、HB比とその対象件数を記録し、前後CPU sampleを採る。候補の保持量・準備費を計時と分ける。

## テスト設計

まず `git diff` のpathと0318のハーネス差分の交差を調べ、隔離コピーで `cargo check --offline -j2` を両sourceに行う。全24ファイルではなく上記18ファイルの依存を `cargo test --offline -j2 -p sofel-shape --lib` でも確認する。大きいreleaseビルド前に、選んだcluster、短いテスト、共通入口の状態を報告する。出力preflightでは既存0318の4 manifestとHB exact gatewayを再利用し、同じ計時外のダンプ機能で各行の glyph ID・cluster・flags・全位置を前後でバイト照合する。

## トレードオフ

候補indexは読み込みと保持領域を増やす可能性があり、冷たい準備とwarm shapeを混ぜると利得を誤る。先行の広いsourceは現在の`chain_rules`と異なる構造を持つため、独立移植が成立しなければ狭い変更の結果だけを採否対象にする。

## 参考文献

- sofel `f2f6f876`、`7e5f17e1`、`d815e9a8`、`ef1f12a9`、`dfdabc43`、`b587bfae` の `git show --stat` と差分。
- sofel `docs/research/2026-12-30-hb-ft-2x/stage-feature-borrow-trial.patch`、`docs/research/2026-12-30-hb-ft-2x/prepared-fresh-plans-0311.md`。
