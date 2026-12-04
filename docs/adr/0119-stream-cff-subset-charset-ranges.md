# ADR 0119: CFF サブセット化で charset の範囲を順に読む

Status: accepted-pending

## 文脈

[ADR 0022](0022-subsetting.md) は、CFF のサブセットを HarfBuzz とバイト単位で一致させる。
[ロードマップ](../roadmap.md#性能) は、SourceHanSans のグリフ番号を保持するサブセット化を性能改善の対象としている。
[ADR 0118](0118-profile-roadmap-performance-cases.md) のサブセット化の切り分けのうち、この ADR は CFF charset からグリフに対応する SID または CID を引く処理を扱う。

## 調査した事項

2026-11-17 の計測では、SourceHanSans-Regular_subset の前処理つき1918グリフでグリフ番号を保つ指定が、HarfBuzz の7.70倍（[linux-x64](../benchmarks/2026-11-17-stage2-rerun-ci-linux-x64.md)）と9.11倍（[macos-arm64](../benchmarks/2026-11-17-stage2-rerun-ci-macos-arm64.md)）だった。
同じ linux-x64 の記録で、先頭10文字に絞ってグリフ番号を保つ指定は109.65倍だった。

sofel `033720de` を macOS 27.0 arm64、Rust 1.100.0 で release ビルドし、`sofel-bench --testdata target/testdata --filter 'subset prepared (1918 glyphs, retain-gids)'` を実行した。
実行中に `sample <pid> 1 1` で取った主スレッドの681標本のうち、235標本のスタックに `HbCharset::sid` が現れた。
この関数は sofel の CFF 書き出しから呼ばれていた。
同じプロセスでは、HarfBuzz の計時や照合も順に走るため、235という数は sofel の処理時間に占める比率には使えない。

`crates/sofel-subset/src/tables/cff/mod.rs` の `old_glyphs` は、出力のグリフ番号順に、元のグリフ番号を返す。
グリフ番号保持で対応の無い番号では、その番号自身を元の番号として返す。
charset の書き出しの計画は、この列の各要素について `acc.hb.sid(old)` を呼ぶ。
`crates/sofel-read/src/cff/hb.rs` の `HbCharset::sid` は、形式1と2では呼び出しのたびに先頭の範囲から探す。
このため、同じ範囲を隣のグリフでも繰り返し読む。

[ADR 0025](0025-cff-charset-index.md) の `CharsetIndex` は FreeType に合わせて SID の範囲を切り詰める。
サブセット化の対応を変えないためには、`HbCharset` と同じ範囲と `u32` の加算を使う必要がある。

## 実装すること

- CFF charset の出力を計画するループの中で、形式1と2の元の範囲を共有して読む。現在の範囲の先頭グリフ番号、最初の SID または CID、範囲の長さ、次に読む範囲の位置を持つ。
- 問い合わせのグリフ番号が現在の範囲を越えたら次の範囲へ進める。出力のグリフ番号を指定するマッピングなどで、現在の範囲より手前に戻る問い合わせが来たら、既存の `HbCharset::sid` で引く。
- 既定の charset と形式0の直接参照、および `CFF_IDENTITY_CHARSET` の経路は、既存の処理を使う。結果の並び、SID の付け直し、空いたグリフの扱い、出力形式の選択は [ADR 0022](0022-subsetting.md) のとおりとする。
- 作業は互換の機能を実装した後に始める。計測の基準、対照項目、変更前後の記録は [ADR 0118](0118-profile-roadmap-performance-cases.md) に従う。

## 実装しないこと

- `Prepared` のキャッシュや公開 API の変更。
- charset を参照する他の経路の高速化。

## 不変条件

- I1: charset の出力の計画が使う SID または CID は、同じ元グリフ番号に対する `HbCharset::sid` の値と等しい。
- I2: 形式1または2の charset を単調に増える元グリフ番号で引くとき、それぞれの範囲を一度だけ読む。
- I3: 同じ入力とオプションで、変更前後のサブセットの全バイトが等しい。前処理の有無でも出力が等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 同じ範囲の最初と最後のグリフ | 既存と同じ値。範囲を1回読む | I1、I2 |
| ある範囲の最後、次の範囲の最初 | 2つの範囲を順に1回ずつ読む | I1、I2 |
| 次の範囲から前の範囲へ戻る、または元フォントのグリフ数と同じ番号を引く | 既存と同じ値を返す | I1 |
| 出力のグリフ番号を保持して穴が開く場合と、番号を詰める場合 | 変更前のグリフ番号と charset のバイト列を保つ | I3 |

## 受けいれ条件

- A1: SourceHanSans の先頭10文字を残すグリフ番号保持と、前処理つき1918グリフのグリフ番号保持で、変更前より再現して短くなる。比較する環境ごとの値を `docs/benchmarks/` に記録する。

## テスト設計

- I1、I2：形式1と2の合成 charset を使い、境界表の内容と、先頭 SID が `0xFFFF` に近い範囲を確かめる。範囲を読む回数はテストで確かめる。テスト名は `adr0119_i<n>_...` とする。
- I3：[ADR 0022](0022-subsetting.md) の HarfBuzz 適合テストを前処理の有無で走らせ、明示のグリフマッピングで元グリフ番号が逆順になる場合も確かめる。
- A1：[ADR 0118](0118-profile-roadmap-performance-cases.md) に従い、同じ条件で変更前後を測る。対照には同じフォントのグリフ番号保持なしの項目と、Roboto のグリフ番号保持の項目を使う。

## トレードオフ

昇順の参照では、グリフごとに範囲の先頭から探す費用がなくなる。元グリフ番号が戻る参照には、既存の先頭からの探索が残る。
範囲のインデックスを作る方式なら任意の順で速く引けるが、すべての範囲を記録する配列の確保が要る。

## 参考文献

- [ADR 0022](0022-subsetting.md)、[ADR 0025](0025-cff-charset-index.md)、[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)、[ADR 0118](0118-profile-roadmap-performance-cases.md)
