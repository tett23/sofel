# ADR 0115: 可変フォントのインスタンス化の残りを仕上げ、全数の照合を足す

Status: superseded-pending [{"part":"食い違う出力と、ほかの誤り・全数の照合・不変条件 I1","by":["docs/adr/0117-omit-redundant-lookup-variation-records.md"]}]

## 文脈

[ADR 0061](0061-subset-axis-instancing.md) は、軸の固定と範囲の制限で可変フォントを書き出すことを決め、`accepted` である。
その I1 は、正常なフォントで HarfBuzz が成功するなら、全バイトが hb-subset の出力と一致することを求める。

しかし、`crates/sofel-subset/unsupported.tsv` には、インスタンス化の入力で `Unsupported` を返す行が残っている。
その根拠の列は「[ADR 0022](0022-subsetting.md) の後回し」と書く。
けれども、[ADR 0109](0109-subset-remaining-unsupported.md) の「後回し」は、後回しの項目を実装した ADR が範囲の外とした入力に限る（`docs/adr/0109-subset-remaining-unsupported.md:34`）。
[ADR 0061](0061-subset-axis-instancing.md) はこれらの入力を範囲の外にしていないので、これらの行は一覧の誤りであり、[ADR 0061](0061-subset-axis-instancing.md) の実装が終わっていないことを示す。
`docs/roadmap.md` も、これを「可変フォントのインスタンス化の残り」の4項目として挙げ、着手するときは ADR を作るとしている。

2026-12-03 に、手元の可変フォントの全数を、いくつかの軸の指定で sofel と HarfBuzz に通した。
その結果、`Unsupported` の行のほかに、両方が成功するのにバイト列が違う組と、sofel だけが別の誤りで失敗する組も見つかった。

この ADR は、[ADR 0061](0061-subset-axis-instancing.md) の実装を仕上げる範囲と順を決め、全数の照合を適合テストに足す。

## 調査した事項

調べたのは main の `03b2317e`（2026-12-03）と、HarfBuzz 15.1.0 のソースである。
sofel の出力は、この版の `sofel-subset`（デバッグのビルド）で、HarfBuzz の出力は `hb-dump --subset` で得た。

### 全数の照合

- `target/testdata` の、fvar を持つ177個のフォント（HarfBuzz のサブセット化の期待する出力を除く）を、次の4つの軸の指定と `--gids='*'` で、両方に通した。
  軸の順は fvar の順である。
  1. 1つ目の軸を最大に固定する。
  2. 1つ目の軸を最小から既定の範囲にする。
  3. 全軸を最大に固定する。
  4. 1つ目の軸を最小に固定し、2つ目の軸を既定から最大の範囲にする（軸が2つ以上のフォントだけ）。
- 軸が1つのフォントでは、1つ目と3つ目の指定が同じになる。
  同じ組と同じ結果の行を除くと、574行だった。
  その内訳は次のとおりである（`sort -u` で重複を除いて数えた）。
  - 両方が成功し、バイト列が同じもの：452行。
  - 両方が成功し、バイト列が違うもの：34行。フォントは、`Roboto-Variable.ttf`（`wght=100:400`。`--unicodes=41` では同じ）、`source-serif.otf`、`SourceSerifVariable-Roman.ttf`、`AdobeVFPrototype-Subset.otf`、`Zycon.ttf`、`Fraunces.ttf`、`Mada-VF.ttf`、`TestGVAROne.ttf`、`TestGVARThree.ttf`、`colr-negative-radii.ttf`、`colr-negative-radii-precision.ttf`、`4e9f0bc6a8f25b5fd3547bbc17423ce8cedb915f.ttf` と、`feature-variation-precision-GSUB-lookup` と `-GPOS-lookup` の4つずつ（接尾辞なし、`-avar2`、`-large`、`-third`）である。
  - sofel が `instancing these variation tables` で失敗し、HarfBuzz が成功するもの：33行。
  - sofel が `instancing VARC` で失敗するもの：36行。HarfBuzz も36行すべてで失敗した。
  - sofel が FeatureVariations の理由で失敗し、HarfBuzz が成功するもの：13行。
  - sofel が成功し、HarfBuzz が失敗するもの：`cff2-nested-delta.otf` の3行（`wght=1`、`wght=0:0`、`wght=0,wdth=0:1`）。
  - sofel が `limit reached in GDEF` で失敗し、HarfBuzz が成功するもの：`feature-variation-precision-GSUB-lookup-large.ttf` と `-GPOS-lookup-large.ttf` の `TEST=1` の2行。
  - 両方が失敗し、sofel の誤りが `subsetting OS/2 failed`（`SubsetError::Failed`）のもの：`amstelvar.ttf` の3つ目の指定の1行。
  - `pinning the axes of avar version 2` で失敗する行は無かった。

### 4項目の中身

- **avar 版2**：`unsupported.tsv` の `pinning the axes of avar version 2` の行の誤り（`crates/sofel-subset/src/plan.rs:477-487`）は、成り立つ条件が `:350-353` の `avar2_range` と重なり、届かない（コードを読んで判断した。上の照合でも0行）。
  実際の不足は、avar 版2で自己完結しない固定のとき、HVAR、VVAR、MVAR、cvar、GSUB、GPOS を書きなおさないことである（`plan.rs:399-428`、`:1513-1514`）。
  例は、`amstelvar.ttf` の `opsz=144` で、sofel は `instancing these variation tables` で失敗し、HarfBuzz は成功する。`--drop-tables=GSUB,HVAR,MVAR` を足すと、バイト列が同じになる。
  HarfBuzz は、avar 版2では自己完結した固定だけを当てる（`src/hb-subset-plan-var.cc:351-356`、`:573-660`）。
- **書きなおしを実装していない表**：`instancing these variation tables`（`plan.rs:548-554`）は、`plan.rs:364-449` の `needs_rebase` が書きなおせないとした表があるときと、avar 版1が既定の値を0以外に写すとき（`simple_avar` が偽、`plan.rs:506-521`）に出る。
  上の照合で出た33行は、avar 版2の項目と FeatureVariations の項目のどちらかに当たった。
  CFF2 と STAT は `needs_rebase` が扱わない（`plan.rs:449`）が、それで失敗するフォントは手元に無かった。
  MATH は、残す変化量の番号があれば書きなおす（`plan.rs:428-437`）。HarfBuzz も、MATH の値の変化量を足して番号を付けかえる（`src/hb-ot-math-table.hh:55-67`）。
- **VARC**：HarfBuzz も、VARC の部品が参照する軸を変えるインスタンス化に失敗する（`src/OT/Var/VARC/VARC-subset.hh:101-110`、`:176`、`test/api/test-subset-varc.c:325`、`:331`）。
  上の照合の36行は、どれも両方が失敗した（例は `varc-ac00-ac01.ttf` の `wght=356.5:356.5`）。
  関わりの無い軸だけを変える入力（`varc-unrelated-axis.ttf` の `DUMY=1` など）は、両方が成功し、バイト列が同じだった。
  [ADR 0067](0067-varc-components.md) は、軸の固定の成否を同じ軸の指定の hb-subset と照合するとする。
- **FeatureVariations**：sofel は、形式1でない条件を既定でない位置で評価せず（`crates/sofel-subset/src/layout/plan.rs:338-342`）、部分的なインスタンス化で書きなおさない（`crates/sofel-subset/src/layout/common.rs:700-711`）。
  HarfBuzz は、形式2から5の条件を任意の位置で評価し（`src/hb-ot-layout-common.hh:4712-4718`）、部分的なインスタンス化で4つの状態に分け（`:4720-4755`、`:5241-5275`）、条件の値を GDEF の変化量の番号の対応で書きなおす（`:4454-4480`）。
  例は、`feature-variation-conditions.ttf` の `TEST=1,DUMY=1` と、`feature-variation-precision-GSUB-legacy-avar2.ttf` の `TEST=-1:0` である。
  avar 版2の項目の GSUB と GPOS の書きなおしは、この項目の条件の書きなおしを前提とする（`plan.rs:1513`）。

### 文書

- `docs/specifications.md:715` は、CLI の `--instance` で「既定の値以外への固定や範囲の指定は、まだ誤りとして終了の状態1で終わる」と書く。上の照合では、sofel は既定の値以外への固定と範囲の指定の多くで成功した。
- `docs/specifications.md:514` と `:524` は、インスタンス化の入力の `Unsupported` を、[ADR 0022](0022-subsetting.md) の「後回しにしたもの」として書く。

## 実装すること

### 順

FeatureVariations、avar 版2、そのほかの表、食い違う出力の順に進める。
avar 版2の GSUB と GPOS の書きなおしが、FeatureVariations の条件の書きなおしを使うためである。

### FeatureVariations

- 形式2から5の条件を、任意の位置への固定で HarfBuzz と同じく評価する。
- 部分的なインスタンス化で、条件と条件集合を HarfBuzz と同じ4つの状態に分けて書きなおし、条件の値の変化量の番号を、GDEF の変化量の番号の対応で書きなおす。

### avar 版2

- 届かない `pinning the axes of avar version 2` の誤りと、その一覧の行を消す。
- 自己完結しない固定で、HVAR、VVAR、MVAR、cvar、GSUB、GPOS を、HarfBuzz と同じく自己完結した固定の位置だけで書きなおす。

### そのほかの表

- `needs_rebase` が扱わない表（CFF2 の部分的なインスタンス化を avar 版2やほかの表と組み合わせる場合と、STAT）と、`simple_avar` が偽の avar 版1を、HarfBuzz と同じく書きなおす。
- 手元のフォントで再現しない場合は、[ADR 0007](0007-sfnt-read-foundation.md) の組み立て方でフォントを作り、HarfBuzz と照合する。
  作れない場合は、`unsupported.tsv` に残し、根拠の列に、作れなかった入力と理由を書く。

### 食い違う出力と、ほかの誤り

- 両方が成功してバイト列が違う34行を、[ADR 0061](0061-subset-axis-instancing.md) I1 のとおりに一致させる。
- `feature-variation-precision-*-lookup-large.ttf` の `limit reached in GDEF` を直し、HarfBuzz と同じ出力を書く。
- `amstelvar.ttf` の3つ目の指定は、HarfBuzz も失敗する。sofel は、理由を調べ、`Failed` ではなく、[ADR 0109](0109-subset-remaining-unsupported.md) のとおり `Unsupported` か `Malformed` を返す。
- `cff2-nested-delta.otf` の3行は、フォントが正しいかを調べる。
  壊れたデータなら、[ADR 0022](0022-subsetting.md) のとおり `Malformed` を返す。
  正しいフォントなら、[ADR 0109](0109-subset-remaining-unsupported.md) I4 のとおり `Unsupported` を返す。

### VARC

- VARC の部品が参照する軸を変えるインスタンス化は、HarfBuzz も失敗するので、`Unsupported` のままとする。
- `unsupported.tsv` の `instancing VARC` と `instancing VARC auxiliary references` の行の根拠を、「HarfBuzz rejects it」とし、上の HarfBuzz の箇所を書く。理由の文も同じく改める。

### 全数の照合

- 適合テスト（`crates/sofel-conformance/tests/harfbuzz_subset_hb.rs` の形）に、fvar を持つ全フォントと上の4つの軸の指定の組（同じ組は1つにまとめる）を足し、`hb-dump --subset` とバイト列を比べる。
  HarfBuzz が失敗する組では、sofel が `Unsupported` か `Malformed` を返すことを確かめる。
- 一致しない組は、期待される失敗の一覧に理由とともに書く。
  理由は、この ADR の実装の途中の項目なら `stage:instancing`、HarfBuzz の誤りなら `upstream:` で始まるものとする。
  この ADR の実装を終えるときに、`stage:instancing` の行は残さない。

### 文書

- `docs/specifications.md:715` の CLI の記述と、`:514`、`:524` のインスタンス化の `Unsupported` の記述を、実装に合わせて直す。
- `docs/roadmap.md` から「可変フォントのインスタンス化の残り」の節を消す。

### ADRのステータス

- この ADR を採択するプルリクエストで、この ADR を `accepted-pending` とする。
- この ADR の実装のプルリクエストは、上の順の項目ごとに分けてよい。最後のプルリクエストで、この ADR を `accepted` とする。

## 実装しないこと

- VARC の部品が参照する軸を変えるインスタンス化。
- 照合する軸の指定を、上の4つより増やすこと。必要になったら別の ADR で足す。

## 不変条件

- I1: fvar を持つ各フォントと、上の4つの軸の指定で、HarfBuzz 15.1.0 が出力を書く組では、sofel の出力は HarfBuzz の出力とバイト単位で等しい（期待される失敗の一覧の `upstream:` の行を除く）。
- I2: 同じ組で、HarfBuzz が失敗する組では、sofel は `Unsupported` か `Malformed` を返す。
- I3: `unsupported.tsv` に、根拠が `ADR 0022 deferred` で始まる行は無い。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `feature-variation-conditions.ttf`、`TEST=1,DUMY=1` | HarfBuzz と同じバイト列 | I1 |
| `feature-variation-precision-GSUB-legacy-avar2.ttf`、`TEST=-1:0` | HarfBuzz と同じバイト列 | I1 |
| `amstelvar.ttf`、`opsz=144` | HarfBuzz と同じバイト列 | I1 |
| `Roboto-Variable.ttf`、`wght=100:400` | HarfBuzz と同じバイト列 | I1 |
| `feature-variation-precision-GSUB-lookup-large.ttf`、`TEST=1` | HarfBuzz と同じバイト列 | I1 |
| `varc-unrelated-axis.ttf`、`DUMY=1` | HarfBuzz と同じバイト列 | I1 |
| `varc-ac00-ac01.ttf`、`wght=356.5:356.5` | `Unsupported`（HarfBuzz も失敗） | I2 |
| `amstelvar.ttf`、全軸を最大 | `Unsupported` か `Malformed`（HarfBuzz も失敗） | I2 |
| `cff2-nested-delta.otf`、`wght=1` | `Unsupported` か `Malformed`（HarfBuzz は失敗） | I2 |
| 実装を終えた後の `unsupported.tsv` | 根拠が `ADR 0022 deferred` で始まる行が無い | I3 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。
識別子のテストの名前は `adr0115_i<n>_...` の形とし、文字列のテストの名前は先頭に `ADR 0115 I<n>: ` を置く。

- I1、I2：全数の照合の適合テストを先に足す。
  いま一致しない組は、期待される失敗の一覧に `stage:instancing` で書き、項目を実装するたびに行を消す。
  上の表の組は、それぞれ別のテストでも確かめる。
- I3：`scripts/tests/` の [ADR 0109](0109-subset-remaining-unsupported.md) I2 の検査に、根拠の列を見る検査を足す（名前の先頭に `ADR 0115 I3: ` を置く）。
  いまの一覧で失敗する。

## トレードオフ

- 4つの軸の指定だけを照合するので、ほかの指定の食い違いは見逃しうる。
  代わりに、照合の時間を、手元と CI で回せる長さに抑えられる。
- 実装を項目ごとのプルリクエストに分けるので、途中の main には、`stage:instancing` の期待される失敗が残る。
  代わりに、項目ごとに HarfBuzz との一致を確かめながら進められる。

## 参考文献

- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0022](0022-subsetting.md)、[ADR 0061](0061-subset-axis-instancing.md)、[ADR 0067](0067-varc-components.md)、[ADR 0109](0109-subset-remaining-unsupported.md)
- HarfBuzz 15.1.0 `src/hb-subset-plan-var.cc`、`src/hb-ot-layout-common.hh`、`src/hb-ot-math-table.hh`、`src/OT/Var/VARC/VARC-subset.hh`、`test/api/test-subset-varc.c`
