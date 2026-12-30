# ADR 0352: HB+FT 比較の結合経路で静的 CFF1 の対象行を確かめる

Status: proposed

## 文脈

[root ADR 0348](0348-experiment-probed-static-glyf-geometry.md) の固定文字列では、10,000 字の 597 行のうち 440 行が位置・画像の完全照合と計時の対象になった。83 行が glyf を持たないため候補から外れた。[root ADR 0345](0345-experiment-cff1-ft-exact-output.md) では静的 CFF1 の 3 フォントで FreeType と全輪郭コマンド・全画素を照合した。文字列でも同じ画像を生成するには、その前の HB FT の glyph、送り、オフセットが揃う必要がある。

## 決定

[root ADR 0348](0348-experiment-probed-static-glyf-geometry.md) の固定 corpus と 32 ppem の研究ハーネスに、静的 OpenType CFF1 と有効な水平メトリクスを持つ face の候補を加える。従来どおり 1,000 または 2,048 UPEM、対応 cmap、kern table なしを条件とする。CFF2、fvar、bitmap、既存 callback で同値性を確かめられない問い合わせは適用外とする。OpenType CFF1 の水平 advance は、参照 FreeType の `cff_get_advances` が SFNT の `hmtx` を使う場合に限り、既存の `Instance::ft_h_advance` と従来の換算を使用する。

計時外に旧対象を従来どおり照合し、CFF1 の行は glyph ID、cluster、送り、オフセット、画像位置・寸法・全画素、成否を個別に照合する。一致した行の一覧と除外理由を保存する。追加の対象が得られた場合は、同じ対象で [root ADR 0348](0348-experiment-probed-static-glyf-geometry.md) の CFF1 処理と [root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) の短縮経路を比較する。公開の API と参照側の処理を変更しない。

## 受けいれ条件

- 固定 corpus・シード、各 face の glyph ID と出力を使い、元の 5/40/440 行の完全一致を維持する。
- 100、1,000、10,000 字の各サイズで増えた CFF1 の対象行と、残った差を記録する。CFF1 の行を計時できる場合、同じ行の cold と warm のサイクル数、命令数と時間を 3 プロセスずつ取り、前後の CPU プロファイルを保存する。
- 確認できた CFF1 の範囲と固定文字列全体を別に集計する。
