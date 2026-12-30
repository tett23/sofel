# ADR 0282: 固定長バッチで glyf 座標を SIMD 復号する試行

Status: discarded

## 文脈

輪郭の読み込みを短縮し、FreeType 比0.50以下になる通常入力を増やす試行を行う。
2026-12-30の `raw/baseline.tsv` のサイクル数を集計すると、FT比較157件のうち達成は28件だった。
輪郭37件中4件、ラスタ39件中1件、autohint18件中0件が達成しており、この三群の未達は89件である。
この89件にはCFFも含まれ、すべてにglyf最適化が効くとは見込まない。

## 調査した事項

先行直接ラスタPoCでは読み込みが残る未達の主因だった。
`prior/raster.md` の32行から33行は、ラスタからロードを差し引いた比が39項目で0.26から0.51、全体が0.50を超える23項目のロード比が0.59から2.38だったと記録している。
これは差し引きによる過去の内訳であり、現行のロード時間割合の実測値ではない。

先行glyf SIMDは4点のflagsから256通りの並べ替え表を引き、座標差分と累積和を計算する。
`poc/2x-outline` の `crates/sofel-simd/src/aarch64.rs` の442行以降と `crates/sofel-font/src/glyf_points.rs` で確認した。
`prior/outline.md` の50行から53行には、この段階でglyfの二つのoutline項目が全書体で0.50以下になったとある。
複数の先行変更が累積した値なので、SIMD単独の効果量は未確認である。

一方、[root ADR 0271](0271-experiment-simple-glyf-bulk-decode.md) のスカラー一括ロード試行は長い文字列で退行した。
`2026-12-30-hb-ft-2x-glyf-load.md` は1000字のサイクル前後比1.140、10000字1.092、命令数比1.004と1.003を報告している。
本試行はglyph全体のflagsと座標配列を追加確保する費用を避け、固定長バッチで復号を進める。

現行の `load_simple` と `draw_simple_streaming` は同じ `Simple::points` を消費する。
`crates/sofel-outline/src/lib.rs` の1720行と2105行にある。
1000字文字列の `string-plans-reuse-profile.txt` の798行では `Points::next` が140標本、総数は2341標本だった。
この5.98%は混合文字列の採取結果であり、FT単体の輪郭項目にそのまま適用できない。

## 実装すること

現在の検証済み `Simple` を入力に、最大4点ずつの座標とtagsを返す内部ヘルパーを追加する。
flagsのrepeatは呼出をまたぐ状態で扱い、glyph全体の展開済みflagsとx/y配列を作らない。
まずスカラー版を既存iteratorと照合し、次にaarch64だけで差分の読み出しと累積和をSIMD化する。
他のターゲットでは同じスカラー版を使う。

ヘルパーは `sofel-font` に置き、SIMD命令は [root ADR 0169](0169-limited-unsafe-for-explicit-simd.md) に従って `sofel-simd` の安全な関数へ閉じ込める。
先行PoCと同じ `sofel-font` から `sofel-simd` への依存を明示し、Cargo依存と `scripts/deps.txt` の許可を同じ差分で扱う。
`sofel-read` の検証と既存公開iteratorは維持し、必要な検証済みスライスの取得だけを追加する。

`load_simple` と `draw_simple_streaming` を別々に切り替えて計測する。
ロード側では可変、複合glyphのsimple成分、ヒント付きの各経路へ同じ未スケール座標を渡す。
既存のスケーリング、gvar、phantom、ヒント処理、輪郭分解、CBox計算の順序を維持する。
静的な直描き側でも既存の輪郭ごとの分割とPenイベント順を維持する。

## 実装しないこと

CFFの解釈、gvarの演算、ヒントの実行、ラスタのセル走査、グリフ結果の呼出間キャッシュは本試行の対象外とする。
先行PoCの `SimpleHeader` 経路と全座標配列の一括移植は別の試行として扱う。
[root ADR 0280](0280-experiment-raster-batched-segment-walk.md) の線分走査とは独立に評価する。

## 型とデータ構造

バッチの状態はflagsとx/yの借用スライス、残り点数、repeatの残り、最後のflag、現在のx/y座標を保持する。
出力は固定長の `PointBatch { flags: [u8; 4], xs: [i32; 4], ys: [i32; 4], len: usize }` とする。
作業状態と出力の実際のサイズを記録し、glyphの点数に比例する新規保持容量を導入しない。
既存の出力scratchの成長と本試行の固定長領域は分けて報告する。

## アルゴリズム

次の最大4点のflagsをrepeat状態から取り出し、各軸の0、1、2バイト差分の長さを決める。
必要なバイト数を確認してから並べ替え表で符号付き差分を復号し、前バッチの最終座標から累積する。
不足したlaneは出力と消費バイト数へ寄与させない。
現在の `Points::next` の逐次 `saturating_add` と一致することを累積演算の条件とする。

先行SIMDのwrap累積を用いる前に、検証済み点数と差分の範囲から全中間和がi32内に収まることを確認する。
その範囲保証が成立しない入力や内部呼出では、逐次の飽和加算に戻す。
SIMD用の読み込みは実際の入力スライス内に限り、短い末尾は固定長のゼロ初期化配列へ必要バイトだけを写す。

## 不変条件

- I1: 各点の座標と有効なtags、消費バイト数、返す点数は既存iteratorと一致する。
- I2: 検証のエラーと点数上限、ヒント命令、phantom、可変処理後の点列とCBoxは対照と一致する。
- I3: 全Penイベントと全bitmap画素、失敗後のscratch再利用結果は対照と一致する。
- I4: 復号の追加領域は固定長で、既存出力scratchの確保後に新規ヒープ確保を生じない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 0、1、3、4、5点 | 端数laneが点数と読み取りに影響しない | I1, I4 |
| repeatがバッチをまたぐ、最大repeat | flagsと各座標が一致する | I1 |
| 256通りの軸別flag配置、負のlong差分 | スカラーとSIMDの全座標が一致する | I1 |
| 短い末尾、切れた座標列、不正輪郭終端 | 元と同じ拒否と読み取り境界になる | I1, I2 |
| 最大点数、累積境界、正負の反転 | 逐次飽和加算と一致する | I1, I2 |
| 静的、可変、複合、ヒント付き、extended tags | 同じ点列、CBox、Penイベント、画素になる | I2, I3 |
| 失敗後に別glyphを描画 | 同じ出力と再利用状態になる | I3, I4 |

## 受けいれ条件

- A1: 境界テストと既存outlineテストでI1からI4を満たす。
- A2: 元のiterator、固定長スカラーバッチ、SIMDバッチの三者を同じ準備条件で測り、FT比較157件の達成数と個別の退行を報告する。
- A3: outline、load、raster、autohintを分け、coldとwarmの時間、CPUサイクル数、命令数、プロファイル、保持容量を記録する。
- A4: HB+FT文字列の全行画像を照合し、異なる画像の性能を同等出力の達成判定へ含めない。
- A5: 成功と失敗を `docs/research/` に追記し、測定スナップショットを `docs/benchmarks/` に保存する。

## テスト設計

`root_adr0282_i1_batch_coordinates` で表の点数境界、flagsの全配置、repeat、累積境界を既存iteratorと照合する。
`root_adr0282_i2_i3_outline_equivalence` でロード結果とPenイベント、画素を全要素比較する。
`root_adr0282_i4_fixed_working_storage` で既存scratch確保後の追加確保0回を検査する。
依存検査とaarch64以外のスカラービルドも実行する。

性能の手動計測では対照と試行を交替させて3回以上反復する。
通常のFT比較の入力とグリフ訪問順、ロードflags、ppem、hint modeを揃え、各呼出で全点を復号する。
両エンジンのfaceとscratchの初期化を含むcoldと、同じ初期化契約で再利用するwarmを分ける。
既存の直接ラスタ適用前後を混ぜず、同じラスタ版の上で復号部分の三者を比較する。

## トレードオフ

固定長バッチは全glyph配列の確保を避けるが、4点ごとのflags処理とヘルパー呼出が費用になる。
混合文字列で観測した `Points::next` の5.98%を完全に除去しても、その採取範囲で減らせる時間は5.98%にとどまる。
通常の小さいglyphと読み込み中心のoutlineで達成数を増やす仮説を、FT単体の内訳で検証する。
先行PoCの累積改善値と今回の効果を区別し、恒久的な性能予算はこの試行で変更しない。

## 参考文献

- [root ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [root ADR 0271](0271-experiment-simple-glyf-bulk-decode.md)
- [root ADR 0169](0169-limited-unsafe-for-explicit-simd.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/baseline.tsv`。Pythonのcsvで第5列を第8列で除し、第2列の先頭語で集計した。
- 同研究の `prior/raster.md` 32行と33行、`prior/outline.md` 50行から53行。
- 同研究の `raw/string-plans-reuse-profile.txt` 26行と798行。
- `docs/benchmarks/2026-12-30-hb-ft-2x-glyf-load.md` 7行から19行。
- `crates/sofel-read/src/glyf.rs` 372行から398行、`crates/sofel-outline/src/lib.rs` 1696行以降と2085行以降。読解時mainは `f3cda04e564accc34d6945afd84f0b6294b0ab1b`。
- `poc/2x-outline` の `crates/sofel-simd/src/aarch64.rs` 442行以降、`scalar.rs` 161行以降、`crates/sofel-font/src/glyf_points.rs`。2026-12-30に読解した。
