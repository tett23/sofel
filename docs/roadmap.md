# ロードマップ

この文書は、sofel にまだ無いものと、メンテナーの判断を待っている事項を書く。
今の振る舞いは [docs/specifications.md](specifications.md) に書き、この文書には書かない。
項目は「扱う事項」の節にまとめる。
どの項目も、着手するときに ADR を作る。
実装を終えたら、同じ変更で項目を消し、振る舞いを仕様書に書く。

## 扱う事項

項目は、上から順に実装できるように並べた。
性能の改善には、互換の機能をすべて実装してから着手する（[ADR 0006](adr/0006-performance-measurement.md)）。

### 互換の機能

- **可変フォントのインスタンス化の残り**（未実装、[ADR 0115](adr/0115-finish-axis-instancing.md)、[ADR 0117](adr/0117-omit-redundant-lookup-variation-records.md)）：[ADR 0061](adr/0061-subset-axis-instancing.md) のインスタンス化のうち、次の入力で HarfBuzz と同じ出力を書けない。全数の照合で残っている組は、`conformance/expected-failures-subset-hb.txt` の `stage:instancing` の行である。
  - 既定の lookup だけを選ぶ空のレコードについては、[ADR 0117](adr/0117-omit-redundant-lookup-variation-records.md) が定めたバイト一致の例外を適合テストに反映する。
  - avar 版2の軸を、自己完結しない形で固定する入力。
  - 書きなおしを実装していない変化量の表を残す入力。
  - 両方が成功するのにバイト列が違う入力（`Roboto-Variable.ttf` の `wght=100:400` や、`feature-variation-precision-GSUB-lookup.ttf` の `TEST=-1:0` など）。
  - HarfBuzz が成功するのに、sofel が `limit reached in GDEF` で失敗する入力（`feature-variation-precision-GSUB-lookup-large.ttf` の `TEST=1` など）。
  - 両方が失敗するのに、sofel が `Unsupported` でも `Malformed` でもない誤りを返す入力（`amstelvar.ttf` の全軸を最大に固定する指定）。
  - HarfBuzz が失敗するのに、sofel が出力を書く入力（`cff2-nested-delta.otf`）。

### 性能

[ADR 0006](adr/0006-performance-measurement.md) の目標は、すべての項目で HarfBuzz と FreeType より遅くならないことである。
次の数値は、[ADR 0080](adr/0080-ci-benchmark-records.md) のワークフローで取った 2026-11-17 の記録による（[linux-x64](benchmarks/2026-11-17-stage2-rerun-ci-linux-x64.md)、[macos-arm64](benchmarks/2026-11-17-stage2-rerun-ci-macos-arm64.md)）。
比は、sofel の時間を参照の時間で割ったもので、ネイティブの値である。
linux-x64 では、332項目のうち254項目が HarfBuzz か FreeType より遅い。
どの項目も、プロファイルで原因を確かめ、直し方を決める ADR を書いてから直す。
計測条件、原因の切り分け、互換性の例外の扱いは [ADR 0118](adr/0118-profile-roadmap-performance-cases.md) に従う（未実装）。
2026-12-04 に確かめた処理と次に測る箇所は、[性能差の切り分け](research/2026-12-04-performance-investigation.md)にまとめた。

- **シェーピング（長い文章）**：文章全体のシェーピングは、HarfBuzz の1.48〜6.06倍（linux-x64）と1.30〜6.02倍（macos-arm64）の時間がかかる。
  - 遅いのは、Gulzar（6.06倍）、Roboto（5.89倍と5.15倍）、SourceSerif の react-dom（3.12倍）、Mplus1p の日本語（1.76倍と1.58倍）などである（linux-x64）。
  - 最初のシェーピングも、21項目のうち14項目で遅い（linux-x64）。
  - [ADR 0020](adr/0020-shaping-foundation.md) が測るまで後回しにした、ClassDef と Coverage の cache の無いことが原因と推測している。測ってはいない。
- **サブセット化**：サブセット化は、HarfBuzz の0.65〜109.65倍の時間がかかる（linux-x64）。
  - 最も遅いのは、SourceHanSans をグリフ番号を保って少ない文字に絞る場合である。
  - 前処理つきの SourceHanSans の CID（グリフ番号の保持）は、7.70倍（linux-x64）と9.11倍（macos-arm64）である。Golem の日本語の経路がこれである。
  - CFF charset の範囲の再走査を減らす（未実装、[ADR 0119](adr/0119-stream-cff-subset-charset-ranges.md)）。
- **COLRv0 のラスタライズ**：TwemojiMozilla.subset は、FreeType の1.59〜1.66倍（linux-x64）と1.15〜1.58倍（macos-arm64）の時間がかかる。
  - `render_color` が、レイヤーとパレットの配列を割り当て、グリフごとに COLR を開き直していることが原因と見ている。
- **RobotoFlex（重なりのある輪郭）のラスタライズ**：12〜96画素のラスタライズは、FreeType の1.05〜1.62倍（linux-x64）、wasm で1.14〜2.08倍の時間がかかる。
  - macos-arm64 では、ネイティブで0.84〜0.98倍、wasm で0.82〜1.02倍である。
  - x64 で時間の内訳を測る。
- **ほかに遅い区分**：可変フォントの位置（最大1688倍）、フォントの単位の輪郭（HarfBuzz の5.31倍）、カラーのグリフの形式（30.07倍）、COLRv1 の塗り（5.35倍）、インデックスの無い CID（335.40倍）、ビットマップのデータ（約3倍）、AdobeVFPrototype のラスタライズ（2.69倍）、cmap（1.37倍）がある（linux-x64）。
- **v1 リリースの性能比較**（v1 のリリースで確かめる）：[ADR 0006](adr/0006-performance-measurement.md) に従って、sofel と HarfBuzz、FreeType の対応する処理を同じ条件で測り、比較の結果を `docs/benchmarks/` に記録する。

### 監査とテストの改善

- **監査**：すべての実装が終わった後に、Fable を使って、ADR と実装とテストの食い違いを調べ、訂正する ADR を書く。セキュリティの監査も行う。その後、足りないテストを足し、弱いテストを直す。
  - [ADR 0016](adr/0016-font-and-vertical-metrics.md) のプルリクエスト2〜4、[ADR 0022](adr/0022-subsetting.md) のいくつかの段階、[ADR 0109](adr/0109-subset-remaining-unsupported.md) の I1 と I3 では、テストを実装の後に書いた。先にテストを書いて失敗させるという方針に反しているので、これらのテストの強さを確かめる。
  - fuzz のターゲットは、手元では動かしていない（cargo-fuzz が入っていない）。CI は fuzz を動かしている。

### Golem への移行

- **Golem の束縛の書き直し**：Golem の C の層（`golem_font.{h,c}`）とそのテストが呼ぶ機能には、すべて sofel の関数がある（グリフのメトリクスと charmap の数は [ADR 0103](adr/0103-freetype-glyph-metrics-and-charmaps.md)）。
  - 残るのは Golem 側の束縛の書き直しで、Golem のリポジトリの ADR で決める。切り替えの前後で Golem の出力を比べる。
  - GHC の wasm でのリンクは、CI で確かめている（[ADR 0105](adr/0105-ghc-wasm-link-check.md)）。
  - GHC のランタイムのロケールの振る舞いは、確かめていない（言語の推定に影響する）。
- **PDF の移行**：[ADR 0022](adr/0022-subsetting.md) のサブセットを Golem の PDF ライターに渡す。[ADR 0068](adr/0068-vector-and-gpu-output.md) の PDF 出力は文字を輪郭で描く。Golem の横書きと縦書きの原稿で、改行と改ページ、グリフの位置、フォントの埋め込み、ToUnicode と ActualText によるテキスト抽出を、切り替えの前後で比べる。
