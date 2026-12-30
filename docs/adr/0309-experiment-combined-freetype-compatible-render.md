# ADR 0309: 直接ラスタと縮小した autofit を個別の FreeType 比較で組み合わせる試行

Status: proposed

## 文脈

[root ADR 0266](0266-experiment-direct-raster-render-path.md) の点列の直接描画で、ラスタ項目の FT 比 0.50 以下が 1/31 から 13/31 に増えた。
[root ADR 0304](0304-experiment-compact-autofit-points-and-edges.md) の自動ヒンティングでは 18 項目の自前サイクル数が幾何平均 18.3% 減り、同じ点列を得た。
同じ描画要求で両者を通る構成を作り、各変更の効果が同居するかをラスタ、アウトライン、自動ヒンティング、FreeType 参照との固定入力で確かめる。

## 実装すること

固定基準 `675e3109` と、検証済みの [root ADR 0266](0266-experiment-direct-raster-render-path.md) の直接ラスタ差分および [root ADR 0304](0304-experiment-compact-autofit-points-and-edges.md) の autofit 5 ファイルを組み合わせた隔離ビルドを作る。
既存の直接ラスタ入口とフォールバック、各 load/hint option、autofit のモード、指定された glyph の順序を維持する。
reject とした SIMD walk、差分セル統合、行パディング省略や配置から出力を再利用する処理をこの比較へ持ち込まない。

## 計測と受けいれ条件

- 387 項目の比較前照合を双方で実行する。単独で 2 倍に近づいたラスタと autohint を含む FT 又は HB の参照のある全個別項目について、該当する既存出力とエラーを固定する。
- 参照合わせの画素比較、autofit の点・タグ・advance・失敗を照合し、参照と同一の計測と sofel 内の同等出力に分けて記録する。適合範囲に差があれば除外と分母を記録する。
- 同じ HB、FT、fat LTO、1 codegen unit、固定入力で、対照と組み合わせを 3 プロセス交互に比較する。全体とラスタ・autohint の指数、比 0.50 以下の件数、回帰を報告する。
- 直接ラスタと autofit の実際の処理区間を CPU プロファイラで採取する。調査結果は成功と未達を含めて research に残す。

## トレードオフ

対象外のロードや HB shaping を含む全項目もあわせて測る。連結時のコード配置とインライン化が変わり得るため、単独試行の倍率を掛けた値を組み合わせの結果として用いない。
