# ADR 0205: サブセット化とシェイピングを HarfBuzz と比べる差分 fuzz を定期の実行に足す

Status: accepted-pending

## 文脈

sofel の fuzz の対象は、panic しないことと、検証器の決まりを確かめる ([ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md))。
一方で、sofel のサブセット化とシェイピングは HarfBuzz 15.1.0 と同じ結果を出すことを目標にしており、その一致は HarfBuzz のテストのフォントと期待のファイルで確かめている。
そのため、テストのフォントに無い形の入力で HarfBuzz と結果が違っても、今の fuzz では見つからない。

[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) は、FreeType と HarfBuzz との差分 fuzz を、別の ADR で決めることとした。
この ADR は、サブセット化とシェイピングについて、HarfBuzz と比べる差分 fuzz を決める。
FreeType との差分 fuzz は、この ADR では決めない。

この ADR の「検証器」は `sofel_read::validate::sfnt` を指し、その診断のうち `Severity::Error` のものを「`Error`」と呼ぶ。

## 調査した事項

コードは、コミット a2a904f9 (origin/main) で読んだ。

### HarfBuzz の取得とビルド

- HarfBuzz は、`testdata.lock` の `harfbuzz https://github.com/harfbuzz/harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372` で、コミットで固定している。
  [ADR 0001](0001-project-goal-and-scope.md) は、このコミットを HarfBuzz 15.1.0 と対応づけている。
  `scripts/fetch-testdata.sh` が、これを `target/testdata/harfbuzz` に取得する。
- `bench/build-c.sh` は、HarfBuzz を静的ライブラリ `target/bench-c/<TARGET>/libharfbuzz.a` にビルドする。
  フラグは `-O2 -DNDEBUG -ffp-contract=off` で、サニタイザのフラグと `-DHB_EXPERIMENTAL_API` は無い (`bench/build-c.sh:28-29`、74 行)。
- 適合のテストが比べる `hb-dump` は、`-DHB_EXPERIMENTAL_API` を付けてビルドする (`tools/hb-dump/build.sh:30`)。
  HarfBuzz は、サブセット化のフラグ `IFTB_REQUIREMENTS` (0x1000) と `RETAIN_NUM_GLYPHS` (0x2000) を、このマクロがあるときだけ扱う (`src/hb-subset-plan.cc:737-739`、792 行)。
  sofel はこの二つを常に扱う ([ADR 0022](0022-subsetting.md) の「トレードオフ」)。
- `bench/build.rs:10-29` は、`libbenchshim.a`、`libharfbuzz.a`、`libfreetype.a` をリンクし、C++ の実行時ライブラリ (macOS は `c++`、Linux は `stdc++`) をリンクする。
  C のビルドは build.rs ではしないので、先に `bench/build-c.sh` を動かす。
- `bench/c/shim.c` の `bhb_shape_line` (493-515 行) は、グリフごとの番号、クラスタ、フラグ、四つの位置を返す。
  その前に、`hb_buffer_set_language(buf, HB_LANGUAGE_INVALID)` で、プロセスのロケールから推定した言語を消す (461-462 行)。
  sofel がロケールを読まないからである。
- `bench/c/shim.c` のサブセット化の関数は、出力のバイト列ではなく、FNV-1a のハッシュと長さだけを返す (595-598 行)。
- `bench/c/shim.c` は FreeType の関数も呼ぶので、FreeType 無しではリンクできない。

### fuzz の crate と cargo-fuzz

- `fuzz/Cargo.toml` には build.rs も C の依存も無い。
  依存は `libfuzzer-sys` と sofel の crate だけで、`[workspace]` は `fuzz/` だけである (`fuzz/Cargo.toml:11-32`)。
- cargo-fuzz 0.13.2 は、`--fuzz-dir` を付けないと、親のプロジェクトの下の `fuzz` ディレクトリを使う (cargo-fuzz の `src/project.rs:17`、1079-1084 行)。
- `fuzz/run.sh` は、`cargo +"$(cat nightly.txt)" fuzz run` を `-max_len=20000 -timeout=10 -rss_limit_mb=2048 -malloc_limit_mb=256` で動かす。
- `check_subset` は先頭の 6 バイトを、`check_shape` は先頭の 3 バイトを、フォントの前の前置きとして読む (`fuzz/src/lib.rs:1526-1529`、1388-1391 行)。
  [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) は、前置きを読む対象に生のフォントを種として渡しても深い経路に届かないとし、前置きを付けた種を別の ADR に回した。
- テストの名前の検査 (`scripts/check-test-names.sh:19`) は、`crates`、`tools`、`scripts/tests` の下だけを見る。

### 今の HarfBuzz との比べ

- サブセット化: `crates/sofel-conformance/tests/harfbuzz_subset.rs` は、HarfBuzz のテストの期待のファイルと、出力をバイト単位で比べる。
  `harfbuzz_subset_hb.rs` は、`hb-dump` と比べる。
- シェイピング: `crates/sofel-conformance/tests/harfbuzz_shape_dump.rs` は、`LC_ALL=C` で動かした `hb-dump --shape` と sofel の出力を、クラスタとフラグを含めて比べる。
  `--shape-random` は、cmap の文字から作る長さ 1 から 16 の乱数の列を比べる。
- どれも、HarfBuzz のテストのフォントだけを入力にする。
- 認めた違いは、`conformance/expected-failures-subset-hb.txt` や `expected-failures-shape-random.txt` に、`upstream:` などの理由とともに載せる。

### 壊れた入力での違いの決まり

- [ADR 0022](0022-subsetting.md) の「実装しないこと」は、壊れた表について HarfBuzz との一致を保証せず、panic しないことと、検証器を通る出力か誤りを返すことだけを保証する。
- [ADR 0022](0022-subsetting.md) は、出力が検証器の `Error` を出さないことも求める。
  そのため、HarfBuzz が検証器を通らない出力を作る入力では、sofel は誤りを返す。
- [ADR 0027](0027-variable-fonts.md) の「実装しないこと」は、壊れた可変フォントの表について、HarfBuzz の sanitize との完全な一致をしないとし、突き合わせで見つかった違いを期待する失敗の一覧に理由を書いて残すとする。

### 定期の実行

`.github/workflows/fuzz-scheduled.yml` は、週に二回、32 個の対象を 600 秒ずつ動かす。
ジョブの `timeout-minutes` は 60 である。

## 実装すること

### 置き場所

差分 fuzz は、`fuzz/` と別の cargo-fuzz の crate `fuzz-hb/` に置く。
`fuzz-hb/` も、自分だけの `[workspace]` を持つ。
`fuzz/` を C のビルドに依存させず、変更ごとの CI の fuzz を今のまま保つためである。
cargo-fuzz は、いつも `--fuzz-dir fuzz-hb` を付けて動かす。

### HarfBuzz のビルドと shim

- `fuzz-hb/build-c.sh` は、`target/testdata/harfbuzz` の HarfBuzz と `fuzz-hb/c/shim.c` を、`target/fuzz-hb-c/<TARGET>/` の静的ライブラリにビルドする。
  フラグは `tools/hb-dump/build.sh` と同じく、`-O2 -DNDEBUG -DHB_EXPERIMENTAL_API -ffp-contract=off` とする。
  適合のテストが比べる HarfBuzz と同じ振る舞いにするためである。
- `fuzz-hb/build.rs` は、`bench/build.rs:10-29` と同じく、その静的ライブラリと C++ の実行時ライブラリをリンクし、ライブラリが無ければビルドを止めて `fuzz-hb/build-c.sh` を動かすよう示す。
  FreeType はリンクしない。
- `shim.c` は、HarfBuzz の公開の API だけを呼び、次の二つの関数を持つ。
  - サブセット化: フォントのバイト列、フラグ、グリフの集合、文字の集合、全軸を既定に固定するかを受け、`hb_subset_or_fail` の成否と出力のバイト列を返す。
  - シェイピング: `bench/c/shim.c` の `bhb_shape_line` と同じ処理を、FreeType を含めずに持つ。
    フォントのバイト列と UTF-8 の文字列を受け、`hb_buffer_guess_segment_properties` の後に `hb_buffer_set_language(buf, HB_LANGUAGE_INVALID)` で言語を消し、機能を指定せず `hb_shape` を動かす。
    グリフごとの番号、クラスタ、x と y の送り幅、x と y のずれを返す。

### 対象

| 対象 | 入力の読み方 | 比べるもの |
| --- | --- | --- |
| `diff_subset` | `fuzz/src/lib.rs` の `check_subset` と同じ。ただし sofel だけのフラグ `PDF_REQUIRED_TABLES` は立てない | 成否と、両方が成功したときの出力のバイト列 |
| `diff_shape` | 先頭の 2 バイトをフォントの長さとして読み、3 バイトめは読み飛ばす。残りを `check_shape` と同じくフォントと文字列に分け、機能の部分は読まない | 成否と、両方が成功したときのグリフごとの五つの値 |

### 比べの関数

`fuzz-hb/src/lib.rs` に、`compare_subset` と `compare_shape` を置く。
どちらも `Compared::Skipped` (比べなかった)、`Compared::Same` (同じ)、`Mismatch` (違う) のどれかを返す。
fuzz の対象の `check_diff_subset` と `check_diff_shape` は、`Mismatch` で panic し、libFuzzer はその入力を artifact に残す。

比べの関数は、次のときに `Compared::Skipped` を返す。

- 入力のフォントが sfnt として読めないか、検証器が `Error` を一つでも報告する。
  [ADR 0022](0022-subsetting.md) と [ADR 0027](0027-variable-fonts.md) が、壊れた入力での一致を保証しないからである。
  コレクションは、先頭のフォントだけを使う。
- サブセット化で、sofel が出力の検証で誤りを返した。
  [ADR 0022](0022-subsetting.md) の、出力が検証器を通る決まりによる違いだからである。
- 認めた違いの条件に当たる。

認めた違いの条件は、比べの関数の中に、理由の名前をつけて置く。
初めの条件は、`conformance/expected-failures-subset-hb.txt` と `expected-failures-shape-random.txt` の `upstream:` の理由と同じ種類の違いである。
新しい条件は、[ADR 0027](0027-variable-fonts.md) の期待する失敗の一覧と同じく、理由とともに足し、HarfBuzz に合わせる直しか、違いを認める ADR で決める。

### 種

`fuzz-hb/build-seeds.sh` は、`fuzz/run.sh` の `font` の対象と同じ種のディレクトリのフォントのうち、前置きを付けて 20000 バイト以下になるものに、前置きを付けたコーパスを `fuzz-hb/seeds/<対象>/` に作る。

- `diff_subset` の前置きは、フラグ 0、軸を固定しない、先頭のグリフ 0、グリフの数 127、文字の数 95 を表す 6 バイトとする。
- `diff_shape` の前置きは、フォントの長さの 2 バイトと、読み飛ばす 1 バイトの 0 とする。
  フォントの後に、NUL の後の機能の部分を空にした文字列 `A` を付ける。

種のディレクトリはリポジトリに足さない。

### 実行

- `fuzz/run.sh` と同じ上限で `fuzz-hb/` の対象を動かす `fuzz-hb/run.sh` を足す。
  `--seeds` を付けると、`fuzz-hb/build-seeds.sh` を動かしてから、その出力を種として渡す。
  辞書は `fuzz/dict/sfnt.dict` を使う。
  新しい入力は `fuzz-hb/corpus/<対象>` に、失敗した入力は `fuzz-hb/artifacts/<対象>` に書く。
- `.github/workflows/fuzz-scheduled.yml` に、`scripts/fetch-testdata.sh` と `fuzz-hb/build-c.sh` を動かしてから、二つの対象を `--seeds` 付きで 600 秒ずつ動かすジョブを足す。
  失敗した入力は、成果物 `fuzz-hb-artifacts-<対象>` に残す。
- 変更ごとの CI には足さない。
- `scripts/check-test-names.sh` の検査の範囲に `fuzz-hb` を足す。

### 仕様書と README

- 仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) の fuzz の節に、差分 fuzz の対象、比べない入力、認めた違いの扱い、種の作り方を書き、この ADR へのリンクを付ける。
- [`docs/readme.ja.md`](../readme.ja.md) の fuzz の段落 (466-480 行) に、`fuzz-hb/` の動かし方を書く。

## 実装しないこと

- FreeType との差分 fuzz。
  輪郭とラスタライズの比べは、比べ方 (許す誤差) を別に決める必要があるからである。
- 検証器が `Error` を出すフォントでの比べ。
  [ADR 0022](0022-subsetting.md) と [ADR 0027](0027-variable-fonts.md) のとおりである。
- 変更ごとの CI での実行。
  HarfBuzz のビルドの時間がかかるからである。
- HarfBuzz の C のコードを、サニタイザとカバレッジの計装つきでビルドすること。
  HarfBuzz の中の誤りを探すのは、この ADR の目的ではないからである。
- シェイピングの機能、言語、用字系、方向、可変フォントの位置を入力から選ぶこと。
  まず `hb_buffer_guess_segment_properties` の既定だけを比べ、広げるかは結果を見て別の ADR で決める。

## 不変条件

- I1: `compare_subset` が比べるとき、sofel の `subset` が成功するのは、HarfBuzz の `hb_subset_or_fail` が成功するときだけであり、その逆も成り立つ。
- I2: I1 で両方が成功したとき、二つの出力はバイト単位で同じである。
- I3: `compare_shape` が比べるとき、sofel のシェイピングのグリフごとの番号、クラスタ、x と y の送り幅、x と y のずれは、HarfBuzz の `hb_shape` と同じである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の入力 | `Compared::Skipped` | I1, I2, I3 |
| 検証器が `Error` を出すフォント | `Compared::Skipped` | I1, I2, I3 |
| `test/api/fonts/Roboto-Regular.abc.ttf` で、グリフを一つ残す要求 | `Compared::Same` | I1, I2 |
| 同じフォントで、残すグリフも文字も無い要求 | `Compared::Same` | I1, I2 |
| 同じフォントで、空の文字列 | `Compared::Same` (どちらもグリフが無い) | I3 |
| 同じフォントで、cmap に無い文字が一つ | `Compared::Same` (グリフの番号 0 が一つ) | I3 |
| 二つの違う結果を比べる | `Mismatch` | I1, I2, I3 |

## 受けいれ条件

- A1: `sh fuzz-hb/build-c.sh` の後に、`fuzz-hb/` の二つの対象が `cargo +"$(cat fuzz/nightly.txt)" fuzz build --fuzz-dir fuzz-hb` でビルドできる。
- A2: 不変条件 I1 から I3 のテストが通る。
- A3: 二つの対象を、手元で `sh fuzz-hb/run.sh --seeds <対象> 600` で 600 秒ずつ動かす。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
  見つかった違いは、プルリクエストに入力と違いを書き、それぞれの扱いを別の ADR かプルリクエストで決める。
  この ADR の実装は、違いが残っていてもマージしてよい。
- A4: マージの後に、定期のワークフローを `workflow_dispatch` で一回動かし、二つの対象のジョブが最後まで動き、失敗した入力が成果物に残ることを確かめる。
  手で確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- I1 から I3: `fuzz-hb/` の crate の `cargo test` で、境界の入力の表の各行を `compare_subset` と `compare_shape` に渡し、期待の値を assert する。
  フォントは `target/testdata/harfbuzz/test/api/fonts` から読む。
  「二つの違う結果を比べる」の行は、比べの関数の内側の、二つの結果を比べる部分に、違う結果を渡して確かめる。
- テストの名前は `adr0205_i<番号>_<内容>` とする。
- A1、A3、A4 は、受けいれ条件の手順のとおりに確かめる。
  A2 は、A3 の前に手元で `cargo test` を動かして確かめ、プルリクエストに結果を書く。

## トレードオフ

- 利点: HarfBuzz のテストのフォントに無い形の正しいフォントで、サブセット化とシェイピングの違いを見つけられる。
- 欠点: 定期の実行に、HarfBuzz のビルドと二つの対象の時間が加わる。
- 欠点: HarfBuzz の C のコードは計装しないので、libFuzzer は HarfBuzz の中の分岐を手がかりにできない。
  sofel の側の分岐だけで入力を広げる。
- 欠点: 検証器が `Error` を出すフォントを比べないので、[ADR 0204](0204-invalid-hhea-vhea-like-harfbuzz.md) のような、壊れた入力の扱いの違いは見つからない。
  そのような違いは、今の fuzz の対象と、手での比べで探す。
- 欠点: 検証器を持たない表は、壊れていても比べの関門を通る。
  その表の違いで fuzz が失敗したら、認めた違いの条件か、検証器を足す ADR で扱う。
- 欠点: 見つかった違いのうち、HarfBuzz の側の誤りとして扱うものがありうる。
  そのときは、認めた違いの条件で比べから外す。

## 参考文献

- [ADR 0001](0001-project-goal-and-scope.md)、[ADR 0022](0022-subsetting.md)、[ADR 0027](0027-variable-fonts.md)、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)、[ADR 0204](0204-invalid-hhea-vhea-like-harfbuzz.md)
- HarfBuzz 15.1.0 (`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`): `hb_subset_or_fail`、`hb_shape`、`hb_buffer_guess_segment_properties`、`src/hb-subset-plan.cc`
- [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) 0.13.2、[libFuzzer](https://llvm.org/docs/LibFuzzer.html)
