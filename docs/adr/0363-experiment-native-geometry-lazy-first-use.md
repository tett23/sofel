# ADR 0363: ネイティブ輪郭保持を face の 2 回目のロードから使う

Status: proposed

## 文脈

[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md) ではネイティブ glyf の warm の自前サイクル数が約半分になった。一方、cold face の自前サイクル数は 1.16～1.24 倍、first load は 1.24～1.29 倍だった。初めての glyph を読むときにスロット表と輪郭のコピーを持つため、一度しかロードしない face にも確保が発生する。

## 決定

[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md) の固定版で、各 `Outlines` の最初のネイティブロードは輪郭保持を作らず、2 回目以降で従来の保持経路を使う。face の共有時は、first use の状態は atomic に扱う。輪郭を共有する clone は公開済みの保持領域も共有する。座標や face の切替では従来どおり新しく初期化する。キャッシュのキー、容量、候補の選び方、glyph の戻り値・丸め、命令実行を変えない。

## 受けいれ条件

- 最初のロードは保持領域を作らず、2 回目で従来の候補を保持できることを、実フォントと前後の同一出力で確認する。
- 出力 15,498 件と fresh face 30 組を FT v40 と照合する。
- cold、first、warm を 3 組交互に測り、固定対照との同一 release profile、前後の CPU プロファイル、保持量と初回の確保を記録する。
