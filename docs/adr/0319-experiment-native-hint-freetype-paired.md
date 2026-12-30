# ADR 0319: native hint の FreeType 比較を同じ glyph 出力で測る

Status: proposed

## 文脈

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の単独試行では、16px の native hint 10 項目で sofel の対照と試行を比較した。通常ロード5項目の自前サイクル数は幾何平均で対照比0.7854だった。固定基準 `675e3109` の `bench/src/main.rs` は native hint の FreeType 側を呼ばないため、この値から FreeType 比は決まらない。

今回の目的は、同じフォントと glyph に native v40 hint を適用した sofel と FreeType の速度を測ることである。命令のない glyph の縦 phantom を省く production 差分の寄与も、両版に同じ計測入口を付けて比較する。

## 調査した事項

`git show 67e84dbc:bench/src/main.rs` と `git show e6df0f66:bench/src/main.rs` は、normal と light に `bft_native_hint` を付けている。`67e84dbc:bench/c/shim.c` の `bft_native_hint` は `FT_LOAD_NO_AUTOHINT | FT_LOAD_NO_BITMAP` を渡し、light のときだけ `FT_LOAD_TARGET_LIGHT` を足す。関数が返すのは advance と座標の合計であり、glyph ごとの点列、タグ、advance、エラーの一致までは示さない。

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の `--once` と `tt_hint` 検査は両版で通った。ただし既存の native hint 項目は `HintTarget::Normal` の反復ロード5項目と first load5項目で、Light の速度を測っていない。first load は同じ `Font` と instance を保持したまま `Outlines` view を新規作成し、`Scratch` を再利用するため、FreeType の新規 face open とは比較範囲が異なる。

## 実装すること

基準 `675e3109` の隔離コピーを二つ用意し、片方だけに [root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の production 差分を適用する。`67e84dbc` と `e6df0f66` の FreeType 参照 hunk を出典として、同じ C/Rust 計測入口を両側へ適用する。計測入口の差分と production 差分を別々に保存し、両側の実行ファイルが同じ FreeType、HarfBuzz、shim の静的ライブラリを使うことを確かめる。

FreeType の TrueType interpreter version は40へ明示的に設定し、読戻しとバージョンを計時前に検査する。設定に失敗したプロセスは計測を止める。normal は `FT_LOAD_NO_AUTOHINT | FT_LOAD_NO_BITMAP`、light はこれに `FT_LOAD_TARGET_LIGHT` を足す。sofel は対応する `HintTarget::Normal` と `HintTarget::Light` の `load_truetype_v40` を使う。

計時外に各 glyph のロード成功、点の x/y 座標とタグ、横 advance、輪郭終点、エラーを両側から保存して照合する。タグは FreeType の `FT_CURVE_TAG` による輪郭種別へ正規化し、生のタグも診断用に記録する。FreeType と sofel のエラー番号は表現が違うため、成功・失敗の一致を必須とし、失敗時の元エラーを双方記録する。

差が一つでもある項目はそのまま差分件数と最初の例を報告する。全 glyph 項目の速度は残し、性能の2倍達成判定には出力一致を満たす項目だけを使う。差がある項目では一致した glyph ID の集合を別に固定して測り、元の全 glyph 項目と明示的に分ける。

warm は bytes と face を事前に開いて16pxを設定し、同じ glyph 列を繰り返し読む。cold face は font bytes を事前に読み、各反復で sofel の `Font`、instance、`Outlines` と FreeType の face を新規に開き、両方とも size を設定して最初の glyph を読む。ライブラリ初期化と静的ライブラリのロードは両側で計時前に済ませる。準備費を分解する必要があれば、face open、size設定、glyph load の区間を別に記録する。[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の既存 first load は別の欄へ残し、cold face と混同しない。

## 実装しないこと

[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) の production コードや公開 API は変更しない。FreeType の結果へ合わせるための輪郭、命令 VM、metrics の修正はこの試行に含めない。以前の混合コピーの FT 比を今回の結果として採用しない。

## 不変条件

- I1: 同じフォント bytes、face index、variation、ppem、target、glyph ID について、対照と試行の sofel 出力は、成功・失敗、全点座標、タグ、advance、輪郭終点の順序まで一致する。
- I2: 性能同等入力として採用する glyph は、sofel と FreeType の両方でロードに成功し、全点座標、輪郭種別タグ、advance、輪郭終点が一致する。
- I3: 対照と試行は同じ C/Rust 計測入口、同じ静的ライブラリ、計測本体1回あたり同じ glyph 順序と件数、同じ cold/warm 境界を使う。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 輪郭なし、1点、複合、命令あり、命令なしの glyph | 全件の値または差の場所を保存 | I1, I2 |
| 成功とエラーの境界、異なるエラー番号 | 成功・失敗を照合し、元エラーも保存。両側失敗は速度の同等範囲から外す | I1, I2 |
| normal と light、最初の glyph、全 glyph の反復 | target と準備範囲を同じにして計測 | I1, I3 |
| 全 glyph と一致した glyph の集合、face の再作成 | 対応する集合と cold/warm を明示 | I2, I3 |

## 受けいれ条件

A1 は5フォントの16px normal/light の全 glyph を計時外に完全照合し、件数、差分種別、最初の差と、対照・試行の同一性を保存する。A2 は FreeType の version40 設定と読戻し、実際の FT バージョン、静的ライブラリの SHA-256 を両版で確認する。A3 は warm と cold face の両方で3組以上の交互ペアを採り、ns、cycles、instructions、最大RSSを記録する。A4 は命令のない代表フォントと命令のある代表フォントを対照・試行で `sample` し、差が出た経路を調べる。A5 は `--once`、関連する native hint、FreeType 適合、outline のテストを通す。

## テスト設計

`root_adr0319_i1_i2_*` は同じ glyph ID と target の出力列をハッシュと件数だけで済ませず、各フィールドの最初の不一致を指す。成功、FT だけ成功、sofel だけ成功、両側失敗の四形態を記録する。`root_adr0319_i3_*` は両側の実行ファイルの入力 manifest とライブラリ SHA-256 を比べる。version40 の設定と読戻しは各実行ログに保存し、異値なら `bft_require_v40` と起動時の検査が停止する分岐を確かめる。性能計測は一致した範囲と一致しない範囲を別の表に置く。

## トレードオフ

完全照合と cold face の準備は実行時間と一時メモリを増やすため、照合は計時外で行う。参照差が残る場合、全 glyph の速度だけでは同等処理の2倍達成と判定できない。測定中のホスト負荷を記録し、壁時計時間のばらつきをサイクル数と命令数と併記する。

## 参考文献

- [root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md)。固定基準と単独差分。
- `67e84dbc:bench/src/main.rs:782–855`、`67e84dbc:bench/src/ffi.rs:24–30, 150–156`、`67e84dbc:bench/c/shim.c:134–150`。既存の checksum 参照実装。
- `e6df0f66:bench/src/main.rs:782–855`。後続コピーの同一計測入口。
- `675e3109:bench/src/main.rs:779–835`。既存の normal と first load。
- [root ADR 0314 の計測](../benchmarks/2026-12-30-hb-ft-2x-native-vertical-phantoms.md)。計測値と残る範囲。
