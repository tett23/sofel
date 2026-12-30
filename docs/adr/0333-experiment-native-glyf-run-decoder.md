# ADR 0333: 単純 glyph のネイティブロードで glyf の flag run を直接処理する試行

Status: proposed

## 文脈

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) では、命令のない単純 glyph の作業領域初期化を省いた。Roboto の warm 対照プロファイルでは、その改善を含む版でも `Points::next` が 2,248 標本中 780 標本を占めた。
[root ADR 0321](0321-experiment-simple-glyf-validated-flags.md) は描画向けに flags を別の配列へ展開し、命令数が増えた。本試行では repeat の run を既存の圧縮列から直接読み、追加の配列を使わず点をロードする。

## 決定

まず、ネイティブ比較の固定 5 フォントで、単純 glyph の flag run と点数、1 点を越える run の割合を数える。
実装には [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の native TrueType v40 の測定済み版を使う。単純 glyph の初回点ロードで、検証済みの `Simple` が持つフラグ、X、Y の列から run を順に進め、各点の座標とタグを既存と同じ順で生成する。拡張 GLYF、可変位置、合成 glyph、native VM での元点再読は既存経路を使う。
公開 iterator とバイナリ出力の契約を維持する。保存先は現在の Scratch とし、flag 展開用の配列を増やさない。

## 不変条件と受けいれ条件

- I1: flag repeat、座標 delta の符号と飽和、タグ、重なり、輪郭終点、送り幅、エラーが既存経路と一致する。
- I2: FreeType v40 の固定 15,498 件の出力を全項目照合し、cold の最初の glyph 30 組は独立に新規 face から照合する。
- A1: 圧縮列の診断と既存の TrueType・glyf テストを保存する。run の境界と途中で終わる列を比較する。
- A2: 不変条件を満たした版を対照と各 3 プロセス測り、cold、warm と first load を分ける。Roboto warm Normal の前後を各 4 秒プロファイルする。

## トレードオフ

run の長さが 1 に集中する場合は処理順の変更による削減余地が小さい。長い run を処理するときの利点と、1 点の run で追加される制御の費用を分けて観測する。

## 参考文献

- sofel、`crates/sofel-read/src/glyf.rs` の `Simple` と `Points::next`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-trial-profile.txt`。
