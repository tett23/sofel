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
