# ADR 0192: AAT の表の検証器を足し、FreeType の gxvalid と照合する

Status: accepted-pending

## 文脈

[ADR 0001](0001-project-goal-and-scope.md) は、sofel の検証器を FreeType の otvalid と gxvalid に相当するものとした（`0001:55`）。
[ADR 0005](0005-conformance-tests.md) は、照合の対象に「FreeType の otvalid と gxvalid の判定」を挙げた（`0005:71`）。
[ADR 0020](0020-shaping-foundation.md) は、AAT の表の読み取りと検証器（gxvalid との照合）を後回しにした（`0020:227`）。
その後の [ADR 0060](0060-aat-shaping.md) は AAT のシェーピングを実装し、読み取りの前の検査（`0060:17`、`:21`）を決めたが、検証器と gxvalid との照合には触れていない。

その結果、sofel の検証器が見る AAT の表は `kerx` だけで、gxvalid との照合も無い。
gxvalid が見る 10 の表のうち、sofel は `feat`、`trak`、`mort`、`morx`、`kern` をシェーピングで読むが、検証器では見ない。
`just`、`prop`、`opbd`、`lcar`、`bsln` は、sofel のどこでも読まない。

## 調査した事項

調べたのは、sofel の main の `aea364a6` と、`target/testdata/freetype` の `37515cf5`（2.15.0）である。
gxvalid の振る舞いはソースを読んで調べ、gxvalid は動かしていない。

- sofel が読む AAT の表：
  - `sofel-read`：`kerx`（`crates/sofel-read/src/kerx.rs`）、`trak`（`trak.rs:6`）、`feat`（`feat.rs:6`）、`ankr`（`ankr.rs:6`）、`ltag`（`ltag.rs`）、共通の lookup（`aat_lookup.rs`）。
  - `sofel-shape`：`morx` と `mort`（`crates/sofel-shape/src/aat.rs:28`）、古い `kern`（`crates/sofel-shape/src/aat/kerning.rs:202`）。
- sofel の検証器（`crates/sofel-read/src/validate.rs`）が見る AAT の表は `kerx` だけである（`validate.rs:153-157`）。
  `Kerx::new`（`kerx.rs:28-59`）が確かめるのは、版、部分表の数（1024 を超えると `WorkLimitExceeded`）、部分表の長さと、版 3 のカバレッジの配列で、最初の 1 件だけを報告する。
- gxvalid の入口は `FT_TrueTypeGX_Validate`（`src/base/ftgxval.c:37`）で、表ごとのフラグ（`include/freetype/ftgxval.h:160-171`）で検証する表を選ぶ。
  本体の `gxv_validate`（`src/gxvalid/gxvmod.c:111`）は、`feat`、`bsln`、`trak`、`just`、`mort`、`morx`、`kern`、`opbd`、`prop`、`lcar` の順に検証し、最初の誤りで止める。
  古い `kern` の 16 ビットの形式だけを見る `FT_ClassicKern_Validate`（`ftgxval.c:90`）もある。
- gxvalid は検証の水準を常に既定の水準とし（`gxvmod.c:96`、`:219`）、公開の API からは変えられない。
  既定より厳しい水準（TIGHT と PARANOID）だけで働く確かめは、公開の API からは働かない（`gxvcommn.h:64-67`）。
  たとえば、`feat` の一部の確かめは TIGHT 以上で働き（`gxvfeat.c:111`、`:120`、`:128`）、グリフ番号の範囲の確かめは PARANOID だけで働く（`src/gxvalid/gxvcommn.c:812-829`）。
  グリフ番号の範囲の確かめは、0xFFFF を通し、グリフの数より大きい番号だけを拒む（`gxvcommn.c:819-828`）。
- gxvalid の表ごとの主な確かめ：
  - `feat`（`gxvfeat.c:273`）：版が 0x00010000（`:305`）、名前と設定（`:138-191`）。
  - `trak`（`gxvtrak.c:208`）：版（`:253`）、形式が 0（`:257`）、予約が 0（`:264`）、trackData（`:144`）。
  - `bsln`（`gxvbsln.c:271`）：版（`:311`）、形式が 3 以下（`:316`）、defaultBaseline が 31 以下（`:319`）、形式 0〜3 の中身（`:150-238`）。
  - `opbd`（`gxvopbd.c:162`）、`prop`（`gxvprop.c:257`）、`lcar`（`gxvlcar.c:183`）：版、形式が 1 以下、lookup の表。
  - `just`（`gxvjust.c:646`）：版（`:688`）、形式が 0（`:693`）、justData（`:582`）、動作の記録の型が 0〜5（`:179-338`）。
  - `mort`（`gxvmort.c:262`）：版が 0x00010000（`:286`）、chain、feature の配列、部分表の型 0〜5。
  - `morx`（`gxvmorx.c:161`）：版が 0x00020000 だけを受け付ける（`:184-185`）。
  - `kern`（`gxvkern.c:898`）：版、Apple と Microsoft の形式の区別（`:834-893`）、部分表の形式 0〜3（`:110-467`）。
  - 共通の確かめ：二分探索のヘッダ（`gxvcommn.c:327`）、lookup の形式 0、2、4、6、8（`:754`）、状態の表（`:1207`）と拡張の状態の表（`:1555`）。
- gxvalid には、`kerx`、`ankr`、`ltag` の検証器が無い。
- FreeType は長さ 0 の表を無い表として扱い（`src/sfnt/ttload.c:78-86`）、gxvalid はその表を検証しない（`gxvmod.c:59-61`、`:93`）。
- ソースから読む限り、gxvalid は版 3 の `morx` を拒む（`gxvmorx.c:184-185`）。
  HarfBuzz は版 3 の `morx` を読む。
  gxvalid が版 3 を拒むことは、動かして確かめていない。
- `ft-dump` は gxvalid をリンクしていない。
  `tools/ft-dump/build.sh:51-62` のソースの一覧に `gxvalid/gxvalid.c` と `base/ftgxval.c` が無く、`tools/ft-dump/ftmodule.h` に `gxv_module_class` が無い。
  固定した FreeType の既定の設定でも、gxvalid は外れている（`modules.cfg:126` が注釈）。
- 照合の対象のフォントのうち、gxvalid が拒む AAT の表の数は、gxvalid を `ft-dump` にリンクしていないので、数えていない。
- otvalid との照合は、`crates/sofel-conformance/tests/otvalid.rs` が、FreeType が拒む表に sofel が `Error` を報告するかを確かめ、食い違いを `conformance/expected-failures-otvalid.txt` に理由とともに書く形である（`otvalid.rs:144-172`）。

## 実装すること

### 検証器

`sofel-read` に、`feat`、`trak`、`bsln`、`opbd`、`prop`、`lcar`、`just`、`mort`、`morx`、`kern` の検証器を足し、`validate.rs` の表の一覧に加える。
`kerx` の検証器は、ほかの表と同じく、見つけたすべての誤りを報告する `validate` 関数に書きかえる。

各検証器は、gxvalid が既定の水準で確かめることを確かめ、落ちたときは `Error` を報告する。
ただし、HarfBuzz が読む表を gxvalid が拒む確かめ（版 3 の `morx` など）と、gxvalid の誤りは真似ず、報告しない。
gxvalid が既定より厳しい水準（TIGHT か PARANOID）だけで確かめることは、`Warning` として報告する。
グリフ番号は、gxvalid と同じく、0xFFFF を除き、グリフの数より大きいときに `Warning` とする。
長さ 0 の表は、FreeType と同じく無い表として扱い、報告しない。
診断には、表のタグ、表の中のオフセット、誤りの種類を付ける。
検証は、たどったオフセットと状態の数に上限を置き、入力の大きさに比例する時間で終える。

### gxvalid との照合

- `ft-dump` に gxvalid をリンクし、`--gxvalid` のモードを足す。
  モードは、表ごとに `FT_TrueTypeGX_Validate` を 1 つの表のフラグで呼び、表のタグと結果を書く。
  古い `kern` は `FT_ClassicKern_Validate` の結果も書く。
  照合の `kern` の基準は `FT_TrueTypeGX_Validate` の結果とし、`FT_ClassicKern_Validate` の結果は記録だけにする。
- 適合テストに、gxvalid の照合を足す。
  HarfBuzz のテストのフォントと、追加のフォント（[ADR 0031](0031-diverse-font-corpus.md)）の AAT の表を検証し、両向きに比べる。
  一つは、gxvalid が拒む表に sofel が `Error` を報告しない組である。
  もう一つは、gxvalid が通す表に sofel が `Error` を報告する組である。
- 食い違いは、両向きとも `conformance/expected-failures-gxvalid.txt` に理由とともに書く。
  後者の組は、識別子の末尾を `:gxvalid-accepts:<タグ>` として区別する。
- 実装の前に、照合の対象のフォントの AAT の表の数を表ごとに数え、gxvalid が拒む数を実装の後に数えて、プルリクエストに書く。
  gxvalid の誤りと、HarfBuzz が読む表を gxvalid が拒む場合（版 3 の `morx` など）は、[ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md) と同じく真似ず、一覧に書く。

### 文書

[docs/specifications/fonts.md](../specifications/fonts.md) の検証器の項と、[docs/specifications/verification.md](../specifications/verification.md) の照合の項に、足した表と照合を書く。

## 実装しないこと

- `just`、`prop`、`opbd`、`lcar`、`bsln` を、シェーピングや描画で使うこと。
  HarfBuzz もこれらをシェーピングに使わない。
- 検証の結果によって、シェーピングで AAT の表を捨てること。
  シェーピングは、今の HarfBuzz と同じ読み方を続ける。
- `kerx`、`ankr`、`ltag` を gxvalid と照合すること。
  gxvalid にこれらの検証器が無い。
- gxvalid の既定より厳しい水準の確かめを、`Error` とすること。

## 不変条件

- `I1`：gxvalid が既定の水準で拒む AAT の表に、sofel の検証器は `Error` を報告する。
  ただし、`expected-failures-gxvalid.txt` に理由とともにある組を除く。
- `I2`：sofel の検証器が AAT の表に `Error` を報告するとき、gxvalid もその表を拒む。
  ただし、gxvalid に検証器の無い `kerx`、`ankr`、`ltag` と、一覧にある組を除く。
- `I3`：どの入力でも、AAT の表の検証は、表の長さに比例する上限の数のオフセットと状態をたどって終わる。
- `I4`：検証器を足した後も、シェーピングの出力は変わらない。
- `I5`：gxvalid が既定より厳しい水準だけで拒む値に、sofel は `Warning` を報告し、`Error` を報告しない。
  グリフ番号では、0xFFFF を除き、グリフの数より大きい番号がこれに当たる。
- `I6`：`kerx` の検証器は、1 つの表の中の誤りをすべて報告し、今の `Kerx::new` が拒む表には `Error` を報告する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 版が 0x00010000 の `feat` | 報告なし | I1, I2 |
| 版が 0x00020000 の `feat` | `Error` | I1 |
| 形式が 1 の `trak` | `Error` | I1 |
| defaultBaseline が 31 の `bsln` | 報告なし | I2 |
| defaultBaseline が 32 の `bsln` | `Error` | I1 |
| 部分表の型が 5 の `morx` | 報告なし | I2 |
| 部分表の型が 6 の `morx` | `Error` | I1 |
| 版 3 の `morx` | 報告なし、一覧に書く | I1 |
| 状態の表が自分を指す `morx` | 上限で止まる | I3 |
| 長さ 0 の AAT の表 | 無い表として報告なし、パニックしない | I2, I3 |
| lookup のグリフ番号がグリフの数 | 報告なし | I5 |
| lookup のグリフ番号がグリフの数 + 1 | `Warning` | I5 |
| lookup のグリフ番号が 0xFFFF | 報告なし | I5 |
| 2 つの部分表の長さがどちらも 12 未満の `kerx` | `Error` 2 件 | I6 |

## 受けいれ条件

- `A1`：I1 から I6 のテストが通る。
- `A2`：gxvalid の照合が、HarfBuzz のテストのフォントと追加のフォントで通る。
  期待失敗の一覧は、この ADR の受けいれの前にメンテナーの判断を受ける。
- `A3`：`ft-dump` のビルドが、Linux と macOS の CI で通る。
- `A4`：fuzz の対象 `font` が、足した検証器を通る入力で落ちない。

## テスト設計

- I1 と I2 は、`crates/sofel-conformance` に `gxvalid.rs` を足して確かめる。
  `otvalid.rs` は FreeType が拒んだ表だけを項目にするが、`gxvalid.rs` は gxvalid が通した表も項目にし、両向きの食い違いを数える。
  テストの名前は `adr0192_i1_i2_…` とする。
- I5 と I6 は、`sofel-read` の統合テストで、境界の表の入力を組んで確かめる。
- I3 は、`sofel-read` の統合テストで、自分を指す状態の表と、長い連鎖の lookup を組み、たどる数を数えて確かめる。
- I4 は、既存のシェーピングの適合テストが、期待失敗を足さずに通ることで確かめる。
- 境界の表の入力は、`sofel-read` のテスト用のビルダーで組み、同じバイト列を `ft-dump --gxvalid` にもかけて、gxvalid の判定を記録する。
- I1 の照合のテストを先に書き、失敗することを確かめてから検証器を実装する。

## トレードオフ

- 10 の表の検証器は大きな作業になる。
  表ごとに分けて実装し、表ごとのプルリクエストで照合の期待失敗を減らしていく。
- `just`、`prop`、`opbd`、`lcar`、`bsln` は検証するだけで使わない。
  `sofel validate` が gxvalid と同じ表を見ることを優先する。
- gxvalid の誤りを真似ないので、照合の期待失敗の一覧が残る。

## 参考文献

- [ADR 0001](0001-project-goal-and-scope.md)：目標と範囲。
- [ADR 0005](0005-conformance-tests.md)：適合テスト。
- [ADR 0020](0020-shaping-foundation.md)：シェーピングの基盤。
- [ADR 0031](0031-diverse-font-corpus.md)：追加のフォント。
- [ADR 0060](0060-aat-shaping.md)：AAT のシェーピング。
- [ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md)：otvalid の例外。
- FreeType 2.15.0：`src/gxvalid/`、`src/base/ftgxval.c`、`include/freetype/ftgxval.h`。
- Apple TrueType Reference Manual：`feat`、`trak`、`bsln`、`opbd`、`prop`、`lcar`、`just`、`mort`、`morx`、`kern`。
