# ADR 0117: 部分インスタンス化で既定の lookup だけを選ぶ空のレコードを省く

Status: accepted-pending

## 文脈

[ADR 0061](0061-subset-axis-instancing.md) I1 は、HarfBuzz がサブセットを書き出す場合に出力のバイト列を一致させる。
[ADR 0115](0115-finish-axis-instancing.md) は、FeatureVariations の条件の書きなおしと、可変フォントの全数照合を決めた。
FeatureVariations 1.1 の lookup variation レコードでは、条件つき lookup がすべて消えても、元の feature の lookup を加えるかどうかを示すフラグが残る。
メンテナーは、まれな境界ケースでは互換性を緩め、高速化につながる場合は互換性を外せる方針を示した（2026-12-04）。
この ADR は、既定の lookup だけを使う空のレコードに限って、バイト一致の例外を定める。

## 調査した事項

HarfBuzz 15.1.0 と sofel `033720de` に同じフォントを渡し、`--gids=*` と表に示す `--instance` で出力を比べた。
入力は HarfBuzz の `test/api/fonts/` にある。

| 入力ファイルの末尾 | 軸の指定 | 表 | HarfBuzz | sofel |
| --- | --- | --- | --- | --- |
| `GSUB-lookup.ttf` | `TEST=-1:0` | GSUB | 1.1、122バイト | 1.0、90バイト |
| `GSUB-lookup-third.ttf` | `TEST=1` | GSUB | 1.1、122バイト | 1.0、90バイト |
| `GPOS-lookup.ttf` | `TEST=-1:0` | GPOS | 1.1、136バイト | 1.0、104バイト |
| `GPOS-lookup-third.ttf` | `TEST=1` | GPOS | 1.1、136バイト | 1.0、104バイト |

HarfBuzz の4つの出力には、従来の feature variation レコードが0件、lookup variation レコードが1件あった。
そのレコードの feature index は0、`FeatureLookupsTable` のフラグは1、条件つき lookup の件数は0だった。
HarfBuzz は feature が残る場合に `FeatureLookupsTable` を書く。
同テーブルのフラグのビット0は、元の feature の lookup を加えるかどうかを示す（`src/hb-ot-layout-common.hh` の `adds_default_lookups`、`FeatureLookupsTable::subset`、`LookupVariationRecord::subset`）。
条件つき lookup が0件でビット0が1なら、参照されるのは元の feature の lookup だけである。
sofel も、追加の lookup が無ければ、明示的に元の lookup を加える場合とレコードを参照しない場合で、同じ lookup 列を作る（`crates/sofel-shape/src/layout/map.rs` の `feature_lookups`）。
上の4組の出力をそれぞれ HarfBuzz でシェーピングした。
`A` から `F` の1文字と2文字の全42行を、feature 指定なし、`liga=1,kern=1`、`liga=0,kern=0` で比べ、既定座標で504行の出力が一致した。

sofel は条件つき lookup が0件になると、その `FeatureLookupsTable` を削除する（`crates/sofel-subset/src/layout/feature_variations11.rs` の `subset_lookup_records`）。
さらに、従来の feature variation レコードの条件が確定したかどうかを、FeatureVariations 全体を落とす判定にも使っている（`crates/sofel-subset/src/layout/common.rs` の `gsubgpos`）。

## 実装すること

- 部分インスタンス化で残る従来の feature variation レコードが0件で、lookup variation レコードが1件以上残り、そのすべてが正常な参照先にフラグ1と条件つき lookup 0件を持つ場合に、FeatureVariations を省く。この条件の入力を [ADR 0061](0061-subset-axis-instancing.md) I1 のバイト一致の例外とする。
- 条件つき lookup が残るレコードや、元の feature の lookup を使わないことを指定するレコードは、その選択を保つ。
- [ADR 0115](0115-finish-axis-instancing.md) の全数照合では、この例外を構造で判定する。HarfBuzz と sofel の出力を読んで、レコードの省略、そのために変わるテーブルの版、長さ、オフセット、アラインメントのための詰め物、チェックサムに限って差を認める。一致しない組の一覧に記録が必要なときは `compat:empty-default-lookup-variations` を理由にする。
- 採択時に [ADR 0061](0061-subset-axis-instancing.md) I1 と、[ADR 0115](0115-finish-axis-instancing.md) のバイト一致と全数照合の該当部分へ、この ADR による変更をステータス行で記録する。

## 実装しないこと

- [ADR 0115](0115-finish-axis-instancing.md) に残る GDEF の上限エラー、CFF2 の成否、その他の出力差分の仕様変更。

## 不変条件

- I1: この例外で省いた lookup variation レコードが選ぶ lookup 列は、レコードが無い場合に選ぶ lookup 列と等しい。
- I2: バイト一致の例外の判定は、元の feature の lookup を使わない空のレコードや、残る条件つき lookup または従来の feature variation レコードがある出力には適用しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 従来の feature variation が無く、残る lookup variation がフラグ1で件数0のテーブルだけ | レコードを省く。選ぶ lookup は同じ | I1 |
| 元の lookup を使わない、件数0のテーブルが1件ある | 例外の対象外とする | I2 |
| 条件つき lookup または従来の feature variation が1件残る | 例外の対象外とする | I2 |

## 受けいれ条件

- A1: 調査した4組について、テーブルの省略を確認でき、HarfBuzz でのシェーピング結果が等しい。

## テスト設計

- I1、A1：調査した4組を `hb-dump --subset` と比較し、例外の判定とシェーピングを確かめるテストを先に書く。指定した例外の構造が判定されることと、既定および残る軸の境界でもグリフ、クラスタ、位置、フラグが一致することを確かめる。
- I2：境界表の例外対象外のケースを合成して、同じ判定に通す。テストの名前は `adr0117_i<n>_...` または `adr0117_a<n>_...` とする。

## トレードオフ

比較した4組では、レコードを省いた GSUB または GPOS が HarfBuzz の出力より32バイト小さい。
その表のバイト一致は失われるが、シェーピングで選ぶ lookup は同じである。
この差による実行時間の改善は測っていない。

## 参考文献

- [ADR 0061](0061-subset-axis-instancing.md)、[ADR 0115](0115-finish-axis-instancing.md)
- HarfBuzz 15.1.0 の `src/hb-ot-layout-common.hh` と `src/hb-ot-layout-gsubgpos.hh`
