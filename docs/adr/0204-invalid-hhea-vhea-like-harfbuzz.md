# ADR 0204: 版や長さの不正な hhea と vhea を HarfBuzz と同じく扱う

Status: accepted-pending

## 文脈

`hhea`、`vhea` と、32 ビットの件数を持つ `HHEA`、`VHEA` の表 (この ADR では四つをまとめて「ヘッダー」と呼ぶ) は、`hmtx`、`vmtx`、`HMTX`、`VMTX` (まとめて「送り幅の表」と呼ぶ) の長いメトリクスの数を持つ。
HarfBuzz 15.1.0 は、ヘッダーの版の major が 1 でないか、表が固定の長さより短いとき、そのヘッダーを無いものとして扱う。
sofel も同じ条件でヘッダーを読めないものとするが、その後の扱いが、サブセット化とシェイピングの二つの経路で HarfBuzz と違う。

一つめの違いは、サブセット化である。
HarfBuzz は、不正なヘッダーと、それに対応する送り幅の表だけを出力から落とし、サブセット化を続ける。
sofel は、サブセット化を失敗させる。
[ADR 0022](0022-subsetting.md) の「実装しないこと」は、ビューを作れない表を `Malformed` とすると決めている。
この ADR は、その例外として、不正なヘッダーでは誤りにせず、ヘッダーと送り幅の表を落とすと決める。

二つめの違いは、シェイピングの横の送り幅である。
HarfBuzz は、`hhea` が無いか不正なとき、横の送り幅を `units_per_em / 2` にする。
sofel は 0 にする。
[ADR 0010](0010-font-foundation.md) は、ヘッダーと送り幅の表の組が読めなければ「メトリクスなし」とし、そのとき `advance` は `unitsPerEm / 2` を返すと決めている。
そのため、sofel の今の振る舞いは [ADR 0010](0010-font-foundation.md) と食い違っており、この ADR はコードを [ADR 0010](0010-font-foundation.md) に合わせる。
仕様書の [`docs/specifications/fonts.md`](../specifications/fonts.md) の 100 行は、`hhea` が無いときに 0 になることを「HarfBuzz と同じく」と書いており、[ADR 0010](0010-font-foundation.md) とも実測とも合わない。
この ADR は、仕様書もあわせて直す。

## 調査した事項

sofel はコミット a2a904f9 (origin/main) で、HarfBuzz は 15.1.0 (`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`) で読んだ。

### 実測

`tools/hb-dump/build.sh` で作った `hb-dump` と、a2a904f9 で release でビルドした `sofel-subset` と `sofel-shape` を比べた。
種のフォントは、HarfBuzz のテストの `test/api/fonts` の次の三つである。
どれも `unitsPerEm` は 1000 で、`vhea` を持つ。

- `Mplus1p-Regular.660E.ttf` (glyf)
- `SourceHanSans-Regular.41,4C2E.otf` (CFF と VORG)
- `SourceSerifVariable-Roman-VVAR.ac.ttf` (HVAR、VVAR、MVAR、gvar)

種ごとに、次の 11 通りのフォントを作った (三つの種で 33 個)。

- 変えないもの。
- `hhea` と `vhea` のそれぞれで、版の major を 0、2、0xFFFF にしたもの、表の目録の長さを 35 にしたもの、major を 1 のまま minor を 1 にしたもの。

サブセット化は、どのフォントでも `--gids=*` と `--gids=0-1` の二通りで動かした。

| 変えたもの | `hb-dump --subset` | `sofel-subset` |
| --- | --- | --- |
| 変えない、minor を 1 | 成功し、すべての表を残す | 成功し、出力は HarfBuzz とバイト単位で同じ |
| `hhea` の major を 0、2、0xFFFF、長さを 35 | 成功し、`hhea` と `hmtx` だけを落とす。`vhea`、`vmtx`、`HVAR`、`VVAR`、`MVAR` は残す | 終了コード 1、`sofel-subset: subsetting hhea failed` |
| `vhea` の major を 0、2、0xFFFF、長さを 35 | 成功し、`vhea` と `vmtx` だけを落とす。`hhea`、`hmtx`、`HVAR`、`VVAR` は残す | 終了コード 1、`subsetting vhea failed` |

可変フォントを `--variations=wght=400` でインスタンス化したときも、HarfBuzz は同じく `hhea` と `hmtx` (または `vhea` と `vmtx`) だけを落として成功した。
sofel は、同じ二つの場合に失敗した。

シェイピングは、"A" と U+4C2E からなる一つの文字列を、`hb-dump --shape` と `sofel-shape --no-glyph-names --show-flags` で、33 個のフォントのすべてで、横書きと縦書きで比べた。

- 66 通りのうち 42 通りは、出力が同じだった。
- 違った 24 通りは、`hhea` を変えたすべての場合 (major を 0、2、0xFFFF、長さを 35) の、横書きと縦書きの両方である。
  HarfBuzz は横の送り幅を 500 (`units_per_em` の半分) にし、sofel は 0 にした。
  たとえば、`SourceHanSans` の `hhea` の major を 0 にしたものでは、HarfBuzz は `[1=0+500|2=1+500]`、sofel は `[1=0+0|2=1+0]` だった。
  縦書きでは、グリフの原点の x が、HarfBuzz では -250、sofel では 0 だった。
- `vhea` を変えた場合は、すべて同じだった。
- sofel-shape は、どのフォントも誤りなく開いた。

あわせて、`SourceHanSans` の表の目録の `hhea` のタグを `xhea` に書き換え、`hhea` が無く `hmtx` があるフォントを作った。
横書きで、HarfBuzz は `[1=0+500|2=1+500]`、sofel は `[1=0+0|2=1+0]` を出した。

### sofel のコード

- サブセット化の送り幅の表は、[`crates/sofel-subset/src/tables/hmtx.rs`](../../crates/sofel-subset/src/tables/hmtx.rs) の `subset` が書く。
  ヘッダーは、同じファイルの 25-28 行の `header` が、長さが 36 (`HHEA` と `VHEA` は 38) 以上で版の major が 1 のときだけ返す。
  195-196 行は、`header` が `None` のとき `SubsetError::Failed { tag }` を返す。
  これが、表の「終了コード 1」の行の原因である。
- [`crates/sofel-subset/src/tables/mod.rs:246`](../../crates/sofel-subset/src/tables/mod.rs) は、ヘッダーを送り幅の表が書くので、ヘッダーそのものは飛ばす。
- シェイピングの横の送り幅は、[`crates/sofel-font/src/var.rs`](../../crates/sofel-font/src/var.rs) の `Instance::base_advance` (1310-1316 行) が、`metrics.advance(glyph, hb_units_per_em() / 2)` で引く。
  `metrics` は、ヘッダーが無いか読めないとき、長いメトリクスの数を 0 とした `Metrics` である ([`crates/sofel-font/src/lib.rs`](../../crates/sofel-font/src/lib.rs) の `dual`)。
  `Metrics::advance` は、`hmtx` がグリフの数の 2 倍より長ければ (正しいフォントでは常に) `num_advances` が 0 にならないので、既定の値でなく 0 を返す (`lib.rs:151-163`、195-208 行)。
- `Metrics::has_data` (`lib.rs:221`) は HarfBuzz の `has_data` にあたる。
  `Instance::advance_with_scratch` (`var.rs:1321`) は、`has_data` が偽のとき可変の補正を飛ばすが、補正の前の値は `base_advance` の値のままである。
- `Metrics::advance` は、`hb_glyf` のファントムポイントの計算からも呼ばれる (`crates/sofel-font/src/hb_glyf.rs:141`、268 行)。
- `Instance::advance` を呼ぶ箇所は、`crates/sofel-font/src/face.rs:104`、261 行 ([ADR 0100](0100-common-face-api.md) の `Face`)、`layout_query.rs:444`、`metrics.rs:363` である。

### HarfBuzz のコード

- `hb-ot-hhea-table.hh:58-63` の sanitize は、固定の長さと `version.major == 1` を確かめる。
- `hb-subset-table-other.cc:20-29` は、`hhea`、`vhea`、`HHEA`、`VHEA` を飛ばし、送り幅の表に任せる。
- `hb-ot-hmtx-table.hh:82-88` の `subset_update_header` は、sanitize を通らないヘッダーで空の blob を得て、`false` を返す。
  同じファイルの 256-258 行で、`hmtx` の subset は `false` を返す。
  このとき serializer は誤りの状態ではない。
- `hb-subset-table.hh:178-181` は、serializer が誤りでなく出力が要らないとき、表を空として落とし、サブセット化を成功させる。
  そのため、送り幅の表は、ヘッダーとともに落ちる。
  `HVAR` と `VVAR` は別に subset されるので、残る。
- `hb-ot-font.cc:396-398` の `hb_ot_get_glyph_h_advances` は、`hmtx` に `has_data` が無いとき、送り幅を `units_per_em / 2` にする。
  縦の送り幅で `has_data` を見る箇所は 520 行にあり、代わりの値はディセンダからアセンダを引いた値である。

## 実装すること

### サブセット化

`hmtx.rs` の `subset` で `header` が `None` のとき、誤りを返さず、そのヘッダーと、対応する送り幅の表を、出力に書かない。
ほかの表 (`HVAR`、`VVAR`、`MVAR`、もう一方の向きのヘッダーと送り幅の表を含む) の扱いは変えない。
インスタンス化するときも同じにする。
これは、[ADR 0022](0022-subsetting.md) の「実装しないこと」の、ビューを作れない表を `Malformed` とする決まりの例外である。

### シェイピングの横の送り幅

`Instance::base_advance` は、`metrics.has_data()` が偽のとき、`hb_units_per_em() / 2` を返す。
これは [ADR 0010](0010-font-foundation.md) の「メトリクスが無ければ `unitsPerEm / 2`」のとおりである。
`Metrics::advance` と `hb_glyf` は変えない。
HarfBuzz は、ファントムポイントに既定の送り幅の代わりの値を使わないからである。
縦の送り幅は変えない。

この直しは、`Instance::advance` を通る公開の API (`Face` の横の送り幅、`layout_query.rs` と `metrics.rs` の呼び出し) にも効く。
どれも [ADR 0010](0010-font-foundation.md) の `advance` の決まりに従うものなので、同じ値になるのが正しい。

### 仕様書

- [`docs/specifications/subsetting.md`](../specifications/subsetting.md) の `Malformed` の段落に、不正なヘッダーの扱いを書き、この ADR へのリンクを付ける。
- [`docs/specifications/fonts.md`](../specifications/fonts.md) の 100 行の「hheaが無くhmtxがあるフォントでは、長いメトリクスが0個なので、すべて0になる」を、ヘッダーが無いか不正なら `unitsPerEm / 2` を返すと直し、[ADR 0010](0010-font-foundation.md) とこの ADR へのリンクを付ける。

README は変えない。

## 実装しないこと

- ヘッダーの minor の版の確かめ。
  HarfBuzz も見ず、今の sofel も見ないので、振る舞いは同じである。
- `HVAR` と `VVAR` を、ヘッダーとともに落とすこと。
  HarfBuzz は残すからである。
- FreeType の経路 (`ft_metrics`) とアウトラインの経路の変更。
  この ADR は、HarfBuzz と比べた経路だけを扱う。
  FreeType がこれらのフォントをどう扱うかは確かめていない。
- 壊れた表についての、ほかの HarfBuzz との違いを直すこと。
  [ADR 0022](0022-subsetting.md) の決まりのとおりである。

## 不変条件

- I1: ヘッダーの版の major が 1 でないか、ヘッダーが固定の長さより短いフォントをサブセット化すると、ほかの理由で失敗しない限り成功し、出力はそのヘッダーと対応する送り幅の表を含まない。
- I2: I1 の出力は、入力のほかの表のうち、HarfBuzz が残す表 (もう一方の向きのヘッダーと送り幅の表、`HVAR`、`VVAR`、`MVAR`) をすべて含む。
- I3: 横のヘッダーが無いか、I1 の意味で不正なフォントで、`Instance::advance` はどのグリフでも `hb_units_per_em() / 2` を返す。
- I4: ヘッダーが正しいフォントのサブセット化の出力と、`Instance::advance` の値は、この ADR の前と同じである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `hhea` の major が 0 | 成功し、`hhea` と `hmtx` が無い。`Instance::advance` は `hb_units_per_em() / 2` | I1, I2, I3 |
| `hhea` の major が 2 | 同上 | I1, I2, I3 |
| `hhea` の major が 0xFFFF | 同上 | I1, I2, I3 |
| `hhea` が 35 バイト (一つ足りない) | 同上 | I1, I2, I3 |
| `hhea` が無く `hmtx` がある | `Instance::advance` は `hb_units_per_em() / 2` | I3 |
| `hhea` がちょうど 36 バイトで major が 1 | 今と同じ | I4 |
| `hhea` の minor が 1 | 今と同じ | I4 |
| `vhea` の major が 0 | 成功し、`vhea` と `vmtx` が無く、`hhea` と `hmtx` は残る | I1, I2 |
| `vhea` が 35 バイト | 同上 | I1, I2 |
| `HHEA` が 37 バイト (一つ足りない) | 成功し、`HHEA` と `HMTX` が無い | I1, I2 |
| 可変フォントの `hhea` の major が 0 をインスタンス化 | 成功し、`hhea` と `hmtx` が無い | I1, I2 |

## 受けいれ条件

- A1: 不変条件 I1 から I4 のテストが通る。
- A2: 「調査した事項」の実測の種のフォントと変えたものについて、`sofel-subset` の出力が `hb-dump --subset` の出力とバイト単位で同じになり、`sofel-shape` の出力が `hb-dump --shape` と同じになる。
  `hb-dump` は CI の参照のツール (`scripts/build-ci-reference-tools.sh`) で作り、`sofel-conformance` のテストとして確かめる。
- A3: 仕様書が、「仕様書」のとおりに直っている。

## テスト設計

- I1、I2: `sofel-subset` のテストで、種のフォントのヘッダーのバイトを変え、`subset` が成功し、出力の表の目録にヘッダーと送り幅の表が無く、ほかの表があることを確かめる。
- I3: `sofel-font` のテストで、`hhea` を変えたフォントと `hhea` の無いフォントの `Instance::advance` が `hb_units_per_em() / 2` であることを確かめる。
- I4: 今のサブセット化とシェイピングの適合のテストと、`glyph_render_unchanged.rs` の描画のハッシュが、変えずに通ることで確かめる。
- A2: `sofel-conformance` に、変えたフォントを `hb-dump` と比べるテストを足す。
  変えたフォントは、テストの中で種のフォントのバイトを変えて作り、リポジトリに置かない。
- テストの名前は、`adr0204_i<番号>_<内容>` と `adr0204_a2_<内容>` とする。

## トレードオフ

- 利点: 不正なヘッダーのフォントのサブセット化が、HarfBuzz と同じく成功する。
- 利点: ヘッダーが無いか不正なフォントの横の送り幅が、[ADR 0010](0010-font-foundation.md) と HarfBuzz に合う。
- 欠点: 送り幅の表の無い出力ができる。
  OpenType の必須の表を欠くが、HarfBuzz の出力と同じである。
- 欠点: [ADR 0022](0022-subsetting.md) が保証しない壊れた入力の振る舞いを、この場合だけ HarfBuzz に合わせる。
  ほかの壊れた入力では、引き続き違いがありうる。

## 参考文献

- [ADR 0010](0010-font-foundation.md)、[ADR 0022](0022-subsetting.md)、[ADR 0100](0100-common-face-api.md)
- HarfBuzz 15.1.0 (`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`): `src/hb-ot-hhea-table.hh`、`src/hb-ot-hmtx-table.hh`、`src/hb-subset-table-other.cc`、`src/hb-subset-table.hh`、`src/hb-ot-font.cc`
- OpenType 1.9.1, hhea: https://learn.microsoft.com/en-us/typography/opentype/spec/hhea
