# Source Serif の GDEF の書き出し順

`source-serif.otf` を `--gids=* --instance=wght=200:400` でサブセット化すると、macOS arm64 の HarfBuzz 15.1.0 と sofel の間で GDEF、GPOS、`head.checkSumAdjustment` が異なった。GDEF の ItemVariationStore から差分の行を読み出し、列を領域番号順にそろえた集合は、両方とも 3515 行で一致した。

HarfBuzz の `src/hb-ot-var-common.hh` の `as_item_varstore` は、VarData のエンコーディングを `qsort` で並べ、その添字を使ってまとめる候補を選ぶ。並べ替えの比較は1行のバイト数と列ごとのバイト数で決まり、値が同じ場合は添字を比較しない。試作で並べ替えだけを `std::stable_sort` に置き換え、同じ比較関数のまま `tools/hb-dump/build.sh` でビルドし、同じサブセットを生成すると sofel と全バイトが一致した。Linux 上の固定版 HarfBuzz は、手元のコンテナでは C++ コンパイラが終了したため未照合である。

| 出力 | SHA-256 |
| --- | --- |
| HarfBuzz 15.1.0、macOS arm64 | `98618ae6a60a1e32e98e050785dc3f476750aacd7f2b794e3ba7a928a4c79a9f` |
| HarfBuzz 15.1.0、安定ソートの試作 | `617e0c9bd37807069aab864308d4349b278c39b6c6791e7e1ed213fc28a08a31` |
| sofel、`6b6997ca` | `617e0c9bd37807069aab864308d4349b278c39b6c6791e7e1ed213fc28a08a31` |

[ADR 0115](../adr/0115-finish-axis-instancing.md) の全数照合では、この入力で macOS の HarfBuzz に出た差を `upstream:varstore-encoding-order` として扱う。双方が出力を書く他の入力は同じバイト列か、[ADR 0117](../adr/0117-omit-redundant-lookup-variation-records.md) の例外に当てはまることを確かめる。
