# ADR 0210: GPOSのクラス別ペア調整をプラン内の索引で引く

Status: accepted-pending

## 文脈

実コードを整形するとき、GPOSのクラス別ペア調整は最初のグリフのCoverageと、ペアの各グリフのClassDefを引く。
Source Serifではこれらの表に100件以上の範囲があり、同じシェーピングプランを使う各ランで探索を繰り返す。
[ADR 0120](0120-cache-chaining-context-classdefs.md) のキャッシュは連鎖コンテキストのClassDefを対象とする。
このADRではPairPos形式2の照会を対象にする。

## 調査した事項

React DOMのコード9,971字をSource Serifで整形するプロファイルでは、`Coverage::get` が末端のCPU標本が21.0%だった。
固定フォントの `kern` にあるPairPos形式2の一つでは、Coverageが117範囲、最初のClassDefが235範囲だった。[CPUプロファイル](../benchmarks/2026-12-13-sofel-rust-profiling.md#cpuサンプル) [テーブルの調査](../research/2026-12-13-gpos-pair-indexes.md)

基準 `413da045` に対し、同じLinuxランナーでCoverageだけを索引化すると、プランを再利用した実コード214ランがネイティブで7.0%、WASIで10.9%短縮した。
ClassDefだけでは4.3%と2.1%、両方では12.3%と18.2%短縮した。
両方を一律に索引化した版は、Source Serifのプラン生成が26.0→74.7 µsと39.3→133.3 µsに延びた。[単独と組み合わせの実測](../benchmarks/2026-12-13-gpos-pair-indexes-native-wasi.md)

選択済みlookupと範囲形式のClassDefに準備を絞った版では、実コード214ランがネイティブで2.252→1.972 ms、WASIで4.186→3.528 msになった。
プラン生成はSource Serifで22.4→29.4 µsと29.7→44.6 µsだった。
Mplus 1pの日本語単一ラン9,999字の中央値は1.060→1.063 msと1.741→1.733 msだった。
同じ比較の出力ハッシュおよび公開API・C ABIの一覧は一致した。[軽量版の実測](../benchmarks/2026-12-13-gpos-pair-indexes-native-wasi.md)

別のランナーで同じ試作を計り直すと、実コード214ランは2.720→2.418 msと5.194→4.351 msになった。
Mplus 1pのWASIプラン生成は初回に40.0%延びたが、再計測の中央値は33.026→33.908 µsだった。
異なる文字9,999字のWASIは再計測で1.4%延びた。
Mplus 1pには対象サブテーブルが無く、対照での時間差の原因は未確定である。

## 実装すること

`ShapePlan` が適用するGPOSのトップレベルlookupを決めた後で、そのlookupにあるPairPos形式2の索引を準備する。
索引を持たないlookupでも照会結果は既存の表から得られる。
コンテキストからだけ参照されるlookupも既存の照会を使える。
索引はプランが所有し、同じプランを使うランで再利用する。
GPOSを適用しないプランでは準備しない。

## アルゴリズム

Coverage形式1と2について、先頭GIDからの差を添字にしたビット集合を使う。
集合の範囲外とビットが0のGIDは対象外である。
PairPos形式2で参照するClassDef形式2は、先頭GIDを基準とした `u16` 配列に展開する。
範囲の穴と配列の範囲外はクラス0を返す。
ClassDef形式1と3は既存の直接参照を使う。

各表は、レコードを昇順に読め、範囲に重なりがなく、先頭から末尾まで4,096 GID以内に収まる場合に展開する。
空、対象外の形式、順序の乱れ、重なり、範囲の逆転、サイズ上限または予算を超える場合は、その表だけ既存の照会を使う。
プランごとの索引予算は、ヒープに作る索引の本体と配列を合計して64 KiBとする。
索引が1つも出来なかったサブテーブルは索引本体を確保しない。

## 実装しないこと

PairPos形式1のCoverageのインデックス、GDEFの分類、連鎖コンテキストのキャッシュ、および24ビット形式の既存の照会方法を保つ。
公開Rust APIとC ABIを維持する。

## 不変条件

- I1: Coverage索引の所属判定は、既存の `Coverage::get` が値を返すかどうかとすべてのGIDで一致する。
- I2: ClassDef索引が返すクラスは、既存の `ClassDef::get` とすべてのGIDで一致する。
- I3: GPOSのlookup順、適用の成否、バッファ位置、グリフID、クラスタ、フラグ、送り幅と位置が既存の経路と一致する。
- I4: プランは予算を超える索引を確保せず、索引を作れない表も既存の経路で引く。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空のCoverage、単一GID、64ビット語をまたぐGID、範囲外 | 既存の所属判定と一致する | I1 |
| ClassDefに穴がある場合、明示的なクラス0、値65535 | 穴と範囲外は0を返し、明示値を保つ | I2 |
| 4,096 GIDと4,097 GIDの範囲、索引予算がちょうど収まる場合と超える場合 | 上限内だけを索引化し、範囲外と予算不足は既存の結果を返す | I1, I2, I4 |
| 重複・逆順・重なったレコード、24ビット形式 | 既存の照会を使い同じ結果になる | I1, I2, I4 |
| 索引対象のlookupが後続グリフを飛ばす場合、ネストしたlookup、補正値が表の末尾を超える場合 | 既存の位置とフラグの処理を保つ | I3 |

## 受けいれ条件

- A1: 出力の境界テスト、HarfBuzz適合、`wasm32-unknown-unknown` ビルド、および公開APIとC ABIの照合が通る。
- A2: 同一ランナーのネイティブとWASIで、プランを再利用する実コード214ランの短縮がA/Aの揺れを超える。日本語9,999字の単一ラン、短いラン、結合マークの対照で、索引に起因する退行が再現しない。
- A3: 索引を作れるプランと索引対象のないプランの生成時間および割り当て量を記録する。Source Serifの実コード214ランの短縮時間は、一度のプラン生成に加わる時間を上回る。索引対象のないMplus 1pでプランの生成に再現性のある退行が残る場合は、準備経路を切り分けて再計測する。

## テスト設計

- I1とI2では、形式1と2のCoverage、形式2のClassDef、穴と境界のある表を基準の照会と全GIDで比較する。テスト名に `adr0210_i1_` または `adr0210_i2_` を付ける。
- I3とI4では、索引の有無で全出力を照合し、予算の境界、途中で予算に達した場合のフォールバックと、選択されたlookupの順序を検査する。
- A2とA3では、準備済みの実コードの整形とプラン生成を別々に、A/A、ABBA、BAABで比較する。単独のCoverage案とClassDef案の計測記録も残す。

## トレードオフ

索引はプランの生成時に走査と確保を追加する。
計測したSource Serifでは要求バイト数がネイティブで12,716バイト、WASIで12,252バイト増えた。
短いランひとつでプランを破棄する場合は準備費用が支配的になり得る。
密な配列の上限を超える疎な表や、選択済みlookupから直接使われない表の照会には従来の費用が残る。

## 参考文献

- [OpenTypeのPair Adjustment Positioning](https://learn.microsoft.com/en-us/typography/opentype/spec/gpos#lookup-type-2-subtable-pair-adjustment-positioning)
- [OpenTypeのCoverageとClass Definition](https://learn.microsoft.com/en-us/typography/opentype/spec/chapter2#coverage-table)
- [HarfBuzzのPairPos形式2](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GPOS/PairPosFormat2.hh#L214-L256)
