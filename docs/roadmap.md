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
各変更は、出力の照合を通した上で、対象と対照の変更前後を同じ環境で計る。

- **長文シェーピング**：Gulzar の連鎖ルールの事前準備と、Noto Sans Duployan のマーク集合の検索を優先して検討する。試作が示した全文の短縮に加え、先頭行、プランの準備、保持メモリを測る。Roboto と Mplus1p の横書きと縦書きも対照にする。
- **CFF の CID 問い合わせとサブセット化**：charset の範囲を読む変更後の残りの処理時間を調べる。CID の問い合わせは、先頭付近の少数、離れた少数、全グリフの順次取得、任意順の取得に分け、索引の構築時間も含めて比べる。Golem の日本語で使う、Source Han Sans の前処理済み1918グリフの番号を保つサブセット化も追う。
- **可変フォントの位置**：RobotoFlex の位置生成では、座標の変換、差分の表ごとの係数計算、位置を作った後の最初の照会を分けて測る。
- **カラーとラスタライズ**：TwemojiMozilla のレイヤーの列挙、パレットの参照、合成を分けて測る。RobotoFlex の重なりのある輪郭は Linux のネイティブと wasm で、輪郭の取り出しとセル帯の処理を分ける。
- **その他の計測項目**：フォント単位の輪郭、カラーグリフの形式と COLRv1 の塗り、ビットマップのデータ、AdobeVFPrototype のラスタライズ、cmap は、計測に含まれる処理を分けて調べる。
- **v1 の性能目標**：HarfBuzz と FreeType の対応機能すべてで、sofel を参照実装より少なくとも2倍高速にすることを目指す。ネイティブと wasm の両方で、項目ごとに sofel の処理時間を対応する各参照実装の半分以下にする。
- **v1 リリースの性能比較**（v1 のリリースで確かめる）：[ADR 0006](adr/0006-performance-measurement.md) に従って、sofel と HarfBuzz、FreeType の対応する処理を同じ条件で測り、項目ごとの目標への到達状況を `docs/benchmarks/` に記録する。

### CI の所要時間

- **適合テストの起動順**（未実装）：同じランナーで従来順と長いバイナリを優先する順を比較し、比較した3組すべてで短縮した OS に適用する。[ADR 0121](adr/0121-start-long-conformance-tests-first.md) [CI 実行時間の調査](research/2026-12-05-ci-runtime-variance.md)
- **実行時間の予算**：同一ランナーでの比較と、バイナリの開始待ち、CPU 時間、I/O の観測をもとに、通常 CI の所要時間予算を決める。

### 監査とテストの改善

- **監査**：すべての実装が終わった後に、Fable を使って、ADR と実装とテストの食い違いを調べ、訂正する ADR を書く。セキュリティの監査も行う。その後、足りないテストを足し、弱いテストを直す。
  - [ADR 0016](adr/0016-font-and-vertical-metrics.md) のプルリクエスト2〜4、[ADR 0022](adr/0022-subsetting.md) のいくつかの段階、[ADR 0109](adr/0109-subset-remaining-unsupported.md) の I1 と I3 では、テストを実装の後に書いた。先にテストを書いて失敗させるという方針に反しているので、これらのテストの強さを確かめる。
  - 手元でも fuzz のターゲットの起動とコーパスの読み込みを確認する。

### Golem への移行

- **Golem の束縛の書き直し**：Golem の C の層（`golem_font.{h,c}`）とそのテストが呼ぶ機能には、すべて sofel の関数がある（グリフのメトリクスと charmap の数は [ADR 0103](adr/0103-freetype-glyph-metrics-and-charmaps.md)）。
  - 残るのは Golem 側の束縛の書き直しで、Golem のリポジトリの ADR で決める。切り替えの前後で Golem の出力を比べる。
  - GHC の wasm でのリンクは、CI で確かめている（[ADR 0105](adr/0105-ghc-wasm-link-check.md)）。
  - GHC のランタイムのロケールの振る舞いは、確かめていない（言語の推定に影響する）。
- **PDF の移行**：[ADR 0022](adr/0022-subsetting.md) のサブセットを Golem の PDF ライターに渡す。[ADR 0068](adr/0068-vector-and-gpu-output.md) の PDF 出力は文字を輪郭で描く。Golem の横書きと縦書きの原稿で、改行と改ページ、グリフの位置、フォントの埋め込み、ToUnicode と ActualText によるテキスト抽出を、切り替えの前後で比べる。
