# ADR 0260: `sofel help` コマンドによる人間向けと AI 向けの構造化 JSON ヘルプ出力および引数なし起動時の案内

Status: accepted-pending

## 文脈

現状の統合バイナリ `sofel`（[crates/sofel-cli/src/bin/sofel.rs](../../crates/sofel-cli/src/bin/sofel.rs)）は、人間向けのプレーンテキストヘルプのみを出力する。
そのため、AI エージェントや自動化スクリプトがサブコマンド一覧、位置引数、オプション、および使用例を取得するには、非構造化テキストをパースする脆弱な処理が必要になる。

また、引数なし起動時および `sofel help` 実行時に出力される案内には、`--ai` による機械可読出力の存在が示されていない。
そこで本 ADR では、`sofel help [<SUBCOMMAND>...] [--human | --ai]` を明確化し、人間向けヘルプ末尾に `AI Help:` 節を設けて `--ai` の利用方法を案内する仕様を定める。

## 調査した事項

`.worktrees/proposal-adrs` のコードベースを調査し、以下の事実を確認した。

- [crates/sofel-cli/src/bin/sofel.rs](../../crates/sofel-cli/src/bin/sofel.rs#L17-L60) の `COMMANDS` 配列には、`info`、`hint`、`render`、`shape`、`paint`、`validate`、`subset` の 7 つのサブコマンドが定義されており、ネストしたサブコマンド階層は存在しない。
- [crates/sofel-cli/src/bin/sofel.rs](../../crates/sofel-cli/src/bin/sofel.rs#L89-L130) の `run` 関数は、引数なし（`[]`、L99-L102）および `help`、`-h`、`--help`（L103-L106）で `list(out)` を呼んで終了コード `0` を返し、`help <name>`（L107）で `detail(cmd, out)` を呼ぶ。余分な引数や不明コマンドに対しては `invalid`（L90-L97）により標準出力を空のまま標準エラー出力へメッセージを出し、終了コード `2` を返す。
- [crates/sofel-cli/Cargo.toml](../../crates/sofel-cli/Cargo.toml#L10-L56) には `clap` や `serde_json` への依存がなく、[[bin]] として `sofel`（暗黙の `src/bin/sofel.rs`）のほか個別バイナリ `sofel-validate`、`sofel-render`、`sofel-shape`、`sofel-paint`、`sofel-subset`、および `src/bin/sofel-woff.rs` が存在する。
- [crates/sofel-cli/src/json.rs](../../crates/sofel-cli/src/json.rs#L1-L43) に、外部依存なしで RFC 8259 準拠の文字列エスケープとオブジェクト生成を行う `json::string` および `json::object` が既に実装されている。
- [crates/sofel-cli/tests/unified_cmd.rs](../../crates/sofel-cli/tests/unified_cmd.rs#L19-L40) の `adr0071_i1_i2_help_forms_and_examples` は、`run(BIN, &[])` と `--help`、`-h`、`help` の標準出力が完全一致することを検証している。また、[crates/sofel-cli/tests/unified_cmd.rs](../../crates/sofel-cli/tests/unified_cmd.rs#L54-L66) の `adr0071_i4_unknown_command` は、`help renderer` および `help render extra` で終了コード `2`、標準出力が空、標準エラー出力にエラーが出ることを検証している。

## 実装すること

### 1. 独立した `help` サブコマンドの `--human` と `--ai` への対応

`sofel help [<SUBCOMMAND>...] [--human | --ai]` を受け付けるよう、`sofel` バイナリの `help` 引数解釈を拡張する。
`--human` と `--ai` は任意の位置に置けるが同時指定は排他エラーとし、どちらも指定しない場合は `--human` として扱う。

`sofel help` の実行ではフォントファイルの読み込みを行わない。
また、既存の `sofel --help` と `sofel -h`、および `sofel <SUBCOMMAND> --help` と `sofel <SUBCOMMAND> -h` のフラグは後方互換のため維持する。

### 2. 引数なし起動時の人間向けヘルプと `AI Help:` 案内

引数なし（`sofel`）で起動した場合、人間向けヘルプを標準出力へ出して終了コード `0` で終了し、出力末尾に `AI Help:` 節を設けて `sofel help [<SUBCOMMAND>...] --ai` の利用を案内する。
ルート `help`（引数なし、`sofel help`、`sofel help --human`）の人間向けヘルプには、サブコマンド一覧として各サブコマンド名と概要（既存の 7 コマンドと `help` 自身を含む全 8 コマンド）を含める。
なお、`sofel` にはネストしたサブコマンド階層が存在しないため、サブコマンド一覧を持つ親コマンドはルート `sofel` のみである。
`list(out)` がこのサブコマンド一覧と `AI Help:` 節を含むため、`sofel --help`、`-h`、`sofel help` でも同じ案内が出力され、`adr0071_i1_i2_help_forms_and_examples` の一致要件を満たす。

### 3. `--ai` 出力 JSON 形式と不明サブコマンドのエラー処理

`--ai` 指定時は、対象コマンド（ルート `sofel` または `help` を含む全 8 サブコマンドのいずれか）のメタデータから `HelpAiDocument` 構造体相当の単一 JSON オブジェクトを構築し、標準出力へ出力して終了コード `0` で終了する。
JSON には `schema_version`（`"1"`）、`command`、`path`、`about`、`usage`、`args`、`options`、`subcommands`、`examples` の全フィールドを含める。
ルート `sofel help --ai` の `subcommands` 配列には、`info`、`hint`、`render`、`shape`、`paint`、`validate`、`subset` に加えて `help` 自身を含む全 8 サブコマンドの `name` と `about` を含める。

JSON の直列化には `serde_json` を追加せず、既存の [crates/sofel-cli/src/json.rs](../../crates/sofel-cli/src/json.rs) に配列出力ヘルパーを追加してゼロ外部依存のまま実装する。

指定されたサブコマンドが存在しない場合や `sofel` の 1 階層を超える余分なサブコマンド引数が渡された場合は、標準出力を空のまま標準エラー出力へエラーメッセージを出力し、終了コード `2` で終了する。

## 実装しないこと

- 個別バイナリ（`sofel-render`、`sofel-shape`、`sofel-paint`、`sofel-validate`、`sofel-subset`、`sofel-woff`）への `help` サブコマンドや `--ai` フラグの導入（サブコマンド体系を持たないためスコープ外とする）。
- `help` 以外の通常サブコマンドへの `--ai` オプション追加（既存の `--json` 等は変更しない）。
- 外部配布用の独立した JSON Schema ファイルの生成。

## 型とデータ構造

[crates/sofel-cli/src/bin/sofel.rs](../../crates/sofel-cli/src/bin/sofel.rs) に定義するヘルプ仕様メタデータと JSON 出力表現を以下に示す。
`sofel-cli` は外部依存を持たないため、`json.rs` へ `array` 関数を追加して直列化する。

```rust
enum HelpFormat {
    Human,
    Ai,
}

struct HelpRequest<'a> {
    subcommands: Vec<&'a str>,
    format: HelpFormat,
}

struct HelpAiArg {
    name: &'static str,
    value_name: Option<&'static str>,
    required: bool,
    multiple: bool,
    help: Option<&'static str>,
    possible_values: &'static [&'static str],
}

struct HelpAiOption {
    long: Option<&'static str>,
    short: Option<&'static str>,
    value_name: Option<&'static str>,
    required: bool,
    takes_value: bool,
    help: Option<&'static str>,
    possible_values: &'static [&'static str],
    env: Option<&'static str>,
}

struct HelpAiSubcommand {
    name: &'static str,
    about: Option<&'static str>,
}

struct HelpAiDocument {
    schema_version: &'static str,
    command: &'static str,
    path: Vec<&'static str>,
    about: Option<&'static str>,
    usage: &'static str,
    args: Vec<HelpAiArg>,
    options: Vec<HelpAiOption>,
    subcommands: Vec<HelpAiSubcommand>,
    examples: Vec<&'static str>,
}
```

## CLI の呼び出しとヘルプ

呼び出し構文は `sofel help [<SUBCOMMAND>...] [--human | --ai]` とする。
主な実行例は以下のとおりである。

- `sofel`（引数なし: ルートの人間向けヘルプと `AI Help:` 案内）
- `sofel help` / `sofel help --human`（ルートの人間向けヘルプ）
- `sofel help --ai`（ルートの構造化 JSON ヘルプ）
- `sofel help render --ai`（`render` サブコマンドの構造化 JSON ヘルプ）

引数なし起動時および `sofel help` の末尾に含める `AI Help:` 節の出力イメージを以下に示す。

```text
usage: sofel COMMAND [OPTIONS]

  info       Inspect font licenses and OpenType features
  hint       Inspect an auto-hinted glyph slot
  render     Render a glyph or a line of text to an image
  shape      Inspect glyph IDs and positions
  paint      Inspect a color glyph's paint commands
  validate   Check a font for errors
  subset     Create a font containing selected characters
  help       Show human-readable or AI-structured help

Example: sofel render --ppem 48 --text "office & affix" font.ttf > sample.pgm
Use 'sofel help COMMAND' for options and examples.

AI Help:
  sofel help [<SUBCOMMAND>...] --ai    Output structured JSON help for AI agents
```

`sofel help render --ai` の標準出力 JSON イメージを以下に示す。

```json
{
  "schema_version": "1",
  "command": "render",
  "path": ["sofel", "render"],
  "about": "Render a glyph or a line of text to an image",
  "usage": "sofel render [OPTIONS] FONT_FILE",
  "args": [
    {
      "name": "FONT_FILE",
      "value_name": "FONT_FILE",
      "required": true,
      "multiple": false,
      "help": "Input font file",
      "possible_values": []
    }
  ],
  "options": [
    {
      "long": "ppem",
      "short": null,
      "value_name": "N",
      "required": false,
      "takes_value": true,
      "help": "Pixels per em",
      "possible_values": [],
      "env": null
    }
  ],
  "subcommands": [],
  "examples": [
    "sofel render --ppem 48 --text \"office & affix\" font.ttf > sample.pgm"
  ]
}
```

## 不変条件

- `I1`: `sofel help` は `--human` と `--ai` の同時指定を排他エラー（標準出力は空、標準エラー出力へエラー、終了コード `2`）として拒否し、どちらも指定しない場合は `--human` 指定時と同一の人間向けヘルプを標準出力へ出力して終了コード `0` で終了する。
- `I2`: `sofel help [<SUBCOMMAND>...] --ai` は、ルートまたは存在するサブコマンドに対して `schema_version`、`command`、`path`、`about`、`usage`、`args`、`options`、`subcommands`、`examples` を含む単一の有効な JSON オブジェクトのみを標準出力へ出力して終了コード `0` で終了する。
  ルートまたはサブコマンドを持つ親コマンドにおいて、`subcommands` 配列には `help` 自身を含む配下の全サブコマンド（各サブコマンドの `name` と `about`）を含める。
- `I3`: `sofel help <SUBCOMMAND>...` に存在しないサブコマンド名または余分な位置引数が含まれる場合、`--human` と `--ai` のいずれを指定しても標準出力を空とし、標準エラー出力へエラーを出して終了コード `2` で終了する。
- `I4`: ルート `help`（引数なしの `sofel`、`sofel help`、`sofel help --human`）およびサブコマンドを持つ親コマンドの人間向けヘルプ出力は、各サブコマンド名と概要からなるサブコマンド一覧（`help` 自身を含む）と末尾の `AI Help:` 案内を標準出力へ出し、終了コード `0` で終了する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `sofel`（引数なし） | サブコマンド一覧と末尾の `AI Help:` 節を含むルートの人間向けヘルプを標準出力へ出し、終了コード `0` | `I4` |
| `sofel help`（フラグなし） | `sofel help --human` と同一の人間向けヘルプを標準出力へ出し、終了コード `0` | `I1` |
| `sofel help --human --ai` | 排他エラーとなり、標準出力は空、標準エラー出力へエラー、終了コード `2` | `I1` |
| `sofel help --ai` | `path: ["sofel"]` かつ `subcommands` に `help` 自身を含む全 8 コマンドを含む有効な JSON を出力し、終了コード `0` | `I2` |
| `sofel help render --ai` | `path: ["sofel", "render"]` かつ `args`、`options`、`examples` を含む有効な JSON を出力し、終了コード `0` | `I2` |
| `sofel help unknown --ai` | 標準出力は空、標準エラー出力へエラーを出力し、終了コード `2` | `I3` |
| `sofel help render extra --ai` | 2 段目が存在しないため標準出力は空、標準エラー出力へエラーを出力し、終了コード `2` | `I3` |

## 受けいれ条件

- `A1`: `cargo test -p sofel-cli` で、`sofel` 引数なし起動の `AI Help:` 案内、`sofel help` の `--human` 既定動作、`--human --ai` 排他、`--ai` 構造化 JSON 出力、全サブコマンド解決、不明サブコマンド時の終了コード `2` を検証する結合テストがすべてパスする。
- `A2`: 既存の `adr0071_i1_i2_help_forms_and_examples` および `adr0071_i4_unknown_command` を含む `sofel-cli` の全テストが回帰なくパスする。

## テスト設計

- `adr0260_i1_help_defaults_to_human_and_rejects_conflicting_flags`: `sofel help` と `sofel help --human` の出力一致、`sofel help render` と `sofel help render --human` の出力一致、および `sofel help --human --ai` が終了コード `2` で標準出力空になることを検証する。
- `adr0260_i2_help_ai_outputs_valid_json_for_root_and_subcommands`: `sofel help --ai` および `help` を含む全 8 サブコマンドの `sofel help <cmd> --ai` の標準出力を JSON として検証し、`schema_version == "1"`、`command`、`path`、`about`、`usage`、`args`、`options`、`subcommands`、`examples` がすべて含まれることを確認する。
- `adr0260_i3_help_unknown_or_extra_subcommand_fails_with_nonzero_exit`: `sofel help unknown --ai` と `sofel help render extra --ai` が終了コード `2`、標準出力空、標準エラー出力非空になることを検証する。
- `adr0260_i4_no_args_prints_human_help_with_ai_guidance`: 引数なしの `sofel` 起動が終了コード `0` で人間向けヘルプを返し、サブコマンド一覧（`help` を含む全 8 コマンド）、`AI Help:` 節、および `sofel help [<SUBCOMMAND>...] --ai` の案内を含むことを検証する。

## トレードオフ

`serde_json` を `sofel-cli` の依存に追加する案は JSON 構築が簡潔になる一方、最小依存で維持されているワークスペース構成へ外部クレートを増やす。
既存の [crates/sofel-cli/src/json.rs](../../crates/sofel-cli/src/json.rs) に配列ヘルパーを足す方式は、追加依存なしで同等の RFC 8259 準拠 JSON を出力できる。

また、各サブコマンドの `args` と `options` を `COMMANDS` 周辺の静的メタデータとして管理する方式は、各サブコマンドの `HELP` 文字列を変更した際の追従が必要になるが、テストで全サブコマンドのヘルプ出力とメタデータの整合性を検証できる。

## 参考文献

- [voxid ADR 0055](https://github.com/tett23/voxid/blob/main/docs/adr/0055-cli-help-human-and-ai-json.md): `voxid help` コマンドによる人間向けと AI 向けの構造化 JSON ヘルプ出力
