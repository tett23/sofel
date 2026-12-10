# ADR 0206: fuzz の対象に、書いて読む往復の検査を足す

Status: accepted-pending

## 文脈

sofel の表を書く処理のうち、この ADR が扱うのは二つである。
一つは `sofel_write::build_sfnt` で、表の組から sfnt のファイルを作る。
もう一つは `sofel_subset::subset` で、フォントのサブセットを作る。

今の fuzz は、この二つが panic しないことと、サブセットの出力が検証器を通ることを確かめる。
しかし、書いたものを読み直して元と同じかは確かめない。
とくに、[ADR 0022](0022-subsetting.md) の「輪郭と送り幅の保存」は、適合テストのフォントだけで確かめていて、fuzz の入力では確かめていない。

この ADR は、`subset` と `build_sfnt` の fuzz に、書いて読む往復の検査を足す。
この ADR の「検証器」は、`sofel_read::validate::sfnt` を指す。
その診断のうち `Severity::Error` のものを「`Error`」と呼ぶ。

## 調査した事項

コードは、コミット a2a904f9 (origin/main) で読んだ。

### `build_sfnt`

- `sofel_write::build_sfnt(tables: &[(Tag, &[u8])]) -> Result<Vec<u8>, WriteError>` ([`crates/sofel-write/src/sfnt.rs:32`](../../crates/sofel-write/src/sfnt.rs)) は、表の組から sfnt を作る。
  同じタグが二つあると `DuplicateTable` を返す。
  表が 65535 個以上だと `TooManyTables` を返す (同じファイルの 52-55 行)。
- `head` の表は、4 の倍数に詰めた長さが 54 バイト (`HEAD_SIZE`) 以上のとき、`checkSumAdjustment` (8-11 バイト目) を 0 にしてから表のチェックサムを数え、最後に `0xB1B0AFBA` からファイル全体のチェックサムを引いた値で書き換える (同じファイルの 115-120 行と 137-145 行)。
  そのため、読み直した `head` の 8-11 バイト目は、渡したバイト列と違いうる。
- 検証器は、`head` が 12 バイト以上なら、表のチェックサムから `checkSumAdjustment` を引いて目録の値と比べる ([`crates/sofel-read/src/validate.rs:36-40`](../../crates/sofel-read/src/validate.rs))。
  `build_sfnt` は、詰めた長さが 54 バイト未満の `head` では `checkSumAdjustment` を 0 にしない。
  そのため、長さが 12 から 52 バイトで 8-11 バイト目が 0 でない `head` では、検証器が目録のチェックサムの違いを報告すると見込む (コードを読んでの推測で、動かしていない)。
- `build_sfnt` を呼ぶのは、サブセット化 ([`crates/sofel-subset/src/tables/mod.rs:127`](../../crates/sofel-subset/src/tables/mod.rs)) と WOFF2 の読み取り ([`crates/sofel-woff/src/woff2/read.rs:413`](../../crates/sofel-woff/src/woff2/read.rs)) などである。
- `fuzz/src/lib.rs` には、`build_sfnt` を直接呼ぶ対象が無い。

### サブセット化とグリフの対応

- `sofel_subset::subset(font, input)` ([`crates/sofel-subset/src/lib.rs:57-58`](../../crates/sofel-subset/src/lib.rs)) は、`Plan::new(font, input)?.execute(font)` である。
  `execute` は `&self` を受ける ([`crates/sofel-subset/src/tables/mod.rs:91`](../../crates/sofel-subset/src/tables/mod.rs))。
- `Plan::new_to_old_glyphs` ([`crates/sofel-subset/src/plan.rs:1125`](../../crates/sofel-subset/src/plan.rs)) は、出力のグリフの番号と元のグリフの番号の組を、出力の番号の昇順で返す。
  `Plan` は公開である ([`crates/sofel-subset/src/lib.rs:43`](../../crates/sofel-subset/src/lib.rs))。

### 今の `check_subset`

[`fuzz/src/lib.rs`](../../fuzz/src/lib.rs) の `check_subset` は、入力の先頭の 6 バイトでフラグ、全軸を既定に固定するか、残すグリフの範囲、`PDF_REQUIRED_TABLES`、文字の数を決め、残りをフォントとする。
グリフの集合は連続した範囲で、文字の集合はいつも U+0020 を含む (同じファイルの 1545-1546 行)。
サブセット化が成功したとき、出力が sfnt として開け、元と違う表に `Error` が無いことを確かめる。
輪郭と送り幅は比べない。

### 輪郭と送り幅の比べの先例

- `sofel_outline::draw` ([`crates/sofel-outline/src/lib.rs:440`](../../crates/sofel-outline/src/lib.rs)) は、インスタンスとグリフの番号から、拡大縮小なし (`Scale::Unscaled`) の輪郭の命令の列を描く。
- `crates/sofel-conformance/tests/harfbuzz_subset.rs` の `pinned_outlines_and_advances` は、`NOTDEF_OUTLINE` を立て、全軸を既定に固定し、すべてのグリフを残したサブセットで、出力と元の既定のインスタンスの輪郭と送り幅を比べる。
- `crates/sofel-conformance/tests/subset_unfixed_preservation.rs` の `adr0022_unfixed_outlines_and_advances` は、軸を固定しないサブセットを `Plan::new` と `execute` で作り (121-122 行)、`new_to_old_glyphs` で対応を引いて (167 行)、既定の位置と各軸の最小と最大の位置で比べる (104-108 行)。
- [ADR 0022](0022-subsetting.md) の「輪郭と送り幅の保存」は、次を求める。
  - 残した各グリフの輪郭と送り幅が、元のフォントと一致する。
  - `RETAIN_GIDS` の空きのグリフの輪郭は空である。
  - glyf の .notdef は、`NOTDEF_OUTLINE` でなければ空である。
  - 既定の値に固定したときは、元の既定のインスタンスと比べる。
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) は、CFF2 の複数の Font DICT が同じ global サブルーチンを使う構造で、固定版の HarfBuzz が輪郭を変える場合を、この決まりの例外にしている。
  その閉包のたどり方は、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) が変えている。

### 壊れた入力の決まり

[ADR 0022](0022-subsetting.md) の「実装しないこと」は、壊れた表について、panic しないことと、検証器の通る出力か誤りを返すことだけを保証する。

### fuzz の crate のテスト

`fuzz/` は自分だけの `[workspace]` を持ち (`fuzz/Cargo.toml`)、CI は `fuzz/` の crate の単体テストを動かしていない (`rg -n 'cargo .*test' .github/workflows/`)。

## 実装すること

### 比べの関数

`fuzz/src/lib.rs` に、往復を比べて違いを `Result` で返す関数を置く。

- `compare_subset(font, input) -> Result<Compared, Mismatch>`: サブセット化をして、下の比べをする。
  比べなかったときは `Compared::Skipped` を、比べて違いが無いときは `Compared::Same` を返す。
- `compare_rebuild(data) -> Result<Compared, Mismatch>`: `build_sfnt` で書き直して、下の比べをする。

fuzz の対象の `check_subset` と `check_rebuild` は、この関数が `Err` を返したら panic する。

### `compare_subset`

`compare_subset` は、`Plan::new` と `execute` を一度ずつ呼んでサブセットを作り、その計画の `new_to_old_glyphs` を使う。
`check_subset` は、`subset` の代わりにこの関数を呼び、今の検査はそのまま続ける。

次の条件をすべて満たすとき、輪郭と送り幅を比べる。
満たさなければ `Compared::Skipped` を返す。

- 元のフォントの `font.sfnt()` に検証器をかけて、`Error` が無い。
- サブセット化が成功した。
- 元のフォントが `CFF2` を持たない。
  [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) と [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) の例外の構造を、fuzz の中で見分けずに済ませるためである。

比べ方は次のとおりである。

- `new_to_old_glyphs` の先頭の 256 組の各組 (新, 元) について、出力の既定のインスタンスのグリフ「新」と、元のフォントの既定のインスタンスのグリフ「元」の、輪郭の命令の列 (誤りなら誤りの値) と送り幅が等しい。
- ただし、元のフォントが `glyf` を持ち、`NOTDEF_OUTLINE` が立っていなければ、グリフ 0 は、出力の輪郭が空であることを比べる。
- `RETAIN_GIDS` が立っているとき、出力の番号が 256 未満で `new_to_old_glyphs` に無いグリフは、輪郭が空であることを比べる。

256 に限るのは、一つの入力の時間を `-timeout=10` に収めるためである。

### `compare_rebuild` と `rebuild` の対象

新しい対象 `rebuild` を足し、`fuzz/src/lib.rs` に `check_rebuild` を置く。
`compare_rebuild` は、次のとおりに比べる。

- 入力を `FontFile::new` で読む。
  sfnt ならそのフォントを、コレクションなら先頭の 4 個のフォントを使う。
  それ以外 (dfont など) と、読めない入力は `Compared::Skipped` にする。
- 各フォントの表の目録のすべての表を、タグとバイト列の組にする。
  表のバイト列は、目録のオフセットと長さで切り出したもので、範囲がファイルを外れる表は除く。
- その組を `build_sfnt` に渡す。
  誤りなら `Compared::Skipped` にする。
- 成功したら、出力を `Sfnt::new` で読み直し、次を比べる。
  - 表のタグの集合が、渡した組と等しい。
  - 各表のバイト列が、渡した組と等しい。
    ただし、`head` の 8-11 バイト目は比べない。
  - 詰めた長さが 54 バイト以上の `head` があれば、出力全体のチェックサムに `checkSumAdjustment` を足した値が `0xB1B0AFBA` である。
  - 詰めた長さが 54 バイト未満の `head` が無ければ、出力に検証器をかけ、表の目録の診断に `Error` が無い。

`rebuild` の辞書は `dict/sfnt.dict` にし、種は `fuzz/run.sh` の `font` の対象と同じディレクトリにする。
変更ごとの CI と定期の実行の行列に `rebuild` を足す。

### 比べの関数のテストと CI

- 比べの関数の単体テストを `fuzz/` の crate に置く。
- `scripts/check-test-names.sh` の検査の範囲に `fuzz` を足す。
- 変更ごとの CI の fuzz のジョブの `subset` の行で、`sh scripts/fetch-testdata.sh` を動かした後に、`cargo +"$(cat fuzz/nightly.txt)" test --manifest-path fuzz/Cargo.toml` を動かす。

### 仕様書と README

- 仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) の種のディレクトリの表に `rebuild` を足し、往復の検査を書き、この ADR へのリンクを付ける。
- [`docs/readme.ja.md`](../readme.ja.md) の対象の数と一覧 (466-480 行) に `rebuild` を足し、`subset` の説明に往復の検査を書く。

## 実装しないこと

- 壊れた入力での往復の検査。
  [ADR 0022](0022-subsetting.md) の「実装しないこと」のとおりである。
- `CFF2` を持つフォントの往復の検査。
  上の理由のとおりである。
- 可変フォントを、既定でない位置で比べること。
  適合テストの `adr0022_unfixed_outlines_and_advances` は各軸の最小と最大の位置でも比べるが、fuzz では一つの入力の時間を抑えるために既定の位置だけにする。
- ヒンティングのある輪郭とラスタライズの比べ。
  ヒンティングの命令はサブセット化で変わりうるからである。
- WOFF と WOFF2 の書いて読む往復。
  `sofel_woff::encode` は信頼する入力の関数で、fuzz の対象にしていないからである ([ADR 0203](0203-fuzz-uncovered-entry-points.md))。
- シェイピングの結果の往復 (サブセットの前後でシェイピングが同じか)。
  サブセット化は GSUB と GPOS の規則を落とすので、前後の比べの条件を別に決める必要があるからである。
- 詰めた長さが 54 バイト未満の `head` での、`build_sfnt` と検証器のチェックサムの扱いの違いを直すこと。
  どちらに合わせるかは、HarfBuzz の `hb_face_builder` と比べて別の ADR で決める。

## 不変条件

- I1: `compare_subset` が比べる条件を満たすとき、比べる各組 (新, 元) で、出力のグリフ「新」と元のグリフ「元」の、既定のインスタンスの拡大縮小なしの輪郭と送り幅は等しい。
  ただし、I2 と I3 のグリフを除く。
- I2: I1 の条件で、元のフォントが `glyf` を持ち、`NOTDEF_OUTLINE` が立っていなければ、出力のグリフ 0 の輪郭は空である。
- I3: I1 の条件で、`RETAIN_GIDS` が立っているとき、出力の番号が 256 未満で `new_to_old_glyphs` に無いグリフの輪郭は空である。
- I4: `build_sfnt` が成功したとき、出力を読み直した表のタグの集合と各表のバイト列は、`head` の 8-11 バイト目を除いて、渡した組と等しい。
- I5: I4 の出力に詰めた長さが 54 バイト以上の `head` があれば、出力全体のチェックサムに `checkSumAdjustment` を足した値は `0xB1B0AFBA` である。
- I6: I4 の出力に詰めた長さが 54 バイト未満の `head` が無ければ、出力の表の目録に `Error` は無い。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の入力 | `Compared::Skipped` | I1 から I6 |
| 検証器が `Error` を出すフォント | `compare_subset` は `Compared::Skipped` | I1 |
| `CFF2` を持つフォント | `compare_subset` は `Compared::Skipped` | I1 |
| 正しい glyf のフォントで、グリフ 0 だけを残す | `Compared::Same`。グリフ 0 の輪郭が空 | I2 |
| 正しい glyf のフォントで、`NOTDEF_OUTLINE` を立ててグリフ 0 だけを残す | `Compared::Same`。グリフ 0 の輪郭が元と等しい | I1 |
| 正しい CFF のフォントで、グリフを一つ残す | `Compared::Same` | I1 |
| 正しいフォントで、`RETAIN_GIDS` を立ててグリフ 2 だけを残す | `Compared::Same`。グリフ 1 の輪郭が空 | I1, I2, I3 |
| 輪郭を変えた出力を比べる | `Err(Mismatch)` | I1 |
| 表が一つの sfnt | `Compared::Same` | I4, I6 |
| 表が無い sfnt | `Compared::Same` | I4, I6 |
| 54 バイトの `head` を持つ sfnt | `Compared::Same`。チェックサムの和が `0xB1B0AFBA` | I4, I5, I6 |
| 範囲が外れる表を持つ sfnt | その表を除いた組で `Compared::Same` | I4, I6 |
| dfont | `Compared::Skipped` | I4 |

## 受けいれ条件

- A1: 不変条件 I1 から I6 のテストが通る。
- A2: `subset` を `sh fuzz/run.sh subset 600` で、`rebuild` を `sh fuzz/run.sh --seeds rebuild 600` で、手元で 600 秒ずつ動かす。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
  見つかった違いは、プルリクエストに入力と違いを書き、それぞれの扱いを別の ADR かプルリクエストで決める。
- A3: 変更ごとの CI の fuzz のジョブが、`rebuild` と比べの関数の単体テストを含めて通る。

## テスト設計

- I1 から I6: `fuzz/` の crate の単体テストで、境界の入力の表の各行を `compare_subset` と `compare_rebuild` に渡し、期待の値を assert する。
  `compare_subset` には、`sofel_subset::Input` を直接組み立てて渡す。
  正しいフォントは、`target/testdata/harfbuzz/test/api/fonts` から読む。
  sfnt の入力は、テストの中でバイト列を組み立てる。
  テストの名前は `adr0206_i<番号>_<内容>` とする。
- 「輪郭を変えた出力を比べる」の行は、比べの関数の内側の、二つの輪郭の列を比べる部分に、違う列を渡して確かめる。
- A1 と A3 は CI で、A2 は受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点: [ADR 0022](0022-subsetting.md) の「輪郭と送り幅の保存」を、適合テストのフォントに無い形の入力でも確かめられる。
- 利点: `build_sfnt` の表の目録とチェックサムの書き方の誤りを、読み直しで見つけられる。
- 欠点: `check_subset` がグリフを描くので、一つの入力の時間が延び、同じ時間で試せる入力が減る。
- 欠点: 比べるグリフを 256 組に限るので、それより後のグリフの違いは見つからない。
- 欠点: 検証器が拾わない誤り (charstring や合成グリフの中の誤り) を持つ入力では、[ADR 0022](0022-subsetting.md) が保証しない違いで fuzz が失敗しうる。
  そのような失敗は、比べから外す条件を、この ADR を直す ADR で足す。
- 欠点: 変更ごとの CI の runner が 1 個増え、`subset` の行に testdata の取得と単体テストの時間が加わる。

## 参考文献

- [ADR 0022](0022-subsetting.md)、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0108](0108-implementation-readings-of-0102-0104-0107.md)、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)、[ADR 0203](0203-fuzz-uncovered-entry-points.md)
- [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)、[libFuzzer](https://llvm.org/docs/LibFuzzer.html)
