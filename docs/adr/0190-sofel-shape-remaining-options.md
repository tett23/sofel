# ADR 0190: sofel-shape で、hb-shape の残りのオプションを受け付ける

Status: accepted-pending

## 文脈

[ADR 0020](0020-shaping-foundation.md) は、`sofel-shape` を `hb-shape` と同じオプションと出力にすると決めた（`0020:156-163`）。
同じ ADR は、解釈しないオプションを使い方の誤りとして終了コード 2 で終えるとした（`0020:162`）。
今の `sofel-shape` は、次の 13 個の `hb-shape` のオプションを、終了コード 2 で拒む（`crates/sofel-cli/src/shape.rs:436-448`）。

`--ft-load-flags`、`--sub-font`、`--font-file`、`--list-shapers`、`--list-font-funcs`、`--list-face-loaders`、`-n`（`--num-iterations`）、`-o`（`--output-file`）、`-V`（`--trace`）、`--verbose`、`--justify-to`、`--batch`、`--version`

このうち `--justify-to` と `-V` は、[ADR 0020](0020-shaping-foundation.md) が `hb_shape_justify` と `hb_buffer_set_message_func` を実装しないと決めた（`0020:238`）ことによる。
ほかの 11 個を外す理由は、どの ADR にも書かれていない。
`sofel-subset` は、同じ種類のオプション（`--font-file`、`-o`、`-n`、`--batch`、`--version`、`--list-face-loaders`）をすでに受け付けている（[ADR 0022](0022-subsetting.md)、`crates/sofel-cli/src/subset.rs:332-392`、`:508-515`、`:1323-1358`、`:1465-1471`）。

## 調査した事項

調べたのは、sofel の main の `aea364a6` と、`target/testdata/harfbuzz` の `3df40d9b`（15.1.0）である。
`hb-shape` の振る舞いはソースを読んで調べ、`hb-shape` は動かしていない。

- `--font-file=FILE`（`util/face-options.hh:170`）：これを指定すると、最初の位置引数を文字列として読む（`util/main-font-text.hh:91-101`）。
  `-` は標準入力を表す（`util/face-options.hh:96-104`）。
- `--list-shapers`（`util/shape-options.hh:389-390`、`:298-306`）：オプションの解析の途中で、ビルドしたシェーパーを 1 行に 1 つ書いて終了コード 0 で終える。
  既定のビルドでは `ot`、`fallback` の順である（`src/hb-shaper-list.hh:38-69`）。
- `--list-font-funcs`（`util/font-options.hh:331-332`、`:146-154`）と `--list-face-loaders`（`util/face-options.hh:173-174`、`:132-141`）：同じく、候補を 1 行に 1 つ書いて終了コード 0 で終える。
  HarfBuzz の候補は、フォントの関数が `ot`、`ft`、`fontations`、`coretext`、`directwrite`、フェイスの読み込みが `ot`、`ft`、`coretext`、`directwrite` である（`src/hb-font.cc:2613-2627`、`src/hb-face.cc:335-361`）。
- HarfBuzz の `test/shape/run-tests.py` は、`--list-shapers`、`--list-font-funcs`、`--list-face-loaders` を毎回呼び、どれかが失敗すると全体を中止する（`run-tests.py:89-110`）。
- `--ft-load-flags=INT`（`util/font-options.hh:335`）：FreeType のフォントの関数のときだけ効く（`src/hb-ft.cc:288`）。
  既定のフォントの関数は `ot` で、`ot` では出力が変わらない。
  整数でない値は、解析の誤りになる（`util/options.hh:62`）。
- `--sub-font`（`util/font-options.hh:333-334`、隠しオプション）：親のフォントの大きさを 2 倍にし、元の大きさの子のフォントを作って形にする（`:136-142`、`src/hb-font.cc:2195-2208`）。
  子のフォントへの委譲を確かめるためのもので、sofel には親子のフォントが無い。
- `-n N`（`util/options.hh:339-352`、既定 1）：1 行を N 回形にし、最後の 1 回だけを書く（`util/shape-consumer.hh:74-95`）。
  N が 0 のときは形にせず、形にする前のバッファを書く（`:77-95`）。
  出力は変わらず、計測に使う。
- `-o FILE`（`util/output-options.hh:60`、`:73-117`）：`-` は標準出力を表す。
  `-O` が無ければ拡張子から書式を決め、知らない拡張子は文字の書式とする（`util/shape-output.hh:52-68`）。
  拡張子は、パスの最後の `.` から後ろの先頭 4 文字を、大文字小文字を区別せずに比べる（`util/output-options.hh:79`、`src/hb-buffer-serialize.cc:74`）。
  開けないときは解析の誤りとして、終了コード 1 で終える（`util/output-options.hh:111-116`）。
- `-V`（`--trace`、`util/shape-format.hh:201`）：`hb_buffer_set_message_func` を使い、内部の段の名前とその時点のバッファを標準エラーに書く（`util/shape-output.hh:86-87`、`:136-145`）。
  段の名前は HarfBuzz の内部の処理の名前で、約 80 か所にある。
- `--verbose`（`util/shape-format.hh:187-188`、`:78-86`）：`--show-text`、`--show-unicode`、`--show-line-num` をまとめて立てる。
  `sofel-shape` はこの 3 つをすでに受け付ける。
- `--batch`（`util/batch.hh:32-73`）：引数がちょうど `--batch` 1 つのときだけ働く（`:36`）。
  標準入力の各行を `;` で区切って引数にし、行ごとに処理を新しく行って書き出しを流す（`:50-56`、`:58-62`）。
  続いた `;` は一つの区切りとし、行頭と行末の `;` は空の引数を作る。
  引数は 63 個までである。
  `hb-shape` では行ごとの `success` や `failure` を書かない（`util/hb-shape.cc:43`）。
  解析の誤りとフェイスの読み込みの失敗は、`fail` で `exit` するので、その行で batch 全体を終える（`util/options.hh:98-114`、`:315-320`）。
  `run-tests.py` は、プロセスが終わると開きなおす（`test/shape/run-tests.py:45-50`）。
  最後まで処理した行の終了コードは、その最大値を全体の終了コードとする。
  `sofel-subset` の `--batch` も、使い方の誤りの行でそこで終える（`crates/sofel-cli/src/subset.rs:1341-1358`）。
- `--version`（`util/options.hh:259-282`）：`hb-shape (HarfBuzz) 15.1.0` を書いて終了コード 0 で終える。
  `sofel-subset` は `<プログラム名> (sofel) <版>` を書く（`crates/sofel-cli/src/subset.rs:1466`）。
- sofel の適合テストは、プロセスを起動せずにライブラリの関数を呼ぶ（`0020:163`、[docs/specifications/verification.md](../specifications/verification.md)）。
  そのため、`--batch` と `--list-*` の欠けは、今の適合テストの通り方には効いていない。

## 実装すること

`sofel-shape` で、次のとおりオプションを受け付ける。

- `--font-file=FILE`：`hb-shape` と同じく、指定したときは最初の位置引数を文字列とする。
  `-` は標準入力を表す。
  `sofel-subset` と同じ処理を使う。
- `--list-shapers`：`ot` と `fallback` を、この順に 1 行ずつ書いて終了コード 0 で終える。
- `--list-font-funcs`：`ot` を 1 行書いて終了コード 0 で終える。
- `--list-face-loaders`：`ot` を 1 行書いて終了コード 0 で終える。
- `--ft-load-flags=INT`：整数として解釈できることを確かめ、値は使わない。
  整数でなければ使い方の誤りとする。
  `--font-funcs` を受けて無視する今の振る舞い（`0020:162`）と合わせる。
- `-n N`（`--num-iterations=N`）：N 回形にし、最後の結果だけを書く。
  N は 1 以上とし、0 と整数でない値は使い方の誤りとする。
- `-o FILE`（`--output-file=FILE`）：結果をそのファイルに書く。
  `-` は標準出力とする。
  `--output-format` が無ければ、パスの最後の `.` から後ろの先頭 4 文字を大文字小文字を区別せずに比べ、`json` なら JSON、それ以外は文字の書式とする。
  開けなければ、エラーを標準エラーに書いて終了コード 1 で終える。
  これは使い方の誤りではなく出力の誤りなので、`hb-shape` と同じく 1 とする。
- `--verbose`：`--show-text`、`--show-unicode`、`--show-line-num` を立てる。
- `--batch`：`hb-shape` と同じく、引数がちょうど `--batch` 1 つのときだけ働く。
  標準入力の各行を、`sofel-subset` と同じ分け方で `;` で区切って引数とし（続いた `;` は一つの区切り、行頭と行末の `;` は空の引数、引数は 63 個まで）、行ごとに処理して書き出しを流す。
  行ごとの状態は書かない。
  使い方の誤りの行では、そこで終了コード 2 で終える。
  最後まで処理したときの終了コードは、すべての行の最大値とする。
- `--version`：`sofel-shape (sofel) <版>` を書いて終了コード 0 で終える。

`--list-shapers`、`--list-font-funcs`、`--list-face-loaders`、`--version` は、ほかの引数を解析する前に処理し、ほかの引数によらず決めた行を書く。
`hb-shape` は GLib の解析の途中でこれらを処理するので、前にある誤ったオプションで先に失敗することがある。
この違いは、確かめていない GLib の振る舞いに頼らないための決定である。

[docs/specifications/interfaces.md](../specifications/interfaces.md) の `sofel-shape` の項に、受け付けるオプションと、下の拒むオプションを書く。

## 実装しないこと

- `-V`（`--trace`）。
  `hb_buffer_set_message_func` に依存し、[ADR 0020](0020-shaping-foundation.md) が実装しないと決めている（`0020:238`）。
  書く段の名前は HarfBuzz の内部の処理の名前で、sofel の処理の段と一対一には対応しない。
  今と同じく、終了コード 2 で拒む。
- `--sub-font`。
  sofel には親子のフォントが無く、確かめる対象が無い。
  今と同じく、終了コード 2 で拒む。
- `--justify-to`（`0020:238`）。
- `--list-font-funcs` と `--list-face-loaders` に、`ot` のほかの名前を書くこと。
- `hb-shape` の終了コードの区別（解析の誤りを 1、フェイスの読み込みの失敗を 2 とすること）。
  `sofel-shape` の使い方の誤りは、今と同じく 2 とする。
  ただし、`-o` で開けないときは 1 とする。
- `-n 0` で、形にする前のバッファを書くこと。
  形にしないバッファの出力は、計測にも確かめにも使わない。
- `--verbose` の短い名前 `-v`。
  `hb-shape` では `--ned` も `-v` を持ち、どちらが勝つかを確かめていない。

## 不変条件

- `I1`：`--font-file=F` と文字列 `T` を位置引数で渡した結果は、位置引数で `F` と `T` を渡した結果と、バイト列が等しい。
- `I2`：`-n N`（N ≥ 1）の出力は、`-n` を付けない出力とバイト列が等しい。
- `I3`：`-o F` で書いたファイルの中身は、`-o` を付けず、`F` の拡張子から決まる `--output-format` を付けたときの標準出力と、バイト列が等しい。
- `I4`：`--batch` に、使い方の誤りの無い k 行を渡した出力は、各行の引数で 1 回ずつ動かした出力を、行の順につないだものと等しく、終了コードは各行の終了コードの最大値に等しい。
  使い方の誤りの行があるときは、その前の行の出力をつないだものを書き、終了コード 2 で終える。
- `I5`：`--list-shapers`、`--list-font-funcs`、`--list-face-loaders`、`--version` は、ほかの引数によらず、決めた行だけを書いて終了コード 0 で終える。
- `I6`：`--trace`、`--sub-font`、`--justify-to` と、ほかの引数とともに渡した `--batch` は、終了コード 2 で終える。
- `I7`：`-n` に 0 か整数でない値を、`--ft-load-flags` に整数でない値を渡すと、終了コード 2 で終える。
- `I8`：`--ft-load-flags=K` の出力は、付けないときの出力とバイト列が等しい。
- `I9`：`--verbose` の出力は、`--show-text --show-unicode --show-line-num` の出力とバイト列が等しい。
- `I10`：`-o` で開けないファイルを指定すると、終了コード 1 で終える。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `--font-file=F T` | `F T` と同じ出力 | I1 |
| `--font-file=- T`、標準入力にフォント | `F T` と同じ出力 | I1 |
| `-n 1` | `-n` なしと同じ | I2 |
| `-n 3` | `-n` なしと同じ | I2 |
| `-n 0` | 終了コード 2 | I7 |
| `-n x` | 終了コード 2 | I7 |
| `-o out.txt` | ファイルの中身が標準出力と同じ | I3 |
| `-o out.json` | `-O json` と同じ出力 | I3 |
| `-o out.JSON` | `-O json` と同じ出力 | I3 |
| `-o -` | 標準出力に書く | I3 |
| 書けない場所の `-o` | 終了コード 1 | I10 |
| `--batch`、0 行 | 出力なし、終了コード 0 | I4 |
| `--batch`、1 行 | その行の出力 | I4 |
| `--batch`、2 行目が使い方の誤りの 3 行 | 1 行目の出力、終了コード 2 | I4 |
| `--batch`、行が `;;--font-file=F;T` | 空の引数 1 つと続く引数 | I4 |
| `--batch` とほかの引数 | 終了コード 2 | I6 |
| `--list-shapers` | `ot` と `fallback` の 2 行 | I5 |
| `--list-font-funcs` | `ot` の 1 行 | I5 |
| `--list-face-loaders` | `ot` の 1 行 | I5 |
| `--version` | 1 行、終了コード 0 | I5 |
| `--ft-load-flags=2` | 付けないときと同じ出力 | I8 |
| `--ft-load-flags=x` | 終了コード 2 | I7 |
| `--verbose` | 3 つのオプションと同じ出力 | I9 |
| `--trace` | 終了コード 2 | I6 |

## 受けいれ条件

- `A1`：I1 から I10 のテストが通る。
- `A2`：HarfBuzz の `test/shape/run-tests.py` が `sofel-shape` に対して呼ぶ `--list-shapers`、`--list-font-funcs`、`--list-face-loaders`、`--batch` が、終了コード 0 で終わる。
- `A3`：既存の `sofel-shape` のテストと、シェーピングの適合テストが通る。

## テスト設計

- I1 から I10 は、`crates/sofel-cli` の統合テストで、ライブラリの関数を呼んで確かめる。
  `--batch` と `--font-file=-` は、標準入力を与えられる関数の入口を使う。
- A2 は、`run-tests.py` が組み立てる `--batch` の行の形（`;` で区切った引数）を、HarfBuzz の `test/shape/data/in-house/tests` の数行から作り、`sofel-shape` の `--batch` に渡して確かめる。
  `run-tests.py` そのものを動かすことは、テストに含めない。
- テストの名前は `adr0190_i<番号>_…` と `adr0190_a<番号>_…` とする。
- I1 と I4 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- `--list-font-funcs` が `ot` しか書かないので、`run-tests.py` は `ft` のフォントの関数のテストを飛ばす。
  sofel はすでに `@font-funcs=ft` の指定を無視している（[ADR 0005](0005-conformance-tests.md)）ので、振る舞いは変わらない。
- `--ft-load-flags` を受けて無視するので、値を変えても出力が変わらない。
  `hb-shape` でも既定の `ot` のフォントの関数では出力が変わらないので、同じ結果になる。
- `--trace` を拒み続けるので、`hb-shape --trace` に頼る調べ方は、sofel では使えない。

## 参考文献

- [ADR 0005](0005-conformance-tests.md)：適合テスト。
- [ADR 0020](0020-shaping-foundation.md)：シェーピングの基盤と `sofel-shape`。
- [ADR 0022](0022-subsetting.md)：サブセット化と `sofel-subset`。
- HarfBuzz 15.1.0：`util/options.hh`、`util/face-options.hh`、`util/font-options.hh`、`util/shape-options.hh`、`util/shape-output.hh`、`util/shape-format.hh`、`util/batch.hh`、`util/hb-shape.cc`、`test/shape/run-tests.py`。
