# ADR 0281: HB+FT 文字列画像の差分を段階別に特定する試行

Status: proposed

## 文脈

[root ADR 0268](0268-experiment-hb-ft-string-pixel-check.md) の固定入力の全画素照合では、1,000 字で 1 run、10,000 字で 8 run が異なった。文字列全体の画素和だけでは、shaping、outline のラスタ、行画像への配置と合成のどこから差が入るか分からない。2 倍速の判定には同じ出力を要するため、性能経路を変えずに最初の差を行とグリフで特定する。

## 調査した事項

既存の `--verify-hb-ft-strings` は `0x50FE_4000_0000_0000 + n * 1_000` の seed、32 ppem、unhinted の 100、1,000、10,000 字を使う。sofel は `shape_with_extents` で得た glyph と advance を `glyph::render` に渡し、`SofelLineCanvas` に配置する。HB+FT は `hb_shape`、`FT_Load_Glyph`、`FT_Render_Glyph` の結果を `rcanvas_push` に渡す。現状の診断は最初の相違 run と行画像の `first_byte` までである。

## 実装すること

`675e3109` の隔離コピーに、既存の direct-raster、HB+FT string-check、string-plan-reuse の順で patch を適用し、0272 の固定入力とハーネスが一致することを確認する。その上で専用の `--diagnose-hb-ft-strings` を追加する。既存の照合と同じ入力、seed、32 ppem、cached plan、unhinted を用い、異なる行だけを計測外で再実行する。両側の glyph ID、advance、offset と順序を比較する。これらが一致するグリフについて、ラスタの成否、寸法、bearing、画素ハッシュと配置座標を照合し、行の画像寸法と最初の異なる画素座標も出す。最初に異なる段階を shaping、raster、placement/composite、未判定に分類し、後続の差も隠さず数える。ハッシュ一致は全バイト一致の証明とせず、必要なら画像の画素列を追加照合する。

## 実装しないこと

通常のベンチマーク、描画、shaping、ラスタおよび合成のアルゴリズムは変更しない。診断の時間を性能の比較に使わない。

## 不変条件

- I1: 入力、seed、32 ppem、font、mode と旧照合の結果を変えない。
- I2: glyph 列の差を raster の差として扱わず、前段が一致する場合のみ後段を判定する。
- I3: 取得不能な glyph と画像を一致件数に含めない。

## 受けいれ条件

- A1: 100、1,000、10,000 字で既存照合と同じ run 件数と相違件数を報告する。
- A2: 相違した各行に、最初に差が入る段階と glyph index、必要な値を報告する。
- A3: 旧ハーネスの通常と paired の計測経路に差分がない。

## テスト設計

固定 seed の診断を実行し、既存 `--verify-hb-ft-strings` と run 件数を照合する。shaping が異なる場合は後段を未判定とし、shaping が一致する場合は個々のラスタと配置を照合する。画像未取得、グリフ数超過、ラスタエラーは未判定として明示する。通常モードと paired のコード差分がないことも確認する。

## トレードオフ

診断は相違行を再描画して glyph ごとの情報を保持するため時間とメモリを使う。ハッシュは衝突し得るので画素列の完全一致と同一視しない。

## 参考文献

- [root ADR 0268](0268-experiment-hb-ft-string-pixel-check.md)
- [root ADR 0272](0272-experiment-string-shape-plan-reuse.md)
- [照合と交互計測の記録](../benchmarks/2026-12-30-hb-ft-2x-verified-string-pixels.md)
