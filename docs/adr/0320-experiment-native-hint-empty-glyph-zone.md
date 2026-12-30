# ADR 0320: 命令のない単純 glyph で TrueType の作業領域を初期化しない

Status: proposed

## 文脈

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の縦 phantom を省く試行では、通常のネイティブロードの自前サイクル数が幾何平均で 21.5% 減った。単純 glyph の命令列が空の場合でも、既存経路は `Work::fill_points` で未スケーリング座標を再復号し、glyph zone と twilight zone、保存された命令や数値領域を初期化する。命令がなければこの経路で出力する点の変化は、phantom の条件付き丸めと touched tag の消去に限られる。先行の `9a0ecdbc` には、この結果を直接算出する N1 と、命令を実行する CALL 系の変更 N2 が同じコミットに入っていた。

## 変更

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) を適用した固定基準で、`load_simple` が空の命令列を持つ場合にだけ、点列を再復号せず既存の丸めとタグの結果を直接反映する。作業領域は保持し、次に命令を実行する glyph が従来どおり初期化する。outline 点数と輪郭終端の関係、backward compatibility、phantom の既存丸めを維持する。命令を実行する経路と composite の入口は同じにする。

## 検査と計測

全点座標とタグ、輪郭終端、横送りとエラー、同じ Scratch で空・非空の命令を交互に読む結果を照合する。輪郭の境界と phantom の丸め、native v35/v40 の既存テストを実行する。[root ADR 0319](0319-experiment-native-hint-freetype-paired.md) の比較入口を両版に適用し、FT と出力が一致した範囲を同じ条件で測る。通常・Light target、cold face と warm を分け、三つの対比較と前後の CPU プロファイルを保存する。

先行 N1/N2 の混合版の値は今回の単独効果に数えず、FT の出力差、試行の失敗と未達も research に保存する。
