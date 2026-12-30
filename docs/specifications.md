# sofel の仕様

実装済みの振る舞いを、採択したADRに従って機能別にまとめる。
決定の経緯は各ADRに、未実装の項目は[ロードマップ](roadmap.md)に、計測結果は[ベンチマーク](benchmarks/)に記録する。
呼び出し例はAPIの手引き（[日本語](api.md) / [English](api.en.md)）を参照する。

## 目的

HarfBuzzのシェーピングと、FreeTypeのグリフの読み込み、ヒンティング、ラスタライズを、1つのRustの実装で提供する（[ADR 0001](adr/0001-project-goal-and-scope.md)）。
品質の優先順位は、高速性を最優先とし、正しさの基準はHarfBuzzとFreeTypeの出力とする。

## 範囲

対象とする機能と対象としない機能は、[ADR 0001](adr/0001-project-goal-and-scope.md) の「対象とする範囲」と「実装しないこと」のとおり。
要点は次のとおり。

- 形式：sfnt（TrueType、OpenType/CFF、CFF2、コレクション、dfont）、WOFF、WOFF2、Type1（Multiple Mastersを含む）、CID、Type42、PFR、BDF、PCF、FNT、FONの読み込み。gzip、LZW、bzip2で包んだフォントの展開。AppleのHVFは扱わない。sfnt以外の形式も、sfntと同じ形（文字からグリフへの対応、メトリクス、輪郭またはビットマップ）で扱う。
- 表の検証器：各表と各形式の構造の誤りを、場所と理由つきで報告する。読み取りを足すときは、同じものの検証器も足す。
- シェーピング：HarfBuzzのOTシェーパーと同じ処理と、AATのシェーピング。Graphiteとプラットフォームのシェーパーは扱わない。
- 輪郭：glyf、CFF、CFF2、VARC、Type1とCIDのcharstring、PFR。可変フォントとMultiple Mastersの補間を含む。
- ヒンティング：TrueTypeバイトコード（FreeTypeのv35とv40）、CFF、Type1、CID、自動ヒンタ。
- ラスタライズ：アンチエイリアス、モノクロ、LCD向けのサブピクセル、SDF。
- カラーグリフと絵文字：COLRv0、COLRv1、埋め込みビットマップ（EBDT、CBDT、sbix）、SVGのグリフ。
- フォントの書き出し：sfntの書き出し、サブセット化、可変フォントの固定と、単一フェイスのsfntからWOFF・WOFF2への変換（[ADR 0070](adr/0070-webfont-encoding.md)）。
- 出力：SVGとPDFへの書き出し、GPUでの描画のためのデータとシェーダー（Slugの方式）、8ビットグレースケールおよびRGBAの静的PNGの書き出し（[ADR 0159](adr/0159-add-grayscale-and-rgba-png-encoder.md)）。GPUの装置とAPIは扱わない。
- 行分割、双方向テキスト、フォントの選択は扱わない。
- C言語のAPIは、sofel独自のABI（`sofel-capi`）として持つ（[ADR 0015](adr/0015-c-abi.md)）。HarfBuzzやFreeTypeと互換のABI（`hb_*`、`FT_*`）は扱わず、互換の層も作らない（[ADR 0113](adr/0113-no-harfbuzz-freetype-compat-layer.md)）。

## 機能別の仕様

| 機能 | 記載内容 |
| --- | --- |
| [フォント、テーブル、可変軸](specifications/fonts.md) | 形式別の読み込み、検証、フォント情報、メトリクスと可変軸、WOFF・WOFF2の読み書き |
| [文字の性質とシェーピング](specifications/shaping.md) | Unicode、言語とスクリプト、OpenTypeとAATの置換および位置調整 |
| [輪郭と描画](specifications/rendering.md) | 輪郭とヒンティング、カラーグリフ、ベクトル出力、ラスタライズ |
| [サブセット化と直列化](specifications/subsetting.md) | グリフの閉包と再番号付け、テーブルの出力、可変フォントのインスタンス化 |
| [コマンドとC ABI](specifications/interfaces.md) | CLIの入出力と終了コード、公開C APIの約束 |
| [構成と共通の契約](specifications/architecture.md) | クレートの依存、座標と固定小数点、Wasm、ライセンス |
| [適合テストと性能計測](specifications/verification.md) | 参照実装との照合範囲、再現手順、CIとフォントギャラリー |

## 破棄した設計

- [ADR 0258](adr/0258-flat-hint-ir-and-zero-alloc-autofit.md)（TrueType バイトコードのフラット IR 化と `autofit` のゼロ確保化）：試作実装を無負荷環境でベースラインと実測比較したところ、`autohint 16px` は全 9 フォントで 1% から 4% の短縮にとどまり受けいれ基準（変更前比 `<= 0.85`、FreeType 比 `<= 0.75x`）に届かず、`native hint 16px` も `normal` が 0% から 6% 短縮にとどまる一方で `Comfortaa-Regular-new` の `first load` が 44.2µs から 78.4µs へ約 1.8 倍に悪化したため破棄した。

### 試して効かなかった速さの工夫

sofel を FreeType と HarfBuzz の 2 倍の速さにする試行（[Claude 側の考察](research/2026-12-30-hb-ft-2x-trials.md)、[Codex 側の試行記録](research/2026-12-30-hb-ft-2x/README.md)）のうち、次の案は実装して測った後に破棄した。
どれも出力は変えない案であり、破棄した理由は速さの悪化、改善なし、または API の決まりにある。

#### Claude 側の試行（`poc/hb-ft-2x`）

- [ADR 0411](adr/0411-skip-uniform-blocks-in-color-layer-blend.md)（色の層の合成で、全部 0 か全部 255 の 16 画素の区画を飛ばす）：COLRv0 の 6 項目の幾何平均で、サイクルが 1.022 倍、命令数が 1.023 倍に増えたため破棄した。
- [ADR 0412](adr/0412-shortcut-axis-moves-and-if-else-skips.md)（TrueType 命令の軸に沿う移動と `IF`/`ELSE` の読み飛ばしの近道）：Comfortaa のサイクルが 1.05 倍と 1.06 倍に増え、CPU の命令数は 0.99 倍にしかならなかったため破棄した。
- [ADR 0413](adr/0413-rework-autohint-segment-comparison-and-walk.md)（自動ヒントの区間の比較をまとめ、点の走査で次の番号を読まない）：比較はコンパイラが値を 1 個ずつ読んで組み立てる命令に展開して `link_segments` の標本が増え、走査はサイクルが 0.997 倍で差が無かったため破棄した。
- [ADR 0414](adr/0414-read-cff-operands-without-branches.md)（CFF の被演算子を分岐なしで、またはウィンドウでまとめて読む）：輪郭ではサイクルが、サブセットでは命令数が増えたため破棄した。1 バイトの数を 8 個まとめて読む形だけは、速くなった箱の計算に残した。
- [ADR 0415](adr/0415-replay-parsed-subroutine-effects.md)（一度読んだ CFF のサブルーチンを実行せず、効果だけを当てる）：SourceHanSans の準備とサブセットで命令数が 1.03〜1.05 倍になったため破棄した。
- [ADR 0416](adr/0416-pack-first-sids-into-charset-index.md)（charset の索引に範囲の先頭の SID も詰める）：`cid` は速くなったが、[ADR 0025](adr/0025-cff-charset-index.md) が決めた配列の中身を変えるため取り消した。代わりにインライン化で FreeType 比を 0.59 から 0.49 に下げたが、[統合試行計測](audits/2026-12-30-hb-ft-2x-trials.md)（`poc/hb-ft-2x`）では 0.54 となり 0.50 を超えたため採用を見送った。
- [ADR 0417](adr/0417-cache-contextual-rules-by-neighboring-glyphs.md)（前後のグリフの組で、文脈の規則が掛かりうるかを覚える）：幾何平均は 0.955 倍になったが、Gulzar の単語の列で命令数が 1.58 倍、HarfBuzz 比が 1.03 から 1.63 に悪化したため破棄した。

#### Codex 側の試行（`docs/research/2026-12-30-hb-ft-2x/`）

| ADR | 試した内容 | 破棄した理由（`README.md` の計測結果） |
| --- | --- | --- |
| [ADR 0263](adr/0263-experiment-string-color-scratch.md) | 混在文字列の `ColorScratch` 再利用 | 命令数の削減が 0.5% 未満で、HB+FT と出力の集計が異なった |
| [ADR 0267](adr/0267-experiment-shaping-category-ccc-lookup.md) | シェーピング用カテゴリと結合クラスの組表 | 29 項目の幾何平均が 0.9987 で、実行ファイルが 33,040 B 増えた |
| [ADR 0269](adr/0269-experiment-forward-gsub-backward-skip-links.md) | 前向き GSUB の後方走査で無視対象を飛ばす | 22 項目の幾何平均が 1.182（Devanagari 1.513）に悪化した |
| [ADR 0271](adr/0271-experiment-simple-glyf-bulk-decode.md) | 単純 glyf のロード時一括復号 | 1,000 字と 10,000 字でサイクル数比が 1.140 と 1.092 に悪化した |
| [ADR 0275](adr/0275-experiment-gsub-context-subtable-candidates.md) | eager GSUB の文脈サブテーブル候補 | Gulzar の命令数比が 1.001 で改善が認められなかった |
| [ADR 0276](adr/0276-experiment-raster-single-crossing.md) | 単一セル境界を横切る斜辺のラスタライズ | 長い文字列でサイクル数が減らなかった |
| [ADR 0277](adr/0277-experiment-lazy-gsub-context-candidates.md) | lazy GSUB の文脈サブテーブル候補 | Gulzar の命令数が 15.6% と 17.5% 増え、6 項目の幾何平均が 1.077 だった |
| [ADR 0278](adr/0278-experiment-string-render-workspace-reuse.md) | 文字列描画の作業領域再利用 | 100 字の対照比が 0.992 で、2 倍速対策としての効果がなかった |
| [ADR 0279](adr/0279-experiment-subset-lazy-glyf-trimming.md) | サブセットの glyf 遅延トリミング | Mplus1p の大規模サブセットで 20% 以上悪化した |
| [ADR 0280](adr/0280-experiment-raster-batched-segment-walk.md) | 直接ラスタの複数線分 SIMD 走査 | 個別描画 37 項目の幾何平均でサイクル数が 7.5% 増え、FT 比 0.50 以下が 14→9/31 に減った |
| [ADR 0282](adr/0282-experiment-streaming-glyf-simd-decode.md) | glyf 座標の固定長バッチ SIMD 復号 | 個別比較 92 項目でサイクル数比が 1.044〜1.131 に悪化し、FT 比 0.50 以下が減った |
| [ADR 0285](adr/0285-experiment-pairglyph-digest-record-walk.md) | GPOS PairGlyphs の連続走査 | 100 字のサイクル数が 7.1% 増えた |
| [ADR 0286](adr/0286-experiment-heldout-pgo.md) | 訓練と未学習を分けた PGO | 全体の対照比が 1.053 で、FT 比 0.50 以下が 2→1 に減った |
| [ADR 0296](adr/0296-experiment-raster-visible-vector-sweep.md) | NEON sweep の右余白除外 | 100 字の自前サイクル中央値が 12.3% 増えた |
| [ADR 0297](adr/0297-experiment-combined-render-pgo.md) | 文字列組合せ版への個別由来 PGO 適用 | 100 字のサイクル数が 6.6% 増えた |
| [ADR 0302](adr/0302-experiment-raster-single-axis-walk.md) | 単一方向セル境界に特化したラスタ | 100 字でサイクル数が 7.0%、命令数が 6.2% 増えた |
| [ADR 0306](adr/0306-experiment-bulk-coverage-words.md) | Coverage narrow の一括直列化 | サイクル数が 1.4% 増え、HB 比 0.50 以下は増えなかった |
| [ADR 0307](adr/0307-experiment-raster-adjacent-cell-merge.md) | X 移動時の隣接差分セル更新統合 | 全サイズで命令数が 4〜5% 増え、1,000 字と 10,000 字で悪化した |
| [ADR 0313](adr/0313-experiment-raster-placement-scale.md) | 直接ラスタの配置倍率 1/4 特化 | 10,000 字で HB+FT 比が 0.596→0.605 に悪化した |
| [ADR 0316](adr/0316-experiment-raster-delta-guard-cell.md) | 差分配列の折り返し末尾セル化 | 100 字で悪化し、10,000 字の HB+FT 比も 0.587 から動かなかった |
| [ADR 0321](adr/0321-experiment-simple-glyf-validated-flags.md) | 単純 glyf の検証済み展開 flags 受け渡し | warm の対 HB+FT 比が 100 字と 1,000 字で悪化し、命令数が全サイズで増えた |
| [ADR 0323](adr/0323-experiment-truetype-published-call-frames.md) | 公開済み TrueType 関数 CALL/LOOPCALL frame 再利用 | warm 1.0019、cold 1.0293、first load 1.0371 で改善しなかった |
| [ADR 0324](adr/0324-experiment-shape-plan-feature-sort-in-place.md) | ShapePlan feature の作業配列内ソートと統合 | 自前サイクル数が 1.6% 増えた |
| [ADR 0326](adr/0326-experiment-raster-small-divisor-reciprocal.md) | 直接ラスタの小除数逆数の表引き | 100、1,000、10,000 字のサイクル数が 7.5%、3.6%、1.6% 増えた |
| [ADR 0334](adr/0334-experiment-glyf-both-short-point-decode.md) | 両軸 1 バイト glyf 差分の専用経路 | warm 1.0222、cold 1.0047、first load 1.0027 で改善しなかった |
| [ADR 0338](adr/0338-experiment-direct-raster-walk-outlining.md) | 直接ラスタ 4 方向 DDA の `#[inline(never)]` | 同一プロファイル再計測でサイクル数が 4.1〜6.8% 増えた |
| [ADR 0340](adr/0340-experiment-gvar-ft-integer-delta-product.md) | FT 互換 gvar 整数 delta の直接乗算 | 4 条件すべてでサイクル数比が 1.004〜1.019 で、命令数も増えた |
| [ADR 0342](adr/0342-experiment-cff-index-fixed-width-offset-read.md) | CFF INDEX offset のデータ幅別直読み | 同一 fat LTO 再計測で 0.987（HB 比 0.494→0.495）と有意な改善がなかった |
| [ADR 0343](adr/0343-experiment-truetype-published-body-index.md) | 公開済み FDEF/IDEF の密度別番号引き | warm 0.9939 に対し cold 1.0292、Comfortaa 1.1131 へ後退した |
| [ADR 0344](adr/0344-experiment-gvar-tuple-header-validation.md) | gvar tuple header 検証ループ短縮 | 同一 fat LTO 再計測でサイクル数比が 1.001292 だった |
| [ADR 0361](adr/0361-experiment-native-operand-stack-fixed-slots.md) | Native TrueType VM operand stack の局所 top 化 | warm 1.0077、cold 1.0437、first load 1.0677 に悪化した |
| [ADR 0368](adr/0368-experiment-native-codegen.md) | `-C target-cpu=native` ビルド（元番号 0262） | 個別比較の幾何平均が 1.0065 で、文字列計測も揺れと画素差があった |

#### 統合後の試行（`origin/main` `866e33f5`、fat LTO、`SOFEL_PAIRED_MS=250`）

- [ADR 0366](adr/0366-experiment-native-hinted-slot-retention.md)（試作 `trial/adr0366`、`bbf04bd1`: 1024 スロット固定、`glyph % 1024`、衝突時破棄、`Outlines` へ 16 バイト直接追加で完成したネイティブ TrueType スロットを保持）：`native hint 16px normal` は Comfortaa で FreeType 比 0.979x→0.004x、RobotoFlex で 0.665x→0.090x、NotoNastaliqUrdu で 0.549x→0.145x、SourceSerif で 0.614x→0.271x、Roboto で 0.601x→0.541x へ短縮し、`first load` は 0.978x〜1.027x、`outlines new` は 0.987x〜1.009x にとどまった。しかし、`glyph % 1024` の衝突時破棄により同一 `Outlines` 上で `normal` の後に実行した `native hint 16px light` 全 5 書体が 100% 衝突して 1.10x〜1.13x に悪化（RobotoFlex 0.669x→0.754x、Comfortaa 0.927x、Roboto 0.609x→0.687x、NotoNastaliqUrdu 0.547x→0.615x、SourceSerif 0.623x→0.683x）し、`Outlines` へフィールドを直接追加したことで非ヒントの `load 12px / 24px` も 1.017x〜1.039x に悪化したため却下した。後継のキー混成ハッシュと衝突時上書きの設計は [ADR 0422](adr/0422-retain-keyed-native-hinted-glyph-slots.md) に記録する。
