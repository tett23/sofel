# ADR 0359: cmap の検証で固定長 group record を先に区切って読む

Status: proposed

## 文脈

[root ADR 0351](0351-experiment-cold-integrated-profile.md) の新規作業領域からの 1,000 字で、`cmap::check::check_groups` が 192/2,644 のトップスタックに現れた。[root ADR 0294](0294-experiment-prepared-ft-charmap.md) の診断でも cmap の group 検証が上位だった。現在は group の先頭、末尾、glyph ID の 3 値を、個別に範囲検査して読む。

## 決定

[root ADR 0351](0351-experiment-cold-integrated-profile.md) の固定 source を対照にして、cmap format 8・12・13 の既存検証で 12 バイトの group 列を一度区切る。配列長に入る group のみ、先頭から従来の順で同じ値を読む。短いレコード、逆転と重複、glyph の上限、format 8 の bit 検査、エラーのオフセットと出力順を維持する。検証対象の増減、フォントの byte 読み込みとキャッシュ、パース・検索 API は変えない。

## 受けいれ条件

- 正常と不正な format 8・12・13 について従来の診断と全件比較する。切り詰められた末尾、順序逆転、重複、glyph 上限・0を含める。
- 固定結合 5/40/440 行と cmap の既存 conformance test を再実行する。新規作業領域の 3 組、1,000 字の前後 CPU profile と、10,000 字での差を記録する。
