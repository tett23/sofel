# ADR 0232: 検証の診断を、種類の名前を先にした決まった順に並べる

Status: accepted-pending

## 文脈

持ち主は、2026-12-14 に、検証器の Warning の順が決定的かを尋ね、決定的でなければ常に同じ順を保つよう求めた。
さらに、順は Golem と同じようにしたいとし、並べ直しで検証が遅くなりすぎるときは別の ADR で扱うとした。

Golem の診断の順は、[golem-syntax ADR 0003](https://github.com/tett23/golem/blob/main/docs/golem-syntax/adr/0003-diagnostic-order.md) が決める。
キーは、notice か、コード、ファイル、開始位置、終了位置、メッセージ、残りの欄の順である。
エラーと警告は区別せずに混ぜて並べ、重大度をキーに入れない。
コードを先にするのは、大量の診断を流し読みするときに行頭のコードで種類を見分けられ、同じ原因の誤りを続けて読み、続けて直せるからである。

この ADR の用語を次のように定める。

- 「検証器」は `sofel_read::validate::sfnt` と、それを呼ぶ `sofel_read::validate::sfnt_with_layout_damage` を指す。
- 「検証の結果」は、`sofel_font::validate_unwrapped` が返す `FileValidation` を指す。`sofel_validate::validate` と `sofel-validate` と C ABI の `sofel_validate` は、これを使う。
- 「種類の名前」は、`Kind` の名前の文字列（`coverage_not_sorted` など。`--json` の `kind`）を指す。
- 「フォントの番号」は、`FontDiagnostic::font` の値（集合の何番めのフォントか。単独のフォントでは無し）を指す。

## 調査した事項

### 今の順

検証器の `sfnt_inner` は、目録を調べた後、head、bhed、maxp、AAT の表、hhea と hmtx の組、cmap、OS/2、name、post、VORG、CFF と、決まった順に表を一つずつ調べ、見つけた診断をそのつど `report` に渡す（[validate.rs#L127-L200](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-read/src/validate.rs#L127-L200)）。
表の中も、オフセットや番号の順にたどる。
`crates/sofel-read/src` には、`HashMap`、`HashSet`、`rayon`、`par_iter`、`thread::spawn` を使う箇所が無い（`rg -n "HashMap|HashSet|rayon|par_iter|thread::spawn" crates/sofel-read/src` の当たりは無い）。

したがって、今の順は決定的である。
ただし、順は表を調べる順で決まり、それを決めた ADR も、固定するテストも無い。
検査の順を変える、表の検査を並列にする、反復の順の決まらない集合で診断を集めると、順は黙って変わる。

### 順を出す箇所

`sofel_font::validate_unwrapped` は、フォントごとに検証器を呼び、`FileValidation::diagnostics` に `FontDiagnostic`（フォントの番号と `Diagnostic`）を集める。
`Diagnostic` は、表のタグ、表の先頭からのオフセット、重大度、`Kind` を持つ（[diag.rs#L17-L26](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-read/src/diag.rs#L17-L26)）。

`sofel-validate` は、引数のファイルを一つずつ検証し、ファイルごとに診断の行と、レイアウトの損傷の要約の行を出す（[validate.rs#L61-L160](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-cli/src/validate.rs#L61-L160)）。
要約の行は、フォントの番号で診断の行と交互に並ぶ。
人が読む形式の行は `パス#フォントの番号: タグ+オフセット: 重大度: メッセージ` である。
C ABI の `sofel_validate` は、`sofel-validate` の行と同じ問題を `report` に一つずつ渡す（`crates/sofel-capi/include/sofel.h`）。

## 実装すること

### 並び順

検証の結果の `diagnostics` を、返す前に次のキーの順で並べる。

1. 種類の名前
2. フォントの番号（無しを先に、その後は小さい順）
3. 表のタグ（4 バイトの値の順）
4. オフセット
5. メッセージ（`Kind` の `Display` の文字列）
6. 残りの欄（`Kind` の `Debug` の文字列。全順序にするための実装の詳細）

- [golem-syntax ADR 0003](https://github.com/tett23/golem/blob/main/docs/golem-syntax/adr/0003-diagnostic-order.md) と同じく、`Error` と `Warning` は区別せず、種類の名前の順で混ぜて並べる。重大度はキーに入れない。
- Golem の「ファイル」と「開始位置」に当たるのは、フォントの番号、表のタグ、オフセットである。sofel の診断には終了位置が無いので、そのキーは置かない。
- Golem の notice に当たる重大度は sofel に無いので、そのキーは置かない。
- 並べ直しは、診断を集め終えてから一度だけ行う。検証器が診断を見つける順（表を調べる順）には頼らない。したがって、検証器の中で検査の順を変えたり、表の検査を並列にしたりしても、検証の結果の順は変わらない。
- 検証器 `sofel_read::validate::sfnt` が `report` に渡す順は、この ADR では決めない。並べた順が要る呼び出し側は、検証の結果を使う。

### sofel-validate

- `sofel-validate` は、引数のすべてのファイルの診断を集めてから、種類の名前、引数でのファイルの順、フォントの番号、表のタグ、オフセット、メッセージ、残りの欄の順で並べて出す。Golem と同じく、ファイルより種類の名前を先にする。
- レイアウトの損傷の要約の行は、すべての診断の行の後に、引数でのファイルの順、フォントの番号の順で出す。集合の全体の要約は、そのファイルの要約の最後に出す。
- 人が読む形式と `--json` の形式は、同じ順で出す。
- 終了コードと、標準エラー出力に書く読めないファイルの知らせは変えない。

### C ABI

`sofel_validate` は、検証の結果の並べた順で `report` を呼ぶ。
`sofel.h` の説明に、その順をこの ADR とともに書く。

### 仕様書

`docs/specifications/fonts.md` の検証器の記述と、`docs/specifications/interfaces.md` の `sofel-validate` と `sofel_validate` の記述に、並び順をこの ADR へのリンクとともに書く。

## 実装しないこと

- 並べ直しで検証が遅くなる場合の対策。遅すぎれば、持ち主の方針のとおり別の ADR で扱う。
- 検証器 `sofel_read::validate::sfnt` の `report` の順を決めること。
- 診断の行の形（人が読む形式と JSON の欄）を変えること。並ぶ順だけを変える。
- 描画、シェーピング、サブセット化の出力の決定性。

## 不変条件

- I1: 検証の結果の `diagnostics` は、上のキーの順に並ぶ。
- I2: 同じ入力の検証の結果は、実行ごとに等しい。
- I3: 検証の結果の順は、検証器が診断を見つける順に依らない。
- I4: `sofel-validate` の出力の診断の行は、すべてのファイルにわたって上の `sofel-validate` のキーの順に並び、要約の行はその後に並ぶ。
- I5: C ABI の `sofel_validate` が `report` に渡す順は、検証の結果の順と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 種類の名前の違う二つの診断を持つフォント | 名前の小さいほうが先。重大度に依らない | I1 |
| 同じ種類の診断を二つの表に持つフォント | 表のタグの小さいほうが先 | I1 |
| 同じ種類と表で、オフセットの違う診断 | オフセットの小さいほうが先 | I1 |
| 二つのフォントの集合で、同じ種類の診断 | フォントの番号の小さいほうが先 | I1 |
| `crates/sofel-read/tests/fuzz-inputs/*.bin` の各ファイル | 二回の結果が等しく、コミットした期待のファイルと等しい | I1, I2 |
| 集めた診断を逆の順にしてから並べ直したもの | 並べ直す前の結果と等しい | I3 |
| 二つのファイルを渡した `sofel-validate` | 種類の名前が先、その中でファイルの順。要約は最後 | I4 |
| C ABI の `sofel_validate` | `report` の順が検証の結果と等しい | I5 |

## 受けいれ条件

- A1: I1 から I5 のテストが通る。
- A2: `target/testdata` のフォントのうち診断の多い 5 個で、`sofel-validate` の実行時間を実装の前と後で比べ、結果を実装のプルリクエストに書く。遅すぎるかは持ち主が判断し、遅すぎれば別の ADR を書く。

## テスト設計

- `crates/sofel-font/tests/adr0232.rs` に、次のテストを足す。
  - 組み立てたフォントで並び順を確かめる `adr0232_i1_diagnostics_are_sorted_by_kind_name_first`
  - fuzz の入力の結果と期待のファイル（`crates/sofel-font/tests/adr0232-expected.txt`）を比べる `adr0232_i1_i2_fuzz_inputs_match_expected`
  - 並べ直しが入力の順に依らないことを確かめる `adr0232_i3_order_ignores_discovery_order`
- `crates/sofel-cli/tests/` に、二つのファイルを渡して行の順を確かめる `adr0232_i4_validate_cli_orders_across_files` を足す。
- `crates/sofel-capi/tests/` に、`report` の順を確かめる `adr0232_i5_capi_report_order` を足す。
- 期待のファイルは、リポジトリに既存の書き直しの決まりがあればそれで、無ければ環境変数 `SOFEL_BLESS=1` で書き直せるようにする。
- 実装の前に、I1 と I4 のテストが落ちることを確かめる。I2 は今の実装でも通る。

## トレードオフ

並べ直しは、診断の数を n として O(n log n) の時間を足し、`sofel-validate` はすべてのファイルを検証し終えるまで何も出さなくなる。
代わりに、検証器の検査の順を変えても、並列にしても出力の順は変わらず、Golem と同じ読み方で診断を読める。

表を調べる順を保つ案は、出力が早く始まる。
しかし、検査の順を変えるたびに出力が変わり、Golem と読み方がそろわないので採らない。

## 参考文献

- [golem-syntax ADR 0003: diagnostics をコードの順を先にして並べる](https://github.com/tett23/golem/blob/main/docs/golem-syntax/adr/0003-diagnostic-order.md)
- [crates/sofel-read/src/validate.rs](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-read/src/validate.rs)
- [crates/sofel-cli/src/validate.rs](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-cli/src/validate.rs)
