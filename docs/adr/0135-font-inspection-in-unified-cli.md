# ADR 0135: フォント検査を sofel info で提供する

Status: accepted-pending

## 文脈

[root ADR 0134](0134-inspect-font-licenses-and-layout-features.md) は、フォントに記録されたライセンス情報と OpenType 機能を CLI から検査する方法を定めた。
フォント検査の入口は、用途の近い `sofel validate` や `sofel shape` と同じ `sofel` コマンドに置く。

## 調査した事項

`crates/sofel-cli/src/bin/sofel.rs` は、操作一覧と詳細ヘルプを同じ操作の定義から生成し、最初の引数で操作を選ぶ。
各操作は、残りの引数と標準出力および標準エラーの出力先を受け取る。[root ADR 0071](0071-unified-sofel-cli.md)

## 実装すること

[root ADR 0134](0134-inspect-font-licenses-and-layout-features.md) の「CLI」節の起動方法を `sofel info [--json] [--face-index N] FONT_FILE` に変更する。
統一 CLI の操作一覧に `info` を追加し、既存のヘルプの仕組みで使い方と `sofel info --json font.ttc` の使用例を示す。
[root ADR 0134](0134-inspect-font-licenses-and-layout-features.md) のテキストと JSON の出力は、このサブコマンドから取得する。

## 実装しないこと

フォント検査は統一 CLI のサブコマンドとして提供し、専用の実行ファイルは追加しない。

## 不変条件

- I1: 操作一覧に `info` が含まれ、詳細ヘルプの各呼び方は、`sofel info` の使用法と JSON の使用例を標準出力に同じバイト列で書き、標準エラーは空で終了コードは 0 になる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `sofel help` | 操作一覧に `info` がある | I1 |
| `sofel help info`、`sofel info -h`、`sofel info --help` | 同じ使用法と JSON の使用例を出す | I1 |

## 受けいれ条件

- A1: `sofel info --json` の出力をパースした値は、同じファイルとフェイス番号を指定した Rust API の結果と全フィールドで一致する。

## テスト設計

- I1: 統一 CLI の実行ファイルを起動し、操作一覧と三つの詳細ヘルプを確認する。
- A1: [root ADR 0134](0134-inspect-font-licenses-and-layout-features.md) A2 の JSON 照合テストで `sofel` の実行ファイルに `info` とオプションを渡す。同じ照合テストで両方の ADR の受けいれ条件を確かめる。

## トレードオフ

利用者はインストール済みの `sofel` から、構造の検証とフォント情報の表示を選べる。
フォント情報だけを使う利用者も `sofel` をインストールする。

## 参考文献

- [root ADR 0071](0071-unified-sofel-cli.md)
- [root ADR 0134](0134-inspect-font-licenses-and-layout-features.md)
