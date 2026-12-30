# ADR 0350: native の単純 glyf を flag run ごとに一括復号する試行

Status: proposed

## 文脈

[root ADR 0343](0343-experiment-truetype-published-body-index.md) の固定対照 Roboto warm profile は主スレッド3,349標本中、`Points::next` 1,223、`parse_simple` 493、`load_simple` 575標本だった。[root ADR 0321](0321-experiment-simple-glyf-validated-flags.md) のflags先行展開、[root ADR 0334](0334-experiment-glyf-both-short-point-decode.md) の両short、および長いrunの先行試行は採用されなかった。現在は`parse_simple`がflagと座標長を検証した後、`Points::next`が点ごとにflag repeat状態を再評価し、outlineの`load_simple`がscaleとtagを別に書き込む。

## 実装すること

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の固定対照から隔離した版で、まずdefault location、native hint、命令列なし、通常のglyfの単純glyphだけを対象とする。`Simple`に追加の確保を持たないrun単位の復号入口を設け、既存の`parse_simple`の検証後にx/y deltaの累計と、呼出側のscale・tag書込みを一つの走査にまとめる。全flagのshort/same/negative/long、repeat、on-curve、cubicの意味を保つ。その他のglyphは既存の`Points` iteratorに戻す。raw/flags全glyph配列、出力cache、composite再帰、hint/variation経路の変更は含めない。

## 不変条件

既存のcontour/point上限、parse時のtruncationとrepeat overrunのエラー優先順、座標のsaturating加算、scaleの丸め、タグ、点数不一致時のエラーとScratch reset/capacityを維持する。対象外の非default位置、命令あり、extended、compositeは既存経路に残す。試行経路の各点・タグ・輪郭終点・advance・エラーは対照と一致する。

## 検査と判定

全幅flag、repeat、truncation、正負・saturating境界を旧iteratorと短い差分テストで比較し、既存read/outline/nativeテストと同一Scratchの交互呼出を`-j2`で通す。固定対照の15,498件とcold30件をexact gateで照合する。warm/cold/最初の3回を各3交互組で計時し、対象に入ったglyph数と前後のCPU profileを保存する。対象が少ない場合はその範囲を記録し、対象を広げる案は別試行にする。成功・失敗を`docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットを`docs/benchmarks/`へ保存する。
