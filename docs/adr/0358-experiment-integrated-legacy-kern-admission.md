# ADR 0358: 固定結合比較で横書き kern を持つ face を照合する

Status: proposed

## 文脈

[root ADR 0355](0355-experiment-static-cff1-retained-geometry.md) で照合した混在文字列は、固定 10,000 字の 597 行のうち 523 行だった。従来の FT メトリクス条件で `kern` テーブルを持つ face は対象外で、固定観測ではそのうち 35 行が `kern` を理由に外れた。HarfBuzz の FT バックエンドは `hb_font_t` の x ppem が 0 のとき `FT_KERNING_UNFITTED` を使う。固定参照の `hb_ft_font_changed` は x ppem を設定する箇所を無効化しており、ハーネスは FT face のサイズのみ指定する。したがって横 kerning は 26.6 の値をピクセル整数に丸めずに使う。

## 決定

[root ADR 0355](0355-experiment-static-cff1-retained-geometry.md) の固定混在 source を基準に、従来の他の適用条件を満たし、横書きの SFNT `kern` format 0 を持つ face を候補へ加える。sofel の既存 `Face::kerning` が返す横の 26.6 値を、既存の horizontal kerning callback に渡す。エラーは既存の未対応問い合わせの扱いに入れる。元の 5/48/523 行の正しさを維持したまま、新しい候補の glyph、cluster、各送りとオフセット、画像位置・寸法・全画素を HB+FT と照合する。データの状態や出力が揃わなかった行は件数と理由を残す。

## 受けいれ条件

- 32 ppem において符号と丸めの境界を比較し、候補行で行った kerning と、その後の HB+FT との完全一致を検証する。
- 一致した `kern` の追加行と従来の行の混在条件を、対照・試行で 3 プロセスずつ測る。CPU profile を固定の 10,000 字で採取する。既存行との比較は同じ出力部分の値を使う。
