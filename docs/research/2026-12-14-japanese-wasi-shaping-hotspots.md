# 日本語9,999字のWASIシェーピングでHarfBuzzとの差を調べる

## 概要

Mplus 1pで日本語9,999字を1ランとして整形すると、sofelとHarfBuzzの両方で前向きlookup適用が多くのゲスト標本を占めた。両者で対応を確認できた処理のうち、前向きlookup適用とGDEFのクラス検索を試作の対象にした。送り幅の関数は両実装とも末端標本の3%未満だった。

## 測定経路

```mermaid
flowchart LR
    T["同じ文とフォント"] --> A["WASIのsofel"]
    T --> H["WASIのHarfBuzz"]
    A --> P["Wasmtimeのゲストスタック"]
    H --> P
    P --> S["対応する処理と呼び出し元を照合"]
    S --> B["試作と基準を同一ランナーで交互に計時"]
```

## 環境と方法

基準のsofelは `d69338ed678c8914a7d682d67717e9eca6f7676a`、HarfBuzzは `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`。HarfBuzzの `ja-runs.txt` を改行抜きで先頭9,999字にそろえた。条件はMplus 1p、LTR、`Hani`、`ja`、既定の機能である。1ランと4,535ランの両方を使った。ソースの探索には `apply_forward`、`get_glyph_props`、`ClassDef::get`、`LigatureSet` を使い、ローカルにある固定コミットを読んだ。

Ubuntu 26.04.1のGitHub Actionsランナーで、AMD EPYC 9V74の論理CPU 0を使った。Rust 1.99.1とwasi-sdk 34.0で両実装を一つの `wasm32-wasip1` モジュールにリンクした。Wasmtime 51.0.1で呼ぶ実装を切り替え、同じ入力を各1,700回処理した。ゲストスタックの採取間隔は1 msに設定した。入力のSHA-256、実行環境、Firefox Profiler形式のJSONは成果物に入っている。[採取ラン](https://github.com/tett23/sofel/actions/runs/49130389652) [採取手順](https://github.com/tett23/sofel/blob/98e07ac11178522304cc2f4d0d148d051cc97ebe/bench/probes/gpos-index.sh)

## 日本語単一ランのプロファイル

| 対応を確認した処理 | 数え方 | sofel 4,406標本 | HarfBuzz 2,254標本 |
| --- | --- | ---: | ---: |
| 前向きlookup適用 | `apply_forward` を含む | 1,937（43.96%） | 784（34.78%） |
| GSUBの適用 | sofelは `gsub::apply`、HarfBuzzはGSUB用 `apply_string` を含む | 1,039（23.58%） | 480（21.30%） |
| GDEFからのクラス検索 | `ClassDef::get` または `ClassDef::get_class` が末端 | 658（14.93%） | 100（4.44%） |
| 正規化 | `normalize` または `_hb_ot_shape_normalize` を含む | 596（13.53%） | 707（31.37%） |
| 横送り幅 | `base_h_advance` または `hb_ot_get_glyph_h_advances` が末端 | 92（2.09%） | 65（2.88%） |

同じ標本が複数の行に数えられる。GSUBは両実装で集計した関数が異なるため、おおよその範囲を示す。sofelの `Coverage::get` は332標本で末端にあった。HarfBuzzには対応する独立した末端シンボルを見つけられなかった。スタック数はゲスト内で観測した回数で、関数別の壁時計時間を測った値ではない。

sofelのClassDefの末端658標本すべてで直上は `shape_internal` だった。HarfBuzzの対応する100標本では `GDEF::get_glyph_props` と `hb_ot_layout_substitute_start_with_digest` が呼び出し元に並んだ。固定Mplus 1pのGDEFには、GID 1から8,675までを覆う形式2の258範囲がある。sofelのGDEFは文字をグリフIDに変えた後、各グリフのクラスをこの表から引く。HarfBuzzはフェイスのGDEFアクセラレーターに512バイトのグリフ属性キャッシュを持つ。[sofelの属性設定](https://github.com/tett23/sofel/blob/d69338ed678c8914a7d682d67717e9eca6f7676a/crates/sofel-shape/src/shape.rs#L405-L416) [sofelのClassDef参照](https://github.com/tett23/sofel/blob/d69338ed678c8914a7d682d67717e9eca6f7676a/crates/sofel-shape/src/layout/mod.rs#L179-L192) [HarfBuzzのキャッシュ](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GDEF/GDEF.hh#L1028-L1044)

前向きlookup適用のうち、sofelの合字候補のイテレーターは `gsub::apply` の1,039標本中348標本のスタックに現れた。sofelは読み取れる候補が2件あるかを判定した後、同じ先頭候補を再び読む。HarfBuzzは参照できる候補数と第2グリフのフィルターを使う。試作ではsofelで読み取れた先頭候補を使い回す処理だけを変えた。[sofelの合字候補](https://github.com/tett23/sofel/blob/d69338ed678c8914a7d682d67717e9eca6f7676a/crates/sofel-shape/src/layout/gsub.rs#L224-L253) [HarfBuzzの合字候補](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSet.hh#L94-L159)

4,535ランでは、sofelのClassDefは9,733標本中691標本が末端で、HarfBuzzは5,953標本中142標本だった。HarfBuzzではプランのキャッシュ照会が979標本のスタックに含まれた。比較用のsofelは明示的に再利用するプランを渡し、HarfBuzzは `hb_shape` の内部でキャッシュを照会する。特に短いランの両実装の時間差には、このAPI利用形態の違いが含まれる。[HarfBuzzのプラン照会](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-shape.cc#L127-L150)

## 試作で確認した差

プラン内のGDEF索引は、同じランナーでの追試でも日本語単一ランをWASIで20.9%短縮した。追試の採取区間には、基準で350件あったClassDef検索の末端標本が索引を使う版では現れなかった。合字候補を再利用する試作はWASIで短縮と延長が混在し、一貫した短縮を確認できなかった。[前後計測と追試](../benchmarks/2026-12-14-japanese-wasi-shaping.md)

## 参考文献

- Wasmtime、[Cross-platform Profiling](https://docs.wasmtime.dev/examples-profiling-guest.html)。ゲスト内タイマー、JSON形式、採取間隔。
- HarfBuzz、[GDEFアクセラレーター](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GDEF/GDEF.hh#L1105-L1108)。固定版とキャッシュの容量。
