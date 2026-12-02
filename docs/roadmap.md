# ロードマップ（放置していること）

この文書は、2026-11-12 時点で sofel に残っている作業と、利用者の判断を待っている事項を一か所にまとめたものである。利用者と、Claude Code や Codex のような道具が、次に何をするかを選ぶために使う。仕様ではないので、決まったことは [docs/specifications.md](specifications.md) と各 ADR に書く。この文書は、作業が済むたびに該当する項を消す。

各項は、何が残っているか、どこに由来するか、何があれば進められるかの順に書く。節と項は、ほかの項が依存するものを先に置いた。確認できなかった事項には「未確認」と書いた。

## HarfBuzz・FreeType 互換に必要な機能

ここでいう互換は、[ADR 0001](adr/0001-project-goal-and-scope.md) が対象にした機能で、同じ入力と設定から参照実装と同じ結果を得ることを指す。次の表には実装済みの機能も含む。C の呼び出し口は [ADR 0015](adr/0015-c-abi.md) の sofel 独自 ABI を使う。

| 照合先 | 機能 | 照合する結果 |
| --- | --- | --- |
| HarfBuzz | OpenType シェーピング。Unicode 正規化、文字体系別の処理、GSUB・GPOS、縦書き、フォールバック、表のサニタイズ | グリフ ID、クラスタ、送り幅、オフセット、グリフフラグ |
| HarfBuzz | AAT シェーピング。morx・mort の置換、kerx・kern のカーニング、trak の字間調整 | 指定した機能と文字サイズでのグリフ列と位置 |
| HarfBuzz | レイアウトの問い合わせ。BASE の基準線、GDEF の合字キャレット、MATH、スタイル値、ppem に応じた Device 補正 | 指定した文字体系、軸座標、サイズでの値 |
| HarfBuzz | サブセット化と可変フォントのインスタンス化。軸の固定と範囲制限 | 出力フォントの表、グリフの対応、残した文字のシェーピング結果 |
| FreeType | sfnt とコレクション、dfont、WOFF・WOFF2、PostScript 系、PFR、BDF・PCF・FNT・FON、圧縮フォントの読み取り | フェイスの選択、文字とグリフの対応、メトリクス、輪郭またはビットマップ |
| FreeType | glyf・CFF・CFF2・VARC、Type1・CID・PFR の輪郭と、TrueType v35・v40、PostScript 系、自動ヒンタによるヒンティング | 指定したサイズとロードフラグでの輪郭点、送り幅、境界 |
| FreeType | グレースケール・モノクロ・LCD・SDF のラスタライズ、埋め込みビットマップ | ビットマップの寸法、原点、画素値 |
| 両方 | 可変フォントの軸と名前つきインスタンス、メトリクス・輪郭・配置・色への変化量の適用、合成太字・斜体 | 同じ軸座標と変形条件で各参照実装が返す値 |
| 両方 | COLRv0・COLRv1、CPAL、CBDT・sbix、OT-SVG のカラーグリフ | パレット、描画命令、復号した画像、合成後の画素 |

すべての機能の実装が終わってから高速化に着手する。実装中は [ADR 0005](adr/0005-conformance-tests.md) に従って出力を照合し、[ADR 0006](adr/0006-performance-measurement.md) に従って性能を記録する。下記の性能差の原因調査と最適化は実装完了後に行う。

## 未実装の ADR

### [ADR 0022](adr/0022-subsetting.md): サブセット化

[ADR 0022](adr/0022-subsetting.md) は、[ADR 0026](adr/0026-harfbuzz-rounding.md) と [ADR 0102](adr/0102-cff2-pinned-harfbuzz-subroutine-semantics.md) に一部を改められたまま未実装である。可変フォントの読み取りは [ADR 0027](adr/0027-variable-fonts.md) で実装した。軸の固定・範囲変更は [ADR 0061](adr/0061-subset-axis-instancing.md) に従って実装した。表ごとの対応範囲は[仕様書](specifications.md)に記す。

[ADR 0022](adr/0022-subsetting.md) は、すべての段階を終えた後に `Unsupported` を返す入力を「後回しにしたもの」に限る。今の実装には、10段階目の理由で `Unsupported` を返す箇所が残る。

- **変化量ストアの不正な参照**：GDEF、COLR、BASE、MATH が、存在しない行を指す VariationIndex や、知らない形式の Device を持つときに `Unsupported` を返す（`crates/sofel-subset/src/plan.rs`、`crates/sofel-subset/src/layout/gdef.rs`、`crates/sofel-subset/src/tables/colr.rs`、`crates/sofel-subset/src/tables/base.rs`）。壊れた表として `Malformed` にするか、HarfBuzz と同じ出力を書くかを決める。
- **VARC の条件と補助の参照**：単純な形に収まらない VARC の条件の列と、`varc_complex` の補助の参照を書けないときに `Unsupported` を返す（`crates/sofel-subset/src/tables/varc.rs`、`crates/sofel-subset/src/tables/varc_complex.rs`）。正しいフォントで起きるかを、`hb-dump --subset` との突き合わせで確かめる。

### [ADR 0064](adr/0064-freetype-hinting-and-render-modes.md): ヒンティングの残り

[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md) は採択（未実装）である。自動ヒンタは、参照ビルドと同じ HarfBuzz なしの構成で、glyf と CFF の輪郭のすべての書記体系を移植した。sfnt の CFF と CFF2、Type1 と CID のネイティブヒンタ（Adobe engine）も移植した。残る作業は次のとおりである。

- **素の CFF のネイティブヒンティング**：素の CFF のフェイス（`load_bare_cff`）にはヒンティングつきのロードが無い。

- **モジュールの設定**：`no-stem-darkening`、`darkening-parameters`、`increase-x-height`、`fallback-script`、`default-script` を FreeType の既定値に固定している。設定を受け取る API は無い。[ADR 0086](adr/0086-hinting-module-properties.md) で、ロード指定で受け取ると採択した（未実装）。
- **`Outlines` 以外のフェイス**：Type1、CID、Type42、PFR、素の CFF のフェイスは自動ヒンティングできない。

### [ADR 0065](adr/0065-legacy-faces-and-webfonts.md)、[ADR 0100](adr/0100-common-face-api.md): 旧形式を含む共通フェイス API

[ADR 0065](adr/0065-legacy-faces-and-webfonts.md) は修正の ADR により採択（未実装）で、[ADR 0100](adr/0100-common-face-api.md) は採択（未実装）である。
既存の `Font` と `sofel_font_t` は保ち、旧形式を含む形式別のフェイスを借用する `Face` と `sofel_face_t` で、グリフ数、Unicode 文字対応、送り幅、カーニング、固定ストライクの列挙と選択を共通にする。

## HarfBuzz のサニタイザの移植

[ADR 0044](adr/0044-shaping-conformance-exceptions.md) で認めた dfont の差は、[ADR 0058](adr/0058-dfont-face-selection.md) に従って解消した。
固定した `in-house/collections.tests:1` は HarfBuzz と一致した。シェーピングの期待する失敗は `conformance/expected-failures.txt` の28件で、すべて範囲外のシェーパーの項目である。dfont を含めた FreeType の654ファイルでは9113項目が一致し、生成した2フェイスの dfont でも cmap とメトリクスの4項目が一致した。

- [ADR 0059](adr/0059-layout-sanitizer-diagnostics.md) に従い、GSUB、GPOS、GDEF のサニタイズを HarfBuzz 15.1.0 に合わせた。シェーピング、レイアウト選択、検証器で表の採否を共有する。`in-house/harfbust.tests:4`、レイアウト選択の3件、無作為な文字列のシェーピングの3件を照合し、7件すべてで HarfBuzz と一致し、`sanitize` の期待失敗を削除した。

`sofel-validate` は、表を破棄しても元のデータの検証を続ける。1回の検証で確認できたすべての破損箇所について、フェイス、表タグ、バイト位置、理由をテキストと JSON に出し、同じ箇所を重複させずに数える。未検査範囲があれば、件数が下限であることと、その範囲と理由を示す。シェーピングが表を無視することは、破損箇所数に含めず、破棄した表ごとに警告する。

## v1 リリース時の性能比較

v1 リリース時に、[ADR 0006](adr/0006-performance-measurement.md) に従って sofel と HarfBuzz・FreeType の対応する処理を同じ条件でベンチマークし、比較結果を `docs/benchmarks/` に記録する。

## 性能の目標に届いていないもの

[ADR 0006](adr/0006-performance-measurement.md) の目標は、すべての項目で HarfBuzz と FreeType より遅くならないことである。以下の数値は、`docs/benchmarks/` の記録と、集めた報告による。報告のうち、記録の中で確かめていない数値（Roboto 5.5倍など）は未確認である。

### シェーピング（長い文章）

文章全体のシェーピングが、HarfBuzz の 1.4〜5.5 倍の時間がかかる。Roboto が 5.5 倍と 5.1 倍、SourceSerif の react-dom が 3.1 倍、Mplus1p の日本語が横書き 1.6 倍と縦書き 1.4 倍である。最初のシェーピングは速く、0.35〜0.81 倍である。原因は、ClassDef と Coverage の cache を [ADR 0020](adr/0020-shaping-foundation.md) が測るまで後回しにしたことだと推測している。これは測っておらず、推測である。記録は [docs/benchmarks/2026-11-10-shaping.md](benchmarks/2026-11-10-shaping.md) にある。進めるには、プロファイルで原因を確かめ、cache を足すかどうかを決める ADR を書く。

### サブセット化

サブセット化が、前処理なしで HarfBuzz の 0.7〜4.3 倍かかる。前処理つきの SourceHanSans の CID（グリフ番号の保持）が 7.2 倍で最も遅い。Golem の日本語の経路がこれである。記録は [docs/benchmarks/2026-11-10-subset.md](benchmarks/2026-11-10-subset.md) と [docs/benchmarks/2026-11-10-subset-prepared.md](benchmarks/2026-11-10-subset-prepared.md) である。

### COLRv0 のカラーのラスタライズ

TwemojiMozilla.subset が、FreeType の 1.16〜1.45 倍かかる。wasm では 1.2〜1.5 倍である。`render_color` が、レイヤーとパレットの配列を割り当て、グリフごとに COLR を開き直していることが原因と見ている。記録は [docs/benchmarks/2026-11-10-colrv0-raster.md](benchmarks/2026-11-10-colrv0-raster.md) である。割り当てと開き直しを避ける変更で解消できる見込みである。

### Unicode の性質

Unicode の性質の引きが HarfBuzz の 1.24 倍である。2段または3段の表という制限のため、一般カテゴリと文字体系の表が HarfBuzz の深い表より大きくなる。表の構造を変えるかどうかを決める必要がある。

### RobotoFlex（重なりのある輪郭）のラスタライズ

[ADR 0014](adr/0014-raster-sweep-touched-cells.md) の実装の後も、Linux（x64）では FreeType より遅い。
[ADR 0080](adr/0080-ci-benchmark-records.md) のワークフローで取った記録では、RobotoFlex-Variable の12〜96画素のラスタライズの比が、`linux-x64` のネイティブで1.05〜1.62、wasm で1.14〜2.08である（[docs/benchmarks/2026-11-17-stage2-rerun-ci-linux-x64.md](benchmarks/2026-11-17-stage2-rerun-ci-linux-x64.md)）。
同じ実行の `macos-arm64` では、ネイティブで0.84〜0.98、wasm で0.82〜1.02である（[docs/benchmarks/2026-11-17-stage2-rerun-ci-macos-arm64.md](benchmarks/2026-11-17-stage2-rerun-ci-macos-arm64.md)）。
進めるには、x64 で時間の内訳を測り、直し方を決める ADR を書く。

## 後続の実装と設計

互換機能の設計 [ADR 0060](adr/0060-aat-shaping.md) から [ADR 0068](adr/0068-vector-and-gpu-output.md) は実装済みで、振る舞いは[仕様書](specifications.md)に書いてある。次の項は、まだ決まっていない、または着手していないものである。

- **JSTF の扱い**：MATH の問い合わせは実装済みだが、JSTF を扱うかどうかは決まっていない。[ADR 0017](adr/0017-base-baselines.md) による。
- **HarfBuzz と FreeType の互換層**：`hb_*` と `FT_*` の名前の関数の層で、既存のプログラムを作りなおさずに置きかえるためのものである。[ADR 0015](adr/0015-c-abi.md) の「後回しにしたもの」にあり、範囲、可変のオブジェクトの写し方、ABI の版を新しい ADR で決める。

## 監査とテストの改善

利用者から、すべての実装が終わった後に行うよう頼まれている作業がある。Fable を使って、ADR と実装とテストの食い違いを調べ、訂正する ADR を書く。セキュリティの監査も行う。その後、足りないテストを足し、弱いテストを直す。

あらかじめ分かっている工程の欠けは、次のとおりである。[ADR 0016](adr/0016-font-and-vertical-metrics.md) のプルリクエスト2〜4と、[ADR 0022](adr/0022-subsetting.md) のいくつかの段階では、テストを実装の後に書いた。これは、先にテストを書いて失敗させるという方針に反している。fuzz のターゲットは、手元では動かしていない（cargo-fuzz が入っていない）。CI は fuzz を動かしている。監査では、この2点を確かめる。

## 環境と運用

- ディスクが逼迫している。2026-11-10 の時点で 98% が埋まり、空きは約 18 GiB だった。`target/wt` の worktree とビルドの出力が容量を使う。使い終えた worktree を消す。
- 共有のツール `target/ft-dump`、`target/hb-dump`、`target/bench-c` は、ツールを変えると古くなる。`tools/*/build.sh` と `bench/build-c.sh` で作りなおす。
- Golem への移行。切り替えの前後で Golem の出力を比べる。Golem と sofel は、どちらも HarfBuzz 15.1.0 と FreeType 2.15.0 を使う。GHC のランタイムのロケールの動作は、確かめていない（言語の推定に影響する）。
- PDF の移行では、[ADR 0022](adr/0022-subsetting.md) のサブセットを Golem の PDF ライターに渡す。[ADR 0068](adr/0068-vector-and-gpu-output.md) の PDF 出力は文字を輪郭で描く。Golem の横書きと縦書きの原稿で、改行・改ページ、グリフの位置、フォントの埋め込み、ToUnicode と ActualText によるテキスト抽出を切り替え前後で比べる。
