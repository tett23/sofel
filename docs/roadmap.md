# ロードマップ

この文書は、sofel にまだ無いものと、メンテナーの判断を待っている事項を書く。
今の振る舞いは [docs/specifications.md](specifications.md) に書き、この文書には書かない。
項目は「扱う事項」の節にまとめる。
どの項目も、着手するときに ADR を作る。
実装を終えたら、同じ変更で項目を消し、振る舞いを仕様書に書く。

## 扱う事項

項目は、上から順に実装できるように並べた。
### 性能

[ADR 0006](adr/0006-performance-measurement.md) が定める性能の基準は、各項目で対応する参照実装と同じ時間以下である。
v1 で目指す水準は、下の「v1 の性能目標」に示す。
[ADR 0118](adr/0118-profile-roadmap-performance-cases.md)（未実装）の手順で、互換機能の完了時点を Linux x64 と macOS arm64 のネイティブおよび wasm で測った。
同じ時点以降の改善の前後計測と、次の試作は [データ構造を含む高速化の検討](research/2026-12-05-performance-data-structures.md) にまとめた。
多様な文字種の単体と文字列の描画については、計測とプロファイル（[単体描画](research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-single-char.md)、[文字列描画](research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-string-rendering.md)、[ヒープ確保と CPU プロファイル](research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)）および [HarfBuzz と FreeType の最適化比較](research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md) にまとめた。
各変更は、出力の照合を通した上で、対象と対照の変更前後を同じ環境で計る。

- **Gulzar の連鎖ルールの事前準備の計測**（未実装）：`ShapePlan::with_prepared_chain_rules` について、現行、通常プラン、準備済みプランを同じランナーの交互計測で比べる。全文の開始から終了まで、準備済みの全文、準備を含む先頭行、構築単独を分け、準備費用を回収する行数と保持バイト数を記録する。Duployan、Roboto、Mplus1p の横書きと縦書きを対照にする。[ADR 0127](adr/0127-opt-in-chain-rule-preparation.md) [ADR 0123](adr/0123-prepare-chained-context-rule-sets.md)
- **CFF の CID 問い合わせ**：先頭付近の少数、離れた少数、全グリフの順次取得、任意順の取得に分け、索引の構築時間も含めて比べる。
- **CFF サブセット化の性能差**：Source Han Sans の前処理済み1918グリフなど、グリフIDを保持してサブセット化する場合に、HarfBuzzとの性能差が残る処理を調べる。
- **可変フォントの位置**：RobotoFlex の位置生成では、座標の変換、差分の表ごとの係数計算、位置を作った後の最初の照会を分けて測る。
- **カラーとラスタライズ**：TwemojiMozilla のレイヤーの列挙とパレット参照の内訳を測る。RobotoFlex の重なりのある輪郭は Linux のネイティブと wasm で、輪郭の取り出しとセル帯の処理を分ける。
- **その他の計測項目**：フォント単位の輪郭、AdobeVFPrototype のラスタライズ、cmap は、計測に含まれる処理を分けて調べる。カラーグリフの形式、COLRv1 の塗り、ビットマップのデータで判明した要因は、下の個別項目で扱う。
- **COLRv1 構造検証のキャッシュと軽量化**：`colr_raster::render` がグリフごとに `sofel_color::Scratch::default()` を作って `Colr::v1_fits` を再実行するため、`colrv1` の単体描画が HarfBuzz の47.350倍（1834.248 µs/ch）となり、混在条件の CPU でも24.6%を占める。HarfBuzz の `COLR::sanitize` と `hb_decycler_t` を参考に、フェイス単位での検証済み状態の保持またはスタック上のサイクル検出へ移し、毎グリフの再走査と確保を省く。
- **TrueType の tricky フォント判定のキャッシュ**：`tt_policy::tricky` がヒンティングのたびに `name` テーブルを線形走査し、ヒンティング CPU の35〜40%、混在条件 CPU の10〜11%を占める。FreeType が `tt_face_init` 時に `FT_FACE_FLAG_TRICKY` を一度だけ決めて保持するのと同様に、フェイス単位の輪郭構築時に一度だけ判定して保持する。
- **TrueType ネイティブヒンティングの実行領域の再利用**：`tt_hint::hint_outline`（210.48 MB）と `execute_frame`（65.85 MB）が、多様な10万字の混在条件で毎グリフの確保を起こしている。サイズ準備は [ADR 0144](adr/0144-cache-native-truetype-size-preparation.md) で再利用するようにしたので、呼び出し側が再利用できる作業状態を導入し、FreeType の `TT_Size` や `TT_Load_Context` と `FT_GlyphLoader` に相当する形で `vm.clone()` と `Vec<HintPoint>` の確保を省く。
- **AutoHint のフェイス情報と作業領域の再利用**：`autofit::hint` はグリフごとに `autofit::Face::new` の `unicode_subtable`（34.10 MB、54,377回の確保）と `load_unscaled` の `Scratch::default()`（58.66 MB）と `metrics.clone()` を実行し、計76.15 MBを確保して FreeType より遅い（30.427 µs/ch 対 24.369 µs/ch）。FreeType の `AF_FaceGlobalsRec` と `AF_GlyphHintsRec` を参考に、Unicode 範囲索引とメトリクスをフェイス単位で再利用し、輪郭作業用の配列とスタック領域を使い回す。
- **PaintMask と PNG 展開の作業領域再利用および SBit 高速化**：`PaintMask::intersect` が矩形マスクでもステップごとに領域を確保し（混在条件で151.72 MB、カラー条件で sofel_color の53.1%にあたる571.83 MB）、`sofel_inflate`（34.21 MB）と `sofel_png`（30.75 MB）も画像ごとに展開領域を確保するため、`cbdt`（223.628 µs/ch 対 FreeType 83.636 µs/ch）と `sbix`（91.529 µs/ch 対 FreeType 31.981 µs/ch）に差がある。HarfBuzz の矩形マスク専用経路と `surface_cache` や `clip_cache` と画像バッファ再利用、および FreeType 相当のストリーム直読みと SIMD 乗算済みアルファ変換を取り入れる。
- **多数フォント混在時のテーブル索引とシェーピングプラン構築の軽量化**：`Cff::new` が単体で 90.472 µs/ch を要し、多書体の文字列描画の初回経路では `Layout::new` と `ShapePlan::new` が88.04 MBを確保する。必要な表の遅延または最小限の索引読み込みと、プラン構築時の一時確保の削減を確かめる。
- **v1 の性能目標**：HarfBuzz と FreeType の対応機能すべてで、sofel を参照実装より少なくとも2倍高速にすることを目指す。ネイティブと wasm の両方で、項目ごとに sofel の処理時間を対応する各参照実装の半分以下にする。
- **v1 リリースの性能比較**（v1 のリリースで確かめる）：[ADR 0006](adr/0006-performance-measurement.md) に従って、sofel と HarfBuzz、FreeType の対応する処理を同じ条件で測り、項目ごとの目標への到達状況を `docs/benchmarks/` に記録する。

### CI の所要時間

- **実行時間の予算**：通常 CI の所要時間予算を決める。macOS で適合テストの起動順を変えた後の分布を、変更前の分布と比べる。[CI 実行時間の調査](research/2026-12-05-ci-runtime-variance.md) [同一ランナーでの計測](benchmarks/2026-12-05-conformance-queue-orders.md)

### 監査とテストの改善

- **監査**：すべての実装が終わった後に、Fable を使って、ADR と実装とテストの食い違いを調べ、訂正する ADR を書く。セキュリティの監査も行う。その後、足りないテストを足し、弱いテストを直す。
  - [ADR 0016](adr/0016-font-and-vertical-metrics.md) のプルリクエスト2〜4、[ADR 0022](adr/0022-subsetting.md) のいくつかの段階、[ADR 0109](adr/0109-subset-remaining-unsupported.md) の I1 と I3 では、テストを実装の後に書いた。先にテストを書いて失敗させるという方針に反しているので、これらのテストの強さを確かめる。

### Golem への移行

- **Golem の束縛の書き直し**：Golem の C の層（`golem_font.{h,c}`）とそのテストが呼ぶ機能には、すべて sofel の関数がある（グリフのメトリクスと charmap の数は [ADR 0103](adr/0103-freetype-glyph-metrics-and-charmaps.md)）。
  - 残るのは Golem 側の束縛の書き直しで、Golem のリポジトリの ADR で決める。切り替えの前後で Golem の出力を比べる。
  - GHC の wasm でのリンクは、CI で確かめている（[ADR 0105](adr/0105-ghc-wasm-link-check.md)）。
  - GHC のランタイムのロケールの振る舞いは、確かめていない（言語の推定に影響する）。
- **PDF の移行**：[ADR 0022](adr/0022-subsetting.md) のサブセットを Golem の PDF ライターに渡す。[ADR 0068](adr/0068-vector-and-gpu-output.md) の PDF 出力は文字を輪郭で描く。Golem の横書きと縦書きの原稿で、改行と改ページ、グリフの位置、フォントの埋め込み、ToUnicode と ActualText によるテキスト抽出を、切り替えの前後で比べる。
